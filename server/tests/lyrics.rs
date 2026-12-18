//! Dalszövegek: `.lrc` a szám mellett, beágyazott címke, és az LRCLIB (egy helyi utánzattal),
//! a beállítás (admin) és az online eredmény megjegyzése.

mod common;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Json;
use axum::extract::{Query, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use common::{T, TestApp, write_track};
use lofty::TextEncoding;
use lofty::config::WriteOptions;
use lofty::id3::v2::{Frame, Id3v2Tag, UnsynchronizedTextFrame};
use lofty::tag::{Accessor, TagExt};
use serde_json::{Value, json};
use vela_server::auth::Role;

/// Az LRCLIB utánzata: hány kérés jött, és mit válaszol.
#[derive(Default)]
struct Mock {
    gets: AtomicUsize,
    searches: AtomicUsize,
}

async fn mock_get(State(m): State<Arc<Mock>>, Query(q): Query<HashMap<String, String>>) -> Response {
    m.gets.fetch_add(1, Ordering::SeqCst);
    assert_eq!(q.get("artist_name").map(String::as_str), Some("Lidia Mare"));
    assert_eq!(q.get("album_name").map(String::as_str), Some("Fekete tenger"));
    assert_eq!(q.get("duration").map(String::as_str), Some("1"));
    match q.get("track_name").map(String::as_str) {
        Some("Világítótorony") => Json(json!({
            "id": 1, "trackName": "Világítótorony", "artistName": "Lidia Mare", "albumName": "Fekete tenger",
            "duration": 1.0, "instrumental": false,
            "plainLyrics": "ahogy a fény megtörik\nminden színre bomlik",
            "syncedLyrics": "[00:00.50]ahogy a fény megtörik\n[00:00.90]minden színre bomlik\n"
        }))
        .into_response(),
        Some("Hazaút") => Json(json!({
            "id": 2, "trackName": "Hazaút", "artistName": "Lidia Mare", "albumName": "Fekete tenger",
            "duration": 1.0, "instrumental": true, "plainLyrics": null, "syncedLyrics": null
        }))
        .into_response(),
        _ => (StatusCode::NOT_FOUND, Json(json!({ "code": 404, "name": "TrackNotFound", "message": "Failed to find specified track" }))).into_response(),
    }
}

async fn mock_search(State(m): State<Arc<Mock>>, Query(q): Query<HashMap<String, String>>) -> Json<Value> {
    m.searches.fetch_add(1, Ordering::SeqCst);
    match q.get("track_name").map(String::as_str) {
        // Más hosszú felvétel: a szerver nem fogadhatja el.
        Some("Mélyvíz") => Json(json!([{ "id": 3, "trackName": "Mélyvíz", "duration": 245.0, "instrumental": false, "plainLyrics": "más", "syncedLyrics": null }])),
        // Két időzített felvétel: a hosszban közelebbi kell (a másikhoz időzített szöveg csúszna).
        Some("Apály") => Json(json!([
            { "id": 4, "trackName": "Apály", "duration": 3.5, "instrumental": false, "plainLyrics": "rádió", "syncedLyrics": "[00:02.00]rádió" },
            { "id": 5, "trackName": "Apály", "duration": 1.2, "instrumental": false, "plainLyrics": "album", "syncedLyrics": "[00:00.40]album" }
        ])),
        _ => Json(json!([])),
    }
}

async fn start_mock() -> (String, Arc<Mock>) {
    let mock = Arc::new(Mock::default());
    let app = axum::Router::new().route("/api/get", get(mock_get)).route("/api/search", get(mock_search)).with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), mock)
}

