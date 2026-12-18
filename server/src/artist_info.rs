//! Előadói adatok az internetről: a MusicBrainzről az ország, az alakulás (születés) éve, a
//! műfajok, a Wikipédiából egy rövid leírás (magyarul, ha van, különben angolul) és a cikk
//! képe. Csak ha az admin bekapcsolta (`onlineArtistInfo`), előadónként egyszer.
//!
//! Kifelé csak az előadó neve és (a pontos egyeztetéshez) egy-két albumának címe, illetve a
//! MusicBrainz-azonosítók mennek; felhasználói adat nem.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::metadata::{MusicBrainz, is_mbid};
use crate::text;

/// A Wikipédia-kép legnagyobb letöltött mérete.
const MAX_IMAGE: u64 = 20 * 1024 * 1024;
/// A tárolt kép hosszabbik oldala legfeljebb ennyi (a nagyobbat a szerver lekicsinyíti).
const STORED_IMAGE: u32 = 1200;
/// A leírás legfeljebb ennyi mondat…
const MAX_SENTENCES: usize = 3;
/// …és nagyjából ennyi karakter.
const MAX_CHARS: usize = 420;
/// Az előadó-keresésben ennél kisebb pontszámú találatot nem fogadunk el.
const MIN_SCORE: u32 = 90;

/// Egy előadó adatai az internetről; ezt adja az API.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtistInfo {
    /// A MusicBrainz-azonosító.
    pub musicbrainz_id: String,
    /// group | person | orchestra | choir | character | other
    pub kind: Option<String>,
    /// Ország (ISO 3166-1 kód, pl. `HU`, `GB`).
    pub country: Option<String>,
    /// A terület neve a MusicBrainzen (angolul), ha nincs országkód (pl. `Europe`).
    pub area: Option<String>,
    /// Az alakulás (személynél a születés) éve.
    pub begin_year: Option<i32>,
    /// A feloszlás (halál) éve.
    pub end_year: Option<i32>,
    /// A leggyakoribb műfajok (legfeljebb három), nagy kezdőbetűvel.
    pub genres: Vec<String>,
    /// 2–3 mondatos leírás a Wikipédiából.
    pub description: Option<String>,
    /// A leírás nyelve: `hu` vagy `en`.
    pub description_lang: Option<String>,
    /// A Wikipédia-cikk címe (a forrásmegjelöléshez és a „Tovább” linkhez).
    pub wikipedia_url: Option<String>,
    /// A cikk képe (borítóazonosító, mint az albumoknál: `/api/covers/{id}`).
    pub image: Option<String>,
    /// A forrásmegjelölés, pl. „Leírás: Wikipédia (CC BY-SA)”.
    pub attribution: Option<String>,
}

/// Amit a szerver keres: az előadó neve, a zenetárban lévő kiadások MusicBrainz-azonosítói és
/// néhány album címe.
#[derive(Debug, Clone, Default)]
pub struct Query {
    pub name: String,
    pub release_ids: Vec<String>,
    pub album_titles: Vec<String>,
}

/// A letöltött adatok; a kép még nyers bájtokban.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub musicbrainz_id: String,
    pub kind: Option<String>,
    pub country: Option<String>,
    pub area: Option<String>,
    pub begin_year: Option<i32>,
    pub end_year: Option<i32>,
    pub genres: Vec<String>,
    pub description: Option<String>,
    pub description_lang: Option<String>,
    pub wikipedia_url: Option<String>,
    pub image: Option<Vec<u8>>,
}

/// A Wikidata és a Wikipédia elérése.
pub struct Wiki {
    wikidata: String,
    /// A Wikipédia címe `{lang}` helyőrzővel: `https://{lang}.wikipedia.org`.
    wikipedia: String,
    agent: ureq::Agent,
}

impl Wiki {
    /// `wikidata`: pl. `https://www.wikidata.org`; `wikipedia`: pl. `https://{lang}.wikipedia.org`.
    pub fn new(wikidata: &str, wikipedia: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent(concat!("Vela/", env!("CARGO_PKG_VERSION"), " ( https://github.com/AdamZ11/Vela )"))
            .http_status_as_error(false)
            .build()
            .into();
        Self { wikidata: wikidata.trim_end_matches('/').to_owned(), wikipedia: wikipedia.trim_end_matches('/').to_owned(), agent }
    }

