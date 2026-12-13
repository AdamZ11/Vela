//! Vela Connect: két app ugyanannak a felhasználónak (sor, állapot, parancs, átadás), más
//! felhasználó, admin, kikapcsolás, kijelentkezés. Valódi WebSocket-kapcsolattal.

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use axum::http::{Method, StatusCode};
use common::{T, TestApp, write_track};
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use vela_server::auth::{self, Role, SessionKind};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn serve(app: &TestApp) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = app.app.clone();
    tokio::spawn(async move {
        axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
    });
    addr
}

async fn open(addr: SocketAddr, token: &str) -> Result<Ws, WsError> {
    let mut req = format!("ws://{addr}/api/connect").into_client_request().unwrap();
    req.headers_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
    tokio_tungstenite::connect_async(req).await.map(|(ws, _)| ws)
}

async fn send(ws: &mut Ws, msg: Value) {
    ws.send(Message::Text(msg.to_string().into())).await.unwrap();
}

/// A következő megadott fajtájú üzenet (a többit átugorja).
async fn expect(ws: &mut Ws, kind: &str) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let msg = tokio::time::timeout_at(deadline, ws.next()).await.unwrap_or_else(|_| panic!("nem jött {kind} üzenet"));
        match msg {
            Some(Ok(Message::Text(t))) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                if v["type"] == kind {
                    return v;
                }
            }
            Some(Ok(_)) => {}
            other => panic!("a kapcsolat bezárult, mielőtt {kind} jött volna: {other:?}"),
        }
    }
}

/// Bezárult-e a kapcsolat (néhány másodpercen belül).
async fn closed(ws: &mut Ws) -> bool {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await {
            Err(_) => return false,
            Ok(None | Some(Ok(Message::Close(_)) | Err(_))) => return true,
            Ok(Some(Ok(_))) => {}
        }
    }
}

async fn session(app: &TestApp, user: i64, name: &str) -> (i64, String) {
    auth::create_session(&app.db.pool, user, SessionKind::App, name, None, None).await.unwrap()
}

