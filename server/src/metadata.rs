//! Online metaadatok: kiadások a MusicBrainzről (keresés, részletek) és borítók a Cover Art
//! Archive-ból. Csak az admin kérésére, és csak ha a beállításokban bekapcsolta.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::scan::group::ReleaseType;

/// A MusicBrainz legfeljebb másodpercenként egy kérést enged egy kliensnek.
const MIN_GAP: Duration = Duration::from_millis(1100);
/// „Foglalt” (503) válasz után ennyit várunk, mielőtt újra próbáljuk. A MusicBrainznek közös,
/// globális rátakorlátja van: ha az kifogy, mindenki 503-at kap egy kis ideig.
const RETRY_AFTER: [Duration; 3] = [Duration::from_millis(1500), Duration::from_millis(3000), Duration::from_millis(5000)];
/// A szerver `Retry-After` fejlécét legfeljebb eddig vesszük figyelembe.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(10);
/// A válaszokat és a borítókat ennyi ideig őrizzük (ugyanazt az albumot ne kérdezzük újra).
const CACHE_TTL: Duration = Duration::from_secs(3600);
/// Legfeljebb ennyi válasz és ennyi borító marad a gyorsítótárban.
const CACHE_ENTRIES: usize = 256;
/// A borítókép legnagyobb mérete (a Cover Art Archive 1200 px-es képe ennél jóval kisebb).
const MAX_IMAGE: u64 = 25 * 1024 * 1024;

/// A borító mérete a Cover Art Archive-ban (a hosszabbik oldal).
#[derive(Debug, Clone, Copy)]
pub enum CoverSize {
    /// Bélyegkép a találatlistában.
    Thumb,
    /// Előnézet az adminban.
    Preview,
    /// Ezt mentjük el.
    Large,
}

impl CoverSize {
    fn path(self) -> &'static str {
        match self {
            Self::Thumb => "front-250",
            Self::Preview => "front-500",
            Self::Large => "front-1200",
        }
    }

    /// A Cover Art Archive az archive.org-ra irányít át, amely gyakran lassan válaszol.
    fn timeout(self) -> Duration {
        match self {
            Self::Thumb => Duration::from_secs(15),
            Self::Preview => Duration::from_secs(20),
            Self::Large => Duration::from_secs(30),
        }
    }
}

/// Mit keresünk: az album címe, előadója és a számok száma (ez csak a sorrendet befolyásolja).
#[derive(Debug, Clone)]
pub struct SearchQuery {
    pub title: String,
    pub artist: Option<String>,
    pub track_count: Option<u32>,
}

/// Egy találat a keresésben.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseCandidate {
    /// A MusicBrainz-azonosító.
    pub id: String,
    pub title: String,
    pub artist: String,
    /// A kiadás dátuma, ahogy a MusicBrainzen van (`1975`, `1975-11-21`).
    pub date: Option<String>,
    pub year: Option<u32>,
    pub country: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    /// A hordozó: `CD`, `2×CD`, `Digital Media`, `CD + DVD`.
    pub format: Option<String>,
    pub track_count: u32,
    /// A MusicBrainz pontszáma (0–100).
    pub score: u32,
    /// album | live | ep | single, ha a MusicBrainz tudja.
    pub release_type: Option<String>,
}

/// Egy kiadás részletei: ezekkel tölti ki az admin a szerkesztőt.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseDetails {
    pub id: String,
    /// A kiadáscsoport (az album összes kiadása); a borítónál tartalék.
    pub release_group_id: Option<String>,
    pub title: String,
    pub artist: String,
    /// A kiadás éve; ha nincs, az első megjelenésé.
    pub year: Option<u32>,
    /// A két leggyakoribb műfaj (a kiadásé, ha nincs, a kiadáscsoporté).
    pub genre: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    /// album | live | ep | single, ha a MusicBrainz tudja.
    pub release_type: Option<String>,
    pub tracks: Vec<ReleaseTrack>,
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseTrack {
    /// A lemez sorszáma (1-től).
    pub disc: u32,
    /// A szám sorszáma a lemezen (1-től).
    pub number: u32,
    pub title: String,
    pub artist: String,
    pub length_ms: Option<i64>,
}