/// Egy album öt számmal: .lrc a szám mellett, beágyazott szöveg, és három, amihez csak az
/// LRCLIB-en van (vagy ott sincs) szöveg.
fn library(root: &Path) {
    let dir = root.join("Lidia Mare - Fekete tenger");
    let t = |title, track| T { album: Some("Fekete tenger"), artist: Some("Lidia Mare"), title: Some(title), track: Some(track), ..T::default() };
    write_track(&dir.join("01.wav"), 44_100, 16, 1.0, t("Partvonal", 1));
    std::fs::write(dir.join("01.lrc"), "[ti:Partvonal]\n[00:00.20]Lassan süllyed a város\n[00:00.60]a hullámok alatt\n").unwrap();

    // Beágyazott (ID3v2 USLT) sima szöveg.
    let path = dir.join("02.wav");
    write_track(&path, 44_100, 16, 1.0, T::default());
    let mut tag = Id3v2Tag::new();
    tag.set_title("Só és szél".into());
    tag.set_artist("Lidia Mare".into());
    tag.set_album("Fekete tenger".into());
    tag.set_track(2);
    tag.insert(Frame::UnsynchronizedText(UnsynchronizedTextFrame::new(TextEncoding::UTF8, *b"hun", String::new(), String::from("üvegen át nézem\n\nmélytengeri fény"))));
    tag.save_to_path(&path, WriteOptions::default()).unwrap();

    write_track(&dir.join("03.wav"), 44_100, 16, 1.0, t("Világítótorony", 3));
    write_track(&dir.join("04.wav"), 44_100, 16, 1.0, t("Mélyvíz", 4));
    write_track(&dir.join("05.wav"), 44_100, 16, 1.0, t("Hazaút", 5));
    write_track(&dir.join("07.wav"), 44_100, 16, 1.0, t("Apály", 7));
    // Címke nélkül: a cím a fájlnévből jön, az előadó ismeretlen.
    write_track(&root.join("Válogatás").join("06 Hullámtörő.wav"), 44_100, 16, 1.0, T::default());
}

fn lines(v: &Value) -> Vec<(Value, &str)> {
    v["lines"].as_array().unwrap().iter().map(|l| (l["ms"].clone(), l["text"].as_str().unwrap())).collect()
}

