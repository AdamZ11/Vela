//! A figyelt zenemappák.

use std::path::{Path, PathBuf};

use axum::Json;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use crate::scan::store;

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: i64,
    /// A mappa a szerveren (Dockerben a konténeren belüli út, pl. `/zene/Hi-Res`).
    pub path: String,
    pub album_count: i64,
    pub track_count: i64,
    pub total_bytes: i64,
    pub last_scan_at: Option<DateTime<Utc>>,
    /// Az utolsó szkennelés hibája (pl. nem elérhető a meghajtó).
    pub last_scan_error: Option<String>,
    /// Olvashatatlan fájlok száma.
    pub problem_count: i64,
    /// Épp ezt szkenneli.
    pub scanning: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct NewFolder {
    /// Abszolút út a szerveren.
    pub path: String,
}

async fn folders(s: &AppState, id: Option<i64>) -> sqlx::Result<Vec<Folder>> {
    let current = s.scanner.status().running.and_then(|r| r.current_folder);
    let rows = sqlx::query!(
        r#"SELECT f.id, f.path, f.last_scan_at, f.last_scan_error,
                  (SELECT count(DISTINCT v.album_id) FROM album_versions v WHERE v.folder_id = f.id) AS "album_count!",
                  (SELECT count(*) FROM tracks t JOIN album_versions v ON v.id = t.version_id WHERE v.folder_id = f.id) AS "track_count!",
                  (SELECT COALESCE(sum(v.total_bytes), 0)::bigint FROM album_versions v WHERE v.folder_id = f.id) AS "total_bytes!",
                  (SELECT count(*) FROM scan_problems p WHERE p.folder_id = f.id) AS "problem_count!"
           FROM library_folders f WHERE $1::bigint IS NULL OR f.id = $1 ORDER BY f.path"#,
        id
    )
    .fetch_all(&s.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Folder {
            scanning: current.as_deref() == Some(r.path.as_str()),
            id: r.id,
            path: r.path,
            album_count: r.album_count,
            track_count: r.track_count,
            total_bytes: r.total_bytes,
            last_scan_at: r.last_scan_at,
            last_scan_error: r.last_scan_error,
            problem_count: r.problem_count,
        })
        .collect())
}

/// A figyelt mappák állapota.
#[utoipa::path(get, path = "/api/folders", tag = "Szkennelés", operation_id = "list_folders",
    responses((status = 200, body = Vec<Folder>)), security(("token" = []), ("cookie" = [])))]
pub async fn list(State(s): State<AppState>) -> ApiResult<Json<Vec<Folder>>> {
    Ok(Json(folders(&s, None).await?))
}

/// Normalizált út: a végéről leveszi az elválasztókat.
pub(crate) fn clean(path: &str) -> PathBuf {
    let trimmed = path.trim();
    let stripped = trimmed.trim_end_matches(['/', '\\']);
    PathBuf::from(if stripped.is_empty() || stripped.ends_with(':') { trimmed } else { stripped })
}

/// Új figyelt mappa; utána rögtön elindul a szkennelése (ha épp nem fut másik).
#[utoipa::path(post, path = "/api/folders", tag = "Szkennelés", request_body = NewFolder,
    responses(
        (status = 201, body = Folder),
        (status = 400, body = ErrorBody, description = "Nem abszolút út, vagy nem létező mappa"),
        (status = 409, body = ErrorBody, description = "Átfedés egy már figyelt mappával")),
    security(("token" = []), ("cookie" = [])))]
pub async fn add(State(s): State<AppState>, Json(body): Json<NewFolder>) -> ApiResult<(StatusCode, Json<Folder>)> {
    let path = clean(&body.path);
    if !path.is_absolute() {
        return Err(ApiError::bad_request("invalid_path", "Abszolút utat adj meg (pl. /zene/Hi-Res)."));
    }
    if !tokio::fs::metadata(&path).await.is_ok_and(|m| m.is_dir()) {
        return Err(ApiError::bad_request("path_not_found", format!("A szerveren nincs ilyen mappa: {}", path.display())));
    }
    let existing = sqlx::query_scalar!("SELECT path FROM library_folders").fetch_all(&s.pool).await?;
    if let Some(other) = existing.iter().find(|e| path.starts_with(e) || Path::new(e).starts_with(&path)) {
        return Err(ApiError::conflict("folder_overlap", format!("Átfedés a már figyelt mappával: {other}")));
    }
    let id = sqlx::query_scalar!("INSERT INTO library_folders (path) VALUES ($1) RETURNING id", store::path_str(&path))
        .fetch_one(&s.pool)
        .await?;
    if let Err(e) = s.scanner.start(Some(id), false).await {
        tracing::info!("az új mappa szkennelése most nem indult: {e}");
    }
    let folder = folders(&s, Some(id)).await?.pop().ok_or_else(|| ApiError::not_found("mappa"))?;
    Ok((StatusCode::CREATED, Json(folder)))
}

/// A mappa levétele: az albumai kikerülnek a zenetárból (a fájlokhoz nem nyúl).
#[utoipa::path(delete, path = "/api/folders/{id}", tag = "Szkennelés",
    params(("id" = i64, Path, description = "A mappa azonosítója")),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "Épp szkennel")),
    security(("token" = []), ("cookie" = [])))]
pub async fn remove(State(s): State<AppState>, UrlPath(id): UrlPath<i64>) -> ApiResult<StatusCode> {
    if s.scanner.status().running.is_some() {
        return Err(ApiError::conflict("scan_running", "Szkennelés közben nem vehető le mappa; állítsd le, vagy várd meg a végét."));
    }
    let deleted = sqlx::query!("DELETE FROM library_folders WHERE id = $1", id).execute(&s.pool).await?.rows_affected();
    if deleted == 0 {
        return Err(ApiError::not_found("mappa"));
    }
    store::remove_orphans(&s.pool).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Indításkor: a beállításban megadott mappák felvétele, ha még nincsenek meg.
pub async fn ensure(pool: &PgPool, paths: &[PathBuf]) -> sqlx::Result<()> {
    for p in paths {
        let path = store::path_str(&clean(&p.to_string_lossy()));
        let added = sqlx::query!("INSERT INTO library_folders (path) VALUES ($1) ON CONFLICT (path) DO NOTHING", path)
            .execute(pool)
            .await?
            .rows_affected();
        if added > 0 {
            tracing::info!("új figyelt mappa: {path}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn trailing_separators_go() {
        assert_eq!(clean(" /zene/Hi-Res/ "), std::path::PathBuf::from("/zene/Hi-Res"));
        assert_eq!(clean("/"), std::path::PathBuf::from("/"));
        assert_eq!(clean("D:\\Zene\\"), std::path::PathBuf::from("D:\\Zene"));
        assert_eq!(clean("D:\\"), std::path::PathBuf::from("D:\\"));
    }
}
