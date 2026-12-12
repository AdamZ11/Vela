//! Dalszövegek: a szám melletti `.lrc` fájlból, a fájl címkéjéből, vagy (ha az admin
//! bekapcsolta) az LRCLIB-ről (<https://lrclib.net>).
//!
//! Az LRC formátum: `[mm:ss.xx]sor` időbélyeges sorok (egy sorban több időbélyeg is lehet),
//! `[ar:…]`-féle fejléccímkék, `[offset:±ms]` eltolás, és a „bővített” LRC szavankénti
//! `<mm:ss.xx>` jelei (ezeket elhagyjuk). Ha nincs benne időbélyeg, sima szövegként kezeljük.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Egy szám dalszövege.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Lyrics {
    /// Honnan van a szöveg.
    pub source: LyricsSource,
    /// Időzített (szinkronizált) szöveg: ekkor minden sornak van kezdőideje.
    pub synced: bool,
    /// Az LRCLIB szerint instrumentális szám: nincs szövege (a `lines` üres).
    pub instrumental: bool,
    /// A sorok sorrendben. Időzített szövegnél az üres sor zenei szünet; sima szövegnél
    /// versszakhatár.
    pub lines: Vec<LyricLine>,
}

/// A dalszöveg forrása.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LyricsSource {
    /// `.lrc` fájl a szám mellett (azonos név, `.lrc` kiterjesztés).
    File,
    /// A hangfájl címkéjében (Vorbis `LYRICS`, ID3v2 `USLT` …).
    Embedded,
    /// Az LRCLIB online adatbázisából.
    Lrclib,
}

/// A dalszöveg egy sora.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct LyricLine {
    /// A sor kezdete ezredmásodpercben a szám elejétől; sima szövegnél `null`.
    pub ms: Option<u32>,
    pub text: String,
}

impl Lyrics {
    /// Szövegből (LRC vagy sima); `None`, ha nincs benne egy értelmes sor sem.
    pub fn from_text(source: LyricsSource, text: &str) -> Option<Self> {
        let (synced, lines) = parse(text);
        lines.iter().any(|l| !l.text.is_empty()).then_some(Self { source, synced, instrumental: false, lines })
    }

    pub fn instrumental(source: LyricsSource) -> Self {
        Self { source, synced: false, instrumental: true, lines: Vec::new() }
    }
}

/// LRC vagy sima szöveg feldolgozása: `(időzített-e, sorok)`.
pub fn parse(text: &str) -> (bool, Vec<LyricLine>) {
    let text = text.trim_start_matches('\u{feff}');
    let mut offset: i64 = 0;
    let mut timed: Vec<(i64, String)> = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        let mut header = false;
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(ms) = timestamp(tag) {
                stamps.push(ms);
            } else if let Some((key, value)) = tag.split_once(':') {
                if key.trim().eq_ignore_ascii_case("offset") {
                    offset = value.trim().trim_start_matches('+').parse().unwrap_or(0);
                }
                header = true;
            } else {
                // Pl. „[Refrén]”: ez a szöveg része.
                break;
            }
            rest = after;
        }
        let line = strip_word_stamps(rest);
        if !stamps.is_empty() {
            timed.extend(stamps.into_iter().map(|ms| (ms, line.clone())));
        } else if !(header && line.is_empty()) {
            plain.push(line);
        }
    }

    if !timed.is_empty() {
        // A pozitív eltolás korábbra hozza a sorokat.
        let mut lines: Vec<(i64, String)> = timed.into_iter().map(|(ms, t)| ((ms - offset).max(0), t)).collect();
        lines.sort_by_key(|(ms, _)| *ms);
        // A záró üres sorok (a szám vége) nem kellenek.
        while lines.last().is_some_and(|(_, t)| t.is_empty()) {
            lines.pop();
        }
        let lines = lines.into_iter().map(|(ms, text)| LyricLine { ms: Some(u32::try_from(ms).unwrap_or(u32::MAX)), text }).collect();
        return (true, lines);
    }

    // Sima szöveg: az egymást követő üres sorokból egy lesz, az elején és végén nincs.
    let mut lines: Vec<LyricLine> = Vec::new();
    for text in plain {
        if text.is_empty() && lines.last().is_none_or(|l| l.text.is_empty()) {
            continue;
        }
        lines.push(LyricLine { ms: None, text });
    }
    while lines.last().is_some_and(|l| l.text.is_empty()) {
        lines.pop();
    }
    (false, lines)
}

/// `mm:ss`, `mm:ss.x`–`mm:ss.xxx` vagy `mm:ss:xx` → ezredmásodperc.
fn timestamp(tag: &str) -> Option<i64> {
    let mut parts = tag.trim().split(':');
    let min = parts.next()?;
    let sec = parts.next()?;
    let centis = parts.next();
    if parts.next().is_some() || min.is_empty() || !min.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (whole, frac) = match (sec.split_once('.'), centis) {
        (Some((w, f)), None) => (w, f),
        (None, Some(c)) => (sec, c),
        (None, None) => (sec, ""),
        (Some(_), Some(_)) => return None,
    };
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let frac_ms: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 100,
        2 => frac.parse::<i64>().ok()? * 10,
        _ => frac[..3].parse().ok()?,
    };
    Some(min.parse::<i64>().ok()? * 60_000 + whole.parse::<i64>().ok()? * 1000 + frac_ms)
}