    fn get(&self, url: &str, query: &[(&str, &str)]) -> Result<Option<String>, String> {
        let mut req = self.agent.get(url).header("Accept", "application/json");
        for (k, v) in query {
            req = req.query(*k, *v);
        }
        let mut res = req.call().map_err(|e| format!("Wikipédia: {e}"))?;
        match res.status().as_u16() {
            200 => res.body_mut().read_to_string().map(Some).map_err(|e| format!("Wikipédia: {e}")),
            404 => Ok(None),
            code => Err(format!("Wikipédia: HTTP {code}")),
        }
    }

    /// A Wikidata-elem magyar és angol Wikipédia-cikkének címe.
    fn sitelinks(&self, qid: &str) -> Result<Vec<(String, String)>, String> {
        let url = format!("{}/w/api.php", self.wikidata);
        let params = [("action", "wbgetentities"), ("ids", qid), ("props", "sitelinks"), ("sitefilter", "huwiki|enwiki"), ("format", "json")];
        let Some(body) = self.get(&url, &params)? else { return Ok(Vec::new()) };
        let v: serde_json::Value = serde_json::from_str(&body).map_err(|e| format!("Wikidata-válasz: {e}"))?;
        let links = &v["entities"][qid]["sitelinks"];
        Ok(["hu", "en"]
            .into_iter()
            .filter_map(|lang| links[format!("{lang}wiki")]["title"].as_str().map(|t| (lang.to_owned(), t.to_owned())))
            .collect())
    }

    /// A cikk összefoglalója (a REST API `page/summary` végpontja).
    fn summary(&self, lang: &str, title: &str) -> Result<Option<Summary>, String> {
        let url = format!("{}/api/rest_v1/page/summary/{}", self.wikipedia.replace("{lang}", lang), encode_title(title));
        let Some(body) = self.get(&url, &[])? else { return Ok(None) };
        let s: Summary = serde_json::from_str(&body).map_err(|e| format!("Wikipédia-válasz: {e}"))?;
        Ok((s.kind.as_deref() != Some("disambiguation")).then_some(s))
    }

    /// A kép letöltése; csak JPEG és PNG (az SVG-logókat kihagyjuk). A nagy képet lekicsinyíti.
    fn image(&self, url: &str) -> Result<Option<Vec<u8>>, String> {
        let lower = url.split(['?', '#']).next().unwrap_or_default().to_lowercase();
        if !(lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png")) {
            return Ok(None);
        }
        let mut res = self.agent.get(url).call().map_err(|e| format!("Wikimedia-kép: {e}"))?;
        if res.status().as_u16() != 200 {
            return Ok(None);
        }
        let data = res.body_mut().with_config().limit(MAX_IMAGE).read_to_vec().map_err(|e| format!("Wikimedia-kép: {e}"))?;
        Ok(shrink(data))
    }
}

/// A túl nagy képet `STORED_IMAGE` px-re kicsinyíti (JPEG); a nem olvasható képet eldobja.
fn shrink(data: Vec<u8>) -> Option<Vec<u8>> {
    let format = image::guess_format(&data).ok().filter(|f| matches!(f, image::ImageFormat::Jpeg | image::ImageFormat::Png))?;
    let img = image::load_from_memory_with_format(&data, format).ok()?;
    if img.width().max(img.height()) <= STORED_IMAGE {
        return Some(data);
    }
    let small = img.resize(STORED_IMAGE, STORED_IMAGE, image::imageops::FilterType::Lanczos3).into_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&small).ok()?;
    Some(out)
}

