//! Egy kiadásmappa fájljaiból albumverziók: csoportosítás címkék szerint, hiányzó adatok
//! pótlása a fájl- és mappanevekből. Tiszta logika, adatbázis és fájlrendszer nélkül.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use vela_engine::StreamInfo;
use vela_engine::meta::Tags;

use crate::text::key;

/// A felületen így jelenik meg, ha a számok előadója különböző, és nincs albumelőadó-címke.
pub const VARIOUS_ARTISTS: &str = "Különböző előadók";
/// Ha egyik fájlban sincs előadó.
pub const UNKNOWN_ARTIST: &str = "Ismeretlen előadó";

/// A kiadás típusa: album, koncertalbum, EP vagy kislemez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseType {
    Album,
    Live,
    Ep,
    Single,
}

impl ReleaseType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Album => "album",
            Self::Live => "live",
            Self::Ep => "ep",
            Self::Single => "single",
        }
    }

    /// `album`, `ep`, `single` – a MusicBrainz elsődleges típusa is így néz ki, esetleg
    /// másodlagos típusokkal (`album; live`, `album/compilation`): az élő album koncertalbum.
    /// Más (`broadcast`, `other`): `None`.
    pub fn parse(s: &str) -> Option<Self> {
        let words: Vec<String> = s.split([';', '/', ',']).map(|w| w.trim().to_ascii_lowercase()).collect();
        let live = words.iter().any(|w| w == "live");
        match words.first().map(String::as_str) {
            Some("album") if live => Some(Self::Live),
            Some("album") => Some(Self::Album),
            Some("ep") => Some(Self::Ep),
            Some("single") => Some(Self::Single),
            Some("live") => Some(Self::Live),
            _ => None,
        }
    }

    /// Az admin és az API értéke (`album`, `live`, `ep`, `single`).
    pub fn from_api(s: &str) -> Option<Self> {
        [Self::Album, Self::Live, Self::Ep, Self::Single].into_iter().find(|t| t.as_str() == s)
    }
}

/// Koncertfelvétel-e a cím alapján: „(Live)”, „Live at Wembley”, „… – Live”, „Unplugged”.
/// A „Live” a cím elején magában nem elég („Live Through This” stúdióalbum).
fn live_title(lower: &str) -> bool {
    ["(live", "[live", "- live", "– live", "live at ", "live in ", "live from ", "unplugged", "in concert", "koncert"].iter().any(|w| lower.contains(w))
        || lower.ends_with(" live")
}

/// Fél óra: ennél rövidebb lehet egy EP vagy kislemez.
const SHORT_RELEASE_MS: i64 = 30 * 60 * 1000;
/// Kislemezen egy szám ennél rövidebb (különben EP).
const SINGLE_TRACK_MS: i64 = 10 * 60 * 1000;

/// A kiadás típusa: 1. a címke (MusicBrainz Picard írja), 2. a cím vége („… – EP”, „… (Single)”),
/// 3. a számok száma és hossza, ahogy az áruházak is számolják: 1–3 szám, mind 10 percnél
/// rövidebb, összesen fél óránál kevesebb – kislemez; legfeljebb 6 szám, fél óránál rövidebb – EP.
/// Az album koncertalbum, ha a címe szerint élő felvétel.
pub fn release_type(tag: Option<&str>, title: &str, track_ms: &[Option<i64>]) -> ReleaseType {
    if let Some(t) = tag.and_then(ReleaseType::parse) {
        return t;
    }
    let lower = title.trim().to_lowercase();
    let ends = |words: &[&str]| words.iter().any(|w| lower.ends_with(w));
    if ends(&["- single", "– single", "(single)", "[single]"]) {
        return ReleaseType::Single;
    }
    if ends(&["- ep", "– ep", "(ep)", "[ep]", " ep"]) {
        return ReleaseType::Ep;
    }
    let total: i64 = track_ms.iter().flatten().sum();
    let longest = track_ms.iter().flatten().copied().max().unwrap_or(0);
    match track_ms.len() {
        _ if total >= SHORT_RELEASE_MS && live_title(&lower) => ReleaseType::Live,
        _ if total >= SHORT_RELEASE_MS => ReleaseType::Album,
        1..=3 if longest < SINGLE_TRACK_MS => ReleaseType::Single,
        1..=6 => ReleaseType::Ep,
        _ if live_title(&lower) => ReleaseType::Live,
        _ => ReleaseType::Album,
    }
}

