//! A HTTP API (JSON). A leírása OpenAPI formában: [`ApiDoc`], a repóban `api/openapi.json`.
//!
//! Hitelesítés: `Authorization: Bearer <token>`. Most egyetlen admin-token van; a
//! felhasználók és a belépés a következő lépésben jönnek. Token nélkül csak az
//! `/api/health` és a borítók érhetők el.

pub mod error;
pub mod folders;
pub mod issues;
pub mod library;
pub mod media;
pub mod scan;
pub mod server;

use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{delete, get, post};
use sqlx::PgPool;
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};

use crate::covers::CoverStore;
use crate::scan::Scanner;
use error::ApiError;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub scanner: Arc<Scanner>,
    pub covers: Arc<CoverStore>,
    pub admin_token: Arc<str>,
    pub started: Instant,
}

pub fn router(state: AppState) -> Router {
    let protected = Router::new()
        .route("/api/server", get(server::info))
        .route("/api/folders", get(folders::list).post(folders::add))
        .route("/api/folders/{id}", delete(folders::remove))
        .route("/api/scan", get(scan::status).post(scan::start))
        .route("/api/scan/stop", post(scan::stop))
        .route("/api/albums", get(library::albums))
        .route("/api/albums/{id}", get(library::album))
        .route("/api/albums/{id}/merge", post(issues::merge))
        .route("/api/versions/{id}/detach", post(issues::detach))
        .route("/api/artists", get(library::artists))
        .route("/api/artists/{id}", get(library::artist))
        .route("/api/tracks/{id}", get(library::track))
        .route("/api/tracks/{id}/stream", get(media::stream))
        .route("/api/search", get(library::search))
        .route("/api/library/issues", get(issues::list))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth));
    Router::new()
        .route("/api/health", get(server::health))
        .route("/api/covers/{id}", get(media::cover))
        .merge(protected)
        .fallback(|| async { ApiError::not_found("végpont") })
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Időben állandó összehasonlítás (a token ne legyen kitalálható a válaszidőből).
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn auth(State(s): State<AppState>, req: Request, next: Next) -> Result<Response, ApiError> {
    let token = req.headers().get(AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    match token {
        Some(t) if same(t.trim().as_bytes(), s.admin_token.as_bytes()) => Ok(next.run(req).await),
        _ => Err(ApiError::unauthorized()),
    }
}

#[derive(OpenApi)]
#[openapi(
    info(title = "Vela API", description = "A Vela zeneszerver API-ja: zenetár, szkennelés, lejátszás."),
    paths(
        server::health, server::info,
        folders::list, folders::add, folders::remove,
        scan::status, scan::start, scan::stop,
        library::albums, library::album, library::artists, library::artist, library::track, library::search,
        media::stream, media::cover,
        issues::list, issues::merge, issues::detach,
    ),
    modifiers(&Security),
    tags(
        (name = "Szerver"), (name = "Zenetár", description = "Albumok, előadók, számok, keresés"),
        (name = "Lejátszás", description = "Hangfájlok és borítók"), (name = "Szkennelés", description = "Figyelt mappák és szkennelés"),
        (name = "Javítás", description = "Javításra váró tételek, albumok összevonása")
    )
)]
pub struct ApiDoc;

struct Security;

impl utoipa::Modify for Security {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme("token", SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build()));
    }
}

/// Az OpenAPI leírás JSON-ban (a repóban: `api/openapi.json`).
pub fn openapi_json() -> String {
    let mut doc = ApiDoc::openapi();
    doc.info.version = env!("CARGO_PKG_VERSION").into();
    doc.to_pretty_json().expect("openapi") + "\n"
}

#[cfg(test)]
mod tests {
    #[test]
    fn constant_time_compare() {
        assert!(super::same(b"abc", b"abc"));
        assert!(!super::same(b"abc", b"abd"));
        assert!(!super::same(b"abc", b"abcd"));
    }
}
