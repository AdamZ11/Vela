//! Előadói adatok az internetről: egy helyi MusicBrainz-, Wikidata- és Wikipédia-utánzattal.
//! Kikapcsolva nem megy ki kérés; bekapcsolva előadónként egyszer tölt le, és megjegyzi.

mod common;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use common::{T, TestApp, png, write_track};
use serde_json::{Value, json};
use vela_server::auth::Role;

const LIDIA: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const TRIO: &str = "bbbbbbbb-2222-4222-8222-222222222222";

/// Az utánzathoz érkezett kérések (útvonal és a `query` paraméter).
#[derive(Default)]
struct Mock {
    requests: Mutex<Vec<String>>,
}

impl Mock {
    fn log(&self, what: String) {
        self.requests.lock().unwrap().push(what);
    }

    fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

/// Lidia Mare az albumcímmel a kiadáscsoportok között van meg.
async fn group_search(State(m): State<Arc<Mock>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let query = q.get("query").cloned().unwrap_or_default();
    m.log(format!("release-group {query}"));
    let hits = if query == r#"releasegroup:"Fekete tenger" AND artist:"Lidia Mare""# {
        json!([{ "id": "cccccccc-3333-4333-8333-333333333333", "score": 100, "title": "Fekete tenger",
                 "artist-credit": [{ "name": "Lidia Mare", "artist": { "id": LIDIA, "name": "Lidia Mare" } }] }])
    } else {
        json!([])
    };
    Json(json!({ "release-groups": hits })).into_response()
}

/// A Kovács Trió csak névre: a találat ékezet nélkül szerepel, és van egy rosszabb, más nevű is.
async fn artist_search(State(m): State<Arc<Mock>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let query = q.get("query").cloned().unwrap_or_default();
    m.log(format!("artist {query}"));
    let hits = match query.as_str() {
        r#"artist:"Kovács Trió""# => json!([
            { "id": "dddddddd-4444-4444-8444-444444444444", "name": "Kovács Kvartett", "score": 100 },
            { "id": TRIO, "name": "Kovacs Trio", "sort-name": "Trio, Kovacs", "score": 96 }
        ]),
        r#"artist:"Senki Sem""# => json!([{ "id": "eeeeeeee-5555-4555-8555-555555555555", "name": "Senki", "score": 70 }]),
        _ => json!([]),
    };
    Json(json!({ "artists": hits })).into_response()
}

