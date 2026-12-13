//! Felhasználók és bejelentkezés: első admin, belépés (app és web), szerepek, ideiglenes
//! jelszó, eszközök, korlátozások.

mod common;

use axum::http::{Method, StatusCode};
use common::{ADMIN, ADMIN_PASSWORD, TestApp};
use serde_json::{Value, json};

fn code(body: &Value) -> Option<&str> {
    body["error"]["code"].as_str()
}

/// Belépés appként; a token.
async fn login(t: &TestApp, username: &str, password: &str) -> String {
    let (status, body) =
        t.call_as("", Method::POST, "/api/auth/login", Some(json!({ "username": username, "password": password, "deviceName": "Teszt telefon" }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["token"].as_str().expect("token").to_owned()
}

#[tokio::test]
async fn first_admin_with_setup_code() {
    let Some(t) = TestApp::with_setup(Some("abcd-efgh-jkmn")).await else { return };
    let (_, body) = t.call_as("", Method::GET, "/api/setup", None).await;
    assert_eq!(body["needed"], true);

    let new_admin = |code: &str, password: &str| json!({ "code": code, "username": "Anna", "password": password, "displayName": "Anna", "deviceName": "Laptop" });
    let (status, body) = t.call_as("", Method::POST, "/api/setup", Some(new_admin("rossz-kod", "titkos-jelszo"))).await;
    assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, Some("invalid_setup_code")));
    let (status, body) = t.call_as("", Method::POST, "/api/setup", Some(new_admin("ABCD-EFGH-JKMN", "rovid"))).await;
    assert_eq!((status, code(&body)), (StatusCode::BAD_REQUEST, Some("weak_password")));

    let (status, body) = t.call_as("", Method::POST, "/api/setup", Some(new_admin(" ABCD-EFGH-JKMN ", "titkos-jelszo"))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!((body["user"]["role"].as_str(), body["user"]["mustChangePassword"].as_bool()), (Some("admin"), Some(false)));
    assert_eq!(body["session"]["deviceName"], "Laptop");
    let token = body["token"].as_str().unwrap().to_owned();
    let (status, _) = t.call_as(&token, Method::GET, "/api/folders", None).await;
    assert_eq!(status, StatusCode::OK, "admin");

    let (_, body) = t.call_as("", Method::GET, "/api/setup", None).await;
    assert_eq!(body["needed"], false);
    let (status, body) = t.call_as("", Method::POST, "/api/setup", Some(new_admin("abcd-efgh-jkmn", "masik-jelszo"))).await;
    assert_eq!((status, code(&body)), (StatusCode::CONFLICT, Some("setup_done")));
    login(&t, "anna", "titkos-jelszo").await;
    t.drop().await;
}

#[tokio::test]
async fn login_app_and_web() {
    let Some(t) = TestApp::new().await else { return };
    let (status, body) = t.call_as("", Method::POST, "/api/auth/login", Some(json!({ "username": ADMIN, "password": "rossz-jelszo" }))).await;
    assert_eq!((status, code(&body)), (StatusCode::UNAUTHORIZED, Some("invalid_credentials")));
    let (status, body) = t.call_as("", Method::POST, "/api/auth/login", Some(json!({ "username": "nincs-ilyen", "password": "barmi-jelszo" }))).await;
    assert_eq!((status, code(&body)), (StatusCode::UNAUTHORIZED, Some("invalid_credentials")), "ugyanaz a válasz");

    // App: token a válaszban; a felhasználónév kis- és nagybetű-független.
    let token = login(&t, "ADMIN", ADMIN_PASSWORD).await;
    let (status, me) = t.call_as(&token, Method::GET, "/api/me", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!((me["user"]["username"].as_str(), me["session"]["kind"].as_str(), me["session"]["current"].as_bool()), (Some(ADMIN), Some("app"), Some(true)));

    // Web: süti, token nélkül a válaszban.
    let login_web = json!({ "username": ADMIN, "password": ADMIN_PASSWORD, "kind": "web" });
    let (status, headers, body) = t.json(Method::POST, "/api/auth/login", Some(login_web), &[("user-agent", "Teszt-bongeszo/1.0")]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["token"].is_null());
    assert_eq!((body["session"]["deviceName"].as_str(), body["session"]["client"].as_str()), (Some("Böngésző"), Some("Teszt-bongeszo/1.0")));
    let set_cookie = headers.get("set-cookie").unwrap().to_str().unwrap().to_owned();
    assert!(set_cookie.contains("HttpOnly") && set_cookie.contains("SameSite=Strict"), "{set_cookie}");
    let cookie = set_cookie.split(';').next().unwrap().to_owned();
    let (status, _, me) = t.json(Method::GET, "/api/me", None, &[("cookie", &cookie)]).await;
    assert_eq!((status, me["session"]["kind"].as_str()), (StatusCode::OK, Some("web")));

    // Sütivel módosító kérés csak ugyanarról az oldalról.
    let scan = |origin: &'static str| {
        let cookie = cookie.clone();
        let t = &t;
        async move { t.json(Method::POST, "/api/scan/stop", None, &[("cookie", &cookie), ("host", "vela.local"), ("origin", origin)]).await }
    };
    let (status, _, body) = scan("http://gonosz.example").await;
    assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, Some("cross_origin")));
    let (status, _, _) = scan("http://vela.local").await;
    assert_eq!(status, StatusCode::OK);

    // Kilépés: a süti törlődik, a munkamenet megszűnik.
    let (status, headers, _) = t.json(Method::POST, "/api/auth/logout", None, &[("cookie", &cookie)]).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(headers.get("set-cookie").unwrap().to_str().unwrap().contains("Max-Age=0"));
    let (status, _, _) = t.json(Method::GET, "/api/me", None, &[("cookie", &cookie)]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = t.call_as(&token, Method::GET, "/api/me", None).await;
    assert_eq!(status, StatusCode::OK, "a többi eszköz bejelentkezve marad");
    t.drop().await;
}

#[tokio::test]
async fn listener_with_temporary_password() {
    let Some(t) = TestApp::new().await else { return };
    let (status, body) = t.call(Method::POST, "/api/users", Some(json!({ "username": "bela", "displayName": "Béla", "role": "listener" }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let temporary = body["temporaryPassword"].as_str().unwrap().to_owned();
    let bela_id = body["user"]["id"].as_i64().unwrap();
    assert_eq!(body["user"]["mustChangePassword"], true);
    let (status, body) = t.call(Method::POST, "/api/users", Some(json!({ "username": "BELA", "role": "admin", "password": "masik-jelszo" }))).await;
    assert_eq!((status, code(&body)), (StatusCode::CONFLICT, Some("username_taken")));

    // Ideiglenes jelszóval csak a saját fiókja érhető el.
    let bela = login(&t, "bela", &temporary).await;
    let other_device = login(&t, "bela", &temporary).await;
    let (status, body) = t.call_as(&bela, Method::GET, "/api/albums", None).await;
    assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, Some("password_change_required")));
    let (status, _) = t.call_as(&bela, Method::GET, "/api/me", None).await;
    assert_eq!(status, StatusCode::OK);

    let change = |current: &str, new: &str| json!({ "currentPassword": current, "newPassword": new });
    let (status, body) = t.call_as(&bela, Method::POST, "/api/me/password", Some(change("rossz", "bela-uj-jelszava"))).await;
    assert_eq!((status, code(&body)), (StatusCode::BAD_REQUEST, Some("wrong_password")));
    let (status, body) = t.call_as(&bela, Method::POST, "/api/me/password", Some(change(&temporary, "bela"))).await;
    assert_eq!((status, code(&body)), (StatusCode::BAD_REQUEST, Some("weak_password")));
    let (status, _) = t.call_as(&bela, Method::POST, "/api/me/password", Some(change(&temporary, "bela-uj-jelszava"))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = t.call_as(&other_device, Method::GET, "/api/me", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "jelszócserénél a többi eszköz kilép");

    // Hallgatóként a zenetár elérhető, a kezelés nem.
    let (status, _) = t.call_as(&bela, Method::GET, "/api/albums", None).await;
    assert_eq!(status, StatusCode::OK);
    for (method, uri) in [(Method::GET, "/api/folders"), (Method::POST, "/api/scan"), (Method::GET, "/api/users"), (Method::GET, "/api/library/issues")] {
        let (status, body) = t.call_as(&bela, method, uri, None).await;
        assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, Some("forbidden")), "{uri}");
    }
    let (status, body) = t.call_as(&bela, Method::PATCH, "/api/me", Some(json!({ "displayName": "  Béla bácsi " }))).await;
    assert_eq!((status, body["displayName"].as_str()), (StatusCode::OK, Some("Béla bácsi")));

    // Az admin letiltja: minden eszköze kilép, és nem tud belépni.
    let (status, body) = t.call(Method::PATCH, &format!("/api/users/{bela_id}"), Some(json!({ "disabled": true }))).await;
    assert_eq!((status, body["disabled"].as_bool()), (StatusCode::OK, Some(true)));
    let (status, _) = t.call_as(&bela, Method::GET, "/api/me", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = t.call_as("", Method::POST, "/api/auth/login", Some(json!({ "username": "bela", "password": "bela-uj-jelszava" }))).await;
    assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, Some("account_disabled")));
    let (status, _) = t.call(Method::PATCH, &format!("/api/users/{bela_id}"), Some(json!({ "disabled": false }))).await;
    assert_eq!(status, StatusCode::OK);

    // Új ideiglenes jelszó az admintól.
    let (status, body) = t.call(Method::POST, &format!("/api/users/{bela_id}/password"), Some(json!({ "password": "ideiglenes-1" }))).await;
    assert_eq!((status, body["temporaryPassword"].clone()), (StatusCode::OK, Value::Null), "megadott jelszót nem ad vissza");
    let bela = login(&t, "bela", "ideiglenes-1").await;
    let (status, body) = t.call_as(&bela, Method::GET, "/api/me", None).await;
    assert_eq!((status, body["user"]["mustChangePassword"].as_bool()), (StatusCode::OK, Some(true)));
    t.drop().await;
}