#[tokio::test]
async fn lyrics_from_files_and_lrclib() {
    let (url, mock) = start_mock().await;
    let Some(t) = TestApp::with_options(vela_server::Options { lrclib_url: url, ..Default::default() }).await else {
        return;
    };
    let lib = tempfile::tempdir().unwrap();
    let root = lib.path().join("zene");
    library(&root);
    let (status, body) = t.call(Method::POST, "/api/folders", Some(json!({ "path": root.to_string_lossy() }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(t.wait_scan().await["status"], "done");
    let all = t.get("/api/tracks?limit=50").await;
    let id = |title: &str| all["items"].as_array().unwrap().iter().find(|x| x["title"] == title).unwrap_or_else(|| panic!("nincs: {title}"))["id"].as_i64().unwrap();
    let lyrics = |title: &str| format!("/api/tracks/{}/lyrics", id(title));

    // Alapból csak a helyi szövegek.
    assert_eq!(t.get("/api/settings").await, json!({ "onlineLyrics": false, "onlineMetadata": false, "onlineArtistInfo": false, "analysisPaused": false, "analysisNightOnly": false, "analysisDuringPlayback": false, "recommendDiscovery": 40, "recommendStrictness": 60, "recommendArtistSpacing": 70, "automixTempoMatch": true, "automixKeyMatch": true, "automixSkipAlbums": true, "connectEnabled": true }));
    let l = t.get(&lyrics("Partvonal")).await;
    assert_eq!((l["source"].as_str(), l["synced"].as_bool(), l["instrumental"].as_bool()), (Some("file"), Some(true), Some(false)));
    assert_eq!(lines(&l), [(json!(200), "Lassan süllyed a város"), (json!(600), "a hullámok alatt")]);
    let l = t.get(&lyrics("Só és szél")).await;
    assert_eq!((l["source"].as_str(), l["synced"].as_bool()), (Some("embedded"), Some(false)));
    assert_eq!(lines(&l), [(Value::Null, "üvegen át nézem"), (Value::Null, ""), (Value::Null, "mélytengeri fény")]);
    let (status, body) = t.call(Method::GET, &lyrics("Világítótorony"), None).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::NOT_FOUND, Some("no_lyrics")));
    assert_eq!(mock.gets.load(Ordering::SeqCst), 0, "kikapcsolva nem kérdezi az LRCLIB-et");

    // A beállítás csak adminnak.
    let (_, listener) = t.user("hallgato", Role::Listener).await;
    let (status, _) = t.call_as(&listener, Method::GET, "/api/settings", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = t.call_as(&listener, Method::PATCH, "/api/settings", Some(json!({ "onlineLyrics": true }))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = t.call(Method::PATCH, "/api/settings", Some(json!({ "onlineLyrics": true }))).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "onlineLyrics": true, "onlineMetadata": false, "onlineArtistInfo": false, "analysisPaused": false, "analysisNightOnly": false, "analysisDuringPlayback": false, "recommendDiscovery": 40, "recommendStrictness": 60, "recommendArtistSpacing": 70, "automixTempoMatch": true, "automixKeyMatch": true, "automixSkipAlbums": true, "connectEnabled": true })));
    let (status, body) = t.call(Method::PATCH, "/api/settings", Some(json!({}))).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "onlineLyrics": true, "onlineMetadata": false, "onlineArtistInfo": false, "analysisPaused": false, "analysisNightOnly": false, "analysisDuringPlayback": false, "recommendDiscovery": 40, "recommendStrictness": 60, "recommendArtistSpacing": 70, "automixTempoMatch": true, "automixKeyMatch": true, "automixSkipAlbums": true, "connectEnabled": true })), "a hiányzó mező marad");

    // Online: időzített szöveg, és másodszor már a megjegyzett eredmény.
    let (status, l) = t.call_as(&listener, Method::GET, &lyrics("Világítótorony"), None).await;
    assert_eq!(status, StatusCode::OK, "{l}");
    assert_eq!((l["source"].as_str(), l["synced"].as_bool()), (Some("lrclib"), Some(true)));
    assert_eq!(lines(&l), [(json!(500), "ahogy a fény megtörik"), (json!(900), "minden színre bomlik")]);
    assert_eq!(t.get(&lyrics("Világítótorony")).await, l);
    assert_eq!(mock.gets.load(Ordering::SeqCst), 1);

    // Nincs meg (a keresés találata más hosszú): 404, és a nemleges eredményt is megjegyzi.
    for _ in 0..2 {
        let (status, body) = t.call(Method::GET, &lyrics("Mélyvíz"), None).await;
        assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::NOT_FOUND, Some("no_lyrics")));
    }
    assert_eq!((mock.gets.load(Ordering::SeqCst), mock.searches.load(Ordering::SeqCst)), (2, 1));

    // Instrumentális szám.
    let l = t.get(&lyrics("Hazaút")).await;
    assert_eq!((l["source"].as_str(), l["instrumental"].as_bool(), l["lines"].as_array().map(Vec::len)), (Some("lrclib"), Some(true), Some(0)));

    // Ismeretlen előadóval nem kérdezi az LRCLIB-et (csak találgatna).
    let asked = (mock.gets.load(Ordering::SeqCst), mock.searches.load(Ordering::SeqCst));
    let (status, body) = t.call(Method::GET, &lyrics("Hullámtörő"), None).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::NOT_FOUND, Some("no_lyrics")));
    assert_eq!((mock.gets.load(Ordering::SeqCst), mock.searches.load(Ordering::SeqCst)), asked);

    let l = t.get(&lyrics("Apály")).await;
    assert_eq!(lines(&l), [(json!(400), "album")], "a hosszban legközelebbi felvétel szövege");

    // A helyi szöveg bekapcsolt online forrás mellett is előbb jön.
    assert_eq!(t.get(&lyrics("Partvonal")).await["source"], "file");

    // Kikapcsolva a megjegyzett online szöveg sem jön.
    t.call(Method::PATCH, "/api/settings", Some(json!({ "onlineLyrics": false }))).await;
    let (status, _) = t.call(Method::GET, &lyrics("Világítótorony"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = t.call(Method::GET, "/api/tracks/999999/lyrics", None).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::NOT_FOUND, Some("not_found")));
    t.drop().await;
}
