//! A HTTP API (JSON). A leírása OpenAPI formában: [`ApiDoc`], a repóban `api/openapi.json`.
//!
//! Hitelesítés: bejelentkezéskor eszközönkénti munkamenet készül ([`account`]); a token az
//! `Authorization: Bearer` fejlécben (appok) vagy a `vela_session` sütiben (webes admin) jön.
//! Csoportok:
//! - nyilvános: `/api/health`, a borítók, az első admin beállítása, a bejelentkezés, és a
//!   párosítás új eszköz felőli lépései;
//! - saját fiók (ideiglenes jelszóval is elérhető, hogy le lehessen cserélni);
//! - zenetár, lejátszás, listák, kedvencek, előzmények, párosítás: bármely felhasználó;
//! - kezelés (mappák, szkennelés, javítás, felhasználók, beállítások, frissítés): csak admin;
//! - az elemző konténer végpontjai (`/api/analyzer/…`): az elemző saját tokenjével.

pub mod account;
pub mod analysis;
pub mod artist_info;
pub mod automix;
pub mod browse;
pub mod connect;
pub mod error;
pub mod favorites;
pub mod folders;
pub mod history;
pub mod issues;
pub mod library;
pub mod lyrics;
pub mod media;
pub mod metadata;
pub mod pairing;
pub mod playlists;
pub mod recommend;
pub mod scan;
pub mod videos;
pub mod server;
pub mod settings;
pub mod update;
pub mod users;
pub mod web;

use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use sqlx::PgPool;
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};