#[tokio::test]
async fn connect_between_devices() {
    let Some(app) = TestApp::new().await else { return };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("zene");
    for (n, title) in ["Mólón", "Szélcsend", "Hajnal"].iter().enumerate() {
        let t = T { album: Some("Hullámtörés"), album_artist: Some("Fekete tenger"), title: Some(title), track: Some(n as u32 + 1), ..Default::default() };
        write_track(&root.join(format!("{:02}.wav", n + 1)), 44_100, 16, 2.0, t);
    }
    let (status, body) = app.call(Method::POST, "/api/folders", Some(json!({ "path": root.to_string_lossy() }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(app.wait_scan().await["status"], "done");
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM tracks ORDER BY track_no").fetch_all(&app.db.pool).await.unwrap();

    let (anna, _) = app.user("anna", Role::Listener).await;
    let (pc_id, pc_token) = session(&app, anna, "Nappali PC").await;
    let (phone_id, phone_token) = session(&app, anna, "Anna telefonja").await;
    let (_, office_token) = session(&app, anna, "Dolgozószoba PC").await;
    let (_bela, bela_token) = app.user("bela", Role::Listener).await;
    let addr = serve(&app).await;

    // A PC kapcsolódik és bemutatkozik; a telefon a listában látja, a dolgozószobát offline.
    let mut pc = open(addr, &pc_token).await.unwrap();
    let w = expect(&mut pc, "welcome").await;
    assert_eq!(w["device"], pc_id);
    send(&mut pc, json!({ "type": "hello", "platform": "windows", "output": "Topping G5 · USB" })).await;
    expect(&mut pc, "devices").await;

    let mut phone = open(addr, &phone_token).await.unwrap();
    let w = expect(&mut phone, "welcome").await;
    let devices = w["devices"].as_array().unwrap();
    assert_eq!(devices.len(), 4, "{w}"); // a felhasználó létrehozásakor is lett egy app-munkamenet
    let pc_dev = devices.iter().find(|d| d["id"] == pc_id).unwrap();
    assert_eq!((pc_dev["online"].as_bool(), pc_dev["platform"].as_str(), pc_dev["output"].as_str()), (Some(true), Some("windows"), Some("Topping G5 · USB")));
    let office = devices.iter().find(|d| d["name"] == "Dolgozószoba PC").unwrap();
    assert_eq!(office["online"], false);
    send(&mut phone, json!({ "type": "hello", "platform": "android", "output": null })).await;
    expect(&mut pc, "devices").await;

    // A PC lejátszik: a telefon megkapja a sort (a szám adataival) és az állapotot.
    let queue = json!([{ "id": ids[0] }, { "name": "demo.wav" }, { "id": ids[1] }, { "id": ids[2] }]);
    send(&mut pc, json!({ "type": "queue", "revision": 1, "items": queue })).await;
    send(&mut pc, json!({ "type": "state", "revision": 1, "index": 2, "positionMs": 1500, "playing": true, "automix": true, "automixLength": 6.0, "format": "WAV 16/44.1 · Bit-perfect" })).await;
    let q = expect(&mut phone, "queue").await;
    assert_eq!(q["device"], pc_id);
    assert_eq!(q["items"][0]["track"]["title"], "Mólón");
    assert_eq!(q["items"][1]["name"], "demo.wav");
    assert!(q["items"][1]["track"].is_null());
    let st = expect(&mut phone, "state").await;
    assert_eq!((st["device"].as_i64(), st["state"]["index"].as_u64()), (Some(pc_id), Some(2)));
    let d = expect(&mut phone, "devices").await;
    assert_eq!(d["active"], pc_id, "a lejátszó lett a most szóló eszköz");

    // A REST lista is mutatja: a szóló szám és az előre számolt pozíció.
    let (status, list) = app.call_as(&phone_token, Method::GET, "/api/connect/devices", None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!((list["enabled"].as_bool(), list["active"].as_i64()), (Some(true), Some(pc_id)));
    let pc_dev = list["devices"].as_array().unwrap().iter().find(|d| d["id"] == pc_id).unwrap().clone();
    assert_eq!(pc_dev["track"]["title"], "Szélcsend");
    assert!(pc_dev["state"]["positionMs"].as_u64().unwrap() >= 1500);

    // A telefon vezérli a PC-t: a PC megkapja a parancsot, a számok adataival.
    send(&mut phone, json!({ "type": "command", "target": pc_id, "command": { "action": "pause" } })).await;
    let c = expect(&mut pc, "command").await;
    assert_eq!((c["from"].as_i64(), c["command"]["action"].as_str()), (Some(phone_id), Some("pause")));
    send(&mut phone, json!({ "type": "command", "target": pc_id, "command": { "action": "playNext", "tracks": [ids[2], 999_999] } })).await;
    let c = expect(&mut pc, "command").await;
    assert_eq!(c["tracks"].as_array().unwrap().len(), 1, "a nem létező szám kimarad");
    assert_eq!(c["tracks"][0]["id"], ids[2]);

    // Offline eszköznek nem megy parancs.
    send(&mut phone, json!({ "type": "command", "target": 424_242, "command": { "action": "play" } })).await;
    assert_eq!(expect(&mut phone, "error").await["code"], "offline");
    send(&mut phone, json!({ "type": "nincs ilyen" })).await;
    assert_eq!(expect(&mut phone, "error").await["code"], "bad_message");

    // Átadás a telefonra: a helyi fájl kimarad, a hely és az Automix átjön; a PC elengedi.
    send(&mut pc, json!({ "type": "state", "revision": 1, "index": 2, "positionMs": 1000, "playing": false, "automix": true, "automixLength": 6.0 })).await;
    expect(&mut phone, "state").await;
    send(&mut phone, json!({ "type": "transfer", "to": phone_id })).await;
    let t = expect(&mut phone, "takeover").await;
    assert_eq!((t["from"].as_i64(), t["index"].as_u64(), t["positionMs"].as_u64()), (Some(pc_id), Some(1), Some(1000)));
    let titles: Vec<&str> = t["tracks"].as_array().unwrap().iter().map(|x| x["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Mólón", "Szélcsend", "Hajnal"]);
    assert_eq!((t["playing"].as_bool(), t["automix"].as_bool(), t["automixLength"].as_f64()), (Some(false), Some(true), Some(6.0)));
    assert_eq!(expect(&mut pc, "released").await["to"], phone_id);
    assert_eq!(expect(&mut pc, "devices").await["active"], phone_id);

    // Ugyanarra az eszközre nem lehet átadni.
    send(&mut phone, json!({ "type": "transfer", "from": phone_id, "to": phone_id })).await;
    assert_eq!(expect(&mut phone, "error").await["code"], "same_device");

    // Más felhasználó nem látja és nem vezérli Anna eszközeit; az admin igen (REST-en).
    let mut bela = open(addr, &bela_token).await.unwrap();
    let w = expect(&mut bela, "welcome").await;
    assert_eq!(w["devices"].as_array().unwrap().len(), 1);
    send(&mut bela, json!({ "type": "command", "target": pc_id, "command": { "action": "play" } })).await;
    assert_eq!(expect(&mut bela, "error").await["code"], "offline");
    let (status, _) = app.call_as(&bela_token, Method::POST, &format!("/api/connect/devices/{pc_id}/command"), Some(json!({ "action": "play" }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = app.call_as(&bela_token, Method::GET, "/api/connect/sessions", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = app.call(Method::POST, &format!("/api/connect/devices/{pc_id}/command"), Some(json!({ "action": "seek", "positionMs": 500 }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(expect(&mut pc, "command").await["command"]["positionMs"], 500);
    let (status, body) = app.call(Method::POST, &format!("/api/connect/devices/{pc_id}/command"), Some(json!({ "action": "repül" }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, all) = app.call(Method::GET, "/api/connect/sessions", None).await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<(&str, &str)> = all.as_array().unwrap().iter().map(|d| (d["username"].as_str().unwrap(), d["name"].as_str().unwrap())).collect();
    assert_eq!(names, [("anna", "Nappali PC"), ("anna", "Anna telefonja"), ("bela", "teszt")]);

    // A webes munkamenet nem csatlakozhat eszközként.
    let (_, web_token) = auth::create_session(&app.db.pool, anna, SessionKind::Web, "böngésző", None, None).await.unwrap();
    assert!(open(addr, &web_token).await.is_err());
    assert!(open(addr, "rossz-token").await.is_err());

    // Kijelentkezéskor a kapcsolat bezárul, a többiek listájában offline lesz.
    let (status, _) = app.call_as(&phone_token, Method::POST, "/api/auth/logout", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(closed(&mut phone).await);
    let d = expect(&mut pc, "devices").await;
    assert!(d["devices"].as_array().unwrap().iter().all(|x| x["id"] != phone_id), "{d}");
    assert!(d["active"].is_null());

    // Kikapcsolt Connect: minden kapcsolat bezárul, újra nem lehet csatlakozni.
    let (status, s) = app.call(Method::PATCH, "/api/settings", Some(json!({ "connectEnabled": false }))).await;
    assert_eq!((status, s["connectEnabled"].as_bool()), (StatusCode::OK, Some(false)));
    assert!(closed(&mut pc).await);
    assert!(closed(&mut bela).await);
    assert!(open(addr, &office_token).await.is_err());
    let (_, list) = app.call_as(&office_token, Method::GET, "/api/connect/devices", None).await;
    assert_eq!(list["enabled"], false);

    app.drop().await;
}

/// Jelszócserekor, új ideiglenes jelszónál és letiltáskor a megszűnt munkamenetek
/// Connect-kapcsolata azonnal bezárul (nem csak a következő időszakos ellenőrzéskor).
#[tokio::test]
async fn revoked_sessions_lose_connect_at_once() {
    let Some(app) = TestApp::new().await else { return };
    let (lidia, _) = app.user("lidia", Role::Listener).await;
    let (_, pc_token) = session(&app, lidia, "Lidia gépe").await;
    let (_, phone_token) = session(&app, lidia, "Lidia telefonja").await;
    let (kovacs, kovacs_token) = app.user("kovacs", Role::Listener).await;
    let addr = serve(&app).await;

    let mut pc = open(addr, &pc_token).await.unwrap();
    expect(&mut pc, "welcome").await;
    let mut phone = open(addr, &phone_token).await.unwrap();
    expect(&mut phone, "welcome").await;
    let mut kovacs_ws = open(addr, &kovacs_token).await.unwrap();
    expect(&mut kovacs_ws, "welcome").await;

    // Lidia a gépéről jelszót cserél: a telefon kapcsolata bezárul, a gépé marad.
    let body = json!({ "currentPassword": "lidia-jelszava-1", "newPassword": "Hosszabb-uj-jelszo-77" });
    let (status, b) = app.call_as(&pc_token, Method::POST, "/api/me/password", Some(body)).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{b}");
    assert!(closed(&mut phone).await, "a jelszócsere után a többi kapcsolat bezárul");
    let d = expect(&mut pc, "devices").await;
    assert!(d["devices"].as_array().unwrap().iter().all(|x| x["name"] != "Lidia telefonja" || x["online"] == false), "{d}");

    // Az admin új ideiglenes jelszót ad Kovácsnak: a kapcsolata bezárul.
    let (status, b) = app.call(Method::POST, &format!("/api/users/{kovacs}/password"), None).await;
    assert_eq!(status, StatusCode::OK, "{b}");
    assert!(closed(&mut kovacs_ws).await);

    // Letiltáskor a gép kapcsolata is bezárul.
    let (status, b) = app.call(Method::PATCH, &format!("/api/users/{lidia}"), Some(json!({ "disabled": true }))).await;
    assert_eq!(status, StatusCode::OK, "{b}");
    assert!(closed(&mut pc).await);

    app.drop().await;
}