/// A bővített LRC szavankénti `<mm:ss.xx>` jeleinek elhagyása.
fn strip_word_stamps(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        match rest[start + 1..].find('>') {
            Some(len) if timestamp(&rest[start + 1..start + 1 + len]).is_some() => {
                out.push_str(&rest[..start]);
                rest = &rest[start + 2 + len..];
            }
            _ => {
                out.push_str(&rest[..=start]);
                rest = &rest[start + 1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A szám helyi dalszövege: előbb a mellette lévő `.lrc` fájl, aztán a címke.
pub fn local(path: &Path) -> Option<Lyrics> {
    if let Some(lyrics) = sidecar(path).and_then(|p| read_text(&p)).and_then(|t| Lyrics::from_text(LyricsSource::File, &t)) {
        return Some(lyrics);
    }
    vela_engine::meta::read_lyrics(path).and_then(|t| Lyrics::from_text(LyricsSource::Embedded, &t))
}

fn sidecar(path: &Path) -> Option<PathBuf> {
    ["lrc", "LRC", "Lrc"].iter().map(|ext| path.with_extension(ext)).find(|p| p.is_file())
}

/// Szövegfájl UTF-8-ban (BOM-mal vagy anélkül), UTF-16-ban (BOM-mal), vagy ha egyik sem,
/// régi Windows-kódolásban (Latin-1, a magyar ő/ű a Latin-2 helyén).
fn read_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Some(String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Some(String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect::<Vec<_>>()));
    }
    match String::from_utf8(bytes) {
        Ok(s) => Some(s),
        Err(e) => Some(
            e.into_bytes()
                .into_iter()
                .map(|b| match b {
                    0xF5 => 'ő',
                    0xFB => 'ű',
                    0xD5 => 'Ő',
                    0xDB => 'Ű',
                    b => char::from(b),
                })
                .collect(),
        ),
    }
}

/// Mit keresünk az LRCLIB-en.
#[derive(Debug, Clone)]
pub struct Query {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    /// A szám hossza másodpercben.
    pub duration: Option<u32>,
}

/// Az LRCLIB válasza egy számra.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub synced: Option<String>,
    pub plain: Option<String>,
    pub instrumental: bool,
}

impl Found {
    pub fn lyrics(&self) -> Option<Lyrics> {
        if self.instrumental {
            return Some(Lyrics::instrumental(LyricsSource::Lrclib));
        }
        let synced = self.synced.as_deref().and_then(|t| Lyrics::from_text(LyricsSource::Lrclib, t));
        synced.or_else(|| self.plain.as_deref().and_then(|t| Lyrics::from_text(LyricsSource::Lrclib, t)))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    synced_lyrics: Option<String>,
}

impl From<Record> for Found {
    fn from(r: Record) -> Self {
        let nonempty = |s: Option<String>| s.filter(|s| !s.trim().is_empty());
        Self { synced: nonempty(r.synced_lyrics), plain: nonempty(r.plain_lyrics), instrumental: r.instrumental }
    }
}

/// LRCLIB-kliens (blokkoló: `spawn_blocking`-ban hívandó).
pub struct Lrclib {
    base: String,
    agent: ureq::Agent,
}

impl Lrclib {
    /// `base`: pl. `https://lrclib.net` (a tesztekben egy helyi utánzat).
    pub fn new(base: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .user_agent(concat!("Vela/", env!("CARGO_PKG_VERSION"), " (https://github.com/AdamZ11/Vela)"))
            .http_status_as_error(false)
            .build()
            .into();
        Self { base: base.trim_end_matches('/').to_owned(), agent }
    }

    /// Pontos keresés (cím, előadó, album, hossz), és ha az nem talál, szabad keresés a
    /// címre és az előadóra (a hossz ±3 mp-en belül egyezzen, ha ismert).
    /// `Ok(None)`: nincs a szám az LRCLIB-en; `Err`: hálózati vagy szerverhiba.
    pub fn find(&self, q: &Query) -> Result<Option<Found>, String> {
        if let (Some(album), Some(duration)) = (&q.album, q.duration) {
            let duration = duration.to_string();
            let params = [("track_name", q.title.as_str()), ("artist_name", q.artist.as_str()), ("album_name", album.as_str()), ("duration", &duration)];
            if let Some(body) = self.get("/api/get", &params)? {
                let record: Record = serde_json::from_str(&body).map_err(|e| format!("LRCLIB-válasz: {e}"))?;
                return Ok(Some(record.into()));
            }
        }
        let params = [("track_name", q.title.as_str()), ("artist_name", q.artist.as_str())];
        let Some(body) = self.get("/api/search", &params)? else {
            return Ok(None);
        };
        let records: Vec<Record> = serde_json::from_str(&body).map_err(|e| format!("LRCLIB-válasz: {e}"))?;
        let close = |r: &Record| match (q.duration, r.duration) {
            (Some(want), Some(got)) => (f64::from(want) - got).abs() <= 3.0,
            _ => true,
        };
        let mut candidates: Vec<Record> = records.into_iter().filter(close).collect();
        // Az időzített szöveg előnyben, aztán a sima szöveg; ezeken belül a hosszban
        // legközelebbi felvétel (más felvételhez időzített szöveg siet vagy késik).
        let missing = |s: &Option<String>| s.as_deref().is_none_or(|s| s.trim().is_empty());
        let off = |r: &Record| match (q.duration, r.duration) {
            (Some(want), Some(got)) => ((f64::from(want) - got).abs() * 1000.0) as u64,
            _ => u64::MAX,
        };
        candidates.sort_by_key(|r| (missing(&r.synced_lyrics), missing(&r.plain_lyrics), off(r)));
        Ok(candidates.into_iter().next().map(Found::from))
    }

    /// `Ok(None)` a 404-re.
    fn get(&self, path: &str, params: &[(&str, &str)]) -> Result<Option<String>, String> {
        let mut req = self.agent.get(format!("{}{path}", self.base));
        for (k, v) in params {
            req = req.query(*k, *v);
        }
        let mut res = req.call().map_err(|e| format!("LRCLIB: {e}"))?;
        match res.status().as_u16() {
            200 => res.body_mut().read_to_string().map(Some).map_err(|e| format!("LRCLIB: {e}")),
            404 => Ok(None),
            code => Err(format!("LRCLIB: HTTP {code}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(lines: &[LyricLine]) -> Vec<(Option<u32>, &str)> {
        lines.iter().map(|l| (l.ms, l.text.as_str())).collect()
    }

    #[test]
    fn parses_synced_lrc() {
        let lrc = "\u{feff}[ar:Lidia Mare]\n[ti:Partvonal]\n[length: 3:20]\n\n[00:12.30]Lassan süllyed a város\n[00:15.5][01:20.25]a hullámok alatt\n[00:18:40]üvegen át nézem\n[00:21.000]\n[00:24.123]<00:24.12>ahogy <00:25.00>a fény megtörik\n";
        let (synced, lines) = parse(lrc);
        assert!(synced);
        assert_eq!(
            texts(&lines),
            [
                (Some(12_300), "Lassan süllyed a város"),
                (Some(15_500), "a hullámok alatt"),
                (Some(18_400), "üvegen át nézem"),
                (Some(21_000), ""),
                (Some(24_123), "ahogy a fény megtörik"),
                (Some(80_250), "a hullámok alatt"),
            ]
        );
    }

    #[test]
    fn applies_offset_and_drops_trailing_blank() {
        let (_, lines) = parse("[offset:+500]\n[00:01.00]egy\n[00:00.20]kettő\n[00:09.00]\n");
        assert_eq!(texts(&lines), [(Some(0), "kettő"), (Some(500), "egy")]);
        let (_, lines) = parse("[offset:-250]\n[00:01.00]egy");
        assert_eq!(texts(&lines), [(Some(1250), "egy")]);
    }

    #[test]
    fn plain_text_keeps_stanzas() {
        let (synced, lines) = parse("\n[Refrén]\nLassan süllyed a város\n\n\n\na hullámok alatt\n\n");
        assert!(!synced);
        assert_eq!(texts(&lines), [(None, "[Refrén]"), (None, "Lassan süllyed a város"), (None, ""), (None, "a hullámok alatt")]);
    }

    #[test]
    fn empty_text_is_no_lyrics() {
        assert_eq!(Lyrics::from_text(LyricsSource::File, "[ar:x]\n\n[00:01.00]\n"), None);
        assert_eq!(Lyrics::from_text(LyricsSource::File, "  \n"), None);
    }

    #[test]
    fn rejects_non_timestamps() {
        assert_eq!(timestamp("00:12.30"), Some(12_300));
        assert_eq!(timestamp("1:02"), Some(62_000));
        assert_eq!(timestamp("ar:Lidia"), None);
        assert_eq!(timestamp("00:12.3x"), None);
        assert_eq!(timestamp("12"), None);
        assert_eq!(strip_word_stamps("a <b> c<00:01.00>d"), "a <b> cd");
    }

    #[test]
    fn reads_sidecar_in_old_encoding() {
        let dir = tempfile::tempdir().unwrap();
        let track = dir.path().join("01 Partvonal.flac");
        std::fs::write(&track, b"nem igazi hangfajl").unwrap();
        assert_eq!(local(&track), None);
        // Latin-2: „ő” = 0xF5, „ű” = 0xFB.
        std::fs::write(dir.path().join("01 Partvonal.lrc"), b"[00:01.00]t\xF5r\xFBl\xE9s").unwrap();
        let l = local(&track).unwrap();
        assert_eq!((l.source, l.synced), (LyricsSource::File, true));
        assert_eq!(l.lines[0].text, "tőrűlés");
    }
}
