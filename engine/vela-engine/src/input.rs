//! Bemenetek: honnan jön egy hangfájl (helyi fájl vagy a Vela-szerver HTTP-n), és a bájtjai
//! kereshető forrásként.

use std::fmt;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::http::{HttpBytes, HttpOptions};
use crate::{Error, Result};

/// Egy szám helye: helyi fájl vagy `http://` cím (a szerver stream végpontja).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Location {
    File(PathBuf),
    Url(String),
}

impl Location {
    /// `http://` vagy `https://` kezdetű szöveg → cím, minden más → fájl.
    pub fn parse(s: &str) -> Self {
        let lower = s.get(..8).unwrap_or(s).to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            Location::Url(s.to_owned())
        } else {
            Location::File(PathBuf::from(s))
        }
    }

    /// A fájl kiterjesztése kisbetűvel (címnél nincs).
    pub fn extension(&self) -> Option<String> {
        match self {
            Location::File(p) => p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase),
            Location::Url(_) => None,
        }
    }

    pub fn as_path(&self) -> Option<&Path> {
        match self {
            Location::File(p) => Some(p),
            Location::Url(_) => None,
        }
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Location::File(p) => write!(f, "{}", p.display()),
            Location::Url(u) => f.write_str(u),
        }
    }
}

impl From<PathBuf> for Location {
    fn from(p: PathBuf) -> Self {
        Location::File(p)
    }
}

impl From<&Path> for Location {
    fn from(p: &Path) -> Self {
        Location::File(p.to_path_buf())
    }
}

/// Kereshető bájtforrás, ismert hosszal.
pub trait ByteSource: Read + Seek + Send + Sync {
    fn len(&self) -> u64;

    /// Szabadon kereshető-e (az átkódolt folyam nem: csak a már letöltött részen belül).
    fn seekable(&self) -> bool {
        true
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Helyi fájl.
pub struct FileBytes {
    file: File,
    len: u64,
}

impl FileBytes {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).map_err(|e| Error::io(path, e))?;
        let len = file.metadata().map_err(|e| Error::io(path, e))?.len();
        Ok(Self { file, len })
    }
}

impl Read for FileBytes {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.file.read(buf)
    }
}

impl Seek for FileBytes {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(pos)
    }
}

impl ByteSource for FileBytes {
    fn len(&self) -> u64 {
        self.len
    }
}

/// A tároló a fájl eleje alapján.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Dsf,
    Dff,
    Flac,
    Wav,
    Aiff,
    /// Más (M4A, MKA…): a Symphonia ismeri fel.
    Other,
}

impl Container {
    /// Felismerés az első bájtokból. Az ID3v2 címke utáni FLAC-ot is felismeri, ha a címke
    /// belefér a kapott bájtokba.
    pub fn sniff(head: &[u8]) -> Self {
        let at = |i: usize, magic: &[u8]| head.get(i..i + magic.len()) == Some(magic);
        if at(0, b"DSD ") {
            return Container::Dsf;
        }
        if at(0, b"FRM8") {
            return Container::Dff;
        }
        if at(0, b"fLaC") {
            return Container::Flac;
        }
        if at(0, b"RIFF") && at(8, b"WAVE") || at(0, b"RF64") || at(0, b"BW64") {
            return Container::Wav;
        }
        if at(0, b"FORM") && (at(8, b"AIFF") || at(8, b"AIFC")) {
            return Container::Aiff;
        }
        if let Some(len) = id3v2_len(head)
            && let Ok(len) = usize::try_from(len)
            && at(len, b"fLaC")
        {
            return Container::Flac;
        }
        Container::Other
    }

    /// A kiterjesztés alapján (ha a tartalom nem árulja el).
    pub fn from_extension(ext: &str) -> Self {
        match ext {
            "dsf" => Container::Dsf,
            "dff" => Container::Dff,
            "flac" => Container::Flac,
            "wav" | "wave" => Container::Wav,
            "aif" | "aiff" | "aifc" => Container::Aiff,
            _ => Container::Other,
        }
    }
}

/// Egy fájl elején lévő ID3v2 címke teljes hossza (fejléccel, lábléccel).
pub fn id3v2_len(head: &[u8]) -> Option<u64> {
    if head.len() < 10 || &head[..3] != b"ID3" {
        return None;
    }
    let size = head[6..10].iter().fold(0u64, |acc, b| (acc << 7) | u64::from(b & 0x7f));
    let footer = if head[5] & 0x10 != 0 { 10 } else { 0 };
    Some(10 + size + footer)
}

/// Egy hely megnyitása bájtforrásként.
pub fn open_bytes(location: &Location, http: &HttpOptions) -> Result<Box<dyn ByteSource>> {
    match location {
        Location::File(p) => Ok(Box::new(FileBytes::open(p)?)),
        Location::Url(u) => Ok(Box::new(HttpBytes::open(u, http)?)),
    }
}

/// A forrás eleje (legfeljebb `n` bájt) a tároló felismeréséhez; utána visszaáll az elejére.
pub(crate) fn read_head(bytes: &mut dyn ByteSource, n: usize) -> std::io::Result<Vec<u8>> {
    let mut head = vec![0u8; n.min(usize::try_from(bytes.len()).unwrap_or(usize::MAX))];
    bytes.seek(SeekFrom::Start(0))?;
    bytes.read_exact(&mut head)?;
    // Hosszú ID3v2 címke (pl. beágyazott borítóval): a FLAC jelölő utána jön.
    if let Some(len) = id3v2_len(&head)
        && len + 4 > head.len() as u64
        && len + 4 <= bytes.len()
    {
        let mut magic = [0u8; 4];
        bytes.seek(SeekFrom::Start(len))?;
        bytes.read_exact(&mut magic)?;
        if &magic == b"fLaC" {
            head = b"fLaC".to_vec();
        }
    }
    bytes.seek(SeekFrom::Start(0))?;
    Ok(head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_locations() {
        assert_eq!(Location::parse("HTTP://vela:8080/api/tracks/1/stream"), Location::Url("HTTP://vela:8080/api/tracks/1/stream".into()));
        assert_eq!(Location::parse("D:\\a\\b.flac"), Location::File(PathBuf::from("D:\\a\\b.flac")));
        assert_eq!(Location::parse("http"), Location::File(PathBuf::from("http")));
        assert_eq!(Location::parse("/x/y.DSF").extension().as_deref(), Some("dsf"));
    }

    #[test]
    fn sniffs_containers() {
        assert_eq!(Container::sniff(b"DSD \x1c\0\0\0"), Container::Dsf);
        assert_eq!(Container::sniff(b"FRM8\0\0\0\0"), Container::Dff);
        assert_eq!(Container::sniff(b"fLaC\0\0\0\x22"), Container::Flac);
        assert_eq!(Container::sniff(b"RIFF\0\0\0\0WAVEfmt "), Container::Wav);
        assert_eq!(Container::sniff(b"FORM\0\0\0\0AIFF"), Container::Aiff);
        assert_eq!(Container::sniff(b"\0\0\0\x20ftypM4A "), Container::Other);
        let mut id3 = b"ID3\x04\0\0\0\0\0\x05".to_vec();
        id3.extend_from_slice(&[0; 5]);
        id3.extend_from_slice(b"fLaC");
        assert_eq!(id3v2_len(&id3), Some(15));
        assert_eq!(Container::sniff(&id3), Container::Flac);
    }
}