/// Egy beolvasott hangfájl.
#[derive(Debug, Clone)]
pub struct AudioFile {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
    /// A fájlba írt címkék (a mappa képe nélkül).
    pub tags: Tags,
    /// Volt-e a fájlban címke.
    pub tagged: bool,
    pub stream: StreamInfo,
    /// MQA-fájl (címke vagy a jel alapján).
    pub mqa: Option<vela_engine::mqa::Mqa>,
}

/// Egy albumverzió a mappában.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// A mappán belüli azonosító: az albumcím normalizált alakja (ha egy mappában azonos
    /// című, de más albumelőadójú albumok vannak, az albumelőadóé is).
    pub group_key: String,
    pub title: String,
    pub artist: String,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub musicbrainz_release_id: Option<String>,
    pub release_type: ReleaseType,
    /// A számok lemez és sorszám szerint.
    pub tracks: Vec<ReleaseTrack>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseTrack {
    /// Index a bemeneti fájllistában.
    pub file: usize,
    pub title: String,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
}

/// A fájl kiadásmappája: a szülőmappa, vagy ha az lemezmappa („CD1”, „Disc 2”), annak
/// szülője – így a többlemezes album egy verzió marad.
pub fn release_dir(file: &Path) -> PathBuf {
    let parent = file.parent().unwrap_or(Path::new(""));
    match (parent.file_name().and_then(|n| n.to_str()).and_then(disc_number), parent.parent()) {
        (Some(_), Some(grand)) => grand.to_path_buf(),
        _ => parent.to_path_buf(),
    }
}

/// Lemezmappa neve → a lemez száma: „CD1”, „cd 2”, „Disc 3 - Bonus”, „Disk_01”, „Lemez 2”.
pub fn disc_number(dir_name: &str) -> Option<u32> {
    let lower = dir_name.trim().to_lowercase();
    ["cd", "disc", "disk", "lemez"].iter().find_map(|prefix| {
        let rest = lower.strip_prefix(prefix)?.trim_start_matches([' ', '-', '_', '.']);
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() || digits.len() > 3 {
            return None;
        }
        digits.parse().ok().filter(|n| *n > 0)
    })
}

/// A lemezjelölés levágása a címről: „Restoring Force: Full Circle CD2” → („Restoring Force:
/// Full Circle”, 2), „Live (Disc 1)” → („Live”, 1), „The Wall [CD 2]” → („The Wall”, 2).
pub fn split_disc_suffix(title: &str) -> (String, Option<u32>) {
    let none = || (title.trim().to_owned(), None);
    let chars: Vec<char> = title.trim_end().chars().collect();
    let mut end = chars.len();
    let bracket = end > 0 && matches!(chars[end - 1], ')' | ']');
    if bracket {
        end -= 1;
    }
    let digits_end = end;
    while end > 0 && chars[end - 1].is_ascii_digit() {
        end -= 1;
    }
    if end == digits_end || digits_end - end > 3 {
        return none();
    }
    let Ok(disc) = chars[end..digits_end].iter().collect::<String>().parse::<u32>() else {
        return none();
    };
    while end > 0 && matches!(chars[end - 1], ' ' | '.' | '_' | '-') {
        end -= 1;
    }
    const SEPARATORS: [char; 7] = [' ', '(', '[', '-', ',', '_', ':'];
    for marker in ["cd", "disc", "disk"] {
        let len = marker.len();
        if end < len + 1 || !chars[end - len..end].iter().collect::<String>().eq_ignore_ascii_case(marker) {
            continue;
        }
        let start = end - len;
        if !SEPARATORS.contains(&chars[start - 1]) {
            return none();
        }
        if bracket && !chars[..start].iter().rev().find(|c| **c != ' ').is_some_and(|c| matches!(c, '(' | '[')) {
            return none();
        }
        let base: String = chars[..start].iter().collect::<String>().trim_end_matches(SEPARATORS).to_owned();
        if base.is_empty() || disc == 0 {
            return none();
        }
        return (base, Some(disc));
    }
    none()
}