/// A cikk címe az URL-ben: szóköz helyett aláhúzás, a többi százalékkódolva.
fn encode_title(title: &str) -> String {
    let mut out = String::new();
    for b in title.replace(' ', "_").bytes() {
        if b.is_ascii_alphanumeric() || b"_-.()',!".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[derive(Debug, Deserialize)]
struct Summary {
    #[serde(rename = "type")]
    kind: Option<String>,
    extract: Option<String>,
    originalimage: Option<Image>,
    thumbnail: Option<Image>,
    content_urls: Option<ContentUrls>,
}

#[derive(Debug, Deserialize)]
struct Image {
    source: String,
}

#[derive(Debug, Deserialize)]
struct ContentUrls {
    desktop: Option<PageUrl>,
}

#[derive(Debug, Deserialize)]
struct PageUrl {
    page: Option<String>,
}

// --- MusicBrainz -------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct CreditArtist {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct Credit {
    name: String,
    artist: Option<CreditArtist>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Credited {
    #[serde(default)]
    artist_credit: Vec<Credit>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct GroupSearch {
    #[serde(default)]
    release_groups: Vec<GroupHit>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct GroupHit {
    #[serde(default)]
    score: u32,
    #[serde(default)]
    artist_credit: Vec<Credit>,
}

#[derive(Debug, Deserialize)]
struct ArtistSearch {
    #[serde(default)]
    artists: Vec<ArtistHit>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct ArtistHit {
    id: String,
    name: String,
    #[serde(default)]
    score: u32,
    sort_name: Option<String>,
    #[serde(default)]
    aliases: Vec<Alias>,
}

#[derive(Debug, Deserialize)]
struct Alias {
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct MbArtist {
    id: String,
    #[serde(rename = "type")]
    kind: Option<String>,
    country: Option<String>,
    area: Option<Area>,
    life_span: Option<LifeSpan>,
    #[serde(default)]
    genres: Vec<Genre>,
    #[serde(default)]
    relations: Vec<Relation>,
}

#[derive(Debug, Deserialize)]
struct Area {
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LifeSpan {
    begin: Option<String>,
    end: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Genre {
    name: String,
    #[serde(default)]
    count: u32,
}

#[derive(Debug, Deserialize)]
struct Relation {
    #[serde(rename = "type")]
    kind: String,
    url: Option<RelationUrl>,
}

#[derive(Debug, Deserialize)]
struct RelationUrl {
    resource: String,
}

fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (text::key(a), text::key(b));
    !a.is_empty() && a == b
}

/// A közreműködők közül az, akinek a neve egyezik (egyetlen közreműködőnél ő maga).
fn credited(credits: &[Credit], name: &str) -> Option<String> {
    let found = credits.iter().find(|c| same_name(&c.name, name) || c.artist.as_ref().is_some_and(|a| same_name(&a.name, name)));
    found.or_else(|| (credits.len() == 1).then(|| &credits[0])).and_then(|c| c.artist.as_ref()).map(|a| a.id.clone()).filter(|id| is_mbid(id))
}

fn json<T: for<'de> Deserialize<'de>>(body: &str) -> Result<T, String> {
    serde_json::from_str(body).map_err(|e| format!("MusicBrainz-válasz: {e}"))
}

/// Idézőjeles kifejezés a keresőbe.
fn phrase(s: &str) -> String {
    s.trim().replace('\\', "\\\\").replace('"', "\\\"")
}

/// Az előadó MusicBrainz-azonosítója: előbb a zenetár kiadásainak azonosítóiból, aztán egy
/// albumcímmel a kiadáscsoportok között, végül névre (csak pontos névegyezéssel).
fn find_artist(mb: &MusicBrainz, q: &Query) -> Result<Option<String>, String> {
    for id in q.release_ids.iter().filter(|id| is_mbid(id)).take(2) {
        if let Some(body) = mb.get_json(&format!("/ws/2/release/{id}"), &[("inc", "artist-credits")])?
            && let Some(found) = credited(&json::<Credited>(&body)?.artist_credit, &q.name)
        {
            return Ok(Some(found));
        }
    }
    for title in q.album_titles.iter().filter(|t| !t.trim().is_empty()).take(2) {
        let query = format!("releasegroup:\"{}\" AND artist:\"{}\"", phrase(title), phrase(&q.name));
        let Some(body) = mb.get_json("/ws/2/release-group/", &[("query", &query), ("limit", "5")])? else { continue };
        let hits = json::<GroupSearch>(&body)?.release_groups;
        if let Some(found) = hits.iter().filter(|h| h.score >= MIN_SCORE).find_map(|h| credited(&h.artist_credit, &q.name)) {
            return Ok(Some(found));
        }
    }
    let query = format!("artist:\"{}\"", phrase(&q.name));
    let Some(body) = mb.get_json("/ws/2/artist/", &[("query", &query), ("limit", "5")])? else { return Ok(None) };
    let hits = json::<ArtistSearch>(&body)?.artists;
    Ok(hits
        .into_iter()
        .filter(|h| h.score >= MIN_SCORE && is_mbid(&h.id))
        .find(|h| same_name(&h.name, &q.name) || h.sort_name.as_deref().is_some_and(|s| same_name(s, &q.name)) || h.aliases.iter().any(|a| same_name(&a.name, &q.name)))
        .map(|h| h.id))
}

fn year(date: Option<&str>) -> Option<i32> {
    date.and_then(|d| d.get(..4)).and_then(|y| y.parse().ok()).filter(|y| *y > 0)
}

/// A leggyakoribb (legfeljebb három) műfaj nagy kezdőbetűvel.
fn genres(list: &[Genre]) -> Vec<String> {
    let mut sorted: Vec<&Genre> = list.iter().filter(|g| !g.name.trim().is_empty()).collect();
    sorted.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    sorted
        .into_iter()
        .take(3)
        .map(|g| {
            let mut c = g.name.trim().chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        })
        .collect()
}

/// A Wikidata-azonosító (`Q15862`) a MusicBrainz-kapcsolatokból.
fn wikidata_id(relations: &[Relation]) -> Option<String> {
    relations
        .iter()
        .filter(|r| r.kind == "wikidata")
        .filter_map(|r| r.url.as_ref())
        .filter_map(|u| u.resource.rsplit('/').next())
        .find(|q| q.len() > 1 && q.starts_with('Q') && q[1..].bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_owned)
}

/// Közvetlen Wikipédia-kapcsolat (régebbi MusicBrainz-adatoknál): nyelv és cikkcím.
fn wikipedia_link(relations: &[Relation]) -> Vec<(String, String)> {
    let mut links: Vec<(String, String)> = relations
        .iter()
        .filter(|r| r.kind == "wikipedia")
        .filter_map(|r| r.url.as_ref())
        .filter_map(|u| {
            let rest = u.resource.split_once("://")?.1;
            let (host, path) = rest.split_once('/')?;
            let lang = host.strip_suffix(".wikipedia.org")?;
            let title = path.strip_prefix("wiki/")?;
            matches!(lang, "hu" | "en").then(|| (lang.to_owned(), decode_title(title)))
        })
        .collect();
    links.sort_by_key(|(lang, _)| lang != "hu");
    links
}

/// Az URL-beli cikkcím visszaalakítása: `%C3%A9` → `é`, aláhúzás → szóköz.
fn decode_title(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(b) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(if bytes[i] == b'_' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A kivonat első (legfeljebb) három mondata, nagyjából `MAX_CHARS` karakterig. A rövidítések
/// (pl. „St.”, „Jr.”, „kb.”, egyetlen betű) után nem vág.
pub fn short_description(extract: &str) -> Option<String> {
    let text = extract.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut cut = Vec::new();
    for i in 0..chars.len() {
        if !matches!(chars[i], '.' | '!' | '?') || chars.get(i + 1) != Some(&' ') {
            continue;
        }
        let next_upper = chars.get(i + 2).is_some_and(|c| c.is_uppercase() || c.is_ascii_digit() || *c == '„' || *c == '"');
        let word: String = chars[..i].iter().rev().take_while(|c| !c.is_whitespace()).collect::<Vec<_>>().into_iter().rev().collect();
        let abbreviation = chars[i] == '.' && (word.chars().count() <= 2 || matches!(word.as_str(), "St" | "Jr" | "Sr" | "Dr" | "Mr" | "Mrs" | "Ms" | "kb" | "ill" | "stb" | "pl" | "vs"));
        if next_upper && !abbreviation {
            cut.push(i + 1);
        }
    }
    let mut end = chars.len();
    for (n, c) in cut.iter().enumerate() {
        if *c > MAX_CHARS && n > 0 {
            end = cut[n - 1];
            break;
        }
        if n + 1 >= MAX_SENTENCES || *c > MAX_CHARS {
            end = *c;
            break;
        }
    }
    if end == chars.len() && end > MAX_CHARS && !cut.is_empty() {
        end = cut[cut.len() - 1];
    }
    // Ha már az első mondat is túl hosszú, szóhatáron vágjuk és kipontozzuk.
    if end > MAX_CHARS + 120 {
        let mut short: String = chars[..MAX_CHARS].iter().collect();
        if let Some(space) = short.rfind(' ') {
            short.truncate(space);
        }
        return Some(format!("{}…", short.trim_end_matches([',', ';', ':', ' '])));
    }
    Some(chars[..end].iter().collect::<String>().trim().to_owned())
}

/// Az előadó adatai. `Ok(None)`: nincs megbízható találat. Blokkoló (hálózat), a MusicBrainz
/// rátakorlátjával (másodpercenként egy kérés).
pub fn lookup(mb: &MusicBrainz, wiki: &Wiki, q: &Query) -> Result<Option<Found>, String> {
    let Some(id) = find_artist(mb, q)? else { return Ok(None) };
    let Some(body) = mb.get_json(&format!("/ws/2/artist/{id}"), &[("inc", "genres+url-rels")])? else { return Ok(None) };
    let a: MbArtist = json(&body)?;
    let life = a.life_span.as_ref();
    let mut found = Found {
        musicbrainz_id: a.id.clone(),
        kind: a.kind.as_deref().map(str::to_lowercase),
        country: a.country.clone().filter(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase())),
        area: a.area.as_ref().and_then(|x| x.name.clone()),
        begin_year: year(life.and_then(|l| l.begin.as_deref())),
        end_year: year(life.and_then(|l| l.end.as_deref())),
        genres: genres(&a.genres),
        description: None,
        description_lang: None,
        wikipedia_url: None,
        image: None,
    };
    let mut articles = match wikidata_id(&a.relations) {
        Some(qid) => wiki.sitelinks(&qid)?,
        None => Vec::new(),
    };
    if articles.is_empty() {
        articles = wikipedia_link(&a.relations);
    }
    for (lang, title) in articles {
        let Some(s) = wiki.summary(&lang, &title)? else { continue };
        let Some(description) = s.extract.as_deref().and_then(short_description) else { continue };
        found.description = Some(description);
        found.description_lang = Some(lang.clone());
        found.wikipedia_url = s.content_urls.and_then(|c| c.desktop).and_then(|d| d.page);
        let image = s.originalimage.or(s.thumbnail);
        if let Some(img) = image {
            // A kép hiánya nem hiba: marad az album borítója.
            found.image = wiki.image(&img.source).unwrap_or_else(|e| {
                tracing::debug!(error = %e, "előadókép: nem sikerült letölteni");
                None
            });
        }
        break;
    }
    Ok(Some(found))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_descriptions() {
        let hu = "A Kovács Trió magyar dzsesszegyüttes, 1998-ban alakult Pécsett. Kb. 300 koncertet adtak. A zenekar vezetője Kovács J. Péter. Negyedik mondat.";
        assert_eq!(
            short_description(hu).as_deref(),
            Some("A Kovács Trió magyar dzsesszegyüttes, 1998-ban alakult Pécsett. Kb. 300 koncertet adtak. A zenekar vezetője Kovács J. Péter.")
        );
        assert_eq!(short_description("Lidia Mare (born 1990) is a singer.").as_deref(), Some("Lidia Mare (born 1990) is a singer."));
        assert_eq!(short_description("Dr. Fekete is a St. Louis band.  Second one.").as_deref(), Some("Dr. Fekete is a St. Louis band. Second one."));
        let long = format!("{} vége.", "szó ".repeat(200));
        let s = short_description(&long).unwrap();
        assert!(s.ends_with('…') && s.chars().count() <= MAX_CHARS + 1, "{s}");
        assert_eq!(short_description("  "), None);
    }

    #[test]
    fn reads_wiki_links() {
        let rel: Vec<Relation> = serde_json::from_str(
            r#"[{"type":"wikipedia","url":{"resource":"https://en.wikipedia.org/wiki/Lidia_Mare"}},
                {"type":"wikipedia","url":{"resource":"https://hu.wikipedia.org/wiki/Lidia_Mar%C3%A9"}},
                {"type":"wikidata","url":{"resource":"https://www.wikidata.org/wiki/Q4711"}},
                {"type":"discogs","url":{"resource":"https://www.discogs.com/artist/1"}}]"#,
        )
        .unwrap();
        assert_eq!(wikidata_id(&rel).as_deref(), Some("Q4711"));
        assert_eq!(wikipedia_link(&rel), [("hu".to_owned(), "Lidia Maré".to_owned()), ("en".to_owned(), "Lidia Mare".to_owned())]);
        assert_eq!(encode_title("Kovács Trió (együttes)"), "Kov%C3%A1cs_Tri%C3%B3_(egy%C3%BCttes)");
    }

    #[test]
    fn matches_credits_by_name() {
        let credits: Vec<Credit> = serde_json::from_str(
            r#"[{"name":"Lidia Mare","artist":{"id":"11111111-1111-4111-8111-111111111111","name":"Lidia Mare"}},
                {"name":"Kovács Trió","artist":{"id":"22222222-2222-4222-8222-222222222222","name":"Kovacs Trio"}}]"#,
        )
        .unwrap();
        assert_eq!(credited(&credits, "kovacs trio").as_deref(), Some("22222222-2222-4222-8222-222222222222"));
        assert_eq!(credited(&credits, "Valaki más"), None);
        assert_eq!(credited(&credits[..1], "Más név").as_deref(), Some("11111111-1111-4111-8111-111111111111"), "egyetlen közreműködő");
    }

    #[test]
    fn picks_top_genres() {
        let g: Vec<Genre> = serde_json::from_str(r#"[{"name":"jazz","count":3},{"name":"ambient","count":9},{"name":"dream pop","count":3},{"name":"rock","count":1}]"#).unwrap();
        assert_eq!(genres(&g), ["Ambient", "Dream pop", "Jazz"]);
    }

    #[test]
    fn shrinks_big_images() {
        let img = image::RgbImage::from_pixel(1500, 300, image::Rgb([10, 20, 30]));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let out = shrink(png).unwrap();
        let back = image::load_from_memory(&out).unwrap();
        assert_eq!((back.width(), back.height()), (1200, 240));
        assert_eq!(shrink(b"<svg/>".to_vec()), None);
    }

    /// A valódi MusicBrainz és Wikipédia (kézzel: `cargo test -p vela-server --lib live_ -- --ignored`).
    #[test]
    #[ignore = "a valódi MusicBrainzt és Wikipédiát kérdezi"]
    fn live_artist_info() {
        let mb = MusicBrainz::new(crate::config::DEFAULT_MUSICBRAINZ_URL, crate::config::DEFAULT_COVERART_URL);
        let wiki = Wiki::new(crate::config::DEFAULT_WIKIDATA_URL, crate::config::DEFAULT_WIKIPEDIA_URL);
        let q = Query { name: "Queen".into(), release_ids: Vec::new(), album_titles: vec!["A Night at the Opera".into()] };
        let found = lookup(&mb, &wiki, &q).unwrap().expect("van találat");
        println!("{:?} {:?} {:?} {:?} kép: {:?} bájt", found.country, found.begin_year, found.genres, found.description, found.image.as_ref().map(Vec::len));
        assert_eq!((found.country.as_deref(), found.begin_year), (Some("GB"), Some(1970)));
        assert_eq!(found.description_lang.as_deref(), Some("hu"));
        assert!(found.image.is_some());
    }
}
