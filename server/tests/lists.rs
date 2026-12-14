//! A hallgatói funkciók: számlista és szűrők, előadók betűi, kedvencek, lejátszási listák,
//! előzmények és kezdőlap, mappaböngészés, a stream formátumai.

mod common;

use std::path::Path;

use axum::http::{Method, StatusCode};
use common::{T, TestApp, png, write_track};
use serde_json::{Value, json};
use vela_server::auth::Role;

/// A teszt zenetára (a mappanevek ékezet nélküliek, hogy a sorrend ne függjön a rendezéstől):
/// - Lidia Mare – Lebegés: 3 szám, borítóval
/// - Orbital/Mely viz és Orbital/Mely viz (24-96): ugyanaz az album két minőségben
/// - Ágnes Kórus – Ének, 123 Band – Szám: 1-1 szám (a betűkhöz)
/// - egy laza fájl közvetlenül a figyelt mappában
fn library(root: &Path) {
    let lm = |title, track| T { album: Some("Lebegés"), artist: Some("Lidia Mare"), title: Some(title), track: Some(track), year: Some("2021"), ..T::default() };
    write_track(&root.join("Lidia Mare - Lebeges/01.wav"), 44_100, 16, 1.0, T { cover: Some(png(300, 300)), ..lm("Hajnal", 1) });
    write_track(&root.join("Lidia Mare - Lebeges/02.wav"), 44_100, 16, 1.0, lm("Dél", 2));
    write_track(&root.join("Lidia Mare - Lebeges/03.wav"), 44_100, 16, 1.0, lm("Este", 3));
    let mv = |title, track| T { album: Some("Mély víz"), artist: Some("Orbitál"), title: Some(title), track: Some(track), year: Some("2019"), ..T::default() };
    write_track(&root.join("Orbital/Mely viz/01.wav"), 44_100, 16, 1.0, mv("Mélység", 1));
    write_track(&root.join("Orbital/Mely viz/02.wav"), 44_100, 16, 1.0, mv("Felszín", 2));
    write_track(&root.join("Orbital/Mely viz (24-96)/01.wav"), 96_000, 24, 1.0, mv("Mélység", 1));
    write_track(&root.join("Orbital/Mely viz (24-96)/02.wav"), 96_000, 24, 1.0, mv("Felszín", 2));
    write_track(&root.join("Agnes - Enek/01.wav"), 44_100, 16, 1.0, T { album: Some("Ének"), artist: Some("Ágnes Kórus"), title: Some("Első"), track: Some(1), ..T::default() });
    write_track(&root.join("123 Band - Szam/01.wav"), 44_100, 16, 1.0, T { album: Some("Szám"), artist: Some("123 Band"), title: Some("Egy"), track: Some(1), ..T::default() });
    write_track(&root.join("laza.wav"), 44_100, 16, 1.0, T { album: Some("Kislemez"), artist: Some("Lidia Mare"), title: Some("Laza"), ..T::default() });
}