/// Érvényes MusicBrainz-azonosító (UUID) – csak ilyen kerülhet a kérés címébe.
pub fn is_mbid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() && !b.is_ascii_uppercase() })
}

pub struct MusicBrainz {
    base: String,
    caa: String,
    agent: ureq::Agent,
    /// A legutóbbi kérés ideje (a rátakorláthoz). Helyi címen (teszt, saját tükör) nincs várakozás.
    last: Option<Mutex<Option<Instant>>>,
    /// A MusicBrainz válaszai (a 404 is) a kérés címe szerint.
    answers: Cache<Option<String>>,
    /// A borítók (a „nincs borító” is) kiadás és méret szerint.
    covers: Cache<Option<Arc<Vec<u8>>>>,
}

/// Kis, időkorlátos gyorsítótár; ha megtelt, a legrégebbi elem megy ki.
struct Cache<T>(Mutex<HashMap<String, (Instant, T)>>);

impl<T: Clone> Cache<T> {
    fn new() -> Self {
        Self(Mutex::new(HashMap::new()))
    }

    fn get(&self, key: &str) -> Option<T> {
        let map = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        map.get(key).filter(|(at, _)| at.elapsed() < CACHE_TTL).map(|(_, v)| v.clone())
    }

    fn put(&self, key: String, value: T) {
        let mut map = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        map.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
        if map.len() >= CACHE_ENTRIES
            && let Some(oldest) = map.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone())
        {
            map.remove(&oldest);
        }
        map.insert(key, (Instant::now(), value));
    }
}

impl MusicBrainz {
    /// `base`: pl. `https://musicbrainz.org`; `caa`: pl. `https://coverartarchive.org`.
    pub fn new(base: &str, caa: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent(concat!("Vela/", env!("CARGO_PKG_VERSION"), " ( https://github.com/AdamZ11/Vela )"))
            .http_status_as_error(false)
            .build()
            .into();
        let base = base.trim_end_matches('/').to_owned();
        let local = ["://127.0.0.1", "://localhost", "://[::1]"].iter().any(|h| base.contains(h));
        Self {
            base,
            caa: caa.trim_end_matches('/').to_owned(),
            agent,
            last: (!local).then(|| Mutex::new(None)),
            answers: Cache::new(),
            covers: Cache::new(),
        }
    }

    /// Kiadások keresése címre és előadóra. Elöl azok, amelyekben ugyanannyi szám van.
    pub fn search(&self, q: &SearchQuery) -> Result<Vec<ReleaseCandidate>, String> {
        let mut query = format!("release:\"{}\"", phrase(&q.title));
        if let Some(artist) = q.artist.as_deref().filter(|a| !a.trim().is_empty()) {
            query.push_str(&format!(" AND artist:\"{}\"", phrase(artist)));
        }
        let body = self.json("/ws/2/release/", &[("query", &query), ("limit", "15")])?.unwrap_or_default();
        let result: SearchResult = serde_json::from_str(&body).map_err(|e| format!("MusicBrainz-válasz: {e}"))?;
        let mut found: Vec<ReleaseCandidate> = result.releases.into_iter().map(candidate).collect();
        if let Some(n) = q.track_count {
            found.sort_by_key(|c| c.track_count != n);
        }
        Ok(found)
    }

    /// Egy kiadás részletei a számokkal. `Ok(None)`: nincs ilyen kiadás.
    pub fn release(&self, id: &str) -> Result<Option<ReleaseDetails>, String> {
        if !is_mbid(id) {
            return Ok(None);
        }
        let Some(body) = self.json(&format!("/ws/2/release/{id}"), &[("inc", "artist-credits+labels+recordings+genres+release-groups")])? else {
            return Ok(None);
        };
        let r: MbRelease = serde_json::from_str(&body).map_err(|e| format!("MusicBrainz-válasz: {e}"))?;
        Ok(Some(details(r)))
    }

