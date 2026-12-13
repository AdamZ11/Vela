//! Előadó, cím és év a videó címkéiből vagy a fájlnevéből, és a mellette lévő poszterkép.

use std::path::{Path, PathBuf};

/// A videófájlok kiterjesztései.
pub const EXTENSIONS: [&str; 9] = ["mkv", "mp4", "m4v", "webm", "mov", "m2ts", "ts", "avi", "mpg"];

pub fn is_video(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    pub artist: Option<String>,
    pub title: String,
    pub year: Option<i32>,
}

/// A fájlnévből: „Előadó - Cím [2016]”, „Előadó - Cím (2016) [1080p BluRay]”. Ha a névben
/// nincs előadó, és a fájl egy almappában van, a mappa neve az előadó.
pub fn from_path(path: &Path, root: &Path) -> Names {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let (clean, year) = strip_brackets(stem);
    let (artist, title) = match clean.split_once(" - ") {
        Some((a, t)) if !a.trim().is_empty() && !t.trim().is_empty() => (Some(tidy(a)), tidy(t)),
        _ => {
            let parent = path.parent().filter(|p| *p != root && p.starts_with(root));
            let artist = parent.and_then(|p| p.file_name()).and_then(|n| n.to_str()).map(|n| tidy(&strip_brackets(n).0)).filter(|a| !a.is_empty());
            (artist, tidy(&clean))
        }
    };
    let title = if title.is_empty() { tidy(stem) } else { title };
    Names { artist, title, year }
}

/// A címkék felülírják a fájlnevet, ha megvannak.
pub fn merge(file: Names, tag_artist: Option<&str>, tag_title: Option<&str>, tag_date: Option<&str>) -> Names {
    let year = tag_date.and_then(|d| d.get(..4)).and_then(|y| y.parse().ok()).filter(|y| (1900..2100).contains(y));
    Names {
        artist: tag_artist.map(tidy).filter(|a| !a.is_empty()).or(file.artist),
        title: tag_title.map(tidy).filter(|t| !t.is_empty()).unwrap_or(file.title),
        year: year.or(file.year),
    }
}

/// A szögletes és kerek zárójeles részek elhagyása (minőség, forrás, év); az évet megtartja.
fn strip_brackets(s: &str) -> (String, Option<i32>) {
    let mut out = String::new();
    let mut year = None;
    let mut depth = 0usize;
    let mut inner = String::new();
    for c in s.chars() {
        match c {
            '[' | '(' => {
                depth += 1;
                if depth == 1 {
                    inner.clear();
                    continue;
                }
            }
            ']' | ')' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    let t = inner.trim();
                    if t.len() == 4 && let Ok(y) = t.parse::<i32>() && (1900..2100).contains(&y) {
                        year.get_or_insert(y);
                    } else if !is_noise(t) {
                        // A tartalmi zárójel (pl. „(Live)”) marad.
                        out.push_str(&format!("({t})"));
                    }
                    continue;
                }
            }
            _ => {}
        }
        if depth > 0 {
            inner.push(c);
        } else {
            out.push(c);
        }
    }
    (out, year)
}

/// Minőségi, forrás- vagy kódolócímke (ezek nem a cím részei).
fn is_noise(s: &str) -> bool {
    let l = s.to_lowercase();
    const WORDS: [&str; 22] = [
        "1080", "720", "2160", "480", "576", "4k", "uhd", "bluray", "blu-ray", "bdrip", "brrip", "web", "dvd", "x264", "x265",
        "h264", "h.264", "hevc", "hdr", "remux", "flac", "dts",
    ];
    l.is_empty() || WORDS.iter().any(|w| l.contains(w)) || l.chars().all(|c| !c.is_alphabetic())
}

/// Felesleges szóközök és elválasztók nélkül.
fn tidy(s: &str) -> String {
    let s = s.replace(['_', '.'], " ");
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.trim_matches(|c: char| c == '-' || c.is_whitespace()).to_owned()
}

/// A videó melletti poszterkép: `<név>-poster.jpg`, `<név>.jpg`, `<név>-thumb.jpg`, vagy ha a
/// mappában csak ez az egy videó van, a `poster.jpg` / `folder.jpg`.
pub fn sidecar_poster(path: &Path, only_video_in_dir: bool) -> Option<PathBuf> {
    let dir = path.parent()?;
    let stem = path.file_stem()?.to_str()?;
    let mut names: Vec<String> = Vec::new();
    for ext in ["jpg", "jpeg", "png"] {
        names.push(format!("{stem}-poster.{ext}"));
        names.push(format!("{}-poster.{ext}", stem.trim_end()));
        names.push(format!("{stem}.{ext}"));
        names.push(format!("{stem}-thumb.{ext}"));
    }
    if only_video_in_dir {
        for n in ["poster", "folder", "cover"] {
            for ext in ["jpg", "jpeg", "png"] {
                names.push(format!("{n}.{ext}"));
            }
        }
    }
    names.into_iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(p: &str) -> Names {
        from_path(Path::new(p), Path::new("/videok"))
    }

    #[test]
    fn eloado_cim_ev_a_fajlnevbol() {
        assert_eq!(
            names("/videok/Lidia Mare - Élő a Partvonalon [2016] .mkv"),
            Names { artist: Some("Lidia Mare".into()), title: "Élő a Partvonalon".into(), year: Some(2016) }
        );
        assert_eq!(
            names("/videok/Kovács Trió - Só és szél (2019) [1080p BluRay x264].mp4"),
            Names { artist: Some("Kovács Trió".into()), title: "Só és szél".into(), year: Some(2019) }
        );
        // A tartalmi zárójel marad.
        assert_eq!(names("/videok/Kovács Trió - Dagály (Live).webm").title, "Dagály (Live)");
    }

    #[test]
    fn eloado_a_mappabol() {
        assert_eq!(
            names("/videok/Argo Kvartett/Csillagtérkép.mkv"),
            Names { artist: Some("Argo Kvartett".into()), title: "Csillagtérkép".into(), year: None }
        );
        assert_eq!(names("/videok/Csillagtérkép.mkv").artist, None, "a gyökérmappa nem előadó");
    }

    #[test]
    fn a_cimkek_elsobbek() {
        let f = names("/videok/valami_klip.mp4");
        let m = merge(f, Some("Lidia Mare"), Some(" Fekete tenger "), Some("2021-05-01"));
        assert_eq!(m, Names { artist: Some("Lidia Mare".into()), title: "Fekete tenger".into(), year: Some(2021) });
    }

    #[test]
    fn video_kiterjesztes() {
        assert!(is_video(Path::new("a.MKV")));
        assert!(!is_video(Path::new("a.flac")));
    }
}
