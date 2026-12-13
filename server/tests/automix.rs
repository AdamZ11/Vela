//! Automix: az átmenetek a lejátszási sorhoz (album, formátum, hangnem, tempó, beállítások).
//! Az elemzés eredményeit a teszt közvetlenül írja be.

mod common;

use std::collections::HashMap;

use axum::http::{Method, StatusCode};
use common::{T, TestApp, write_track};
use serde_json::{Value, json};
use vela_server::auth::Role;

/// Egy szám: cím, BPM, Camelot.
type Song = (&'static str, f32, &'static str);

/// Album, előadó, mintavétel, majd a számai.
const ALBUMS: [(&str, &str, u32, &[Song]); 3] = [
    ("Éjszakai járat", "Kovács Trió", 44_100, &[("Körút", 120.0, "8A"), ("Utolsó villamos", 121.0, "8A"), ("Hajnali busz", 118.0, "8A")]),
    ("Hullámtörés", "Fekete tenger", 44_100, &[("Mólón", 123.0, "9A"), ("Szélcsend", 126.0, "3B")]),
    ("Napfordító", "Lidia Mare", 96_000, &[("Nyárközép", 120.0, "8A")]),
];

async fn library() -> Option<(TestApp, tempfile::TempDir, HashMap<String, i64>)> {
    let app = TestApp::new().await?;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("zene");
    for (a, (album, artist, rate, tracks)) in ALBUMS.iter().enumerate() {
        for (n, (title, ..)) in tracks.iter().enumerate() {
            let t = T { album: Some(album), album_artist: Some(artist), artist: Some(artist), title: Some(title), track: Some(n as u32 + 1), ..Default::default() };
            write_track(&root.join(format!("{a}/{:02}.wav", n + 1)), *rate, 16, 6.0, t);
        }
    }
    let (status, body) = app.call(Method::POST, "/api/folders", Some(json!({ "path": root.to_string_lossy() }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(app.wait_scan().await["status"], "done");

    let rows: Vec<(i64, String)> = sqlx::query_as("SELECT id, title FROM tracks").fetch_all(&app.db.pool).await.unwrap();
    let ids: HashMap<String, i64> = rows.into_iter().map(|(id, title)| (title, id)).collect();
    for (_, _, _, tracks) in ALBUMS {
        for (title, bpm, key) in tracks {
            let beats: Vec<f32> = (0..).map(|i| 0.25 + i as f32 * 60.0 / bpm).take_while(|b| *b < 6.0).collect();
            sqlx::query(
                "INSERT INTO track_analysis (track_id, file_size, modified_at, signal_version, signal_at, bpm, beats, camelot, outro_start_ms)
                 SELECT id, file_size, modified_at, 1, now(), $2, $3, $4, 4500 FROM tracks WHERE id = $1",
            )
            .bind(ids[*title])
            .bind(bpm)
            .bind(&beats)
            .bind(key)
            .execute(&app.db.pool)
            .await
            .unwrap();
        }
    }
    Some((app, dir, ids))
}

fn kinds(plan: &Value) -> Vec<&str> {
    plan["transitions"].as_array().unwrap().iter().map(|t| t["kind"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn automix_plan_follows_albums_formats_keys_and_tempo() {
    let Some((app, _dir, id)) = library().await else {
        return;
    };
    let queue = json!({ "tracks": [id["Körút"], id["Utolsó villamos"], id["Mólón"], id["Szélcsend"], id["Nyárközép"], id["Hajnali busz"], 999_999] });
    let (status, plan) = app.call(Method::POST, "/api/automix/plan", Some(queue.clone())).await;
    assert_eq!(status, StatusCode::OK, "{plan}");
    assert_eq!((plan["tempoMatch"].as_bool(), plan["keyMatch"].as_bool(), plan["skipAlbums"].as_bool()), (Some(true), Some(true), Some(true)));
    assert_eq!(plan["length"], 8.0);
    // Körút → Utolsó villamos: egy album, marad az eredeti átmenet. Utolsó villamos → Mólón:
    // átmenet (8A → 9A illik). Mólón → Szélcsend: egy album. Szélcsend → Nyárközép: más
    // mintavétel. Nyárközép → Hajnali busz: szintén. Az ismeretlen szám kimarad.
    assert_eq!(kinds(&plan), ["album", "mix", "album", "format", "format"]);

    let mix = &plan["transitions"][1];
    assert_eq!((mix["from"].as_i64(), mix["to"].as_i64()), (Some(id["Utolsó villamos"]), Some(id["Mólón"])));
    assert_eq!((mix["fromBpm"].as_f64(), mix["toBpm"].as_f64(), mix["syncBpm"].as_f64()), (Some(121.0), Some(123.0), Some(123.0)));
    assert_eq!((mix["fromKey"].as_str(), mix["toKey"].as_str()), (Some("8A"), Some("9A")));
    // A 6 mp-es számoknál az átmenet legfeljebb a szám fele; a bejövő az első ütemétől indul,
    // a kimenőben ütemre esik, és a szám vége előtt befejeződik.
    let (out_at, in_at, length) = (mix["outAt"].as_f64().unwrap(), mix["inAt"].as_f64().unwrap(), mix["length"].as_f64().unwrap());
    assert_eq!((length, in_at), (3.0, 0.25));
    assert!(out_at + length <= 6.0, "{out_at}");
    let beat = (out_at - 0.25) * 121.0 / 60.0;
    assert!((beat - beat.round()).abs() < 0.01, "ütemre: {out_at}");
    assert!(plan["transitions"][0].get("outAt").is_none());

    // Albumon belül is keverhet, ha az admin így állítja; ütköző hangnemnél rövid átúsztatás.
    let (status, _) = app.call(Method::PATCH, "/api/settings", Some(json!({ "automixSkipAlbums": false }))).await;
    assert_eq!(status, StatusCode::OK);
    let (_, plan) = app.call(Method::POST, "/api/automix/plan", Some(queue.clone())).await;
    assert_eq!(kinds(&plan), ["mix", "mix", "short", "format", "format"]);
    assert_eq!(plan["transitions"][2]["length"], 3.0);
    assert!(plan["transitions"][2].get("syncBpm").is_none());
    let (status, settings) =
        app.call(Method::PATCH, "/api/settings", Some(json!({ "automixKeyMatch": false, "automixTempoMatch": false }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!((settings["automixKeyMatch"].as_bool(), settings["automixTempoMatch"].as_bool()), (Some(false), Some(false)));
    let (_, plan) = app.call(Method::POST, "/api/automix/plan", Some(json!({ "tracks": queue["tracks"], "length": 2.0 }))).await;
    assert_eq!(kinds(&plan), ["mix", "mix", "mix", "format", "format"]);
    assert!(plan["transitions"][1].get("syncBpm").is_none());
    assert_eq!(plan["length"], 2.0);

    // Hibák és jogosultság: a hallgató is kérhet tervet.
    for length in [1.5, 16.5] {
        let (status, body) = app.call(Method::POST, "/api/automix/plan", Some(json!({ "tracks": [], "length": length }))).await;
        assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_length")));
    }
    let (status, body) = app.call(Method::POST, "/api/automix/plan", Some(json!({ "tracks": vec![1; 201] }))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("too_many_tracks")));
    let (_, listener) = app.user("bela", Role::Listener).await;
    let (status, plan) = app.call_as(&listener, Method::POST, "/api/automix/plan", Some(json!({ "tracks": [id["Körút"]] }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(plan["transitions"], json!([]));
    app.drop().await;
}
