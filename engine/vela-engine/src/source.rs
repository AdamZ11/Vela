//! Források: egy fájl megnyitása és a minták darabonkénti kiolvasása.

use std::path::{Path, PathBuf};

use crate::http::{HttpOptions, Remote};
use crate::input::{ByteSource, Container, Location};
use crate::{Error, Result, StreamInfo, dsd, pcm};

/// A lejátszható fájlok kiterjesztései (kisbetűvel).
pub const AUDIO_EXTENSIONS: [&str; 9] = ["flac", "wav", "aif", "aiff", "m4a", "mka", "dsf", "dff", "alac"];

/// Lejátszható hangfájl-e (a kiterjesztés alapján).
pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Fájlok és mappák → a bennük lévő hangfájlok. A mappákat bejárja (almappákkal együtt), a
/// tartalmukat név szerint rendezi; a megadott sorrendet megtartja. Ami nem hangfájl, kimarad.
pub fn collect_audio_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|e| Error::io(dir, e))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort_by_key(|p| p.to_string_lossy().to_lowercase());
        for p in entries {
            if p.is_dir() {
                walk(&p, out)?;
            } else if is_audio_file(&p) {
                out.push(p);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            walk(p, &mut out)?;
        } else if is_audio_file(p) {
            out.push(p.clone());
        }
    }
    Ok(out)
}

/// Egy kiolvasott darab.
#[derive(Debug, PartialEq, Eq)]
pub enum Chunk<'a> {
    /// Összefésült (interleaved) PCM minták, **jobbra igazítva**: az értékek a forrás
    /// bitmélységének tartományában vannak (24 bitnél −8 388 608 … 8 388 607), pontosan úgy,
    /// ahogy a fájlban.
    Pcm(&'a [i32]),
    /// DSD bájtok csatornánként összefésülve (L, R, L, R, …). Minden bájt 8 egymást követő
    /// DSD bit, **a legrégebbi bit a legfelső (MSB)**.
    Dsd(&'a [u8]),
}

/// Egy megnyitott hangforrás.
pub trait AudioSource: Send {
    fn info(&self) -> &StreamInfo;

    /// A fájl eredeti formátuma, ha a forrás átalakít (pl. [`crate::dsd2pcm::DsdToPcm`]);
    /// a felület és a jelút ezt mutatja.
    fn original_info(&self) -> &StreamInfo {
        self.info()
    }

    /// A következő darab, vagy `None` a forrás végén. Egy darab mindig egész számú keretet
    /// tartalmaz (minden csatornából ugyanannyit).
    fn next_chunk(&mut self) -> Result<Option<Chunk<'_>>>;

    /// Ugrás a `frame`-edik keretre (PCM: minta csatornánként, DSD: bit csatornánként).
    /// A fájl végén túli kérés a végére ugrik. Visszaadja a tényleges pozíciót: PCM-nél
    /// pontosan a kért, DSD-nél bájthatárra (8 bitre) lefelé kerekítve.
    fn seek(&mut self, frame: u64) -> Result<u64>;
}

/// Helyi fájl megnyitása: DSF / DFF → DSD olvasó, minden más → PCM dekódoló. A formátumot a
/// tartalom alapján ismeri fel (a kiterjesztés csak tipp).
pub fn open(path: &Path) -> Result<Box<dyn AudioSource>> {
    open_location(&Location::File(path.to_path_buf()), &HttpOptions::default())
}

/// Egy szám megnyitása a helye alapján (helyi fájl vagy a szerver címe).
pub fn open_location(location: &Location, http: &HttpOptions) -> Result<Box<dyn AudioSource>> {
    if let Location::Url(url) = location {
        return open_remote(crate::http::open(url, http)?, url, http);
    }
    let bytes = crate::input::open_bytes(location, http)?;
    open_bytes(bytes, location.extension().as_deref(), &location.to_string())
}

/// Egy megnyitott cím: fájl (Range-dzsel kereshető), vagy átkódolt folyam.
pub fn open_remote(remote: Remote, url: &str, http: &HttpOptions) -> Result<Box<dyn AudioSource>> {
    match remote {
        Remote::File(bytes) => open_bytes(Box::new(bytes), None, url),
        Remote::Stream(bytes) => Ok(Box::new(crate::transcoded::Transcoded::new(bytes, url, http)?)),
    }
}

/// Megnyitás egy bájtforrásból; `ext`: kiterjesztés-tipp, `name`: a hibaüzenetekhez.
pub fn open_bytes(mut bytes: Box<dyn ByteSource>, ext: Option<&str>, name: &str) -> Result<Box<dyn AudioSource>> {
    let head = crate::input::read_head(bytes.as_mut(), 64).map_err(|e| read_error(name, e))?;
    let container = match Container::sniff(&head) {
        Container::Other => ext.map_or(Container::Other, Container::from_extension),
        c => c,
    };
    match container {
        Container::Dsf => Ok(Box::new(dsd::DsdSource::dsf(bytes)?)),
        Container::Dff => Ok(Box::new(dsd::DsdSource::dff(bytes)?)),
        _ => Ok(Box::new(pcm::PcmSource::open_bytes(bytes, container, ext, name)?)),
    }
}

fn read_error(name: &str, e: std::io::Error) -> Error {
    if name.starts_with("http") { Error::Network(format!("{name}: {e}")) } else { Error::io(name, e) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_audio_files_recursively_in_name_order() {
        let dir = std::env::temp_dir().join(format!("vela-collect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("CD2")).unwrap();
        for f in ["b.flac", "A.dsf", "folder.jpg", "CD2/01.FLAC", "notes.txt"] {
            std::fs::write(dir.join(f), []).unwrap();
        }
        let single = dir.join("b.flac");
        let got = collect_audio_files(&[single.clone(), dir.clone(), dir.join("notes.txt")]).unwrap();
        let names: Vec<String> = got.iter().map(|p| p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/")).collect();
        assert_eq!(names, ["b.flac", "A.dsf", "b.flac", "CD2/01.FLAC"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
