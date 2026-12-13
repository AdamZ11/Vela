//! A szerver állapota.

use axum::Json;
use axum::extract::State;
use serde::Serialize;
use utoipa::ToSchema;

use super::AppState;
use super::error::ApiResult;

#[derive(Debug, Serialize, ToSchema)]
pub struct Health {
    /// Mindig `ok`, ha a szerver válaszol.
    pub status: String,
    pub version: String,
    /// A szerver neve (`VELA_NAME`), a belépőképernyőkhöz.
    pub name: String,
    /// Az elérhető átkódolt formátumok a stream végpont `format` paraméteréhez (`flac`,
    /// `opus256`, `opus128`); üres, ha a szerveren nincs ffmpeg.
    pub transcoding: Vec<String>,
}

/// Él-e a szerver (token nélkül hívható).
#[utoipa::path(get, path = "/api/health", tag = "Szerver", responses((status = 200, body = Health)))]
pub async fn health(State(s): State<AppState>) -> Json<Health> {
    Json(Health {
        status: "ok".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        name: s.name.to_string(),
        transcoding: transcoding(&s),
    })
}

/// Az elérhető átkódolt formátumok (`flac`, `opus256`, `opus128`).
fn transcoding(s: &AppState) -> Vec<String> {
    s.transcoder.as_ref().map(|t| t.profiles().iter().map(|p| p.as_str().to_owned()).collect()).unwrap_or_default()
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStats {
    /// Albumelőadók.
    pub artists: i64,
    pub albums: i64,
    pub versions: i64,
    pub tracks: i64,
    pub total_bytes: i64,
    pub duration_ms: i64,
}

/// Hány szám van egy minőségi osztályban.
#[derive(Debug, Serialize, ToSchema)]
pub struct QualityShare {
    /// `hires` | `cd` | `dsd`
    pub quality: String,
    pub tracks: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    /// A szerver neve (`VELA_NAME`).
    pub name: String,
    pub version: String,
    pub uptime_secs: u64,
    pub library: LibraryStats,
    /// A számok megoszlása minőség szerint, a leggyakoribbal kezdve.
    pub qualities: Vec<QualityShare>,
    /// Az elérhető átkódolt formátumok; üres, ha nincs ffmpeg.
    pub transcoding: Vec<String>,
}

/// A szerver adatai és a zenetár számai (az admin áttekintő oldalához).
#[utoipa::path(get, path = "/api/server", tag = "Szerver",
    responses((status = 200, body = ServerInfo)), security(("token" = []), ("cookie" = [])))]
pub async fn info(State(s): State<AppState>) -> ApiResult<Json<ServerInfo>> {
    let r = sqlx::query!(
        r#"SELECT (SELECT count(DISTINCT artist_id) FROM album_versions) AS "artists!",
                  (SELECT count(*) FROM albums) AS "albums!",
                  (SELECT count(*) FROM album_versions) AS "versions!",
                  (SELECT count(*) FROM tracks) AS "tracks!",
                  (SELECT COALESCE(sum(total_bytes), 0)::bigint FROM album_versions) AS "total_bytes!",
                  (SELECT COALESCE(sum(duration_ms), 0)::bigint FROM album_versions) AS "duration_ms!""#
    )
    .fetch_one(&s.pool)
    .await?;
    let qualities = sqlx::query_as!(QualityShare, r#"SELECT quality, count(*) AS "tracks!" FROM tracks GROUP BY quality ORDER BY 2 DESC, 1"#)
        .fetch_all(&s.pool)
        .await?;
    Ok(Json(ServerInfo {
        name: s.name.to_string(),
        qualities,
        version: env!("CARGO_PKG_VERSION").into(),
        uptime_secs: s.started.elapsed().as_secs(),
        transcoding: transcoding(&s),
        library: LibraryStats {
            artists: r.artists,
            albums: r.albums,
            versions: r.versions,
            tracks: r.tracks,
            total_bytes: r.total_bytes,
            duration_ms: r.duration_ms,
        },
    }))
}
