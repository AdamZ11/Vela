//! Egy kiadásmappa beolvasása: címkék, formátum, borító (blokkoló, külön szálon fut).

use std::io::Cursor;
use std::path::{Path, PathBuf};

use vela_engine::meta::{self, Cover, Tags};
use vela_engine::mqa::{self, Mqa};

use super::group::{AudioFile, Release, group};
use super::walk::ReleaseDir;

/// Honnan van a borító.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverSource {
    Embedded,
    Folder,
}

impl CoverSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Embedded => "embedded",
            Self::Folder => "folder",
        }
    }
}

/// Egy albumverzió borítója.
#[derive(Debug, Clone)]
pub struct FoundCover {
    pub data: Vec<u8>,
    pub source: CoverSource,
    /// A mappabeli kép neve (pl. `folder.jpg`).
    pub file: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// A beolvasott mappa.
#[derive(Debug)]
pub struct ReadRelease {
    pub dir: ReleaseDir,
    pub files: Vec<AudioFile>,
    pub releases: Vec<(Release, Option<FoundCover>)>,
    /// Az olvashatatlan fájlok és az ok.
    pub failed: Vec<(PathBuf, String)>,
}

/// A jelben ennyi másodpercig keresi az MQA szinkronszavát (ha a címke nem árulja el).
const MQA_SCAN_SECS: f64 = 8.0;

/// Beolvassa a mappa minden hangfájlját, és albumverziókba rendezi.
pub fn read_release(dir: ReleaseDir) -> ReadRelease {
    let mut files = Vec::with_capacity(dir.files.len());
    let mut failed = Vec::new();
    for f in &dir.files {
        let (stream, mqa) = match vela_engine::open(&f.path) {
            Ok(mut source) => {
                let stream = source.info().clone();
                let mqa = mqa::from_tags(&f.path).or_else(|| mqa::detect(source.as_mut(), MQA_SCAN_SECS).then(Mqa::default));
                (stream, mqa)
            }
            Err(e) => {
                failed.push((f.path.clone(), explain(&f.path, &e.to_string())));
                continue;
            }
        };
        let tags = meta::read_embedded(&f.path).unwrap_or_else(|e| {
            tracing::debug!("címkék: {e}");
            Tags::default()
        });
        let tagged = Tags { cover: None, ..tags.clone() } != Tags::default();
        files.push(AudioFile { path: f.path.clone(), size: f.size, modified: f.modified, tags, tagged, stream, mqa });
    }

    let releases = group(&dir.dir, &files)
        .into_iter()
        .map(|r| {
            let cover = find_cover(&dir.dir, &r, &files);
            (r, cover)
        })
        .collect();
    // A beágyazott képekre már nincs szükség.
    for f in &mut files {
        f.tags.cover = None;
    }
    ReadRelease { dir, files, releases, failed }
}

/// A hibaüzenet kiegészítése, ha a fájl eleje csupa nulla: ez jellemzően félbemaradt
/// letöltés (a még le nem töltött részek helyén nullák vannak).
fn explain(path: &Path, error: &str) -> String {
    let mut head = [0xFFu8; 4096];
    let n = std::fs::File::open(path).and_then(|mut f| std::io::Read::read(&mut f, &mut head)).unwrap_or(0);
    if n > 0 && head[..n].iter().all(|b| *b == 0) {
        "A fájl eleje üres (csupa nulla bájt): valószínűleg még tart a letöltése, vagy sérült. Ha elkészül, a következő szkennelés beolvassa.".into()
    } else {
        error.to_owned()
    }
}

/// Az első (sorrend szerinti) szám beágyazott borítója; ha egyikben sincs, a legjobb
/// pontszámú kép a mappából ([`folder_images`]).
fn find_cover(dir: &Path, release: &Release, files: &[AudioFile]) -> Option<FoundCover> {
    let embedded = release.tracks.iter().find_map(|t| files[t.file].tags.cover.as_ref()).and_then(|c| usable(c, CoverSource::Embedded, None));
    embedded.or_else(|| {
        folder_images(dir, release, files).into_iter().find_map(|(_, path)| {
            let data = std::fs::read(&path).ok()?;
            let name = path.strip_prefix(dir).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            usable(&Cover { mime: String::new(), data }, CoverSource::Folder, Some(name))
        })
    })
}

/// Almappák, amelyekben borító lehet („Covers”, „Album Artwork”, „Iron Maiden - Scans”…).
const COVER_DIR_WORDS: &[&str] = &["cover", "covers", "artwork", "art", "scans", "scan", "images", "pictures", "pics"];
/// Ezek nem előlapok.
const NOT_FRONT: &[&str] =
    &["back", "rear", "inside", "inlay", "inner", "label", "side", "tray", "booklet", "page", "cd", "disc", "disk", "report", "logo", "matrix", "obi"];
const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png"];

/// Borítós almappa-e („Covers”, „Album Artwork”, „Iron Maiden - Scans”).
pub fn is_cover_dir(name: &str) -> bool {
    words(name).iter().any(|w| COVER_DIR_WORDS.contains(&w.as_str()))
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// Mennyire valószínű, hogy a kép (a fájlneve alapján) az album előlapja; `None`, ha nem az.
/// `alone`: ez az egyetlen kép a kiadásmappában.
fn cover_score(stem: &str, title: &str, artist: &str, alone: bool) -> Option<i32> {
    let w = words(stem);
    if w.iter().any(|x| NOT_FRONT.contains(&x.as_str()) || x.starts_with("back") || x.starts_with("spectr")) {
        return None;
    }
    let title = words(title);
    let artist = words(artist);
    // A cím szavai egymás után, egész szavanként szerepelnek-e a fájlnévben.
    let has_title = !title.is_empty() && w.windows(title.len()).any(|win| win == title.as_slice());
    let score = if w.len() == 1 && ["cover", "folder", "front", "albumart", "album"].contains(&w[0].as_str()) {
        100
    } else if w.iter().any(|x| x.starts_with("front")) {
        90
    } else if w.iter().any(|x| x.starts_with("cover")) {
        80
    } else if has_title {
        70
    } else if w.iter().any(|x| x == "face") {
        60
    } else if !artist.is_empty() && w == artist {
        55
    } else if w.last().is_some_and(|x| x == "f") {
        50
    } else if w.iter().any(|x| x.starts_with("thumb")) {
        20
    } else if alone {
        10
    } else {
        return None;
    };
    Some(score)
}

/// A borítójelölt képek pontszám szerint csökkenő sorrendben: a kiadásmappában, a
/// lemezmappákban és a borítós almappákban (ezekben kicsit kevesebb ponttal).
pub fn folder_images(dir: &Path, release: &Release, files: &[AudioFile]) -> Vec<(i32, PathBuf)> {
    let images = |d: &Path| -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(d) else { return Vec::new() };
        let mut v: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())))
            .collect();
        v.sort();
        v
    };
    let mut dirs: Vec<(PathBuf, i32)> = vec![(dir.to_path_buf(), 0)];
    for t in &release.tracks {
        if let Some(p) = files[t.file].path.parent()
            && !dirs.iter().any(|(d, _)| d == p)
        {
            dirs.push((p.to_path_buf(), 5));
        }
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        let mut subs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir() && p.file_name().and_then(|n| n.to_str()).is_some_and(is_cover_dir))
            .collect();
        subs.sort();
        dirs.extend(subs.into_iter().filter(|s| !dirs.iter().any(|(d, _)| d == s)).map(|s| (s, 5)).collect::<Vec<_>>());
    }

    let mut out = Vec::new();
    for (d, penalty) in &dirs {
        let found = images(d);
        let alone = *penalty == 0 && found.len() == 1;
        for p in found {
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if let Some(score) = cover_score(stem, &release.title, &release.artist, alone) {
                out.push((score - penalty, p));
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    out
}

/// Csak a JPEG és a PNG borító használható (ezekből készül bélyegkép is).
fn usable(cover: &Cover, source: CoverSource, file: Option<String>) -> Option<FoundCover> {
    let format = image::guess_format(&cover.data).ok()?;
    if !matches!(format, image::ImageFormat::Jpeg | image::ImageFormat::Png) {
        tracing::debug!("nem támogatott borítóformátum: {format:?}");
        return None;
    }
    let dims = image::ImageReader::with_format(Cursor::new(&cover.data), format).into_dimensions().ok();
    Some(FoundCover { data: cover.data.clone(), source, file, width: dims.map(|d| d.0), height: dims.map(|d| d.1) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_names() {
        let s = |stem: &str| cover_score(stem, "Black Ice", "AC/DC", false);
        assert_eq!(s("folder"), Some(100));
        assert_eq!(s("Cover"), Some(100));
        assert_eq!(s("ACDC - Ballbreaker-(front)"), Some(90));
        assert_eq!(s("Cover_Front"), Some(90));
        assert_eq!(s("Cover11"), Some(80));
        assert_eq!(s("Album_Cover"), Some(80));
        assert_eq!(s("Black Ice"), Some(70));
        assert_eq!(cover_score("For_Those_About_to_Rock_We_Salute_Y[1]", "For Those About To Rock", "x", false), Some(70));
        assert_eq!(cover_score("While She Sleeps - So What", "So What?", "x", false), Some(70));
        assert_eq!(s("Blackice"), None);
        assert_eq!(s("Book - Face"), Some(60));
        assert_eq!(s("ACDC"), None, "a key-jel (írásjel nélkül) nem egyezik");
        assert_eq!(cover_score("AC DC", "x", "AC/DC", false), Some(55));
        assert_eq!(s("killers_f"), Some(50));
        assert_eq!(s("thumb"), Some(20));
        assert_eq!(s("FiLMFiX.jpeg"), None);
        assert_eq!(cover_score("FiLMFiX.jpeg", "x", "y", true), Some(10), "egyedüli kép");
        for no in ["Cover_Back", "back", "Rear", "Side 1", "ACDC - Ballbreaker-(cd)", "Booklet_01", "Book_Page-1", "01 - Halo.flac_report", "label 001", "Inlay"] {
            assert_eq!(s(no), None, "{no}");
        }
    }

    #[test]
    fn best_folder_image_wins() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ACDC - Fly on the Wall");
        for f in ["FiLMFiX.jpeg.jpg", "thumb.jpg", "Covers Fly_On_The_Wall/Book - page (1).jpg", "Covers Fly_On_The_Wall/Book_Face.jpg", "CD1/01.flac"] {
            let p = dir.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let release = Release {
            group_key: String::new(),
            title: "Fly on the Wall".into(),
            artist: "AC/DC".into(),
            year: None,
            genre: None,
            label: None,
            catalog_number: None,
            musicbrainz_release_id: None,
            release_type: super::super::group::ReleaseType::Album,
            tracks: vec![],
        };
        let found: Vec<_> = folder_images(&dir, &release, &[]).into_iter().map(|(s, p)| (s, p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/"))).collect();
        assert_eq!(found, [(55, "Covers Fly_On_The_Wall/Book_Face.jpg".to_owned()), (20, "thumb.jpg".to_owned())]);
    }

    #[test]
    fn zero_filled_files_are_explained() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("letoltes.flac");
        std::fs::write(&p, vec![0u8; 10_000]).unwrap();
        assert!(super::explain(&p, "Nem támogatott formátum").contains("letöltése"));
        std::fs::write(&p, b"szemet").unwrap();
        assert_eq!(super::explain(&p, "Nem támogatott formátum"), "Nem támogatott formátum");
    }
}