/// Szóköz előtti négyjegyű évszám (1900–2099).
fn as_year(s: &str) -> Option<u32> {
    let s = s.trim();
    (s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten().filter(|y| (1900..2100).contains(y))
}

/// A zárójeles rész formátum- vagy forrásjelölés-e („FLAC”, „24-96”, „Vinyl”…).
fn is_release_note(s: &str) -> bool {
    let l = s.to_lowercase();
    ["flac", "dsd", "wav", "alac", "aiff", "bit", "khz", "24-", "16-", "hi-res", "hires", "vinyl", "web", "sacd", "remaster", "mp3"].iter().any(|w| l.contains(w))
}

/// Albumcím (és év) a mappanévből, ha a fájlokban nincs albumcím: a zárójeles kiadási
/// jelölések, az évszám és – ha a számok előadójával egyezik – az előadó neve nélkül.
/// „1982 - The Number Of The Beast [EMI Vinyl 24-96 FLAC][1990]” → („The Number Of The
/// Beast”, 1982); „System Of A Down - Hypnotize (2005) [FLAC]” → („Hypnotize”, 2005).
pub fn title_from_dir(name: &str, artist: Option<&str>) -> (String, Option<u32>) {
    let mut s: String = name.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}')).collect::<String>().trim().to_owned();
    // Az évszámok elsőbbsége: a név eleji („1982 - …”), a kerek zárójeles vagy a név végi,
    // végül a szögletes zárójeles (ez gyakran a kiadás vagy a digitalizálás éve).
    let (mut leading, mut plain, mut bracketed) = (None, None, None);
    loop {
        let t = s.trim_end();
        let group = if t.ends_with(']') {
            t.rfind('[').map(|i| (i, &t[i + 1..t.len() - 1]))
        } else if t.ends_with(')') {
            t.rfind('(').map(|i| (i, &t[i + 1..t.len() - 1])).filter(|(_, inner)| as_year(inner).is_some() || is_release_note(inner))
        } else {
            None
        };
        let Some((i, inner)) = group.filter(|(i, _)| *i > 0) else { break };
        if t.ends_with(']') {
            bracketed = bracketed.or(as_year(inner));
        } else {
            plain = plain.or(as_year(inner));
        }
        s = t[..i].trim_end().to_owned();
    }
    if let Some((rest, y)) = s.rsplit_once(' ').and_then(|(rest, y)| as_year(y).map(|y| (rest, y)))
        && !rest.trim().is_empty()
    {
        plain = plain.or(Some(y));
        s = rest.trim_end().to_owned();
    }
    let split = |s: &str| ["-", "–", "—"].iter().find_map(|d| s.split_once(&format!(" {d} ")).map(|(a, b)| (a.trim().to_owned(), b.trim().to_owned())));
    if let Some((a, b)) = split(&s)
        && let Some(y) = as_year(&a)
        && !b.is_empty()
    {
        leading = Some(y);
        s = b;
    }
    if let (Some(artist), Some((a, b))) = (artist, split(&s))
        && key(&a) == key(artist)
        && !b.is_empty()
    {
        s = b;
    }
    let year = leading.or(plain).or(bracketed);
    if s.is_empty() { (name.trim().to_owned(), year) } else { (s, year) }
}

/// A fájlnév elején álló sorszám: „01 - Hells Bells” → 1.
fn leading_number(stem: &str) -> Option<u32> {
    let digits: String = stem.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 3 {
        return None;
    }
    digits.parse().ok().filter(|n| *n > 0)
}

/// Cím a fájlnévből, a sorszám és az elválasztók nélkül: „01 - Hells Bells” → „Hells Bells”.
fn title_from_stem(stem: &str) -> String {
    let rest = stem.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches([' ', '-', '_', '.']).trim();
    if rest.is_empty() { stem.trim().to_owned() } else { rest.to_owned() }
}

