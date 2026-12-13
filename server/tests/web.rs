//! A webes admin felület kiszolgálása és az admin oldalak kiegészítő adatai.

mod common;

use axum::http::{Method, StatusCode};
use chrono::NaiveTime;
use common::TestApp;
use serde_json::Value;

fn code(body: &Value) -> Option<&str> {
    body["error"]["code"].as_str()
}

#[tokio::test]
async fn serves_the_admin_ui() {
    let web = tempfile::tempdir().unwrap();
    std::fs::create_dir(web.path().join("assets")).unwrap();
    std::fs::write(web.path().join("index.html"), "<!doctype html><title>Vela admin</title>").unwrap();
    std::fs::write(web.path().join("assets/app-1a2b3c.js"), "console.log(1)").unwrap();
    let opts = vela_server::Options { web_dir: Some(web.path().to_path_buf()), ..Default::default() };
    let Some(t) = TestApp::with_options(opts).await else { return };

    // A gyökér és a felület saját útvonalai az index.html-t kapják, gyorsítótár nélkül.
    for path in ["/", "/felhasznalok", "/javitas/duplikatumok"] {
        let (status, headers, body) = t.raw(Method::GET, path, None, &[]).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert!(String::from_utf8(body).unwrap().contains("Vela admin"));
        assert!(headers["content-type"].to_str().unwrap().starts_with("text/html"));
        assert_eq!(headers["cache-control"], "no-cache");
        assert!(headers["content-security-policy"].to_str().unwrap().contains("frame-ancestors 'none'"));
        assert_eq!(headers["x-content-type-options"], "nosniff");
    }
    // A lefordított fájlok örökre gyorsítótárazhatók; a hiányzók 404-et kapnak, nem az indexet.
    let (status, headers, _) = t.raw(Method::GET, "/assets/app-1a2b3c.js", None, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers["content-type"].to_str().unwrap().contains("javascript"));
    assert!(headers["cache-control"].to_str().unwrap().contains("immutable"));
    let (status, _, body) = t.json(Method::GET, "/assets/regi-9z9z.js", None, &[]).await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, Some("not_found")));
    // Az API ismeretlen címei továbbra is JSON-hibát adnak; a felületre csak olvasni lehet.
    let (status, _, body) = t.json(Method::GET, "/api/nincs-ilyen", None, &[]).await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, Some("not_found")));
    let (status, _, body) = t.json(Method::POST, "/felhasznalok", None, &[]).await;
    assert_eq!((status, code(&body)), (StatusCode::METHOD_NOT_ALLOWED, Some("method_not_allowed")));
    t.drop().await;
}

#[tokio::test]
async fn without_web_dir_only_the_api() {
    let Some(t) = TestApp::new().await else { return };
    let (status, _, body) = t.json(Method::GET, "/", None, &[]).await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, Some("not_found")));
    t.drop().await;
}

#[tokio::test]
async fn scan_schedule_and_last_scan_after_restart() {
    let opts = vela_server::Options { name: "vela-01".into(), scan_at: NaiveTime::from_hms_opt(4, 0, 0), ..Default::default() };
    let Some(t) = TestApp::with_options(opts).await else { return };
    let status = t.get("/api/scan").await;
    assert_eq!(status["dailyAt"], "04:00");
    let next = chrono::DateTime::parse_from_rfc3339(status["nextRunAt"].as_str().unwrap()).unwrap();
    let wait = next.signed_duration_since(chrono::Utc::now());
    assert!(wait > chrono::Duration::zero() && wait <= chrono::Duration::days(1), "{status}");
    assert!(status["last"].is_null());

    // Egy korábbi futás eredménye (pl. újraindítás előttről) az adatbázisból jön.
    sqlx::query("INSERT INTO scans (status, finished_at, files_seen, files_read, files_failed) VALUES ('done', now(), 120, 7, 1)")
        .execute(&t.db.pool)
        .await
        .unwrap();
    let last = &t.get("/api/scan").await["last"];
    assert_eq!((last["status"].as_str(), last["filesSeen"].as_u64(), last["filesFailed"].as_u64()), (Some("done"), Some(120), Some(1)));
    assert_eq!(t.get("/api/server").await["name"], "vela-01");
    let (_, _, health) = t.json(Method::GET, "/api/health", None, &[]).await;
    assert_eq!(health["name"], "vela-01", "a belépőképernyő token nélkül is látja");
    t.drop().await;
}