use crate::auth::Auth;
use crate::covers::CoverStore;
use crate::pair::Pairing;
use crate::scan::Scanner;
use crate::transcode::Transcoder;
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
    /// A függő párosítási kódok.
    pub pairing: Arc<Pairing>,
    /// Az átkódoló, ha van megfelelő ffmpeg.
    pub transcoder: Option<Arc<Transcoder>>,
    /// Az online dalszövegek forrása (csak akkor kérdezzük, ha a beállításokban be van kapcsolva).
    pub lrclib: Arc<crate::lyrics::Lrclib>,
    /// Az online metaadatok forrása (csak az admin kérésére, ha be van kapcsolva).
    pub musicbrainz: Arc<crate::metadata::MusicBrainz>,
    /// Wikidata és Wikipédia az előadói adatokhoz.
    pub wiki: Arc<crate::artist_info::Wiki>,
    /// Egyszerre egy előadó adatait tölti le a szerver (a rátakorlát és a dupla letöltés miatt).
    pub artist_info_lock: Arc<tokio::sync::Mutex<()>>,
    /// A zeneelemzés: az elemző tokenje, az elemzők és a lejátszás figyelése.
    pub analyzer: Arc<crate::analysis::Analyzer>,
    /// A napi mixek felhasználónként (egy napig).
    pub mixes: Arc<crate::recommend::MixCache>,
    /// A Vela Connect kapcsolatai.
    pub connect: Arc<crate::remote::Hub>,
    /// A szerver frissítése (a webes admin Frissítés oldala).
    pub updater: Arc<crate::update::Updater>,
    /// A videoklipek és koncertfelvételek.
    pub videos: Arc<crate::video::VideoLibrary>,
    /// A számok hullámformája az idősávhoz.
    pub waveforms: Arc<crate::waveform::Waveforms>,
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
        .route("/api/home", get(history::home))
        .route("/api/albums", get(library::albums))
        .route("/api/albums/{id}", get(library::album))
        .route("/api/artists", get(library::artists))
        .route("/api/artists/letters", get(library::artist_letters))
        .route("/api/artists/{id}", get(library::artist))
        .route("/api/artists/{id}/info", get(artist_info::artist_info))
        .route("/api/artists/{id}/similar", get(library::similar_artists))
        .route("/api/artists/{id}/top", get(library::artist_top_tracks))
        .route("/api/tracks", get(library::tracks))
        .route("/api/tracks/{id}", get(library::track))
        .route("/api/tracks/{id}/stream", get(media::stream))
        .route("/api/tracks/{id}/lyrics", get(lyrics::track_lyrics))
        .route("/api/tracks/{id}/waveform", get(media::waveform))
        .route("/api/search", get(library::search))
        .route("/api/browse", get(browse::browse))
        .route("/api/browse/tracks", get(browse::folder_tracks))
        .route("/api/playlists", get(playlists::list).post(playlists::create))
        .route("/api/playlists/{id}", get(playlists::detail).patch(playlists::update).delete(playlists::delete))
        .route("/api/playlists/{id}/items", post(playlists::add_items))
        .route("/api/playlists/{id}/items/{item}", delete(playlists::remove_item))
        .route("/api/playlists/{id}/items/{item}/move", post(playlists::move_item))
        .route("/api/favorites", get(favorites::ids))
        .route("/api/favorites/tracks", get(favorites::tracks))
        .route("/api/favorites/tracks/{id}", put(favorites::add_track).delete(favorites::remove_track))
        .route("/api/favorites/albums", get(favorites::albums))
        .route("/api/favorites/albums/{id}", put(favorites::add_album).delete(favorites::remove_album))
        .route("/api/plays", post(history::report))
        .route("/api/history", get(history::list))
        .route("/api/automix/plan", post(automix::plan))
        .route("/api/discover", get(recommend::discover))
        .route("/api/mixes", post(recommend::mood_mix))
        .route("/api/mixes/{mood}", get(recommend::daily_mix))
        .route("/api/radio", post(recommend::radio))
        .route("/api/recommendations/continue", post(recommend::continue_queue))
        .route("/api/recommendations/feedback", post(recommend::feedback))
        .route("/api/recommendations/feedback/{id}", delete(recommend::undo_feedback))
        .route("/api/tracks/{id}/similar", get(recommend::similar))
        .route("/api/videos", get(videos::list))
        .route("/api/videos/{id}", get(videos::get_video))
        .route("/api/videos/{id}/file", get(videos::file))
        .route("/api/videos/{id}/file/{name}", get(videos::file_named))
        .route("/api/videos/{id}/audio", get(videos::audio))
        .route("/api/videos/{id}/frame", get(videos::frame))
        .route("/api/connect", get(connect::socket))
        .route("/api/connect/devices", get(connect::devices))
        .route("/api/connect/devices/{id}/command", post(connect::command))
        .route("/api/pair/grants", post(pairing::create_grant))
        .route("/api/pair/grants/{code}", get(pairing::grant_status))
        .route("/api/pair/requests/{code}", get(pairing::request_info))
        .route("/api/pair/requests/{code}/approve", post(pairing::approve))
        .route("/api/pair/requests/{code}/reject", post(pairing::reject))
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
        .route("/api/settings", get(settings::get_settings).patch(settings::update_settings))
        .route("/api/update", get(update::update_status).post(update::start_update))
        .route("/api/update/check", post(update::check_update))
        .route("/api/metadata/albums", get(metadata::metadata_albums))
        .route(
            "/api/metadata/albums/{id}",
            get(metadata::album_metadata).put(metadata::update_album_metadata).delete(metadata::reset_album_metadata),
        )
        .route("/api/metadata/albums/{id}/matches", get(metadata::album_matches))
        .route("/api/metadata/covers", post(metadata::upload_cover).layer(DefaultBodyLimit::max(metadata::MAX_COVER_UPLOAD)))
        .route("/api/metadata/releases/{mbid}", get(metadata::musicbrainz_release))
        .route("/api/metadata/releases/{mbid}/cover", get(metadata::release_cover))
        .route("/api/analysis", get(analysis::analysis_status))
        .route("/api/analysis/reanalyze", post(analysis::reanalyze))
        .route("/api/analysis/map", get(analysis::library_map))
        .route("/api/connect/sessions", get(connect::sessions))
        .route("/api/video-folders", get(videos::list_folders).post(videos::add_folder))
        .route("/api/video-folders/{id}", delete(videos::remove_folder))
        .route("/api/videos/scan", get(videos::scan_status).post(videos::start_scan))
        .route("/api/videos/{id}/edit", axum::routing::patch(videos::patch))
        .route("/api/videos/{id}/chapters", put(videos::set_chapters))
        .route("/api/videos/{id}/chapters/detect", post(videos::detect_chapters))
        .route_layer(middleware::from_fn(account::require_admin));
    let protected = account.merge(listener).merge(admin).route_layer(middleware::from_fn_with_state(state.clone(), account::authenticate));
    let analyzer = Router::new()
        .route("/api/analyzer/claim", post(analysis::claim))
        .route("/api/analyzer/tracks/{id}/file", get(analysis::track_file))
        .route("/api/analyzer/tracks/{id}/signal", put(analysis::submit_signal))
        .route("/api/analyzer/tracks/{id}/model", put(analysis::submit_model))
        .route_layer(middleware::from_fn_with_state(state.clone(), analysis::require_analyzer));
    Router::new()
        .route("/api/health", get(server::health))
        .route("/api/covers/{id}", get(media::cover))
        .route("/api/setup", get(account::setup_status).post(account::setup))
        .route("/api/auth/login", post(account::login))
        .route("/api/pair/redeem", post(pairing::redeem))
        .route("/api/pair/requests", post(pairing::create_request))
        .route("/api/pair/requests/claim", post(pairing::claim))
        .merge(protected)
        .merge(analyzer)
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
        server::health, server::info, settings::get_settings, settings::update_settings,
        update::update_status, update::check_update, update::start_update,
        account::setup_status, account::setup, account::login, account::logout,
        account::me, account::update_me, account::change_password, account::my_sessions, account::revoke_my_session,
        users::list, users::create, users::update, users::reset_password, users::delete, users::sessions, users::revoke_session,
        folders::list, folders::add, folders::remove,
        scan::status, scan::start, scan::stop,
        pairing::create_grant, pairing::grant_status, pairing::redeem,
        pairing::create_request, pairing::claim, pairing::request_info, pairing::approve, pairing::reject,
        history::home,
        library::albums, library::album, library::artists, library::artist_letters, library::artist, library::similar_artists, library::artist_top_tracks,
        artist_info::artist_info,
        library::tracks, library::track, library::search, lyrics::track_lyrics, media::waveform,
        browse::browse, browse::folder_tracks,
        playlists::list, playlists::create, playlists::detail, playlists::update, playlists::delete,
        playlists::add_items, playlists::move_item, playlists::remove_item,
        favorites::ids, favorites::tracks, favorites::albums,
        favorites::add_track, favorites::remove_track, favorites::add_album, favorites::remove_album,
        history::report, history::list,
        recommend::discover, recommend::daily_mix, recommend::mood_mix, recommend::radio, recommend::continue_queue,
        recommend::similar, recommend::feedback, recommend::undo_feedback,
        automix::plan,
        connect::devices, connect::command, connect::sessions,
        media::stream, media::cover,
        videos::list, videos::get_video, videos::file, videos::audio, videos::frame, videos::list_folders, videos::add_folder, videos::remove_folder,
        videos::scan_status, videos::start_scan, videos::patch, videos::set_chapters, videos::detect_chapters,
        issues::list, issues::merge, issues::detach,
        metadata::metadata_albums, metadata::album_metadata, metadata::update_album_metadata, metadata::reset_album_metadata,
        metadata::album_matches, metadata::upload_cover, metadata::musicbrainz_release, metadata::release_cover,
        analysis::analysis_status, analysis::reanalyze, analysis::library_map,
        analysis::claim, analysis::track_file, analysis::submit_signal, analysis::submit_model,
    ),
    modifiers(&Security),
    tags(
        (name = "Szerver"),
        (name = "Fiók", description = "Első beállítás, bejelentkezés, saját fiók és eszközök"),
        (name = "Párosítás", description = "Belépés jelszó nélkül egy bejelentkezett eszköz kódjával (QR-kód)"),
        (name = "Felhasználók", description = "Felhasználók és eszközök kezelése (admin)"),
        (name = "Zenetár", description = "Albumok, előadók, számok, mappák, keresés"),
        (name = "Listák", description = "Saját lejátszási listák"),
        (name = "Kedvencek", description = "Kedvenc számok és albumok"),
        (name = "Előzmények", description = "Lejátszási előzmények és a kezdőlap"),
        (name = "Ajánló", description = "Napi mixek, végtelen rádió, automatikus folytatás, hasonló számok, hangulat-mix"),
        (name = "Automix", description = "DJ-szerű átmenetek a lejátszási sorhoz: ütemre igazítva, tempó- és hangnem-illesztéssel"),
        (name = "Connect", description = "Az appok látják és vezérlik egymást, átadhatják a lejátszást (a WebSocket: GET /api/connect)"),
        (name = "Lejátszás", description = "Hangfájlok (eredeti vagy átkódolt) és borítók"),
        (name = "Videók", description = "Videoklipek és koncertfelvételek: a videó, a hangsáv (a hangmotornak) és a fejezetek"),
        (name = "Szkennelés", description = "Figyelt mappák és szkennelés (admin)"),
        (name = "Javítás", description = "Javításra váró tételek, albumok összevonása (admin)"),
        (name = "Metaadatok", description = "Album- és számadatok, borítók javítása; online egyeztetés a MusicBrainzzel (admin)"),
        (name = "Zeneelemzés", description = "A zeneelemzés állása, újraelemzés, a zenetár térképe (admin)"),
        (name = "Elemző", description = "Az elemző konténer végpontjai: munka, hangfájl, eredmény (az elemző tokenjével)")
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
        components.add_security_scheme(
            "analyzer",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .description(Some("Az elemző tokenje (VELA_ANALYZER_TOKEN, vagy a szerver adatmappájában az analyzer-token fájl)"))
                    .build(),
            ),
        );
    }
}

/// Az OpenAPI leírás JSON-ban (a repóban: `api/openapi.json`).
pub fn openapi_json() -> String {
    let mut doc = ApiDoc::openapi();
    doc.info.version = env!("CARGO_PKG_VERSION").into();
    doc.to_pretty_json().expect("openapi") + "\n"
}
