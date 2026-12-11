//! Párosítás: belépés egy bejelentkezett eszköz kódjával, mindkét irányban.

mod common;

use axum::http::{Method, StatusCode};
use common::TestApp;
use serde_json::{Value, json};
use vela_server::auth::Role;

fn code(body: &Value) -> Option<&str> {
    body["error"]["code"].as_str()
}

#[tokio::test]
async fn code_from_a_signed_in_device() {
    let Some(t) = TestApp::new().await else { return };
    let (status, grant) = t.call(Method::POST, "/api/pair/grants", None).await;
    assert_eq!(status, StatusCode::CREATED, "{grant}");
    let c = grant["code"].as_str().unwrap().to_owned();
    assert_eq!(c.len(), 6);
    assert!(grant["expiresAt"].is_string());
    let status_uri = format!("/api/pair/grants/{c}");
    assert_eq!(t.get(&status_uri).await["status"], "pending");

    // Más felhasználó nem látja.
    let (bela_id, other) = t.user("bela", Role::Listener).await;
    let (status, _) = t.call_as(&other, Method::GET, &status_uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Hibás kód, aztán a jó (tagolva begépelve).
    let (status, body) = t.call_as("", Method::POST, "/api/pair/redeem", Some(json!({ "code": "000000", "deviceName": "Pixel 8" }))).await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, Some("invalid_pair_code")));
    let typed = format!("{} {}", &c[..3], &c[3..]);
    let (status, login) = t.call_as("", Method::POST, "/api/pair/redeem", Some(json!({ "code": typed, "deviceName": "Pixel 8" }))).await;
    assert_eq!(status, StatusCode::OK, "{login}");
    assert_eq!((login["user"]["username"].as_str(), login["session"]["deviceName"].as_str(), login["session"]["kind"].as_str()), (Some("admin"), Some("Pixel 8"), Some("app")));
    let phone = login["token"].as_str().unwrap();
    let (status, me) = t.call_as(phone, Method::GET, "/api/me", None).await;
    assert_eq!((status, me["user"]["username"].as_str(), me["session"]["deviceName"].as_str()), (StatusCode::OK, Some("admin"), Some("Pixel 8")));

    // A kódot mutató eszköz látja, hogy beléptek vele; másodszor nem használható.
    let state = t.get(&status_uri).await;
    assert_eq!((state["status"].as_str(), state["deviceName"].as_str()), (Some("used"), Some("Pixel 8")));
    let (status, _) = t.call_as("", Method::POST, "/api/pair/redeem", Some(json!({ "code": c }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Letiltott fiók kódjával nem lehet belépni.
    let (_, g) = t.call_as(&other, Method::POST, "/api/pair/grants", None).await;
    let (status, _) = t.call(Method::PATCH, &format!("/api/users/{bela_id}"), Some(json!({ "disabled": true }))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = t.call_as("", Method::POST, "/api/pair/redeem", Some(json!({ "code": g["code"] }))).await;
    assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, Some("account_disabled")));
    t.drop().await;
}

#[tokio::test]
async fn new_device_asks_for_approval() {
    let Some(t) = TestApp::new().await else { return };
    let (_, listener) = t.user("cili", Role::Listener).await;
    let (status, _, req) = t.json(Method::POST, "/api/pair/requests", Some(json!({ "deviceName": "Nappali PC" })), &[("user-agent", "Vela/0.1 Windows")]).await;
    assert_eq!(status, StatusCode::CREATED, "{req}");
    let (c, secret) = (req["code"].as_str().unwrap().to_owned(), req["secret"].as_str().unwrap().to_owned());
    let claim = json!({ "code": c, "secret": secret });

    let (status, body) = t.call_as("", Method::POST, "/api/pair/requests/claim", Some(claim.clone())).await;
    assert_eq!((status, body["status"].as_str()), (StatusCode::ACCEPTED, Some("pending")));
    let (status, _) = t.call_as("", Method::POST, "/api/pair/requests/claim", Some(json!({ "code": c, "secret": "rossz" }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A bejelentkezett eszköz megnézi, mit enged be, és jóváhagyja.
    let (status, info) = t.call_as(&listener, Method::GET, &format!("/api/pair/requests/{c}"), None).await;
    assert_eq!(status, StatusCode::OK, "{info}");
    assert_eq!((info["deviceName"].as_str(), info["client"].as_str()), (Some("Nappali PC"), Some("Vela/0.1 Windows")));
    let (status, _) = t.call_as(&listener, Method::POST, &format!("/api/pair/requests/{c}/approve"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = t.call_as(&listener, Method::POST, &format!("/api/pair/requests/{c}/reject"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "már eldőlt");

    let (status, login) = t.call_as("", Method::POST, "/api/pair/requests/claim", Some(claim.clone())).await;
    assert_eq!(status, StatusCode::OK, "{login}");
    assert_eq!((login["user"]["username"].as_str(), login["session"]["deviceName"].as_str()), (Some("cili"), Some("Nappali PC")));
    assert_eq!(login["session"]["client"], "Vela/0.1 Windows");
    let (status, _) = t.call_as(login["token"].as_str().unwrap(), Method::GET, "/api/albums", None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = t.call_as("", Method::POST, "/api/pair/requests/claim", Some(claim)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "csak egyszer");

    // Elutasítás.
    let (_, req) = t.call_as("", Method::POST, "/api/pair/requests", Some(json!({}))).await;
    let (status, _) = t.call(Method::POST, &format!("/api/pair/requests/{}/reject", req["code"].as_str().unwrap()), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = t.call_as("", Method::POST, "/api/pair/requests/claim", Some(json!({ "code": req["code"], "secret": req["secret"] }))).await;
    assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, Some("pairing_rejected")));

    // Kódok találgatása: 10 hiba után letiltja egy időre (egy hiba már volt: az eldőlt kérés).
    for _ in 0..9 {
        let (status, _) = t.call_as(&listener, Method::POST, "/api/pair/requests/000001/approve", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, body) = t.call_as(&listener, Method::GET, "/api/pair/requests/000002", None).await;
    assert_eq!((status, code(&body)), (StatusCode::TOO_MANY_REQUESTS, Some("too_many_attempts")));

    // Bejelentkezés nélkül nem lehet jóváhagyni.
    let (status, _) = t.call_as("", Method::POST, "/api/pair/requests/123456/approve", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    t.drop().await;
}
