//! A borítóképek tárolása (a tartalmuk hash-ével elnevezve, így minden kép egyszer van meg)
//! és a bélyegképek (igény szerint készülnek, aztán a lemezről jönnek).

use std::io;
use std::path::{Path, PathBuf};

use image::ImageFormat;
use image::imageops::FilterType;

/// A bélyegképek mérete (px, a hosszabbik oldal). A kért méret felfelé kerekítődik ezek egyikére.
pub const THUMBNAIL_SIZES: [u32; 4] = [128, 256, 512, 1024];

pub struct CoverStore {
    dir: PathBuf,
}

impl CoverStore {
    pub fn new(dir: PathBuf) -> io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    /// Elmenti a képet (ha még nincs meg), és visszaadja az azonosítóját. Csak JPEG és PNG.
    pub fn save(&self, data: &[u8]) -> io::Result<String> {
        let ext = match image::guess_format(data) {
            Ok(ImageFormat::Jpeg) => "jpg",
            Ok(ImageFormat::Png) => "png",
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "a borító nem JPEG vagy PNG")),
        };
        let hash = blake3::hash(data).to_hex()[..32].to_owned();
        let path = self.dir.join(format!("{hash}.{ext}"));
        if !path.exists() {
            write_atomic(&path, data)?;
        }
        Ok(hash)
    }

    /// Érvényes azonosító-e (32 hexa karakter) – a fájlnévbe csak ilyen kerülhet.
    pub fn is_valid_id(id: &str) -> bool {
        id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    /// Az eredeti kép és a MIME típusa.
    pub fn original(&self, id: &str) -> Option<(PathBuf, &'static str)> {
        if !Self::is_valid_id(id) {
            return None;
        }
        [("jpg", "image/jpeg"), ("png", "image/png")]
            .into_iter()
            .map(|(ext, mime)| (self.dir.join(format!("{id}.{ext}")), mime))
            .find(|(p, _)| p.is_file())
    }

    /// Bélyegkép (JPEG) legalább `size` px-es hosszabbik oldallal. Ha az eredeti nem nagyobb
    /// ennél, az eredetit adja. Blokkoló (képátméretezés).
    pub fn thumbnail(&self, id: &str, size: u32) -> io::Result<Option<(PathBuf, &'static str)>> {
        let Some((original, mime)) = self.original(id) else {
            return Ok(None);
        };
        let size = THUMBNAIL_SIZES.iter().copied().find(|s| *s >= size).unwrap_or(THUMBNAIL_SIZES[THUMBNAIL_SIZES.len() - 1]);
        let path = self.dir.join(format!("{id}-{size}.jpg"));
        if path.is_file() {
            return Ok(Some((path, "image/jpeg")));
        }
        let img = image::open(&original).map_err(io::Error::other)?;
        if img.width().max(img.height()) <= size {
            return Ok(Some((original, mime)));
        }
        let small = img.resize(size, size, FilterType::Lanczos3).into_rgb8();
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 88).encode_image(&small).map_err(io::Error::other)?;
        write_atomic(&path, &bytes)?;
        Ok(Some((path, "image/jpeg")))
    }
}

fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([200, 120, 40]));
        let mut out = Vec::new();
        img.write_to(&mut io::Cursor::new(&mut out), ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn saves_once_and_makes_thumbnails() {
        let dir = tempfile::tempdir().unwrap();
        let store = CoverStore::new(dir.path().join("covers")).unwrap();
        let data = png(600, 400);
        let id = store.save(&data).unwrap();
        assert_eq!(store.save(&data).unwrap(), id);
        assert!(CoverStore::is_valid_id(&id));

        let (orig, mime) = store.original(&id).unwrap();
        assert_eq!((std::fs::read(orig).unwrap(), mime), (data, "image/png"));

        let (thumb, mime) = store.thumbnail(&id, 200).unwrap().unwrap();
        assert_eq!(mime, "image/jpeg");
        let t = image::open(thumb).unwrap();
        assert_eq!((t.width(), t.height()), (256, 171));

        let (big, mime) = store.thumbnail(&id, 1000).unwrap().unwrap();
        assert_eq!(mime, "image/png", "kisebb az eredeti, mint 1024");
        assert!(big.ends_with(format!("{id}.png")));
    }

    #[test]
    fn rejects_bad_ids_and_formats() {
        let dir = tempfile::tempdir().unwrap();
        let store = CoverStore::new(dir.path().to_path_buf()).unwrap();
        assert!(store.original("../../etc/passwd").is_none());
        assert!(!CoverStore::is_valid_id("ABCDEF0123456789abcdef0123456789"));
        assert!(store.save(b"GIF89a....").is_err());
    }
}
