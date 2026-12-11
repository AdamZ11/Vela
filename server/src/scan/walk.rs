//! Egy figyelt mappa bejárása: a hangfájlok kiadásmappánként, ujjlenyomattal.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio_util::sync::CancellationToken;
use vela_engine::source::is_audio_file;
use walkdir::WalkDir;

use super::group::release_dir;
use super::read::is_cover_dir;

/// Ezeket a mappákat kihagyja (rendszer- és NAS-mappák, lomtárak).
const SKIPPED_DIRS: &[&str] = &["@eadir", "#recycle", "#snapshot", "$recycle.bin", "system volume information", "lost+found"];
const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png"];

/// Egy fájl a lemezen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskFile {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
}

/// Egy kiadásmappa (lemezmappáival együtt) hangfájljai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseDir {
    pub dir: PathBuf,
    /// Név szerint rendezve.
    pub files: Vec<DiskFile>,
    /// A hangfájlok és a képek (borító) neve, mérete és módosítási ideje alapján: ha nem
    /// változott, a mappát nem kell újraolvasni.
    pub fingerprint: String,
}

/// A bejárás eredménye.
#[derive(Debug, Default)]
pub struct Walk {
    pub dirs: Vec<ReleaseDir>,
    /// A bejárás közben elért, de nem olvasható mappák, fájlok.
    pub errors: Vec<(PathBuf, String)>,
}

impl Walk {
    pub fn file_count(&self) -> usize {
        self.dirs.iter().map(|d| d.files.len()).sum()
    }
}

/// Bejárja a mappát. Hibát csak akkor ad, ha maga a gyökér nem olvasható; a többi hiba a
/// [`Walk::errors`]-ba kerül. Leállításkor `Ok(None)`.
pub fn walk(root: &Path, cancel: &CancellationToken) -> io::Result<Option<Walk>> {
    std::fs::read_dir(root)?;
    let mut audio: BTreeMap<PathBuf, Vec<DiskFile>> = BTreeMap::new();
    let mut images: BTreeMap<PathBuf, Vec<DiskFile>> = BTreeMap::new();
    let mut errors = Vec::new();

    let entries = WalkDir::new(root).follow_links(false).sort_by_file_name().into_iter().filter_entry(|e| {
        let name = e.file_name().to_string_lossy();
        e.depth() == 0 || !(name.starts_with('.') || (e.file_type().is_dir() && SKIPPED_DIRS.contains(&name.to_lowercase().as_str())))
    });
    for (n, entry) in entries.enumerate() {
        if n % 256 == 0 && cancel.is_cancelled() {
            return Ok(None);
        }
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                errors.push((e.path().map(Path::to_path_buf).unwrap_or_default(), e.to_string()));
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let is_image = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
        if !is_audio_file(path) && !is_image {
            continue;
        }
        if path.to_str().is_none() {
            errors.push((path.to_path_buf(), "A fájl neve nem UTF-8 kódolású.".into()));
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(e) => {
                errors.push((path.to_path_buf(), e.to_string()));
                continue;
            }
        };
        let file = DiskFile { path: path.to_path_buf(), size: meta.len(), modified: meta.modified().unwrap_or(UNIX_EPOCH) };
        if is_image {
            // A borítós almappák („Covers”) képei a kiadásmappához tartoznak.
            let parent = path.parent().unwrap_or(Path::new(""));
            let owner = match (parent.file_name().and_then(|n| n.to_str()), parent.parent()) {
                (Some(name), Some(grand)) if is_cover_dir(name) => grand.to_path_buf(),
                _ => release_dir(path),
            };
            images.entry(owner).or_default().push(file);
        } else {
            audio.entry(release_dir(path)).or_default().push(file);
        }
    }

    let dirs = audio
        .into_iter()
        .map(|(dir, files)| {
            let fingerprint = fingerprint(&dir, &files, images.get(&dir).map_or(&[][..], Vec::as_slice));
            ReleaseDir { dir, files, fingerprint }
        })
        .collect();
    Ok(Some(Walk { dirs, errors }))
}

fn fingerprint(dir: &Path, audio: &[DiskFile], images: &[DiskFile]) -> String {
    let mut h = blake3::Hasher::new();
    for (kind, files) in [("a", audio), ("i", images)] {
        for f in files {
            let rel = f.path.strip_prefix(dir).unwrap_or(&f.path);
            let nanos = f.modified.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
            h.update(format!("{kind}\t{}\t{}\t{nanos}\n", rel.to_string_lossy(), f.size).as_bytes());
        }
    }
    h.finalize().to_hex()[..32].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_by_release_dir_and_skips_junk() {
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        for p in ["A/CD1/01.flac", "A/CD2/01.flac", "A/cover.jpg", "B/01.dsf", "B/notes.txt", ".hidden/x.flac", "@eaDir/y.flac", "C/only.jpg"] {
            let path = r.join(p);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"x").unwrap();
        }
        let w = walk(r, &CancellationToken::new()).unwrap().unwrap();
        let dirs: Vec<_> = w.dirs.iter().map(|d| (d.dir.strip_prefix(r).unwrap().to_path_buf(), d.files.len())).collect();
        assert_eq!(dirs, [(PathBuf::from("A"), 2), (PathBuf::from("B"), 1)]);
        assert_eq!(w.file_count(), 3);

        let before = w.dirs[0].fingerprint.clone();
        std::fs::create_dir_all(r.join("A/Covers")).unwrap();
        std::fs::write(r.join("A/Covers/front.jpg"), b"y").unwrap();
        let with_covers = walk(r, &CancellationToken::new()).unwrap().unwrap().dirs[0].fingerprint.clone();
        assert_ne!(with_covers, before, "a Covers almappa képe is számít");
        let before = with_covers;
        assert_eq!(walk(r, &CancellationToken::new()).unwrap().unwrap().dirs[0].fingerprint, before, "változatlan");
        std::fs::write(r.join("A/cover.jpg"), b"uj borito").unwrap();
        assert_ne!(walk(r, &CancellationToken::new()).unwrap().unwrap().dirs[0].fingerprint, before, "a borító is számít");
    }

    #[test]
    fn missing_root_is_an_error() {
        assert!(walk(Path::new("/nincs/ilyen/mappa"), &CancellationToken::new()).is_err());
    }
}
