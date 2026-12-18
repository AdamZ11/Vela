//! Metaadatok: hiányos albumok, javítás (megmarad az újraszkennelés után is), visszaállítás,
//! borítófeltöltés, és az online egyeztetés egy helyi MusicBrainz- és Cover Art Archive-utánzattal.

mod common;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Json;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use common::{T, TestApp, png, write_track};
use serde_json::{Value, json};
use vela_server::auth::Role;

const RELEASE: &str = "11111111-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";
const GROUP: &str = "33333333-3333-4333-8333-333333333333";

#[derive(Default)]
struct Mock {
    requests: AtomicUsize,
}

async fn mock_search(State(m): State<Arc<Mock>>, Query(q): Query<HashMap<String, String>>) -> Response {
    m.requests.fetch_add(1, Ordering::SeqCst);
    assert_eq!(q.get("fmt").map(String::as_str), Some("json"));
    match q.get("query").map(String::as_str) {
        Some(r#"release:"Fekete tenger" AND artist:"Lidia Mare""#) => Json(json!({ "count": 2, "releases": [
            { "id": OTHER, "score": 100, "title": "Fekete tenger", "date": "2022", "track-count": 12,
              "artist-credit": [{ "name": "Lidia Mare" }], "media": [{ "format": "Digital Media", "track-count": 12 }] },
            { "id": RELEASE, "score": 95, "title": "Fekete tenger", "date": "2021-03-05", "country": "HU", "track-count": 2,
              "artist-credit": [{ "name": "Lidia Mare" }],
              "label-info": [{ "catalog-number": "MT-021", "label": { "name": "Mélytenger Records" } }],
              "media": [{ "format": "CD", "track-count": 2 }] }
        ]}))
        .into_response(),
        // Ismeretlen előadónál csak a címre keres.
        Some(r#"release:"Válogatás""#) => Json(json!({ "count": 0, "releases": [] })).into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn mock_release(State(m): State<Arc<Mock>>, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    m.requests.fetch_add(1, Ordering::SeqCst);
    assert!(q.get("inc").is_some_and(|i| i.contains("recordings")), "{q:?}");
    if id != RELEASE {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "Not Found" }))).into_response();
    }
    Json(json!({
        "id": RELEASE, "title": "Fekete tenger", "date": "2021-03-05",
        "artist-credit": [{ "name": "Lidia Mare", "joinphrase": "" }],
        "label-info": [{ "catalog-number": "MT-021", "label": { "name": "Mélytenger Records" } }],
        "genres": [{ "name": "jazz", "count": 4 }, { "name": "ambient", "count": 2 }],
        "release-group": { "id": GROUP, "first-release-date": "2021-03-05", "genres": [] },
        "media": [{ "position": 1, "format": "CD", "tracks": [
            { "position": 1, "title": "Partvonal", "length": 298000, "artist-credit": [{ "name": "Lidia Mare" }] },
            { "position": 2, "title": "Só és szél", "length": 241000, "artist-credit": [{ "name": "Lidia Mare" }] }
        ]}]
    }))
    .into_response()
}

/// Cover Art Archive: a kiadásnak nincs borítója, a kiadáscsoportnak van.
async fn mock_cover(UrlPath((kind, id, size)): UrlPath<(String, String, String)>) -> Response {
    match (kind.as_str(), id.as_str(), size.as_str()) {
        ("release-group", GROUP, "front-1200") => ([(header::CONTENT_TYPE, "image/png")], png(600, 600)).into_response(),
        ("release-group", GROUP, "front-500") => ([(header::CONTENT_TYPE, "image/png")], png(500, 500)).into_response(),
        ("release-group", GROUP, "front-250") => ([(header::CONTENT_TYPE, "image/png")], png(250, 250)).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn start_mock() -> (String, Arc<Mock>) {
    let mock = Arc::new(Mock::default());
    let app = axum::Router::new()
        .route("/ws/2/release/", get(mock_search))
        .route("/ws/2/release/{id}", get(mock_release))
        .route("/{kind}/{id}/{size}", get(mock_cover))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), mock)
}

/// Egy album évszám, műfaj és borító nélkül, és egy címkézetlen szám (ismeretlen előadó, az
/// album címe a mappáé).
fn library(root: &Path) {
    let dir = root.join("Lidia Mare - Fekete tenger");
    let t = |title, track| T { album: Some("Fekete tenger"), artist: Some("Lidia Mare"), title: Some(title), track: Some(track), ..T::default() };
    write_track(&dir.join("01.wav"), 44_100, 16, 1.0, t("Partvonal", 1));
    write_track(&dir.join("02.wav"), 44_100, 16, 1.0, t("So es szel", 2));
    write_track(&root.join("Válogatás").join("06 Hullámtörő.wav"), 44_100, 16, 1.0, T::default());
}