#[tokio::test]
async fn admins_cannot_lock_themselves_out() {
    let Some(t) = TestApp::new().await else { return };
    let (_, me) = t.call(Method::GET, "/api/me", None).await;
    let admin_id = me["user"]["id"].as_i64().unwrap();
    for body in [json!({ "disabled": true }), json!({ "role": "listener" })] {
        let (status, res) = t.call(Method::PATCH, &format!("/api/users/{admin_id}"), Some(body)).await;
        assert_eq!((status, code(&res)), (StatusCode::CONFLICT, Some("cannot_change_self")));
    }
    let (status, res) = t.call(Method::DELETE, &format!("/api/users/{admin_id}"), None).await;
    assert_eq!((status, code(&res)), (StatusCode::CONFLICT, Some("cannot_change_self")));
    let (status, res) = t.call(Method::POST, &format!("/api/users/{admin_id}/password"), None).await;
    assert_eq!((status, code(&res)), (StatusCode::CONFLICT, Some("cannot_change_self")));
    let (status, res) = t.call(Method::PATCH, &format!("/api/users/{admin_id}"), Some(json!({ "displayName": "Főnök" }))).await;
    assert_eq!((status, res["displayName"].as_str()), (StatusCode::OK, Some("Főnök")), "a saját neve módosítható");

    // Második admin: őt már lehet lefokozni, majd törölni.
    let (_, body) = t.call(Method::POST, "/api/users", Some(json!({ "username": "cili", "role": "admin", "password": "cili-jelszava" }))).await;
    let cili = body["user"]["id"].as_i64().unwrap();
    let (status, body) = t.call(Method::PATCH, &format!("/api/users/{cili}"), Some(json!({ "role": "listener" }))).await;
    assert_eq!((status, body["role"].as_str()), (StatusCode::OK, Some("listener")));
    let (status, _) = t.call(Method::DELETE, &format!("/api/users/{cili}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = t.call(Method::DELETE, &format!("/api/users/{cili}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    t.drop().await;
}

#[tokio::test]
async fn devices_and_revocation() {
    let Some(t) = TestApp::new().await else { return };
    let phone = login(&t, ADMIN, ADMIN_PASSWORD).await;
    let (_, sessions) = t.call_as(&phone, Method::GET, "/api/me/sessions", None).await;
    let sessions = sessions.as_array().unwrap();
    assert_eq!(sessions.len(), 2);
    assert_eq!(sessions.iter().filter(|s| s["current"] == true).count(), 1);
    let phone_id = sessions.iter().find(|s| s["current"] == true).unwrap()["id"].as_i64().unwrap();

    let (_, all) = t.call(Method::GET, "/api/sessions", None).await;
    assert_eq!(all.as_array().unwrap().len(), 2);
    let (status, _) = t.call(Method::DELETE, &format!("/api/me/sessions/{phone_id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = t.call_as(&phone, Method::GET, "/api/albums", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = t.call(Method::DELETE, &format!("/api/sessions/{phone_id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Lejárt munkamenet (web: 30 nap tétlenség) nem érvényes.
    let web = json!({ "username": ADMIN, "password": ADMIN_PASSWORD, "kind": "web" });
    let (_, headers, body) = t.json(Method::POST, "/api/auth/login", Some(web), &[]).await;
    let cookie = headers.get("set-cookie").unwrap().to_str().unwrap().split(';').next().unwrap().to_owned();
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '31 days' WHERE id = $1")
        .bind(body["session"]["id"].as_i64().unwrap())
        .execute(&t.db.pool)
        .await
        .unwrap();
    let (status, _, _) = t.json(Method::GET, "/api/me", None, &[("cookie", &cookie)]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Régi használat: a kérés frissíti, és sütinél a süti lejáratát is.
    let (_, headers, body) = t.json(Method::POST, "/api/auth/login", Some(json!({ "username": ADMIN, "password": ADMIN_PASSWORD, "kind": "web" })), &[]).await;
    let cookie = headers.get("set-cookie").unwrap().to_str().unwrap().split(';').next().unwrap().to_owned();
    let id = body["session"]["id"].as_i64().unwrap();
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '1 hour' WHERE id = $1").bind(id).execute(&t.db.pool).await.unwrap();
    let (status, headers, _) = t.json(Method::GET, "/api/me", None, &[("cookie", &cookie)]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.get("set-cookie").is_some_and(|c| c.to_str().unwrap().starts_with(&cookie)), "a süti megújul");
    let fresh: bool = sqlx::query_scalar("SELECT last_seen_at > now() - interval '1 minute' FROM sessions WHERE id = $1").bind(id).fetch_one(&t.db.pool).await.unwrap();
    assert!(fresh);
    t.drop().await;
}

#[tokio::test]
async fn too_many_failed_logins() {
    let Some(t) = TestApp::new().await else { return };
    for _ in 0..10 {
        let (status, _) = t.call_as("", Method::POST, "/api/auth/login", Some(json!({ "username": ADMIN, "password": "rossz-jelszo" }))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, body) = t.call_as("", Method::POST, "/api/auth/login", Some(json!({ "username": ADMIN, "password": ADMIN_PASSWORD }))).await;
    assert_eq!((status, code(&body)), (StatusCode::TOO_MANY_REQUESTS, Some("too_many_attempts")), "a helyes jelszó sem megy át");
    let (status, _) = t.call(Method::GET, "/api/me", None).await;
    assert_eq!(status, StatusCode::OK, "a meglévő munkamenet működik");
    t.drop().await;
}

#[tokio::test]
async fn command_line_password_reset() {
    let Some(t) = TestApp::new().await else { return };
    let password = vela_server::auth::reset_password(&t.db.pool, " Admin ").await.unwrap();
    let (status, _) = t.call(Method::GET, "/api/me", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "a régi munkamenetek kilépnek");
    let token = login(&t, ADMIN, &password).await;
    let (_, me) = t.call_as(&token, Method::GET, "/api/me", None).await;
    assert_eq!(me["user"]["mustChangePassword"], true);
    assert!(vela_server::auth::reset_password(&t.db.pool, "nincs-ilyen").await.is_err());
    t.drop().await;
}

#[tokio::test]
async fn malformed_requests_get_json_errors() {
    let Some(t) = TestApp::new().await else { return };
    let (status, _, body) = t.json(Method::POST, "/api/auth/login", None, &[("content-type", "application/json")]).await;
    assert_eq!((status, code(&body)), (StatusCode::BAD_REQUEST, Some("invalid_request")), "üres törzs");
    let (status, body) = t.call_as("", Method::POST, "/api/auth/login", Some(json!({ "username": "admin" }))).await;
    assert_eq!((status, code(&body)), (StatusCode::UNPROCESSABLE_ENTITY, Some("invalid_request")), "hiányzó mező");
    assert!(body["error"]["message"].as_str().unwrap().contains("password"), "{body}");
    let (status, _, body) = t.json(Method::POST, "/api/auth/login", None, &[]).await;
    assert_eq!((status, code(&body)), (StatusCode::UNSUPPORTED_MEDIA_TYPE, Some("unsupported_media_type")));
    let (status, body) = t.call(Method::GET, "/api/albums?limit=sok", None).await;
    assert_eq!((status, code(&body)), (StatusCode::BAD_REQUEST, Some("invalid_request")));
    let (status, headers, body) = t.json(Method::DELETE, "/api/health", None, &[]).await;
    assert_eq!((status, code(&body)), (StatusCode::METHOD_NOT_ALLOWED, Some("method_not_allowed")));
    assert!(headers.get("allow").is_some(), "az Allow fejléc megmarad");
    t.drop().await;
}