async fn artist(State(m): State<Arc<Mock>>, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    m.log(format!("artist/{id}"));
    assert_eq!(q.get("inc").map(String::as_str), Some("genres+url-rels"));
    match id.as_str() {
        LIDIA => Json(json!({
            "id": LIDIA, "name": "Lidia Mare", "type": "Person", "country": "HU", "area": { "name": "Hungary" },
            "life-span": { "begin": "1990-04-02", "end": null },
            "genres": [{ "name": "jazz", "count": 5 }, { "name": "ambient", "count": 2 }],
            "relations": [{ "type": "wikidata", "url": { "resource": "https://www.wikidata.org/wiki/Q4711" } }]
        }))
        .into_response(),
        TRIO => Json(json!({
            "id": TRIO, "name": "Kovacs Trio", "type": "Group", "area": { "name": "Europe" },
            "life-span": { "begin": "1998", "end": "2015" }, "genres": [],
            "relations": [{ "type": "wikipedia", "url": { "resource": "https://en.wikipedia.org/wiki/Kovacs_Trio" } }]
        }))
        .into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn wikidata(State(m): State<Arc<Mock>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let id = q.get("ids").cloned().unwrap_or_default();
    m.log(format!("wikidata {id}"));
    assert_eq!(q.get("sitefilter").map(String::as_str), Some("huwiki|enwiki"));
    Json(json!({ "entities": { "Q4711": { "sitelinks": {
        "huwiki": { "site": "huwiki", "title": "Lidia Mare" },
        "enwiki": { "site": "enwiki", "title": "Lidia Mare (singer)" }
    }}}}))
    .into_response()
}

async fn summary(State(m): State<Arc<Mock>>, UrlPath((lang, title)): UrlPath<(String, String)>) -> Response {
    m.log(format!("summary {lang} {title}"));
    match (lang.as_str(), title.as_str()) {
        ("hu", "Lidia_Mare") => Json(json!({
            "type": "standard", "title": "Lidia Mare",
            "extract": "Lidia Mare (1990. április 2. –) magyar dzsesszénekesnő. Pécsett tanult. Első lemeze 2021-ben jelent meg. Negyedik mondat.",
            "originalimage": { "source": format!("{}/kepek/Lidia_Mare.png?utm_source=hu.wikipedia.org", m.base()), "width": 1500, "height": 600 },
            "content_urls": { "desktop": { "page": "https://hu.wikipedia.org/wiki/Lidia_Mare" } }
        }))
        .into_response(),
        ("en", "Kovacs_Trio") => Json(json!({
            "type": "standard", "title": "Kovacs Trio",
            "extract": "Kovacs Trio was a Hungarian jazz trio.",
            "originalimage": { "source": format!("{}/kepek/Logo.svg", m.base()) },
            "content_urls": { "desktop": { "page": "https://en.wikipedia.org/wiki/Kovacs_Trio" } }
        }))
        .into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn picture(UrlPath(name): UrlPath<String>) -> Response {
    match name.as_str() {
        "Lidia_Mare.png" => ([(header::CONTENT_TYPE, "image/png")], png(1500, 600)).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

static BASE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

impl Mock {
    fn base(&self) -> &str {
        BASE.get().unwrap()
    }
}

async fn start_mock() -> (String, Arc<Mock>) {
    let mock = Arc::new(Mock::default());
    let app = axum::Router::new()
        .route("/ws/2/release-group/", get(group_search))
        .route("/ws/2/artist/", get(artist_search))
        .route("/ws/2/artist/{id}", get(artist))
        .route("/w/api.php", get(wikidata))
        .route("/{lang}/api/rest_v1/page/summary/{title}", get(summary))
        .route("/kepek/{name}", get(picture))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    BASE.set(base.clone()).unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, mock)
}

fn library(root: &Path) {
    let t = |artist, album, title| T { album: Some(album), artist: Some(artist), title: Some(title), track: Some(1), ..T::default() };
    write_track(&root.join("Lidia Mare - Fekete tenger").join("01.wav"), 44_100, 16, 1.0, t("Lidia Mare", "Fekete tenger", "Partvonal"));
    write_track(&root.join("Kovács Trió - Hullámtörő").join("01.wav"), 44_100, 16, 1.0, t("Kovács Trió", "Hullámtörő", "Hullámtörő"));
    write_track(&root.join("Senki Sem - Csend").join("01.wav"), 44_100, 16, 1.0, t("Senki Sem", "Csend", "Csend"));
}

#[tokio::test]
async fn artist_info_is_fetched_once_when_enabled() {
    let (base, mock) = start_mock().await;
    let opts = vela_server::Options {
        musicbrainz_url: base.clone(),
        coverart_url: base.clone(),
        wikidata_url: base.clone(),
        wikipedia_url: format!("{base}/{{lang}}"),
        ..Default::default()
    };
    let Some(t) = TestApp::with_options(opts).await else {
        return;
    };
    let lib = tempfile::tempdir().unwrap();
    let root = lib.path().join("zene");
    library(&root);
    let (status, body) = t.call(Method::POST, "/api/folders", Some(json!({ "path": root.to_string_lossy() }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(t.wait_scan().await["status"], "done");
    let artists = t.get("/api/artists").await;
    let id = |name: &str| artists["items"].as_array().unwrap().iter().find(|a| a["name"] == name).unwrap()["id"].as_i64().unwrap();
    let (lidia, trio, senki) = (id("Lidia Mare"), id("Kovács Trió"), id("Senki Sem"));

    // Kikapcsolva (alapból) nem megy ki kérés.
    let (status, body) = t.call(Method::GET, &format!("/api/artists/{lidia}/info"), None).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::NOT_FOUND, Some("no_artist_info")));
    assert_eq!(mock.count(), 0);
    let (status, body) = t.call(Method::GET, "/api/artists/999999/info", None).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::NOT_FOUND, Some("not_found")));
    let (status, body) = t.call(Method::PATCH, "/api/settings", Some(json!({ "onlineArtistInfo": true }))).await;
    assert_eq!((status, body["onlineArtistInfo"].as_bool()), (StatusCode::OK, Some(true)));

    // Lidia Mare: az albumcímmel találja meg, magyar leírás, a nagy kép lekicsinyítve.
    let (_, listener) = t.user("hallgato", Role::Listener).await;
    let (status, info) = t.call_as(&listener, Method::GET, &format!("/api/artists/{lidia}/info"), None).await;
    assert_eq!(status, StatusCode::OK, "{info}");
    assert_eq!(info["musicbrainzId"], LIDIA);
    assert_eq!((info["kind"].as_str(), info["country"].as_str(), info["beginYear"].as_i64(), info["endYear"].clone()), (Some("person"), Some("HU"), Some(1990), Value::Null));
    assert_eq!(info["genres"], json!(["Jazz", "Ambient"]));
    assert_eq!(
        info["description"],
        "Lidia Mare (1990. április 2. –) magyar dzsesszénekesnő. Pécsett tanult. Első lemeze 2021-ben jelent meg."
    );
    assert_eq!((info["descriptionLang"].as_str(), info["wikipediaUrl"].as_str()), (Some("hu"), Some("https://hu.wikipedia.org/wiki/Lidia_Mare")));
    assert_eq!(info["attribution"], "Leírás: Wikipédia (CC BY-SA) · Kép: Wikimedia Commons");
    let image = info["image"].as_str().unwrap().to_owned();
    let (status, _, bytes) = t.raw(Method::GET, &format!("/api/covers/{image}"), None, &[]).await;
    assert_eq!(status, StatusCode::OK);
    let img = image::load_from_memory(&bytes).unwrap();
    assert_eq!((img.width(), img.height()), (1200, 480));
    let asked = mock.requests.lock().unwrap().clone();
    assert_eq!(
        asked,
        [
            r#"release-group releasegroup:"Fekete tenger" AND artist:"Lidia Mare""#.to_owned(),
            format!("artist/{LIDIA}"),
            "wikidata Q4711".to_owned(),
            "summary hu Lidia_Mare".to_owned(),
        ]
    );
    // Másodszor az adatbázisból jön.
    assert_eq!(t.get(&format!("/api/artists/{lidia}/info")).await, info);
    assert_eq!(mock.count(), 4);

    // Kovács Trió: névre, a pontos (ékezet nélküli) nevűt választja; angol leírás, az SVG-logó nem kép.
    let info = t.get(&format!("/api/artists/{trio}/info")).await;
    assert_eq!(info["musicbrainzId"], TRIO);
    assert_eq!((info["country"].clone(), info["area"].as_str(), info["beginYear"].as_i64(), info["endYear"].as_i64()), (Value::Null, Some("Europe"), Some(1998), Some(2015)));
    assert_eq!((info["description"].as_str(), info["descriptionLang"].as_str()), (Some("Kovacs Trio was a Hungarian jazz trio."), Some("en")));
    assert_eq!((info["image"].clone(), info["attribution"].as_str()), (Value::Null, Some("Leírás: Wikipédia (CC BY-SA)")));

    // Senki Sem: nincs megbízható találat; ezt is megjegyzi.
    let (status, body) = t.call(Method::GET, &format!("/api/artists/{senki}/info"), None).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::NOT_FOUND, Some("no_artist_info")), "{body}");
    let asked = mock.count();
    let (status, _) = t.call(Method::GET, &format!("/api/artists/{senki}/info"), None).await;
    assert_eq!((status, mock.count()), (StatusCode::NOT_FOUND, asked));

    // A már letöltött adat kikapcsolás után is megmarad.
    t.call(Method::PATCH, "/api/settings", Some(json!({ "onlineArtistInfo": false }))).await;
    assert_eq!(t.get(&format!("/api/artists/{lidia}/info")).await["musicbrainzId"], LIDIA);
    t.db.drop().await;
}
