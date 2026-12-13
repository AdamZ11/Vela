//! Zeneelemzés: munka kiosztása az elemzőnek, a hangfájl, az eredmények ellenőrzése és mentése,
//! az állapot, a zenetár térképe, a szüneteltetés és a lejátszás közbeni lassítás.

mod common;

use axum::http::{Method, StatusCode};
use common::{T, TestApp, write_track};
use serde_json::{Value, json};

/// Az elemző tokenje a tesztben.
const TOKEN: &str = "vela_elemzo_teszt";

fn t(title: &str, n: u32) -> T<'_> {
    T { album: Some("Fekete tenger"), album_artist: Some("Lidia Mare"), artist: Some("Lidia Mare"), title: Some(title), track: Some(n), ..Default::default() }
}

fn version() -> Value {
    json!({ "signal": 1, "model": 1, "label": "teszt" })
}

async fn app_with_library(titles: &[&str]) -> Option<(TestApp, tempfile::TempDir)> {
    let opts = vela_server::Options { analyzer_token: Some(TOKEN.into()), ..Default::default() };
    let app = TestApp::with_options(opts).await?;
    let lib = tempfile::tempdir().unwrap();
    let root = lib.path().join("zene");
    for (i, title) in titles.iter().enumerate() {
        write_track(&root.join(format!("{:02}.wav", i + 1)), 44_100, 16, 1.0, t(title, i as u32 + 1));
    }
    let (status, body) = app.call(Method::POST, "/api/folders", Some(json!({ "path": root.to_string_lossy() }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(app.wait_scan().await["status"], "done");
    Some((app, lib))
}

async fn claim(app: &TestApp, max: i64) -> Value {
    let (status, body) =
        app.call_as(TOKEN, Method::POST, "/api/analyzer/claim", Some(json!({ "worker": "elemzo-1", "version": version(), "threads": 2, "max": max }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

async fn put(app: &TestApp, id: i64, stage: &str, body: Value) -> (StatusCode, Value) {
    app.call_as(TOKEN, Method::PUT, &format!("/api/analyzer/tracks/{id}/{stage}"), Some(body)).await
}

fn signal(job: &Value, bpm: f64) -> Value {
    json!({
        "version": 1, "fileSize": job["fileSize"], "modifiedAt": job["modifiedAt"], "seconds": 0.5,
        "bpm": bpm, "bpmConfidence": 3.2, "beats": [0.5, 1.0, 1.5], "keyTonic": "A", "keyScale": "minor", "keyStrength": 0.8,
        "loudnessLufs": -14.2, "loudnessRange": 6.5, "truePeakDb": -1.1, "introEndMs": 0, "outroStartMs": 900, "partial": false
    })
}

fn model(job: &Value) -> Value {
    json!({
        "version": 1, "fileSize": job["fileSize"], "modifiedAt": job["modifiedAt"], "seconds": 1.5,
        "energy": 0.8, "valence": 0.3, "danceability": 0.4, "moods": { "happy": 0.7, "sad": 0.1 },
        "styles": [{ "label": "Electronic---House", "score": 0.6 }, { "label": "Jazz---Modal", "score": 0.2 }],
        "embedding": vec![0.01f32; 512]
    })
}

fn jobs(body: &Value) -> Vec<Value> {
    body["jobs"].as_array().cloned().unwrap_or_default()
}

#[tokio::test]
async fn analyzer_claims_and_submits_results() {
    let Some((app, _lib)) = app_with_library(&["Partvonal", "Világítótorony"]).await else {
        return;
    };

    // Az elemző végpontjai csak az elemző tokenjével; az admin végpontjai azzal nem.
    let req = Some(json!({ "worker": "x", "version": version(), "threads": 1, "max": 1 }));
    for token in ["", "rossz", app.token.as_str()] {
        let (status, _) = app.call_as(token, Method::POST, "/api/analyzer/claim", req.clone()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "token: {token:?}");
    }
    let (status, _) = app.call_as(TOKEN, Method::GET, "/api/analysis", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = app.call_as(TOKEN, Method::POST, "/api/analyzer/claim", Some(json!({ "worker": " ", "version": version(), "threads": 1, "max": 1 }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let st = app.get("/api/analysis").await;
    assert_eq!((st["state"].as_str(), st["tracks"].as_i64(), st["signal"]["pending"].as_i64(), st["model"]["pending"].as_i64()), (Some("no_worker"), Some(2), Some(2), Some(2)), "{st}");

    // Jelfeldolgozás: a kiosztott munkát más nem kapja meg.
    let first = jobs(&claim(&app, 1).await);
    assert_eq!(first.len(), 1);
    let first = first[0].clone();
    assert_eq!((first["stage"].as_str(), first["fileName"].as_str()), (Some("signal"), Some("01.wav")), "{first}");
    let id1 = first["trackId"].as_i64().unwrap();
    let second = jobs(&claim(&app, 5).await);
    assert_eq!(second.len(), 1, "{second:?}");
    let second = second[0].clone();
    let id2 = second["trackId"].as_i64().unwrap();
    assert_ne!(id1, id2);
    assert!(jobs(&claim(&app, 5).await).is_empty(), "minden ki van osztva");

    // A hangfájl, bájttartománnyal is.
    let auth = format!("Bearer {TOKEN}");
    let (status, _, bytes) = app.raw(Method::GET, &format!("/api/analyzer/tracks/{id1}/file"), None, &[("authorization", &auth), ("range", "bytes=0-3")]).await;
    assert_eq!((status, bytes.as_slice()), (StatusCode::PARTIAL_CONTENT, b"RIFF".as_slice()));
    let (status, _, _) = app.raw(Method::GET, "/api/analyzer/tracks/999999/file", None, &[("authorization", &auth)]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Hibás, majd jó eredmény; a második számot nem sikerült elemezni.
    let (status, body) = put(&app, id1, "signal", signal(&first, 500.0)).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_result")), "{body}");
    let (status, body) = put(&app, id1, "signal", signal(&first, 122.0)).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let failed = json!({ "version": 1, "fileSize": second["fileSize"], "modifiedAt": second["modifiedAt"], "error": "nem olvasható" });
    let (status, body) = put(&app, id2, "signal", failed).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, _) = put(&app, 999_999, "signal", signal(&first, 122.0)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let camelot: Option<String> = sqlx::query_scalar("SELECT camelot FROM track_analysis WHERE track_id = $1").bind(id1).fetch_one(&app.db.pool).await.unwrap();
    assert_eq!(camelot.as_deref(), Some("8A"));

    // Utána a gépi tanulás jön, csak a sikeresen feldolgozott számra.
    let m = jobs(&claim(&app, 5).await);
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!((m[0]["stage"].as_str(), m[0]["trackId"].as_i64()), (Some("model"), Some(id1)));
    let mut stale = model(&m[0]);
    stale["fileSize"] = json!(1);
    let (status, body) = put(&app, id1, "model", stale).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::CONFLICT, Some("stale_result")), "{body}");
    let mut short = model(&m[0]);
    short["embedding"] = json!([0.1, 0.2]);
    let (status, _) = put(&app, id1, "model", short).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = put(&app, id1, "model", model(&m[0])).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let empty = claim(&app, 5).await;
    assert_eq!((jobs(&empty).len(), empty["retryAfter"].as_u64()), (0, Some(120)), "{empty}");

    // Az állapot.
    let st = app.get("/api/analysis").await;
    assert_eq!(st["state"], "done", "{st}");
    assert_eq!(st["signal"]["done"].as_i64().zip(st["signal"]["failed"].as_i64()), Some((1, 1)));
    assert_eq!(st["model"]["done"].as_i64().zip(st["model"]["failed"].as_i64()), Some((1, 1)));
    assert_eq!(st["features"], json!({ "tempo": 1, "key": 1, "loudness": 1, "mood": 1, "genre": 1, "similarity": 1 }));
    assert_eq!((st["workers"][0]["name"].as_str(), st["workers"][0]["threads"].as_u64(), st["workers"][0]["version"].as_str()), (Some("elemzo-1"), Some(2), Some("teszt")));

    // A térkép.
    let map = app.get("/api/analysis/map").await;
    assert_eq!(map, json!({ "points": [{ "trackId": id1, "energy": 0.8, "valence": 0.3, "genre": "Electronic" }], "total": 1, "genres": [{ "genre": "Electronic", "count": 1 }] }));

    // Ha a fájl megváltozik, újra sorra kerül.
    sqlx::query("UPDATE tracks SET file_size = file_size + 1 WHERE id = $1").bind(id1).execute(&app.db.pool).await.unwrap();
    let again = jobs(&claim(&app, 5).await);
    assert_eq!((again.len(), again[0]["stage"].as_str(), again[0]["trackId"].as_i64()), (1, Some("signal"), Some(id1)), "{again:?}");

    // Teljes újraelemzés: minden szám újra sorra kerül.
    let (status, st) = app.call(Method::POST, "/api/analysis/reanalyze", None).await;
    assert_eq!((status, st["signal"]["pending"].as_i64()), (StatusCode::OK, Some(2)), "{st}");
    assert_eq!(jobs(&claim(&app, 5).await).len(), 2);
    app.drop().await;
}

#[tokio::test]
async fn analyzer_waits_when_paused_and_slows_during_playback() {
    let Some((app, _lib)) = app_with_library(&["Hazaút"]).await else {
        return;
    };
    let id: i64 = sqlx::query_scalar("SELECT id FROM tracks").fetch_one(&app.db.pool).await.unwrap();

    let (status, body) = app.call(Method::PATCH, "/api/settings", Some(json!({ "analysisPaused": true }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["analysisPaused"], true);
    let body = claim(&app, 1).await;
    assert_eq!((jobs(&body).len(), body["waiting"].as_str(), body["retryAfter"].as_u64()), (0, Some("paused"), Some(60)), "{body}");
    let st = app.get("/api/analysis").await;
    assert_eq!((st["state"].as_str(), st["waiting"].as_str(), st["workers"][0]["waiting"].as_str()), (Some("waiting"), Some("paused"), Some("paused")), "{st}");
    app.call(Method::PATCH, "/api/settings", Some(json!({ "analysisPaused": false }))).await;

    // Lejátszás közben alapból nem áll meg, csak lassít: egyszerre egy számot kap.
    let (status, _, _) = app.raw(Method::GET, &format!("/api/tracks/{id}/stream"), None, &[("authorization", &format!("Bearer {}", app.token))]).await;
    assert_eq!(status, StatusCode::OK);
    let body = claim(&app, 4).await;
    assert_eq!((jobs(&body).len(), body["waiting"].as_str(), body["limit"].as_u64()), (1, Some("playback"), Some(1)), "{body}");
    let st = app.get("/api/analysis").await;
    assert_eq!((st["state"].as_str(), st["waiting"].as_str()), (Some("running"), Some("playback")), "{st}");
    let (_, body) = app.call(Method::PATCH, "/api/settings", Some(json!({ "analysisDuringPlayback": true }))).await;
    assert_eq!(body["analysisDuringPlayback"], true);
    let body = claim(&app, 4).await;
    assert_eq!((body["waiting"].as_str(), body["limit"].as_u64()), (None, None), "{body}");
    app.drop().await;
}
