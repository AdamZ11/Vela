//! A HTTP API (JSON). A leírása OpenAPI formában: [`ApiDoc`], a repóban `api/openapi.json`.
//!
//! Hitelesítés: bejelentkezéskor eszközönkénti munkamenet készül ([`account`]); a token az
//! `Authorization: Bearer` fejlécben (appok) vagy a `vela_session` sütiben (webes admin) jön.
//! Csoportok:
//! - nyilvános: `/api/health`, a borítók, az első admin beállítása, a bejelentkezés;
//! - saját fiók (ideiglenes jelszóval is elérhető, hogy le lehessen cserélni);
//! - zenetár és lejátszás: bármely felhasználó;
//! - kezelés (mappák, szkennelés, javítás, felhasználók): csak admin.

pub mod account;
pub mod error;
pub mod folders;
pub mod issues;
pub mod library;
pub mod media;
pub mod scan;
pub mod server;
pub mod users;
pub mod web;

use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::extract::{Request, State};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use sqlx::PgPool;
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};

use crate::auth::Auth;
use crate::covers::CoverStore;
use crate::scan::Scanner;
use error::ApiError;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub scanner: Arc<Scanner>,
    pub covers: Arc<CoverStore>,
    pub auth: Arc<Auth>,
    pub started: Instant,
    /// A szerver neve (`VELA_NAME`).
    pub name: Arc<str>,
    /// A napi szkennelés ideje, ha be van kapcsolva.
    pub scan_at: Option<chrono::NaiveTime>,
    /// A webes admin felület, ha van (`VELA_WEB_DIR`).
    pub web: Option<Arc<web::WebUi>>,
}

pub fn router(state: AppState) -> Router {
    let account = Router::new()
        .route("/api/auth/logout", post(account::logout))
        .route("/api/me", get(account::me).patch(account::update_me))
        .route("/api/me/password", post(account::change_password))
        .route("/api/me/sessions", get(account::my_sessions))
        .route("/api/me/sessions/{id}", delete(account::revoke_my_session));
    let listener = Router::new()
        .route("/api/server", get(server::info))
        .route("/api/albums", get(library::albums))
        .route("/api/albums/{id}", get(library::album))
        .route("/api/artists", get(library::artists))
        .route("/api/artists/{id}", get(library::artist))
        .route("/api/tracks/{id}", get(library::track))
        .route("/api/tracks/{id}/stream", get(media::stream))
        .route("/api/search", get(library::search))
        .route_layer(middleware::from_fn(account::require_user));
    let admin = Router::new()
        .route("/api/folders", get(folders::list).post(folders::add))
        .route("/api/folders/{id}", delete(folders::remove))
        .route("/api/scan", get(scan::status).post(scan::start))
        .route("/api/scan/stop", post(scan::stop))
        .route("/api/albums/{id}/merge", post(issues::merge))
        .route("/api/versions/{id}/detach", post(issues::detach))
        .route("/api/library/issues", get(issues::list))
        .route("/api/users", get(users::list).post(users::create))
        .route("/api/users/{id}", axum::routing::patch(users::update).delete(users::delete))
        .route("/api/users/{id}/password", post(users::reset_password))
        .route("/api/sessions", get(users::sessions))
        .route("/api/sessions/{id}", delete(users::revoke_session))
        .route_layer(middleware::from_fn(account::require_admin));
    let protected = account.merge(listener).merge(admin).route_layer(middleware::from_fn_with_state(state.clone(), account::authenticate));
    Router::new()
        .route("/api/health", get(server::health))
        .route("/api/covers/{id}", get(media::cover))
        .route("/api/setup", get(account::setup_status).post(account::setup))
        .route("/api/auth/login", post(account::login))
        .merge(protected)
        .fallback(fallback)
        .layer(middleware::map_response(error::json_errors))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Ismeretlen `/api/…` cím: JSON-hiba; minden más a webes felületé (ha van).
async fn fallback(State(s): State<AppState>, req: Request) -> Response {
    let path = req.uri().path();
    if path == "/api" || path.starts_with("/api/") {
        return ApiError::not_found("végpont").into_response();
    }
    match &s.web {
        Some(web) => web.serve(req).await,
        None => ApiError::not_found("oldal (a webes felület nincs beállítva: VELA_WEB_DIR)").into_response(),
    }
}

#[derive(OpenApi)]
#[openapi(
    info(title = "Vela API", description = "A Vela zeneszerver API-ja: fiókok, zenetár, szkennelés, lejátszás."),
    paths(
        server::health, server::info,
        account::setup_status, account::setup, account::login, account::logout,
        account::me, account::update_me, account::change_password, account::my_sessions, account::revoke_my_session,
        users::list, users::create, users::update, users::reset_password, users::delete, users::sessions, users::revoke_session,
        folders::list, folders::add, folders::remove,
        scan::status, scan::start, scan::stop,
        library::albums, library::album, library::artists, library::artist, library::track, library::search,
        media::stream, media::cover,
        issues::list, issues::merge, issues::detach,
    ),
    modifiers(&Security),
    tags(
        (name = "Szerver"),
        (name = "Fiók", description = "Első beállítás, bejelentkezés, saját fiók és eszközök"),
        (name = "Felhasználók", description = "Felhasználók és eszközök kezelése (admin)"),
        (name = "Zenetár", description = "Albumok, előadók, számok, keresés"),
        (name = "Lejátszás", description = "Hangfájlok és borítók"),
        (name = "Szkennelés", description = "Figyelt mappák és szkennelés (admin)"),
        (name = "Javítás", description = "Javításra váró tételek, albumok összevonása (admin)")
    )
)]
pub struct ApiDoc;

struct Security;

impl utoipa::Modify for Security {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "token",
            SecurityScheme::Http(
                HttpBuilder::new().scheme(HttpAuthScheme::Bearer).description(Some("Az appok munkamenet-tokenje (bejelentkezéskor kapják)")).build(),
            ),
        );
        components.add_security_scheme(
            "cookie",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::with_description(account::COOKIE_NAME, "A webes admin munkamenete (HttpOnly süti)"))),
        );
    }
}

/// Az OpenAPI leírás JSON-ban (a repóban: `api/openapi.json`).
pub fn openapi_json() -> String {
    let mut doc = ApiDoc::openapi();
    doc.info.version = env!("CARGO_PKG_VERSION").into();
    doc.to_pretty_json().expect("openapi") + "\n"
}
