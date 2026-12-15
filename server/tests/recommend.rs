//! Ajánló: rádió, automatikus folytatás, hasonló számok, hangulat-mix, napi mixek, felfedezés,
//! visszajelzés és a beállítások. Az elemzés eredményeit a teszt közvetlenül írja be (négy
//! hangulati csoport, csoportonként közeli hasonlósági ujjlenyomattal).

mod common;

use std::collections::{HashMap, HashSet};

use axum::http::{Method, StatusCode};
use common::{T, TestApp, write_track};
use serde_json::{Value, json};
use vela_server::auth::Role;

/// Csoportonként: album-előtag, előadó, hangulat, alap BPM, Camelot, energia, valencia, hangulatcímkék.
const GROUPS: [(&str, &str, f32, &str, f32, f32, &str); 4] = [
    ("Csend", "Lidia Mare", 70.0, "8A", 0.15, 0.4, r#"{"relaxed": 0.9, "aggressive": 0.05, "party": 0.1, "sad": 0.3}"#),
    ("Láz", "Fekete tenger", 128.0, "5A", 0.9, 0.7, r#"{"relaxed": 0.1, "aggressive": 0.4, "party": 0.9, "happy": 0.7}"#),
    ("Mérce", "Kovács Trió", 100.0, "11B", 0.45, 0.5, r#"{"relaxed": 0.5, "aggressive": 0.02, "party": 0.05, "happy": 0.4}"#),
    ("Alkony", "Szél Anna", 86.0, "2A", 0.3, 0.25, r#"{"relaxed": 0.6, "aggressive": 0.05, "party": 0.1, "sad": 0.8}"#),
];
/// Csoportonként két album, albumonként öt szám.
const ALBUMS_PER_GROUP: usize = 2;
const TRACKS_PER_ALBUM: usize = 5;

fn embedding(group: usize, n: usize) -> String {
    let mut v = vec![0.01f32; 512];
    v[group * 10] = 1.0;
    v[group * 10 + 1 + n % 5] = 0.2;
    v[200 + n] = 0.05;
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    format!("[{}]", v.iter().map(|x| format!("{:.5}", x / norm)).collect::<Vec<_>>().join(","))
}

struct Library {
    app: TestApp,
    _dir: tempfile::TempDir,
    /// Csoport → a számok azonosítói.
    groups: Vec<Vec<i64>>,
    /// Album címe → azonosító.
    albums: HashMap<String, i64>,
}

async fn library(analyze_all: bool) -> Option<Library> {
    let app = TestApp::new().await?;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("zene");
    for (g, (prefix, artist, ..)) in GROUPS.iter().enumerate() {
        for a in 0..ALBUMS_PER_GROUP {
            let album = format!("{prefix} {}", a + 1);
            for n in 0..TRACKS_PER_ALBUM {
                let title = format!("{prefix} {}-{}", a + 1, n + 1);
                let t = T { album: Some(&album), album_artist: Some(artist), artist: Some(artist), title: Some(&title), track: Some(n as u32 + 1), ..Default::default() };
                write_track(&root.join(format!("{g}/{a}/{:02}.wav", n + 1)), 44_100, 16, 0.2, t);
            }
        }
    }
    let (status, body) = app.call(Method::POST, "/api/folders", Some(json!({ "path": root.to_string_lossy() }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(app.wait_scan().await["status"], "done");

    let rows: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT t.id, t.title, o.title FROM tracks t JOIN album_versions v ON v.id = t.version_id JOIN album_overview o ON o.id = v.album_id ORDER BY t.path",
    )
    .fetch_all(&app.db.pool)
    .await
    .unwrap();
    let mut groups = vec![Vec::new(); GROUPS.len()];
    let mut albums = HashMap::new();
    for (i, (id, _title, album)) in rows.iter().enumerate() {
        let g = i / (ALBUMS_PER_GROUP * TRACKS_PER_ALBUM);
        groups[g].push(*id);
        let album_id: i64 = sqlx::query_scalar("SELECT v.album_id FROM tracks t JOIN album_versions v ON v.id = t.version_id WHERE t.id = $1").bind(id).fetch_one(&app.db.pool).await.unwrap();
        albums.insert(album.clone(), album_id);
        // Az utolsó szám elemzetlen marad, ha nem kell mind.
        if !analyze_all && i == rows.len() - 1 {
            continue;
        }
        let (_, _, bpm, camelot, energy, valence, moods) = GROUPS[g];
        let n = i % (ALBUMS_PER_GROUP * TRACKS_PER_ALBUM);
        sqlx::query(
            "INSERT INTO track_analysis (track_id, file_size, modified_at, signal_version, model_version, bpm, camelot, energy, valence, danceability, moods, embedding)
             SELECT id, file_size, modified_at, 1, 1, $2, $3, $4, $5, 0.5, $6::jsonb, $7::text::vector FROM tracks WHERE id = $1",
        )
        .bind(id)
        .bind(bpm + n as f32)
        .bind(camelot)
        .bind(energy)
        .bind(valence)
        .bind(moods)
        .bind(embedding(g, n))
        .execute(&app.db.pool)
        .await
        .unwrap();
    }
    Some(Library { app, _dir: dir, groups, albums })
}

fn ids(list: &Value) -> Vec<i64> {
    list["tracks"].as_array().unwrap().iter().map(|s| s["track"]["id"].as_i64().unwrap()).collect()
}

fn group_of(lib: &Library, id: i64) -> usize {
    lib.groups.iter().position(|g| g.contains(&id)).unwrap()
}

#[tokio::test]
async fn radio_continue_and_similar() {
    let Some(lib) = library(false).await else {
        return;
    };
    let app = &lib.app;
    let seed = lib.groups[0][0];

    // Alapból ugyanaz az előadó öt számon belül nem jön újra; egy csoport számai itt egy
    // előadóéi, ezért a rádió a többi előadó felé is elmegy.
    let (status, radio) = app.call(Method::POST, "/api/radio", Some(json!({ "trackId": seed, "limit": 8 }))).await;
    assert_eq!(status, StatusCode::OK, "{radio}");
    let artists: Vec<&str> = radio["tracks"].as_array().unwrap().iter().map(|s| s["track"]["artist"].as_str().unwrap()).collect();
    assert_eq!(artists[..4].iter().collect::<HashSet<_>>().len(), 4, "{artists:?}");
    assert!(artists.windows(2).all(|w| w[0] != w[1]), "{artists:?}");

    // Az előadó-szabály és a véletlen nélkül a hasonlóság dönt.
    let (status, _) = app.call(Method::PATCH, "/api/settings", Some(json!({ "recommendArtistSpacing": 0, "recommendStrictness": 100 }))).await;
    assert_eq!(status, StatusCode::OK);

    // Rádió egy számból: az első a szám maga, utána a hozzá hasonlók.
    let (status, radio) = app.call(Method::POST, "/api/radio", Some(json!({ "trackId": seed, "limit": 8 }))).await;
    assert_eq!(status, StatusCode::OK, "{radio}");
    let got = ids(&radio);
    assert_eq!(got.len(), 8, "{radio}");
    assert_eq!(got[0], seed);
    assert_eq!(radio["tracks"][0]["reasons"], json!(["seed"]));
    assert_eq!(got.iter().collect::<HashSet<_>>().len(), got.len(), "nincs ismétlés");
    // A hasonló csoport számai jönnek előbb (a csoportban 9 másik szám van).
    assert!(got[1..6].iter().all(|id| group_of(&lib, *id) == 0), "{got:?}");
    let first = &radio["tracks"][1];
    assert!(first["bpm"].as_f64().is_some() && first["camelot"] == "8A", "{first}");
    let reasons: Vec<&str> = first["reasons"].as_array().unwrap().iter().map(|r| r.as_str().unwrap()).collect();
    assert!(reasons.contains(&"key") && reasons.contains(&"mood:calm"), "{reasons:?}");
    // Egy album két száma nem jön egymás után.
    let album_of: Vec<i64> = radio["tracks"].as_array().unwrap().iter().map(|s| s["track"]["albumId"].as_i64().unwrap()).collect();
    assert!(album_of.windows(2).all(|w| w[0] != w[1]), "{album_of:?}");

    // Album- és előadó-rádió.
    let album = lib.albums["Láz 1"];
    let (status, radio) = app.call(Method::POST, "/api/radio", Some(json!({ "albumId": album, "limit": 5 }))).await;
    assert_eq!(status, StatusCode::OK, "{radio}");
    let got = ids(&radio);
    assert_eq!(group_of(&lib, got[0]), 1);
    assert_eq!(radio["tracks"][0]["track"]["albumId"], album);
    // Utána a hasonló album jön, de egy album két száma nem egymás után; az indító album
    // többi száma kimarad.
    assert_eq!(group_of(&lib, got[1]), 1, "{got:?}");
    assert_eq!(radio["tracks"].as_array().unwrap().iter().filter(|s| s["track"]["albumId"] == album).count(), 1);
    let artist: i64 = radio["tracks"][0]["track"]["artistId"].as_i64().unwrap();
    let (status, _) = app.call(Method::POST, "/api/radio", Some(json!({ "artistId": artist }))).await;
    assert_eq!(status, StatusCode::OK);

    // Hibás kérések.
    let (status, body) = app.call(Method::POST, "/api/radio", Some(json!({ "trackId": seed, "albumId": album }))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_seed")));
    let (status, _) = app.call(Method::POST, "/api/radio", Some(json!({ "trackId": 999_999 }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let unanalyzed = *lib.groups[3].last().unwrap();
    let (status, body) = app.call(Method::POST, "/api/radio", Some(json!({ "trackId": unanalyzed }))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::CONFLICT, Some("not_analyzed")), "{body}");

    // Automatikus folytatás: ami a sorban van vagy nemrég szólt, kimarad.
    let g = &lib.groups[2];
    let (status, played) = app.call(Method::POST, "/api/plays", Some(json!({ "trackId": g[5] }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{played}");
    let (status, cont) = app.call(Method::POST, "/api/recommendations/continue", Some(json!({ "recent": [g[0], g[1]], "exclude": [g[2]], "limit": 5 }))).await;
    assert_eq!(status, StatusCode::OK, "{cont}");
    let got = ids(&cont);
    assert_eq!(got.len(), 5);
    assert!(got.iter().all(|id| ![g[0], g[1], g[2], g[5]].contains(id)), "{got:?}");
    assert!(got[..3].iter().all(|id| group_of(&lib, *id) == 2), "{got:?}");
    let (status, body) = app.call(Method::POST, "/api/recommendations/continue", Some(json!({ "recent": [] }))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("no_seed")));

    // Hasonló számok: a legjobb illeszkedés szerint, véletlen nélkül.
    let a = app.get(&format!("/api/tracks/{seed}/similar?limit=4")).await;
    let b = app.get(&format!("/api/tracks/{seed}/similar?limit=4")).await;
    assert_eq!(ids(&a), ids(&b));
    assert!(ids(&a).iter().all(|id| group_of(&lib, *id) == 0 && *id != seed));

    // „Ne javasold”: többé nem jön; visszavonva újra jöhet.
    let hidden = ids(&a)[0];
    let (status, _) = app.call(Method::POST, "/api/recommendations/feedback", Some(json!({ "trackId": hidden, "kind": "hide" }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = app.call(Method::POST, "/api/recommendations/feedback", Some(json!({ "trackId": hidden, "kind": "hide" }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "kétszer is mehet");
    let c = app.get(&format!("/api/tracks/{seed}/similar?limit=20")).await;
    assert!(!ids(&c).contains(&hidden));
    let (status, _) = app.call(Method::DELETE, &format!("/api/recommendations/feedback/{hidden}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(ids(&app.get(&format!("/api/tracks/{seed}/similar?limit=20")).await).contains(&hidden));
    let (status, _) = app.call(Method::POST, "/api/recommendations/feedback", Some(json!({ "trackId": seed, "kind": "skip" }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = app.call(Method::POST, "/api/recommendations/feedback", Some(json!({ "trackId": 999_999, "kind": "skip" }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Hallgató is használhatja.
    let (_, listener) = app.user("bela", Role::Listener).await;
    let (status, _) = app.call_as(&listener, Method::POST, "/api/radio", Some(json!({ "trackId": seed }))).await;
    assert_eq!(status, StatusCode::OK);
    lib.app.drop().await;
}

#[tokio::test]
async fn mixes_and_discover() {
    let Some(lib) = library(true).await else {
        return;
    };
    let app = &lib.app;

    // Hangulat-mix tempótartománnyal, illő sorrendben.
    let (status, mix) = app.call(Method::POST, "/api/mixes", Some(json!({ "mood": "energy", "bpmMin": 120, "bpmMax": 140 }))).await;
    assert_eq!(status, StatusCode::OK, "{mix}");
    let got = ids(&mix);
    assert_eq!(got.len(), 10, "{mix}");
    assert!(got.iter().all(|id| group_of(&lib, *id) == 1));
    assert_eq!(mix["tracks"][0]["reasons"], json!(["mood:energy"]));
    let (status, mix) = app.call(Method::POST, "/api/mixes", Some(json!({ "mood": "calm", "bpmMin": 300, "bpmMax": 320 }))).await;
    assert_eq!((status, ids(&mix).len()), (StatusCode::OK, 0));
    let (status, body) = app.call(Method::POST, "/api/mixes", Some(json!({ "mood": "calm", "bpmMin": 120, "bpmMax": 100 }))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_tempo")));
    let (status, _) = app.call(Method::POST, "/api/mixes", Some(json!({ "mood": "vidám" }))).await;
    assert!(status.is_client_error());

    // Előzmények: a „Csend 1” album a kedvenc.
    for id in &lib.groups[0][..5] {
        for _ in 0..2 {
            let (status, _) = app.call(Method::POST, "/api/plays", Some(json!({ "trackId": id }))).await;
            assert_eq!(status, StatusCode::NO_CONTENT);
        }
    }

    let d = app.get("/api/discover").await;
    assert_eq!((d["analyzed"].as_i64(), d["tracks"].as_i64()), (Some(40), Some(40)), "{d}");
    let moods: Vec<&str> = d["mixes"].as_array().unwrap().iter().map(|m| m["mood"].as_str().unwrap()).collect();
    assert_eq!(moods, ["calm", "energy", "focus", "evening"], "{d}");
    assert_eq!(d["mixes"][0]["name"], "Nyugalom");
    assert_eq!(d["because"]["album"]["title"], "Csend 1", "{d}");
    let because: Vec<&str> = d["because"]["albums"].as_array().unwrap().iter().map(|a| a["title"].as_str().unwrap()).collect();
    assert_eq!(because[0], "Csend 2", "a leghasonlóbb album elöl: {because:?}");
    assert!(!because.contains(&"Csend 1"));
    let rare: Vec<&str> = d["rare"].as_array().unwrap().iter().map(|a| a["title"].as_str().unwrap()).collect();
    assert!(!rare.contains(&"Csend 1") && !rare.iter().any(|t| because.contains(t)), "{rare:?}");

    // A napi mix számai: ugyanazok, amiket a felfedezés mutat, és egész nap ugyanazok.
    let calm = app.get("/api/mixes/calm").await;
    assert_eq!(calm["name"], "Nyugalom");
    assert_eq!(ids(&calm).len() as i64, d["mixes"][0]["trackCount"].as_i64().unwrap());
    // A mozaikhoz: legfeljebb 4 különböző albumborító (a tesztalbumoknak nincs borítója, így üres lehet).
    assert!(d["mixes"][0]["covers"].as_array().unwrap().len() <= 4);
    assert!(ids(&calm).iter().all(|id| group_of(&lib, *id) == 0), "{calm}");
    assert_eq!(ids(&app.get("/api/mixes/calm").await), ids(&calm));
    let mut all = Vec::new();
    for mood in ["calm", "energy", "focus", "evening"] {
        all.extend(ids(&app.get(&format!("/api/mixes/{mood}")).await));
    }
    assert_eq!(all.len(), all.iter().collect::<HashSet<_>>().len(), "egy szám csak egy mixben: {all:?}");
    let (status, _) = app.call(Method::GET, "/api/mixes/vidam", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A beállítások: 0–100.
    let (status, body) = app.call(Method::PATCH, "/api/settings", Some(json!({ "recommendDiscovery": 90, "recommendStrictness": 10, "recommendArtistSpacing": 0 }))).await;
    assert_eq!((status, body["recommendDiscovery"].as_u64(), body["recommendArtistSpacing"].as_u64()), (StatusCode::OK, Some(90), Some(0)), "{body}");
    let (status, body) = app.call(Method::PATCH, "/api/settings", Some(json!({ "recommendDiscovery": 101 }))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_setting")));
    lib.app.drop().await;
}