    /// A kiadás előlapi borítója (JPEG); ha a kiadásnak nincs, a kiadáscsoporté.
    /// `Ok(None)`: egyiknek sincs.
    pub fn front_cover(&self, release: &str, group: Option<&str>, size: CoverSize) -> Result<Option<Arc<Vec<u8>>>, String> {
        // A nagy képet a szerver úgyis elmenti: azt nem érdemes a memóriában tartani.
        if matches!(size, CoverSize::Large) {
            return Ok(self.fetch_cover(release, group, size)?.map(Arc::new));
        }
        let key = format!("{release}/{}/{}", group.unwrap_or(""), size.path());
        if let Some(hit) = self.covers.get(&key) {
            return Ok(hit);
        }
        let found = self.fetch_cover(release, group, size)?.map(Arc::new);
        self.covers.put(key, found.clone());
        Ok(found)
    }

    fn fetch_cover(&self, release: &str, group: Option<&str>, size: CoverSize) -> Result<Option<Vec<u8>>, String> {
        let candidates = [Some(("release", release)), group.map(|g| ("release-group", g))];
        for (kind, id) in candidates.into_iter().flatten().filter(|(_, id)| is_mbid(id)) {
            let url = format!("{}/{kind}/{id}/{}", self.caa, size.path());
            // Egy megszakadt kapcsolat (a távoli gép bontotta) után még egyszer próbálja.
            let mut res = match self.agent.get(&url).config().timeout_global(Some(size.timeout())).build().call() {
                Err(ureq::Error::Io(_)) => {
                    std::thread::sleep(RETRY_AFTER[0]);
                    self.agent.get(&url).config().timeout_global(Some(size.timeout())).build().call()
                }
                other => other,
            }
            .map_err(|e| format!("Cover Art Archive: {e}"))?;
            match res.status().as_u16() {
                200 => return res.body_mut().with_config().limit(MAX_IMAGE).read_to_vec().map(Some).map_err(|e| format!("Cover Art Archive: {e}")),
                404 => continue,
                code => return Err(format!("Cover Art Archive: HTTP {code}")),
            }
        }
        Ok(None)
    }

    /// JSON-kérés a MusicBrainzhez (`/ws/2/...`) a rátakorláttal és a gyorsítótárral; `Ok(None)` a 404-re.
    pub fn get_json(&self, path: &str, params: &[(&str, &str)]) -> Result<Option<String>, String> {
        self.json(path, params)
    }

    /// JSON-kérés a MusicBrainzhez a rátakorláttal. „Foglalt” válasznál és megszakadt
    /// kapcsolatnál (a MusicBrainz terheléskor bontja) háromszor újrapróbálja. `Ok(None)` a 404-re.
    /// A válaszokat egy óráig megjegyzi.
    fn json(&self, path: &str, params: &[(&str, &str)]) -> Result<Option<String>, String> {
        let key = params.iter().fold(path.to_owned(), |k, (n, v)| format!("{k}&{n}={v}"));
        if let Some(hit) = self.answers.get(&key) {
            return Ok(hit);
        }
        let found = self.fetch_json(path, params)?;
        self.answers.put(key, found.clone());
        Ok(found)
    }

    fn fetch_json(&self, path: &str, params: &[(&str, &str)]) -> Result<Option<String>, String> {
        let mut waits = RETRY_AFTER.iter();
        loop {
            self.wait_turn();
            let mut req = self.agent.get(format!("{}{path}", self.base)).header("Accept", "application/json").query("fmt", "json");
            for (k, v) in params {
                req = req.query(*k, *v);
            }
            let mut res = match req.call() {
                Ok(res) => res,
                Err(e @ (ureq::Error::Io(_) | ureq::Error::Timeout(_) | ureq::Error::ConnectionFailed)) => match waits.next() {
                    Some(wait) => {
                        tracing::debug!(error = %e, "MusicBrainz: újrapróbálás");
                        std::thread::sleep(*wait);
                        continue;
                    }
                    None => return Err(format!("MusicBrainz: {e}")),
                },
                Err(e) => return Err(format!("MusicBrainz: {e}")),
            };
            match (res.status().as_u16(), waits.next()) {
                (200, _) => return res.body_mut().read_to_string().map(Some).map_err(|e| format!("MusicBrainz: {e}")),
                (404, _) => return Ok(None),
                (503, Some(wait)) => {
                    let asked = res.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<u64>().ok());
                    std::thread::sleep(asked.map_or(*wait, |s| Duration::from_secs(s).min(MAX_RETRY_AFTER)));
                }
                (code, _) => return Err(format!("MusicBrainz: HTTP {code}")),
            }
        }
    }

    fn wait_turn(&self) {
        let Some(last) = &self.last else { return };
        let mut last = last.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(gap) = last.map(|t| t.elapsed()).filter(|e| *e < MIN_GAP) {
            std::thread::sleep(MIN_GAP - gap);
        }
        *last = Some(Instant::now());
    }
}

