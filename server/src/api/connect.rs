//! Vela Connect: a WebSocket-kapcsolat és az eszközök listája (lásd [`crate::remote`]).

use std::time::Duration;

use axum::Json;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use futures::{SinkExt, StreamExt};
use serde::Serialize;
use tokio::sync::mpsc;
use utoipa::ToSchema;

use super::AppState;
use super::account::CurrentUser;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::auth::{Role, SessionKind};
use crate::remote::{self, Command, ConnectError, Device, Incoming, MAX_QUEUE, Outgoing, Peer, PlayerState, Signal};
use crate::api::library::Track;
use crate::settings;

/// Ennyi csend után (üzenet és ping nélkül) a szerver bontja a kapcsolatot.
const IDLE: Duration = Duration::from_secs(90);
/// Ilyen gyakran nézi meg, hogy a munkamenet él-e még (máshol kijelentkeztették).
const RECHECK: Duration = Duration::from_secs(60);

/// A felhasználó eszközei.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectDevices {
    /// Be van-e kapcsolva a Connect a szerveren.
    pub enabled: bool,
    pub devices: Vec<Device>,
    /// A most szóló (legutóbb lejátszást kezdő) eszköz.
    pub active: Option<i64>,
}

/// Egy csatlakozott eszköz az admin listájában.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ActiveDevice {
    pub id: i64,
    pub user_id: i64,
    pub username: String,
    pub name: String,
    pub platform: Option<remote::Platform>,
    pub output: Option<String>,
    pub state: Option<PlayerState>,
    pub track: Option<Track>,
}

/// A WebSocket-kapcsolat (csak az app munkamenetével). Az üzenetek JSON-ok, a `type` mező
/// szerint: az app `hello`, `queue`, `state`, `command` és `transfer` üzenetet küld, a szerver
/// `welcome`, `devices`, `state`, `queue`, `command`, `takeover`, `released` és `error`
/// üzenetet. A részletek a szerver README-jében vannak.
pub async fn socket(State(s): State<AppState>, Extension(me): Extension<CurrentUser>, ws: WebSocketUpgrade) -> ApiResult<Response> {
    if me.session_kind != SessionKind::App {
        return Err(ApiError::forbidden("app_only", "A Connecthez az app munkamenete kell."));
    }
    if !settings::load(&s.pool).await?.connect_enabled {
        return Err(ApiError::forbidden("connect_disabled", "A Vela Connect ki van kapcsolva a szerveren."));
    }
    Ok(ws.on_upgrade(move |socket| run(s, me, socket)))
}

async fn run(s: AppState, me: CurrentUser, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Signal>();
    let (peer, cancel) = s.connect.join(me.id, me.session_id, tx);
    let writer = tokio::spawn(async move {
        while let Some(Signal::Text(text)) = rx.recv().await {
            if sink.send(Message::Text(text.as_ref().into())).await.is_err() {
                break;
            }
        }
        let _ = sink.send(Message::Close(None)).await;
    });

    welcome(&s, peer).await;
    let mut recheck = tokio::time::interval(RECHECK);
    recheck.tick().await;
    loop {
        tokio::select! {
            () = cancel.cancelled() => break,
            _ = recheck.tick() => {
                if !session_alive(&s, me.session_id).await {
                    break;
                }
            }
            msg = tokio::time::timeout(IDLE, stream.next()) => match msg {
                Ok(Some(Ok(Message::Text(text)))) => {
                    if let Err(e) = handle(&s, &me, peer, text.as_str()).await {
                        s.connect.send_to(me.id, me.session_id, &e.outgoing());
                    }
                }
                Ok(Some(Ok(Message::Close(_)) | Err(_)) | None) | Err(_) => break,
                Ok(Some(Ok(_))) => {}
            }
        }
    }
    // A kapcsolat kikerül a központból, a csatorna bezárul: a writer elküldi a záró keretet.
    s.connect.leave(peer);
    if tokio::time::timeout(Duration::from_secs(2), writer).await.is_err() {
        tracing::debug!("Connect: a kapcsolat írója nem állt le időben");
    }
    broadcast_devices(&s, me.id).await;
}

async fn session_alive(s: &AppState, session: i64) -> bool {
    sqlx::query_scalar!("SELECT EXISTS (SELECT 1 FROM sessions WHERE id = $1) AS \"alive!\"", session)
        .fetch_one(&s.pool)
        .await
        .unwrap_or(true)
}

async fn welcome(s: &AppState, peer: Peer) {
    match s.connect.devices(&s.pool, peer.user).await {
        Ok((devices, active)) => {
            s.connect.send_to(peer.user, peer.session, &Outgoing::Welcome { device: peer.session, devices, active });
            s.connect.catch_up(peer);
        }
        Err(e) => tracing::warn!("Connect: az eszközlista nem olvasható: {e}"),
    }
}

/// Mindenkinek az új eszközlista (kapcsolódás, bontás, új lejátszó).
async fn broadcast_devices(s: &AppState, user: i64) {
    match s.connect.devices(&s.pool, user).await {
        Ok((devices, active)) => s.connect.broadcast(user, &Outgoing::Devices { devices, active }),
        Err(e) => tracing::warn!("Connect: az eszközlista nem olvasható: {e}"),
    }
}

fn db_error(e: &sqlx::Error) -> ConnectError {
    tracing::warn!("Connect: adatbázishiba: {e}");
    ConnectError { code: "server_error", message: "Szerverhiba; próbáld újra.".into() }
}