async fn setup() -> Option<(TestApp, tempfile::TempDir, String)> {
    let t = TestApp::new().await?;
    let lib = tempfile::tempdir().unwrap();
    let root = lib.path().join("zene");
    library(&root);
    let (status, body) = t.call(Method::POST, "/api/folders", Some(json!({ "path": root.to_string_lossy() }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let last = t.wait_scan().await;
    assert_eq!(last["status"], "done", "{last}");
    let root = body["path"].as_str().unwrap().to_owned();
    Some((t, lib, root))
}

fn titles(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().map(|t| t["title"].as_str().or_else(|| t["track"]["title"].as_str()).unwrap()).collect()
}

fn album<'a>(page: &'a Value, title: &str, quality: &str) -> &'a Value {
    page["items"].as_array().unwrap().iter().find(|a| a["title"] == title && a["quality"] == quality).unwrap_or_else(|| panic!("nincs: {title} ({quality})"))
}

/// Út a lekérdezésbe (minden nem betű/szám kódolva).
fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn code(body: &Value) -> Option<&str> {
    body["error"]["code"].as_str()
}

#[tokio::test]
async fn tracks_letters_and_favorites() {
    let Some((t, _lib, _)) = setup().await else { return };
    let albums = t.get("/api/albums?limit=50").await;
    let cd = album(&albums, "Mély víz", "cd")["id"].as_i64().unwrap();
    let hires = album(&albums, "Mély víz", "hires")["id"].as_i64().unwrap();

    // Kedvenc a CD-s albumra; összevonás után a hi-res albumon marad meg.
    let (status, _) = t.call(Method::PUT, &format!("/api/favorites/albums/{cd}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, merged) = t.call(Method::POST, &format!("/api/albums/{hires}/merge"), Some(json!({ "albumIds": [cd] }))).await;
    assert_eq!(status, StatusCode::OK, "{merged}");
    assert_eq!(t.get("/api/favorites").await["albums"], json!([hires]));

    // Minden szám, albumonként csak a legjobb verzióból.
    let all = t.get("/api/tracks?limit=50").await;
    assert_eq!(all["total"], 8, "{all}");
    let orbital: Vec<&Value> = all["items"].as_array().unwrap().iter().filter(|t| t["albumTitle"] == "Mély víz").collect();
    assert_eq!(orbital.len(), 2);
    assert!(orbital.iter().all(|t| t["quality"] == "hires"));
    assert_eq!(titles(&t.get("/api/tracks?sort=title&limit=3").await["items"]), ["Dél", "Egy", "Első"]);
    let search = t.get("/api/tracks?q=melyseg").await;
    assert_eq!((search["total"].as_i64(), search["items"][0]["format"].as_str()), (Some(1), Some("WAV 24/96")));
    assert_eq!(t.get("/api/tracks?quality=hires").await["total"], 2);
    let lidia = t.get("/api/artists?q=lidia").await["items"][0]["id"].as_i64().unwrap();
    let lm = t.get(&format!("/api/tracks?artistId={lidia}&sort=title")).await;
    assert_eq!(titles(&lm["items"]), ["Dél", "Este", "Hajnal", "Laza"]);
    let page2 = t.get("/api/tracks?sort=title&limit=2&offset=2").await;
    assert_eq!((page2["total"].as_i64(), titles(&page2["items"])), (Some(8), vec!["Első", "Este"]));

    // Betűk: a helyek a név szerinti listához illenek.
    let letters = t.get("/api/artists/letters").await;
    let got: Vec<(String, i64, i64)> = letters
        .as_array()
        .unwrap()
        .iter()
        .map(|l| (l["letter"].as_str().unwrap().to_owned(), l["count"].as_i64().unwrap(), l["offset"].as_i64().unwrap()))
        .collect();
    assert_eq!(got, [("#".into(), 1, 0), ("A".into(), 1, 1), ("L".into(), 1, 2), ("O".into(), 1, 3)]);
    let names = t.get("/api/artists").await;
    assert_eq!(names["items"][2]["name"], "Lidia Mare");

    // Kedvenc számok.
    let ids: Vec<i64> = lm["items"].as_array().unwrap().iter().map(|t| t["id"].as_i64().unwrap()).collect();
    for id in [ids[2], ids[0], ids[0]] {
        let (status, _) = t.call(Method::PUT, &format!("/api/favorites/tracks/{id}"), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let (status, body) = t.call(Method::PUT, "/api/favorites/tracks/999999", None).await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, Some("not_found")));
    let fav = t.get("/api/favorites/tracks").await;
    assert_eq!(fav["total"], 2);
    assert_eq!(titles(&fav["items"]).len(), 2);
    assert_eq!(t.get("/api/favorites/albums").await["items"][0]["id"], hires);
    let (status, _) = t.call(Method::DELETE, &format!("/api/favorites/tracks/{}", ids[2]), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(t.get("/api/favorites").await["tracks"], json!([ids[0]]));

    // Más felhasználónak saját kedvencei vannak.
    let (_, other) = t.user("bela", Role::Listener).await;
    let (_, theirs) = t.call_as(&other, Method::GET, "/api/favorites", None).await;
    assert_eq!(theirs, json!({ "tracks": [], "albums": [] }));
    t.drop().await;
}

#[tokio::test]
async fn playlists() {
    let Some((t, _lib, _)) = setup().await else { return };
    let tracks = t.get("/api/tracks?sort=title&limit=50").await;
    let id = |title: &str| tracks["items"].as_array().unwrap().iter().find(|t| t["title"] == title).unwrap()["id"].as_i64().unwrap();
    let (hajnal, del, este, egy) = (id("Hajnal"), id("Dél"), id("Este"), id("Egy"));

    let (status, list) = t.call(Method::POST, "/api/playlists", Some(json!({ "name": "  Esti   válogatás ", "trackIds": [hajnal, del] }))).await;
    assert_eq!(status, StatusCode::CREATED, "{list}");
    assert_eq!((list["name"].as_str(), list["trackCount"].as_i64(), list["durationMs"].as_i64()), (Some("Esti válogatás"), Some(2), Some(2000)));
    assert_eq!(list["covers"].as_array().unwrap().len(), 1);
    let pid = list["id"].as_i64().unwrap();
    let (status, body) = t.call(Method::POST, "/api/playlists", Some(json!({ "name": "ESTI VALOGATAS" }))).await;
    assert_eq!((status, code(&body)), (StatusCode::CONFLICT, Some("name_taken")));
    let (status, body) = t.call(Method::POST, "/api/playlists", Some(json!({ "name": "   " }))).await;
    assert_eq!((status, code(&body)), (StatusCode::BAD_REQUEST, Some("invalid_name")));
    let (status, _) = t.call(Method::POST, "/api/playlists", Some(json!({ "name": "Hibás", "trackIds": [999999] }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(t.get("/api/playlists").await.as_array().unwrap().len(), 1, "a hibás lista nem jött létre");

    // Beszúrás az elejére, ugyanaz a szám többször is lehet.
    let (status, s) = t.call(Method::POST, &format!("/api/playlists/{pid}/items"), Some(json!({ "trackIds": [este, hajnal], "position": 0 }))).await;
    assert_eq!((status, s["trackCount"].as_i64()), (StatusCode::OK, Some(4)), "{s}");
    let (status, _) = t.call(Method::POST, &format!("/api/playlists/{pid}/items"), Some(json!({ "trackIds": [egy] }))).await;
    assert_eq!(status, StatusCode::OK);
    let detail = t.get(&format!("/api/playlists/{pid}")).await;
    assert_eq!(titles(&detail["items"]), ["Este", "Hajnal", "Hajnal", "Dél", "Egy"]);
    let item = |d: &Value, i: usize| d["items"][i]["itemId"].as_i64().unwrap();

    // Áthelyezés: az utolsót a második helyre, aztán az elsőt a végére.
    let (status, _) = t.call(Method::POST, &format!("/api/playlists/{pid}/items/{}/move", item(&detail, 4)), Some(json!({ "position": 1 }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = t.call(Method::POST, &format!("/api/playlists/{pid}/items/{}/move", item(&detail, 0)), Some(json!({ "position": 99 }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let detail = t.get(&format!("/api/playlists/{pid}")).await;
    assert_eq!(titles(&detail["items"]), ["Egy", "Hajnal", "Hajnal", "Dél", "Este"]);

    // Eltávolítás (csak az egyik „Hajnal”).
    let (status, _) = t.call(Method::DELETE, &format!("/api/playlists/{pid}/items/{}", item(&detail, 1)), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = t.call(Method::DELETE, &format!("/api/playlists/{pid}/items/{}", item(&detail, 1)), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(titles(&t.get(&format!("/api/playlists/{pid}")).await["items"]), ["Egy", "Hajnal", "Dél", "Este"]);

    // Rajta van-e egy szám (a „Hozzáadás listához” laphoz).
    let (_, second) = t.call(Method::POST, "/api/playlists", Some(json!({ "name": "Reggeli" }))).await;
    let lists = t.get(&format!("/api/playlists?containsTrack={egy}")).await;
    let contains: Vec<(&str, bool)> = lists.as_array().unwrap().iter().map(|l| (l["name"].as_str().unwrap(), l["containsTrack"].as_bool().unwrap())).collect();
    assert_eq!(contains, [("Esti válogatás", true), ("Reggeli", false)]);
    assert!(t.get("/api/playlists").await[0]["containsTrack"].is_null());

    // Átnevezés, leírás; ütköző név.
    let (status, s) = t.call(Method::PATCH, &format!("/api/playlists/{pid}"), Some(json!({ "name": "Éjjeli", "description": "Halkan." }))).await;
    assert_eq!((status, s["name"].as_str(), s["description"].as_str()), (StatusCode::OK, Some("Éjjeli"), Some("Halkan.")));
    let (status, s) = t.call(Method::PATCH, &format!("/api/playlists/{pid}"), Some(json!({ "description": "" }))).await;
    assert_eq!((status, s["name"].as_str(), s["description"].is_null()), (StatusCode::OK, Some("Éjjeli"), true));
    let (status, body) = t.call(Method::PATCH, &format!("/api/playlists/{pid}"), Some(json!({ "name": "reggeli" }))).await;
    assert_eq!((status, code(&body)), (StatusCode::CONFLICT, Some("name_taken")));

    // Más felhasználó nem látja és nem módosíthatja; ő is adhat ilyen nevet.
    let (_, other) = t.user("cili", Role::Listener).await;
    for (method, uri) in [(Method::GET, format!("/api/playlists/{pid}")), (Method::DELETE, format!("/api/playlists/{pid}"))] {
        let (status, _) = t.call_as(&other, method, &uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _) = t.call_as(&other, Method::POST, &format!("/api/playlists/{pid}/items"), Some(json!({ "trackIds": [egy] }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = t.call_as(&other, Method::POST, "/api/playlists", Some(json!({ "name": "Éjjeli" }))).await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = t.call(Method::DELETE, &format!("/api/playlists/{}", second["id"]), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(t.get("/api/playlists").await.as_array().unwrap().len(), 1);
    t.drop().await;
}

#[tokio::test]
async fn history_and_home() {
    let Some((t, _lib, _)) = setup().await else { return };
    let home = t.get("/api/home").await;
    assert!(home["continueListening"].is_null());
    assert_eq!(home["recentlyAdded"].as_array().unwrap().len(), 6);
    assert_eq!(home["recentlyPlayed"], json!([]));

    let all = t.get("/api/tracks?limit=50").await;
    let id = |title: &str| all["items"].as_array().unwrap().iter().find(|t| t["title"] == title).unwrap()["id"].as_i64().unwrap();
    let egy = id("Egy");
    for (track, ms) in [(egy, 900), (id("Hajnal"), 1000), (id("Dél"), 950)] {
        let (status, body) = t.call(Method::POST, "/api/plays", Some(json!({ "trackId": track, "playedMs": ms }))).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }
    let (status, _) = t.call(Method::POST, "/api/plays", Some(json!({ "trackId": 999999 }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let history = t.get("/api/history").await;
    assert_eq!(titles(&history), ["Dél", "Hajnal", "Egy"]);
    assert_eq!((history[0]["deviceName"].as_str(), history[0]["playedMs"].as_i64()), (Some("teszt"), Some(950)));

    let home = t.get("/api/home").await;
    let c = &home["continueListening"];
    assert_eq!((c["track"]["title"].as_str(), c["position"].as_u64(), c["nextTrackId"].as_i64()), (Some("Dél"), Some(2), Some(id("Este"))));
    assert_eq!(c["album"]["title"], "Lebegés");
    let played: Vec<&str> = home["recentlyPlayed"].as_array().unwrap().iter().map(|a| a["title"].as_str().unwrap()).collect();
    assert_eq!(played, ["Lebegés", "Szám"]);

    // Az utolsó szám után nincs következő.
    t.call(Method::POST, "/api/plays", Some(json!({ "trackId": id("Este") }))).await;
    let c = t.get("/api/home").await["continueListening"].clone();
    assert_eq!((c["position"].as_u64(), c["nextTrackId"].is_null()), (Some(3), true));

    // Más felhasználó előzményei üresek.
    let (_, other) = t.user("dani", Role::Listener).await;
    let (_, h) = t.call_as(&other, Method::GET, "/api/history", None).await;
    assert_eq!(h, json!([]));

    // Az előadó Top 5-je: minden felhasználó lejátszásai, egyenlőségnél a kedvencek számítanak;
    // amit senki nem hallgatott és nem kedvel, nem kerül bele.
    t.call(Method::POST, "/api/plays", Some(json!({ "trackId": id("Dél") }))).await;
    let (status, _) = t.call_as(&other, Method::PUT, &format!("/api/favorites/tracks/{}", id("Hajnal")), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let artist = all["items"].as_array().unwrap().iter().find(|t| t["title"] == "Dél").unwrap()["artistId"].as_i64().unwrap();
    let top = t.get(&format!("/api/artists/{artist}/top")).await;
    let names: Vec<&str> = top.as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap()).collect();
    assert_eq!(&names[..3], ["Dél", "Hajnal", "Este"], "{names:?}");
    assert!(names.len() <= 5);
    let one = t.get(&format!("/api/artists/{artist}/top?limit=1")).await;
    assert_eq!(one.as_array().unwrap().len(), 1);
    t.drop().await;
}

#[tokio::test]
async fn browse_folders() {
    let Some((t, _lib, root)) = setup().await else { return };
    let sep = if root.contains('\\') { '\\' } else { '/' };
    let sub = |rel: &str| format!("{root}{sep}{}", rel.replace('/', &sep.to_string()));

    let top = t.get("/api/browse").await;
    assert!(top["path"].is_null());
    assert_eq!(top["folders"].as_array().unwrap().len(), 1);
    assert_eq!((top["folders"][0]["path"].as_str(), top["folders"][0]["trackCount"].as_i64()), (Some(root.as_str()), Some(10)));
    assert_eq!(top["folders"][0]["quality"], "hires");

    let r = t.get(&format!("/api/browse?path={}", enc(&root))).await;
    let names: Vec<&str> = r["folders"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["123 Band - Szam", "Agnes - Enek", "Lidia Mare - Lebeges", "Orbital"]);
    assert_eq!(titles(&r["tracks"]), ["Laza"]);
    assert!(r["parent"].is_null());
    let orbital = &r["folders"][3];
    assert_eq!((orbital["trackCount"].as_i64(), orbital["format"].as_str(), orbital["quality"].as_str()), (Some(4), Some("WAV 24/96"), Some("hires")));
    assert_eq!(orbital["path"].as_str(), Some(sub("Orbital").as_str()));
    assert!(r["folders"][2]["cover"].is_string(), "a Lidia Mare mappának van borítója");

    let o = t.get(&format!("/api/browse?path={}", enc(&sub("Orbital")))).await;
    assert_eq!(o["parent"].as_str(), Some(root.as_str()));
    let crumbs: Vec<&str> = o["breadcrumbs"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(crumbs, [root.as_str(), "Orbital"]);
    assert_eq!(o["folders"].as_array().unwrap().len(), 2);
    assert_eq!(o["tracks"], json!([]));
    let leaf = t.get(&format!("/api/browse?path={}", enc(&sub("Orbital/Mely viz (24-96)")))).await;
    assert_eq!(titles(&leaf["tracks"]), ["Mélység", "Felszín"]);

    // Egy mappa összes száma (lejátszáshoz), út szerint (a pontos sorrend a rendezéstől függ).
    let all = t.get(&format!("/api/browse/tracks?path={}", enc(&sub("Orbital")))).await;
    let mut formats: Vec<&str> = all.as_array().unwrap().iter().map(|t| t["format"].as_str().unwrap()).collect();
    assert_eq!(&formats[..2], [formats[0], formats[0]], "egy mappa számai egymás után");
    formats.sort_unstable();
    assert_eq!(formats, ["WAV 16/44,1", "WAV 16/44,1", "WAV 24/96", "WAV 24/96"]);

    // A zenetáron kívülre nem lát.
    for bad in [sub("Nincs ilyen"), sub("../.."), format!("{root}x"), "/etc".into()] {
        let (status, _) = t.call(Method::GET, &format!("/api/browse?path={}", enc(&bad)), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{bad}");
    }
    let (status, _) = t.call(Method::GET, &format!("/api/browse/tracks?path={}", enc(&sub("../.."))), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    t.drop().await;
}

#[tokio::test]
async fn stream_formats_without_ffmpeg() {
    let Some((t, _lib, _)) = setup().await else { return };
    let id = t.get("/api/tracks?q=hajnal").await["items"][0]["id"].as_i64().unwrap();
    let auth = format!("Bearer {}", t.token);
    let h = [("authorization", auth.as_str())];
    let (status, headers, bytes) = t.raw(Method::GET, &format!("/api/tracks/{id}/stream?format=original"), None, &h).await;
    assert_eq!(status, StatusCode::OK);
    assert!(bytes.starts_with(b"RIFF") || bytes.starts_with(b"ID3"));
    assert!(headers.get("x-vela-format").is_none());
    let (status, _, body) = t.json(Method::GET, &format!("/api/tracks/{id}/stream?format=mp3"), None, &h).await;
    assert_eq!((status, code(&body)), (StatusCode::BAD_REQUEST, Some("unknown_format")));
    let (status, _, body) = t.json(Method::GET, &format!("/api/tracks/{id}/stream?format=flac"), None, &h).await;
    assert_eq!((status, code(&body)), (StatusCode::SERVICE_UNAVAILABLE, Some("transcoding_unavailable")));
    let (_, health) = t.call_as("", Method::GET, "/api/health", None).await;
    assert_eq!(health["transcoding"], json!([]));
    t.drop().await;
}

/// Valódi átkódolás, ha van ffmpeg (`VELA_TEST_FFMPEG`, vagy a `PATH`-ban).
#[tokio::test]
async fn transcoding_with_ffmpeg() {
    let ffmpeg = std::env::var("VELA_TEST_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let transcoder = match vela_server::transcode::Transcoder::detect(Path::new(&ffmpeg)).await {
        Ok(tr) => std::sync::Arc::new(tr),
        Err(e) => {
            eprintln!("KIHAGYVA: nincs használható ffmpeg ({e:#})");
            return;
        }
    };
    let Some(t) = TestApp::with_options(vela_server::Options { transcoder: Some(transcoder), ..Default::default() }).await else { return };
    let lib = tempfile::tempdir().unwrap();
    library(&lib.path().join("zene"));
    t.call(Method::POST, "/api/folders", Some(json!({ "path": lib.path().join("zene").to_string_lossy() }))).await;
    t.wait_scan().await;
    let id = t.get("/api/tracks?q=melyseg").await["items"][0]["id"].as_i64().unwrap();
    let auth = format!("Bearer {}", t.token);
    let h = [("authorization", auth.as_str())];

    let (status, headers, bytes) = t.raw(Method::GET, &format!("/api/tracks/{id}/stream?format=flac"), None, &h).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "audio/flac");
    assert_eq!(headers["x-vela-format"], "FLAC 16/48");
    assert!(bytes.starts_with(b"fLaC"), "FLAC kimenet");
    let (status, headers, bytes) = t.raw(Method::GET, &format!("/api/tracks/{id}/stream?format=opus128&start=500"), None, &h).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["x-vela-format"], "Opus 128 kbps");
    let left: u64 = headers["x-vela-duration-ms"].to_str().unwrap().parse().unwrap();
    assert!(left > 0, "a hátralévő hossz");
    assert!(bytes.starts_with(b"OggS"), "Ogg kimenet");
    let (_, health) = t.call_as("", Method::GET, "/api/health", None).await;
    assert_eq!(health["transcoding"], json!(["flac", "opus256", "opus128"]));
    t.drop().await;
}