fn titles(page: &Value) -> Vec<&str> {
    page["items"].as_array().unwrap().iter().map(|a| a["title"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn metadata_edits_survive_rescans() {
    let (url, mock) = start_mock().await;
    let opts = vela_server::Options { musicbrainz_url: url.clone(), coverart_url: url, ..Default::default() };
    let Some(t) = TestApp::with_options(opts).await else {
        return;
    };
    let lib = tempfile::tempdir().unwrap();
    let root = lib.path().join("zene");
    library(&root);
    let (status, body) = t.call(Method::POST, "/api/folders", Some(json!({ "path": root.to_string_lossy() }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(t.wait_scan().await["status"], "done");

    // A hiányos albumok listája (alapból).
    let page = t.get("/api/metadata/albums").await;
    assert_eq!((page["total"].as_i64(), page["all"].as_i64(), page["incomplete"].as_i64(), page["edited"].as_i64()), (Some(2), Some(2), Some(2), Some(0)));
    assert_eq!(titles(&page), ["Válogatás", "Fekete tenger"], "{page}");
    assert_eq!(page["items"][0]["missing"], json!(["cover", "artist", "year", "genre"]));
    assert_eq!(page["items"][1]["missing"], json!(["cover", "year", "genre"]));
    let album = page["items"][1]["id"].as_i64().unwrap();
    let single = page["items"][0]["id"].as_i64().unwrap();
    assert_eq!(titles(&t.get("/api/metadata/albums?q=tenger&filter=all").await), ["Fekete tenger"]);
    let (_, listener) = t.user("hallgato", Role::Listener).await;
    let (status, _) = t.call_as(&listener, Method::GET, "/api/metadata/albums", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let detail = t.get(&format!("/api/metadata/albums/{album}")).await;
    assert_eq!((detail["title"].as_str(), detail["artist"].as_str(), detail["year"].as_i64()), (Some("Fekete tenger"), Some("Lidia Mare"), None));
    assert_eq!((detail["fileCount"].as_i64(), detail["versionCount"].as_i64(), detail["editedFields"].clone()), (Some(2), Some(1), json!([])));
    assert_eq!(detail["releaseType"], "single", "két rövid szám: kislemez");
    let tracks: Vec<(&str, &str)> = detail["tracks"].as_array().unwrap().iter().map(|t| (t["title"].as_str().unwrap(), t["format"].as_str().unwrap())).collect();
    assert_eq!(tracks, [("Partvonal", "WAV 16/44,1"), ("So es szel", "WAV 16/44,1")]);
    let second = detail["tracks"][1]["id"].as_i64().unwrap();

    // Kikapcsolva nem kérdezi a MusicBrainzt.
    let (status, body) = t.call(Method::GET, &format!("/api/metadata/albums/{album}/matches"), None).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::CONFLICT, Some("online_disabled")));
    assert_eq!(mock.requests.load(Ordering::SeqCst), 0);
    let (status, body) = t.call(Method::PATCH, "/api/settings", Some(json!({ "onlineMetadata": true }))).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "onlineLyrics": false, "onlineMetadata": true, "onlineArtistInfo": false, "analysisPaused": false, "analysisNightOnly": false, "analysisDuringPlayback": false, "recommendDiscovery": 40, "recommendStrictness": 60, "recommendArtistSpacing": 70, "automixTempoMatch": true, "automixKeyMatch": true, "automixSkipAlbums": true, "connectEnabled": true })));

    // Találatok: elöl az, amelyikben ugyanannyi szám van.
    let found = t.get(&format!("/api/metadata/albums/{album}/matches")).await;
    let ids: Vec<&str> = found.as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(ids, [RELEASE, OTHER]);
    // Ugyanaz a keresés másodszor a gyorsítótárból jön, a MusicBrainzhez nem megy ki.
    let asked = mock.requests.load(Ordering::SeqCst);
    assert_eq!(t.get(&format!("/api/metadata/albums/{album}/matches")).await, found);
    assert_eq!(mock.requests.load(Ordering::SeqCst), asked);
    assert_eq!(found[0]["label"], "Mélytenger Records");
    assert_eq!((found[0]["year"].as_i64(), found[0]["format"].as_str(), found[0]["trackCount"].as_i64()), (Some(2021), Some("CD"), Some(2)));
    assert_eq!(t.get(&format!("/api/metadata/albums/{single}/matches")).await, json!([]));
    assert_eq!(t.get(&format!("/api/metadata/albums/{album}/matches?title=V%C3%A1logat%C3%A1s&artist=")).await, json!([]), "üres előadóval csak a címre");
    let (status, body) = t.call(Method::GET, &format!("/api/metadata/albums/{album}/matches?title=Hiba"), None).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_GATEWAY, Some("metadata_unavailable")));

    let release = t.get(&format!("/api/metadata/releases/{RELEASE}")).await;
    assert_eq!((release["genre"].as_str(), release["releaseGroupId"].as_str()), (Some("Jazz, Ambient"), Some(GROUP)));
    assert_eq!(release["tracks"][1]["title"], "Só és szél");
    let (status, _) = t.call(Method::GET, &format!("/api/metadata/releases/{OTHER}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = t.call(Method::GET, "/api/metadata/releases/nem-azonosito", None).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_mbid")));
    let (status, headers, bytes) = t.raw(Method::GET, &format!("/api/metadata/releases/{RELEASE}/cover?group={GROUP}"), None, &[("authorization", &format!("Bearer {}", t.token))]).await;
    assert_eq!((status, headers[header::CONTENT_TYPE].to_str().unwrap()), (StatusCode::OK, "image/png"));
    assert!(bytes.starts_with(b"\x89PNG"));
    let (status, _, bytes) = t.raw(Method::GET, &format!("/api/metadata/releases/{RELEASE}/cover?group={GROUP}&size=thumb"), None, &[("authorization", &format!("Bearer {}", t.token))]).await;
    assert_eq!((status, bytes == png(250, 250)), (StatusCode::OK, true));
    let (status, headers, _) = t.raw(Method::GET, &format!("/api/metadata/releases/{RELEASE}/cover"), None, &[("authorization", &format!("Bearer {}", t.token))]).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a kiadásnak magának nincs borítója");
    assert_eq!(headers[header::CACHE_CONTROL], "private, max-age=3600");

    // Mentés: év, műfaj, kiadó, borító a kiadáscsoporttól, és egy szám címe.
    let save = json!({
        "title": "Fekete tenger", "artist": "Lidia Mare", "year": 2021, "genre": "Jazz, Ambient", "label": " Mélytenger Records ",
        "catalogNumber": "MT-021", "musicbrainzReleaseId": RELEASE, "releaseType": "live",
        "coverMusicbrainz": { "releaseId": RELEASE, "releaseGroupId": GROUP },
        "tracks": [{ "id": second, "title": "Só és szél", "artist": "" }]
    });
    let (status, saved) = t.call(Method::PUT, &format!("/api/metadata/albums/{album}"), Some(save.clone())).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["editedFields"], json!(["year", "genre", "label", "catalogNumber", "musicbrainzReleaseId", "releaseType", "cover"]));
    let (status, body) = t.call(Method::PUT, &format!("/api/metadata/albums/{album}"), Some(json!({ "title": "Fekete tenger", "artist": "Lidia Mare", "releaseType": "kislemez" }))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_metadata")));
    assert_eq!((saved["label"].as_str(), saved["missing"].clone()), (Some("Mélytenger Records"), json!([])));
    assert_eq!((saved["coverSource"].as_str(), saved["coverWidth"].as_i64(), saved["coverFile"].clone()), (Some("musicbrainz"), Some(600), Value::Null));
    assert_eq!((saved["tracks"][1]["title"].as_str(), saved["tracks"][1]["edited"].as_bool(), saved["tracks"][0]["edited"].as_bool()), (Some("Só és szél"), Some(true), Some(false)));

    // A hallgatók is a javított adatokat látják, a keresés is ezekkel megy.
    let a = t.get(&format!("/api/albums/{album}")).await;
    assert_eq!((a["album"]["year"].as_i64(), a["album"]["genre"].as_str()), (Some(2021), Some("Jazz, Ambient")));
    assert_eq!(a["album"]["cover"], saved["cover"]);
    assert_eq!(a["album"]["releaseType"], "live");
    let live = t.get("/api/albums?release=live").await;
    assert_eq!((live["total"].as_i64(), live["items"][0]["id"].as_i64()), (Some(1), Some(album)));
    assert_eq!(t.get("/api/albums?release=album").await["total"], 0);
    let found = t.get("/api/tracks?q=so%20es%20szel").await;
    assert_eq!(found["items"][0]["title"], "Só és szél");

    // Újraszkennelés (teljes újraolvasás): a javítás megmarad.
    let (status, _) = t.call(Method::POST, "/api/scan", Some(json!({ "force": true }))).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(t.wait_scan().await["status"], "done");
    let again = t.get(&format!("/api/metadata/albums/{album}")).await;
    for field in ["year", "genre", "label", "catalogNumber", "releaseType", "cover", "coverSource", "editedFields"] {
        assert_eq!(again[field], saved[field], "{field}");
    }
    assert_eq!(again["tracks"][1]["title"], "Só és szél");

    // Változatlan mentés nem hoz új javítást; az előadó javítása a régit eltünteti.
    let (status, same) = t.call(Method::PUT, &format!("/api/metadata/albums/{album}"), Some(json!({ "title": "Fekete tenger", "artist": "Lidia Mare", "year": 2021, "genre": "Jazz, Ambient", "label": "Mélytenger Records", "catalogNumber": "MT-021", "musicbrainzReleaseId": RELEASE }))).await;
    assert_eq!((status, same["editedFields"].clone()), (StatusCode::OK, saved["editedFields"].clone()));
    let (status, body) = t.call(Method::PUT, &format!("/api/metadata/albums/{single}"), Some(json!({ "title": "Válogatás", "artist": "Kovács Trió" }))).await;
    assert_eq!((status, body["editedFields"].clone(), body["missing"].clone()), (StatusCode::OK, json!(["artist"]), json!(["cover", "year", "genre"])));
    let artists = t.get("/api/artists?limit=50").await;
    let names: Vec<&str> = artists["items"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"Kovács Trió") && !names.contains(&"Ismeretlen előadó"), "{names:?}");

    // Feltöltött borító.
    let (status, body) = t.upload("/api/metadata/covers", b"nem kep".to_vec(), "image/jpeg").await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_image")));
    let (status, up) = t.upload("/api/metadata/covers", png(320, 320), "image/png").await;
    assert_eq!((status, up["width"].as_i64()), (StatusCode::OK, Some(320)), "{up}");
    let (status, body) = t.call(Method::PUT, &format!("/api/metadata/albums/{single}"), Some(json!({ "title": "Válogatás", "artist": "Kovács Trió", "coverUpload": up["id"] }))).await;
    assert_eq!((status, body["coverSource"].as_str(), body["cover"].clone()), (StatusCode::OK, Some("upload"), up["id"].clone()));

    // Hibás adatok.
    let bad = [
        json!({ "title": " ", "artist": "Lidia Mare" }),
        json!({ "title": "Fekete tenger", "artist": "Lidia Mare", "year": 3000 }),
        json!({ "title": "Fekete tenger", "artist": "Lidia Mare", "musicbrainzReleaseId": "nem-azonosito" }),
        json!({ "title": "Fekete tenger", "artist": "Lidia Mare", "coverUpload": "00000000000000000000000000000000" }),
        json!({ "title": "Fekete tenger", "artist": "Lidia Mare", "tracks": [{ "id": body["tracks"][0]["id"], "title": "Idegen" }] }),
    ];
    for b in bad {
        let (status, err) = t.call(Method::PUT, &format!("/api/metadata/albums/{album}"), Some(b.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{b} → {err}");
    }
    let (status, _) = t.call(Method::PUT, "/api/metadata/albums/999999", Some(json!({ "title": "x", "artist": "y" }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A javított albumok, a legutóbb javított elöl.
    let page = t.get("/api/metadata/albums?filter=edited").await;
    assert_eq!((titles(&page), page["edited"].as_i64(), page["incomplete"].as_i64()), (vec!["Válogatás", "Fekete tenger"], Some(2), Some(1)));

    // Visszaállítás: a fájlok szerint, a mappa azonnali újraolvasásával.
    let (status, body) = t.call(Method::DELETE, &format!("/api/metadata/albums/{album}"), None).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "albumId": album, "scanStarted": false })));
    let reset = t.get(&format!("/api/metadata/albums/{album}")).await;
    assert_eq!((reset["year"].clone(), reset["genre"].clone(), reset["cover"].clone(), reset["editedFields"].clone()), (Value::Null, Value::Null, Value::Null, json!([])));
    assert_eq!((reset["tracks"][1]["title"].as_str(), reset["tracks"][1]["edited"].as_bool()), (Some("So es szel"), Some(false)));
    let page = t.get("/api/metadata/albums?filter=edited").await;
    assert_eq!(titles(&page), ["Válogatás"]);
    t.drop().await;
}