async fn handle(s: &AppState, me: &CurrentUser, peer: Peer, text: &str) -> Result<(), ConnectError> {
    let msg: Incoming = serde_json::from_str(text)
        .map_err(|e| ConnectError { code: "bad_message", message: format!("Érvénytelen üzenet: {e}") })?;
    match msg {
        Incoming::Hello { platform, output } => {
            let output = output.map(|o| o.chars().take(120).collect::<String>());
            s.connect.hello(peer, platform, output.clone());
            sqlx::query!("UPDATE sessions SET platform = $2, output = $3 WHERE id = $1", me.session_id, platform.as_str(), output)
                .execute(&s.pool)
                .await
                .map_err(|e| db_error(&e))?;
            broadcast_devices(s, me.id).await;
        }
        Incoming::Queue { revision, items } => {
            if items.len() > MAX_QUEUE {
                return Err(too_many());
            }
            let items = remote::resolve_queue(&s.pool, items).await.map_err(|e| db_error(&e))?;
            s.connect.set_queue(peer, revision, items);
        }
        Incoming::State(state) => {
            if s.connect.set_state(peer, state) {
                broadcast_devices(s, me.id).await;
            }
        }
        Incoming::Command { target, command } => {
            send_command(s, me.id, me.session_id, target, command).await?;
        }
        Incoming::Transfer { from, to } => {
            s.connect.transfer(me.id, from, to)?;
            broadcast_devices(s, me.id).await;
        }
    }
    Ok(())
}

fn too_many() -> ConnectError {
    ConnectError { code: "too_many_tracks", message: format!("Legfeljebb {MAX_QUEUE} szám küldhető egyszerre.") }
}

/// Parancs a felhasználó egy eszközének, a parancs számainak adataival.
async fn send_command(s: &AppState, user: i64, from: i64, target: i64, command: Command) -> Result<(), ConnectError> {
    if command.track_ids().len() > MAX_QUEUE {
        return Err(too_many());
    }
    let tracks = if command.track_ids().is_empty() {
        Vec::new()
    } else {
        remote::resolve_tracks(&s.pool, command.track_ids()).await.map_err(|e| db_error(&e))?
    };
    if s.connect.send_to(user, target, &Outgoing::Command { from, command, tracks }) {
        Ok(())
    } else {
        Err(ConnectError { code: "offline", message: "Az eszköz nem érhető el.".into() })
    }
}

/// A saját eszközeim: az app munkamenetei, a csatlakozottak lejátszási állapotával.
#[utoipa::path(get, path = "/api/connect/devices", tag = "Connect", operation_id = "connect_devices",
    responses((status = 200, body = ConnectDevices), (status = 401, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn devices(State(s): State<AppState>, Extension(me): Extension<CurrentUser>) -> ApiResult<Json<ConnectDevices>> {
    let enabled = settings::load(&s.pool).await?.connect_enabled;
    let (devices, active) = s.connect.devices(&s.pool, me.id).await?;
    Ok(Json(ConnectDevices { enabled, devices, active }))
}

/// Parancs egy csatlakozott eszköznek (szünet, folytatás, léptetés, tekerés, új sor…). A saját
/// eszközeidnek küldhetsz; az admin bárkiének.
#[utoipa::path(post, path = "/api/connect/devices/{id}/command", tag = "Connect", operation_id = "connect_command", request_body = Command,
    params(("id" = i64, Path, description = "Az eszköz (az app munkamenete)")),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)),
    security(("token" = []), ("cookie" = [])))]
pub async fn command(
    State(s): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<i64>,
    Json(command): Json<Command>,
) -> ApiResult<StatusCode> {
    let owner = s.connect.owner(id).filter(|o| *o == me.id || me.role == Role::Admin).ok_or_else(|| ApiError::not_found("eszköz"))?;
    match send_command(&s, owner, me.session_id, id, command).await {
        Ok(()) => Ok(StatusCode::NO_CONTENT),
        Err(e) if e.code == "offline" => Err(ApiError::not_found("eszköz")),
        Err(e) if e.code == "server_error" => Err(ApiError::internal(e.message)),
        Err(e) => Err(ApiError::bad_request(e.code, e.message)),
    }
}

/// Minden most csatlakozott eszköz, felhasználónként.
#[utoipa::path(get, path = "/api/connect/sessions", tag = "Connect", operation_id = "connect_sessions",
    responses((status = 200, body = Vec<ActiveDevice>), (status = 403, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn sessions(State(s): State<AppState>) -> ApiResult<Json<Vec<ActiveDevice>>> {
    let online = s.connect.all_online();
    let ids: Vec<i64> = online.iter().map(|d| d.session).collect();
    let rows = sqlx::query!(
        "SELECT s.id, s.device_name, u.username FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.id = ANY($1)",
        &ids
    )
    .fetch_all(&s.pool)
    .await?;
    let names: std::collections::HashMap<i64, (String, String)> = rows.into_iter().map(|r| (r.id, (r.device_name, r.username))).collect();
    Ok(Json(
        online
            .into_iter()
            .filter_map(|d| {
                let (name, username) = names.get(&d.session)?.clone();
                Some(ActiveDevice {
                    id: d.session,
                    user_id: d.user,
                    username,
                    name,
                    platform: d.platform,
                    output: d.output,
                    state: d.state,
                    track: d.track,
                })
            })
            .collect(),
    ))
}