/// A leggyakoribb érték (a kulcsa szerint számolva); egyenlőségnél az, amelyik előbb jött.
fn most_common<'a>(values: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut counts: Vec<(String, &str, usize)> = Vec::new();
    for v in values.map(str::trim).filter(|v| !v.is_empty()) {
        let k = key(v);
        match counts.iter_mut().find(|(ck, _, _)| *ck == k) {
            Some((_, _, n)) => *n += 1,
            None => counts.push((k, v, 1)),
        }
    }
    let best = counts.iter().map(|(_, _, n)| *n).max()?;
    counts.into_iter().find(|(_, _, n)| *n == best).map(|(_, v, _)| v)
}

/// A mappa (`dir`, `dir_name` a neve) fájljai albumverziókba rendezve.
pub fn group(dir: &Path, files: &[AudioFile]) -> Vec<Release> {
    let dir_name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("Ismeretlen album");

    // Albumcím szerint (a lemezjelölés nélkül); a cím nélküli fájlok egy csoport (a mappa
    // nevével).
    let album = |f: &AudioFile| f.tags.album.as_deref().map(split_disc_suffix);
    let mut by_title: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, f) in files.iter().enumerate() {
        by_title.entry(key(&album(f).map(|(t, _)| t).unwrap_or_default())).or_default().push(i);
    }

    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (title_key, members) in by_title {
        // Azonos cím, de több különböző albumelőadó → külön albumok. Akinek nincs
        // albumelőadója, a leggyakoribbhoz kerül.
        let mut by_artist: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for &i in &members {
            by_artist.entry(key(files[i].tags.album_artist.as_deref().unwrap_or(""))).or_default().push(i);
        }
        let unnamed = by_artist.remove("").unwrap_or_default();
        if by_artist.len() < 2 {
            groups.push((title_key, members));
            continue;
        }
        let main = by_artist.iter().max_by_key(|(_, v)| v.len()).map(|(k, _)| k.clone()).unwrap_or_default();
        by_artist.get_mut(&main).expect("van").extend(unnamed);
        for (artist_key, mut m) in by_artist {
            m.sort_unstable();
            groups.push((format!("{title_key}\u{1f}{artist_key}"), m));
        }
    }

    groups
        .into_iter()
        .map(|(group_key, members)| {
            let tags = || members.iter().map(|&i| &files[i].tags);
            let titles: Vec<String> = members.iter().filter_map(|&i| album(&files[i]).map(|(t, _)| t)).collect();
            let artist = most_common(tags().filter_map(|t| t.album_artist.as_deref()))
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    let mut artists = tags().filter_map(|t| t.artist.as_deref()).map(key).collect::<Vec<_>>();
                    artists.dedup();
                    artists.sort();
                    artists.dedup();
                    match artists.len() {
                        0 => UNKNOWN_ARTIST.to_owned(),
                        1 => most_common(tags().filter_map(|t| t.artist.as_deref())).unwrap_or(UNKNOWN_ARTIST).to_owned(),
                        _ => VARIOUS_ARTISTS.to_owned(),
                    }
                });
            let known_artist = (artist != UNKNOWN_ARTIST && artist != VARIOUS_ARTISTS).then_some(artist.as_str());
            let (title, dir_year) = match most_common(titles.iter().map(String::as_str)) {
                Some(t) => (t.to_owned(), None),
                None => title_from_dir(dir_name, known_artist),
            };
            let year = {
                let years: Vec<u32> = tags().filter_map(|t| t.year).collect();
                let best = years.iter().map(|y| years.iter().filter(|x| *x == y).count()).max();
                best.and_then(|n| years.iter().filter(|y| years.iter().filter(|x| x == y).count() == n).min().copied()).or(dir_year)
            };
            let text = |get: fn(&Tags) -> Option<&str>| most_common(tags().filter_map(get)).map(str::to_owned);

            let mut tracks: Vec<ReleaseTrack> = members
                .iter()
                .map(|&i| {
                    let f = &files[i];
                    let stem = f.path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    let disc_dir = f
                        .path
                        .parent()
                        .filter(|p| *p != dir)
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .and_then(disc_number);
                    ReleaseTrack {
                        file: i,
                        title: f.tags.title.clone().unwrap_or_else(|| title_from_stem(stem)),
                        track_no: f.tags.track.or_else(|| leading_number(stem)),
                        disc_no: f.tags.disc.or_else(|| album(f).and_then(|(_, d)| d)).or(disc_dir),
                    }
                })
                .collect();
            tracks.sort_by(|a, b| {
                (a.disc_no.unwrap_or(0), a.track_no.unwrap_or(u32::MAX), &files[a.file].path)
                    .cmp(&(b.disc_no.unwrap_or(0), b.track_no.unwrap_or(u32::MAX), &files[b.file].path))
            });

            let track_ms: Vec<Option<i64>> = tracks
                .iter()
                .map(|t| files[t.file].stream.duration_secs().map(|s| (s * 1000.0).round() as i64))
                .collect();
            let release_type = release_type(text(|t| t.release_type.as_deref()).as_deref(), &title, &track_ms);
            Release {
                group_key,
                title,
                artist,
                year,
                genre: text(|t| t.genre.as_deref()),
                label: text(|t| t.label.as_deref()),
                catalog_number: text(|t| t.catalog_number.as_deref()),
                musicbrainz_release_id: text(|t| t.musicbrainz_release_id.as_deref()),
                release_type,
                tracks,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use vela_engine::SampleKind;

    use super::*;

    fn file(path: &str, tags: Tags) -> AudioFile {
        AudioFile {
            path: PathBuf::from(path),
            size: 1,
            modified: SystemTime::UNIX_EPOCH,
            tagged: tags != Tags::default(),
            tags,
            mqa: None,
            stream: StreamInfo {
                sample_rate: 44_100,
                channels: 2,
                kind: SampleKind::Pcm { bits: 16 },
                total_frames: Some(44_100),
                codec: "flac".into(),
            },
        }
    }

    fn tags(album: &str, artist: &str, title: &str, track: u32) -> Tags {
        Tags {
            album: Some(album.into()),
            artist: Some(artist.into()),
            title: Some(title.into()),
            track: Some(track),
            ..Tags::default()
        }
    }

    #[test]
    fn release_types() {
        let min = |m: i64| Some(m * 60 * 1000);
        assert_eq!(release_type(Some("EP"), "Fekete tenger", &[min(40)]), ReleaseType::Ep, "a címke dönt");
        assert_eq!(release_type(Some("album; live"), "x", &[min(3)]), ReleaseType::Live, "Picard: album + live");
        assert_eq!(release_type(Some("Album/Compilation"), "x", &[min(3)]), ReleaseType::Album);
        assert_eq!(release_type(None, "Live at Wembley '86", &[min(5); 12]), ReleaseType::Live);
        assert_eq!(release_type(None, "Fekete tenger (Live)", &[min(5); 9]), ReleaseType::Live);
        assert_eq!(release_type(None, "MTV Unplugged in New York", &[min(4); 14]), ReleaseType::Live);
        assert_eq!(release_type(None, "Live Through This", &[min(3); 12]), ReleaseType::Album, "a cím eleji Live magában nem élő");
        assert_eq!(ReleaseType::from_api("live"), Some(ReleaseType::Live));
        assert_eq!(ReleaseType::from_api("kislemez"), None);
        assert_eq!(release_type(Some("other"), "x", &[min(3)]), ReleaseType::Single, "ismeretlen címke: a hossz szerint");
        assert_eq!(release_type(None, "Partvonal - Single", &[min(3); 4]), ReleaseType::Single);
        assert_eq!(release_type(None, "Hullámok (EP)", &[min(9); 5]), ReleaseType::Ep, "a cím vége dönt");
        assert_eq!(release_type(None, "Só és szél", &[min(4), min(3)]), ReleaseType::Single);
        assert_eq!(release_type(None, "Só és szél", &[min(4), min(12)]), ReleaseType::Ep, "egy 10 percnél hosszabb szám");
        assert_eq!(release_type(None, "Hullámok", &[min(4); 5]), ReleaseType::Ep);
        assert_eq!(release_type(None, "Hullámok", &[min(4); 7]), ReleaseType::Album);
        assert_eq!(release_type(None, "Szimfónia", &[min(42)]), ReleaseType::Album, "egyetlen hosszú szám");
        assert_eq!(release_type(None, "Ismeretlen", &[None, None]), ReleaseType::Single, "hossz nélkül a számok száma");
    }

    #[test]
    fn disc_folders() {
        assert_eq!(disc_number("CD1"), Some(1));
        assert_eq!(disc_number("cd 2"), Some(2));
        assert_eq!(disc_number("Disc 3 - Bonus"), Some(3));
        assert_eq!(disc_number("Disk_01"), Some(1));
        assert_eq!(disc_number("Lemez 2"), Some(2));
        assert_eq!(disc_number("Discography"), None);
        assert_eq!(disc_number("CDs"), None);
        assert_eq!(disc_number("Back in Black"), None);
        assert_eq!(release_dir(Path::new("/zene/Album/CD2/01.flac")), PathBuf::from("/zene/Album"));
        assert_eq!(release_dir(Path::new("/zene/Album/01.flac")), PathBuf::from("/zene/Album"));
    }

    #[test]
    fn one_album_with_discs_sorted() {
        let dir = Path::new("/zene/Album");
        let files = vec![
            file("/zene/Album/CD2/01.flac", tags("The Stage", "Avenged Sevenfold", "B1", 1)),
            file("/zene/Album/CD1/02.flac", tags("The Stage", "Avenged Sevenfold", "A2", 2)),
            file("/zene/Album/CD1/01.flac", tags("The Stage", "Avenged Sevenfold", "A1", 1)),
        ];
        let r = group(dir, &files);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].title, "The Stage");
        assert_eq!(r[0].artist, "Avenged Sevenfold");
        let order: Vec<_> = r[0].tracks.iter().map(|t| (t.disc_no, t.title.as_str())).collect();
        assert_eq!(order, [(Some(1), "A1"), (Some(1), "A2"), (Some(2), "B1")]);
    }

    #[test]
    fn untagged_files_use_folder_and_file_names() {
        let dir = Path::new("/zene/Yello - Baby");
        let files = vec![file("/zene/Yello - Baby/02 - On Track.dff", Tags::default()), file("/zene/Yello - Baby/01 Homage.dff", Tags::default())];
        let r = group(dir, &files);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].title.as_str(), r[0].artist.as_str()), ("Yello - Baby", UNKNOWN_ARTIST), "ismeretlen előadónál nem vág");
        let t: Vec<_> = r[0].tracks.iter().map(|t| (t.track_no, t.title.as_str())).collect();
        assert_eq!(t, [(Some(1), "Homage"), (Some(2), "On Track")]);
    }

    #[test]
    fn disc_suffixes() {
        let s = |t: &str| split_disc_suffix(t);
        assert_eq!(s("Restoring Force: Full Circle CD2"), ("Restoring Force: Full Circle".into(), Some(2)));
        assert_eq!(s("Live (Disc 1)"), ("Live".into(), Some(1)));
        assert_eq!(s("The Wall [CD 2]"), ("The Wall".into(), Some(2)));
        assert_eq!(s("Live - Disk.3"), ("Live".into(), Some(3)));
        for keep in ["Abacab", "CD1", "Discovery", "Blink-182", "Volume 2", "Live (1979)", "ACDC 2"] {
            assert_eq!(s(keep), (keep.to_owned(), None), "{keep}");
        }
    }

    #[test]
    fn titles_from_folder_names() {
        let t = |n: &str, a: Option<&str>| title_from_dir(n, a);
        assert_eq!(t("1982 - The Number Of The Beast [EMI Vinyl 24-96 FLAC][1990][Rothna]", None), ("The Number Of The Beast".into(), Some(1982)));
        assert_eq!(t("Yello \u{200e}– Touch Yello DSD", Some("Yello")), ("Touch Yello DSD".into(), None));
        assert_eq!(t("System Of A Down - Hypnotize (2005) [FLAC]", Some("System of a Down")), ("Hypnotize".into(), Some(2005)));
        assert_eq!(t("ACDC - Back in Black 1980", Some("AC/DC")), ("Back in Black".into(), Some(1980)));
        assert_eq!(t("Asylum (2010) [FLAC]", None), ("Asylum".into(), Some(2010)));
        assert_eq!(t("Depeche Mode - Violator SACD 24-88", None), ("Depeche Mode - Violator SACD 24-88".into(), None));
        assert_eq!(t("Live (Montreux)", None), ("Live (Montreux)".into(), None));
        assert_eq!(t("[2001]", None), ("[2001]".into(), None));
    }

    #[test]
    fn disc_marked_titles_are_one_album() {
        let dir = Path::new("/zene/Full Circle");
        let files = vec![
            file("/zene/Full Circle/CD2/01.flac", tags("Restoring Force: Full Circle CD2", "Of Mice & Men", "b", 1)),
            file("/zene/Full Circle/CD1/01.flac", tags("Restoring Force: Full Circle CD1", "Of Mice & Men", "a", 1)),
        ];
        let r = group(dir, &files);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].title, "Restoring Force: Full Circle");
        assert_eq!(r[0].tracks.iter().map(|t| t.disc_no).collect::<Vec<_>>(), [Some(1), Some(2)]);
    }

    #[test]
    fn untagged_album_title_and_year_from_folder() {
        let dir = Path::new("/zene/Yello - Touch Yello DSD (2009)");
        let a = Tags { artist: Some("Yello".into()), ..Default::default() };
        let r = group(dir, &[file("/zene/Yello - Touch Yello DSD (2009)/01.dff", a)]);
        assert_eq!((r[0].title.as_str(), r[0].artist.as_str(), r[0].year), ("Touch Yello DSD", "Yello", Some(2009)));
    }

    #[test]
    fn compilation_without_album_artist_is_various() {
        let dir = Path::new("/zene/Hits");
        let files = vec![file("/zene/Hits/01.flac", tags("Hits", "Yello", "a", 1)), file("/zene/Hits/02.flac", tags("Hits", "Exist", "b", 2))];
        let r = group(dir, &files);
        assert_eq!(r[0].artist, VARIOUS_ARTISTS);
    }

    #[test]
    fn album_artist_tag_wins_and_accents_do_not_split() {
        let dir = Path::new("/zene/X");
        let mut a = tags("Árvíztűrő", "Lidia Mare feat. Ő", "a", 1);
        a.album_artist = Some("Lidia Mare".into());
        let mut b = tags("ARVIZTURO", "Lidia Mare", "b", 2);
        b.album_artist = Some("Lidia Mare".into());
        b.year = Some(2021);
        let r = group(dir, &[file("/zene/X/1.flac", a), file("/zene/X/2.flac", b)]);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].title.as_str(), r[0].artist.as_str(), r[0].year), ("Árvíztűrő", "Lidia Mare", Some(2021)));
    }

    #[test]
    fn two_albums_in_one_folder_stay_apart() {
        let dir = Path::new("/zene/Letöltések");
        let mut x = tags("Greatest Hits", "Queen", "a", 1);
        x.album_artist = Some("Queen".into());
        let mut y = tags("Greatest Hits", "ABBA", "b", 1);
        y.album_artist = Some("ABBA".into());
        let z = tags("Baby", "Yello", "c", 1);
        let r = group(dir, &[file("/1.flac", x), file("/2.flac", y), file("/3.flac", z)]);
        let mut names: Vec<_> = r.iter().map(|r| format!("{} – {}", r.artist, r.title)).collect();
        names.sort();
        assert_eq!(names, ["ABBA – Greatest Hits", "Queen – Greatest Hits", "Yello – Baby"]);
        assert_ne!(r.iter().find(|r| r.artist == "Queen").unwrap().group_key, r.iter().find(|r| r.artist == "ABBA").unwrap().group_key);
    }
}