/// Idézőjeles kifejezés a keresőbe (a Lucene szintaxisa szerint).
fn phrase(s: &str) -> String {
    s.trim().replace('\\', "\\\\").replace('"', "\\\"")
}

#[derive(Deserialize)]
struct SearchResult {
    #[serde(default)]
    releases: Vec<MbRelease>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct MbRelease {
    id: String,
    title: String,
    score: Option<u32>,
    date: Option<String>,
    country: Option<String>,
    #[serde(default)]
    artist_credit: Vec<Credit>,
    #[serde(default)]
    label_info: Vec<LabelInfo>,
    #[serde(default)]
    media: Vec<Medium>,
    track_count: Option<u32>,
    release_group: Option<ReleaseGroup>,
    #[serde(default)]
    genres: Vec<Genre>,
}

#[derive(Deserialize)]
struct Credit {
    name: String,
    #[serde(default)]
    joinphrase: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct LabelInfo {
    catalog_number: Option<String>,
    label: Option<LabelRef>,
}

#[derive(Deserialize)]
struct LabelRef {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Medium {
    format: Option<String>,
    position: Option<u32>,
    #[serde(default)]
    track_count: u32,
    #[serde(default)]
    tracks: Vec<MbTrack>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct MbTrack {
    position: Option<u32>,
    title: String,
    length: Option<i64>,
    #[serde(default)]
    artist_credit: Vec<Credit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct ReleaseGroup {
    id: String,
    first_release_date: Option<String>,
    #[serde(default)]
    genres: Vec<Genre>,
    primary_type: Option<String>,
    #[serde(default)]
    secondary_types: Vec<String>,
}

/// A kiadáscsoport típusa a Vela szerint: az élő album koncertalbum.
fn release_type(group: Option<&ReleaseGroup>) -> Option<String> {
    let g = group?;
    let all = std::iter::once(g.primary_type.as_deref()?).chain(g.secondary_types.iter().map(String::as_str)).collect::<Vec<_>>().join("; ");
    ReleaseType::parse(&all).map(|t| t.as_str().to_owned())
}

#[derive(Deserialize)]
struct Genre {
    name: String,
    #[serde(default)]
    count: u32,
}

/// Az előadók neve az összekötőkkel: „Kovács Trió feat. Lidia Mare”.
fn credit(c: &[Credit]) -> String {
    c.iter().map(|c| format!("{}{}", c.name, c.joinphrase)).collect::<String>().trim().to_owned()
}

fn year(date: Option<&str>) -> Option<u32> {
    date.and_then(|d| d.get(..4)).and_then(|y| y.parse().ok()).filter(|y| *y > 0)
}

/// Az első valódi kiadó (a „[no label]” nem az) és az első katalógusszám.
fn label(info: &[LabelInfo]) -> (Option<String>, Option<String>) {
    let label = info.iter().filter_map(|l| l.label.as_ref()).map(|l| l.name.trim()).find(|n| !n.is_empty() && !n.starts_with('[')).map(str::to_owned);
    let catalog = info
        .iter()
        .filter_map(|l| l.catalog_number.as_deref())
        .map(str::trim)
        .find(|c| !c.is_empty() && !c.eq_ignore_ascii_case("[none]"))
        .map(str::to_owned);
    (label, catalog)
}

/// A hordozók: két CD → `2×CD`, CD és DVD → `CD + DVD`.
fn format(media: &[Medium]) -> Option<String> {
    let mut groups: Vec<(String, u32)> = Vec::new();
    for m in media {
        let name = m.format.clone().unwrap_or_else(|| "?".into());
        match groups.iter_mut().find(|(n, _)| *n == name) {
            Some((_, count)) => *count += 1,
            None => groups.push((name, 1)),
        }
    }
    if groups.is_empty() || groups.iter().all(|(n, _)| n == "?") {
        return None;
    }
    Some(groups.into_iter().map(|(n, c)| if c > 1 { format!("{c}×{n}") } else { n }).collect::<Vec<_>>().join(" + "))
}

/// A két leggyakoribb műfaj, nagy kezdőbetűvel: „Hard rock, Rock”.
fn genre(genres: &[Genre]) -> Option<String> {
    let mut sorted: Vec<&Genre> = genres.iter().filter(|g| !g.name.trim().is_empty()).collect();
    sorted.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    let names: Vec<String> = sorted
        .into_iter()
        .take(2)
        .map(|g| {
            let mut c = g.name.trim().chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        })
        .collect();
    (!names.is_empty()).then(|| names.join(", "))
}

fn candidate(r: MbRelease) -> ReleaseCandidate {
    let (label, catalog_number) = label(&r.label_info);
    let track_count = r.track_count.unwrap_or_else(|| r.media.iter().map(|m| m.track_count).sum());
    ReleaseCandidate {
        year: year(r.date.as_deref()),
        artist: credit(&r.artist_credit),
        format: format(&r.media),
        id: r.id,
        title: r.title,
        date: r.date.filter(|d| !d.is_empty()),
        country: r.country,
        label,
        catalog_number,
        track_count,
        score: r.score.unwrap_or(0),
        release_type: release_type(r.release_group.as_ref()),
    }
}

fn details(r: MbRelease) -> ReleaseDetails {
    let (label, catalog_number) = label(&r.label_info);
    let artist = credit(&r.artist_credit);
    let group_genres = r.release_group.as_ref().map(|g| g.genres.as_slice()).unwrap_or_default();
    let genre = genre(&r.genres).or_else(|| genre(group_genres));
    let first = r.release_group.as_ref().and_then(|g| g.first_release_date.as_deref());
    let mut tracks = Vec::new();
    for (i, m) in r.media.iter().enumerate() {
        let disc = m.position.unwrap_or(u32::try_from(i + 1).unwrap_or(u32::MAX));
        for (j, t) in m.tracks.iter().enumerate() {
            let own = credit(&t.artist_credit);
            tracks.push(ReleaseTrack {
                disc,
                number: t.position.unwrap_or(u32::try_from(j + 1).unwrap_or(u32::MAX)),
                title: t.title.clone(),
                artist: if own.is_empty() { artist.clone() } else { own },
                length_ms: t.length,
            });
        }
    }
    let release_type = release_type(r.release_group.as_ref());
    ReleaseDetails {
        year: year(r.date.as_deref()).or_else(|| year(first)),
        release_type,
        release_group_id: r.release_group.map(|g| g.id),
        id: r.id,
        title: r.title,
        artist,
        genre,
        label,
        catalog_number,
        tracks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valódi MusicBrainz és Cover Art Archive (kézzel: `cargo test -p vela-server --lib live_ -- --ignored`).
    #[test]
    #[ignore = "a valódi MusicBrainzt kérdezi"]
    fn live_musicbrainz() {
        let mb = MusicBrainz::new(crate::config::DEFAULT_MUSICBRAINZ_URL, crate::config::DEFAULT_COVERART_URL);
        let q = SearchQuery { title: "A Night at the Opera".into(), artist: Some("Queen".into()), track_count: Some(12) };
        let found = mb.search(&q).unwrap();
        assert!(!found.is_empty());
        assert!(found.iter().any(|c| c.track_count == 12 && c.artist == "Queen"), "{found:?}");
        assert_eq!(found[0].track_count, 12, "elöl az azonos számú");
        let d = mb.release(&found[0].id).unwrap().expect("van ilyen kiadás");
        assert_eq!((d.title.as_str(), d.artist.as_str(), d.tracks.len()), ("A Night at the Opera", "Queen", 12));
        assert_eq!(d.year.map(|y| y >= 1975), Some(true));
        println!("találatok: {}, első: {} {:?} {:?}, műfaj: {:?}, kiadó: {:?}", found.len(), d.id, d.year, found[0].format, d.genre, d.label);
        let cover = mb.front_cover(&d.id, d.release_group_id.as_deref(), CoverSize::Preview).unwrap();
        println!("borító: {:?} bájt", cover.as_ref().map(|c| c.len()));
        assert!(cover.is_some_and(|c| image::guess_format(&c).is_ok()));
        assert_eq!(mb.release("00000000-0000-4000-8000-000000000000").unwrap(), None);
    }

    #[test]
    fn checks_mbids() {
        assert!(is_mbid("531a7692-148b-465f-ad11-5d28af301414"));
        assert!(!is_mbid("531A7692-148b-465f-ad11-5d28af301414"));
        assert!(!is_mbid("531a7692-148b-465f-ad11-5d28af30141"));
        assert!(!is_mbid("../../ws/2/release/x-465f-ad11-5d28af301414"));
    }

    #[test]
    fn escapes_search_phrases() {
        assert_eq!(phrase(r#" Az "igazi" \ album "#), r#"Az \"igazi\" \\ album"#);
    }

    #[test]
    fn reads_search_results() {
        let body = r#"{"releases":[
            {"id":"11111111-1111-4111-8111-111111111111","score":100,"title":"Fekete tenger","date":"2021-03-05","country":"HU",
             "artist-credit":[{"name":"Lidia Mare","joinphrase":" & "},{"name":"Kovács Trió"}],
             "label-info":[{"catalog-number":null,"label":{"name":"[no label]"}},{"catalog-number":"MT-021","label":{"name":"Mélytenger Records"}}],
             "track-count":10,"media":[{"format":"CD","track-count":5},{"format":"CD","track-count":5},{"format":"DVD","track-count":0}],
             "release-group":{"id":"33333333-3333-4333-8333-333333333333","primary-type":"Album","secondary-types":["Live"]}},
            {"id":"22222222-2222-4222-8222-222222222222","score":90,"title":"Fekete tenger","media":[],
             "release-group":{"id":"44444444-4444-4444-8444-444444444444","primary-type":"EP"}}]}"#;
        let result: SearchResult = serde_json::from_str(body).unwrap();
        let found: Vec<ReleaseCandidate> = result.releases.into_iter().map(candidate).collect();
        assert_eq!(found[0].artist, "Lidia Mare & Kovács Trió");
        assert_eq!((found[0].year, found[0].label.as_deref(), found[0].catalog_number.as_deref()), (Some(2021), Some("Mélytenger Records"), Some("MT-021")));
        assert_eq!(found[0].format.as_deref(), Some("2×CD + DVD"));
        assert_eq!((found[1].format.clone(), found[1].track_count, found[1].year), (None, 0, None));
        assert_eq!((found[0].release_type.as_deref(), found[1].release_type.as_deref()), (Some("live"), Some("ep")));
    }

    #[test]
    fn reads_release_details() {
        let body = r#"{"id":"11111111-1111-4111-8111-111111111111","title":"Fekete tenger","date":"",
            "artist-credit":[{"name":"Lidia Mare","joinphrase":""}],"genres":[],
            "release-group":{"id":"33333333-3333-4333-8333-333333333333","first-release-date":"2019-10-01",
                "genres":[{"name":"ambient","count":3},{"name":"jazz","count":7},{"name":"dream pop","count":3}]},
            "media":[{"position":1,"tracks":[{"position":1,"title":"Partvonal","length":298000,"artist-credit":[]},
                                             {"position":2,"title":"Só és szél","length":null,"artist-credit":[{"name":"Kovács Trió","joinphrase":""}]}]},
                     {"position":2,"tracks":[{"position":1,"title":"Hazaút","length":200000}]}]}"#;
        let r: MbRelease = serde_json::from_str(body).unwrap();
        let d = details(r);
        assert_eq!((d.year, d.genre.as_deref()), (Some(2019), Some("Jazz, Ambient")));
        assert_eq!(d.release_group_id.as_deref(), Some("33333333-3333-4333-8333-333333333333"));
        assert_eq!(d.release_type, None, "a kiadáscsoport típusa nélkül");
        let tracks: Vec<(u32, u32, &str, &str)> = d.tracks.iter().map(|t| (t.disc, t.number, t.title.as_str(), t.artist.as_str())).collect();
        assert_eq!(tracks, [(1, 1, "Partvonal", "Lidia Mare"), (1, 2, "Só és szél", "Kovács Trió"), (2, 1, "Hazaút", "Lidia Mare")]);
    }
}
