//! Mappák böngészése: a zenetár úgy, ahogy a lemezen van (a figyelt mappák szerkezete). A
//! hallgatók is használhatják; csak a beolvasott hangfájlokat mutatja, a figyelt mappákon
//! kívülre nem lát.

use axum::Json;
use axum::extract::{Query, State};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::AppState;
use super::error::{ApiError, ApiResult, ErrorBody};
use super::library::{Track, label, track_details};

/// Egy mappa lejátszásakor legfeljebb ennyi szám jön.
pub const MAX_FOLDER_TRACKS: i64 = 5000;

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    /// A mappa neve (figyelt mappánál a teljes út).
    pub name: String,
    /// A teljes út a szerveren: ezzel lehet tovább böngészni.
    pub path: String,
    /// A számok száma a mappában és az almappáiban.
    pub track_count: i64,
    pub total_bytes: i64,
    /// A legjobb minőségű szám formátuma, pl. „DSD128”, „FLAC 24/96”.
    pub format: Option<String>,
    /// dsd | hires | cd
    pub quality: Option<String>,
    /// A mappában lévő album borítója, ha van.
    pub cover: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BrowseResult {
    /// A böngészett mappa; a figyelt mappák listájánál üres.
    pub path: Option<String>,
    /// A szülőmappa; figyelt mappánál és a listánál nincs (onnan a figyelt mappák listája jön).
    pub parent: Option<String>,
    /// Az a figyelt mappa, amelyikben ez van.
    pub root: Option<String>,
    /// Az elérési út részei a morzsamenühöz (a figyelt mappától).
    pub breadcrumbs: Vec<FolderCrumb>,
    pub folders: Vec<FolderEntry>,
    /// A közvetlenül ebben a mappában lévő számok, fájlnév szerint.
    pub tracks: Vec<Track>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FolderCrumb {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BrowseQuery {
    /// A mappa a szerveren; ha nincs megadva, a figyelt mappák listája jön.
    pub path: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FolderTracksQuery {
    pub path: String,
}

/// Egy figyelt mappán belüli út: a figyelt mappa és az elválasztójel.
struct Located {
    path: String,
    root: String,
    sep: char,
}

fn separator(root: &str) -> char {
    if root.contains('\\') && !root.contains('/') { '\\' } else { '/' }
}

fn trim_path(p: &str) -> &str {
    let t = p.trim();
    let stripped = t.trim_end_matches(['/', '\\']);
    if stripped.is_empty() { t } else { stripped }
}

/// Melyik figyelt mappában van az út (a `..` részeket tartalmazó utat elutasítja).
fn locate(path: &str, roots: &[String]) -> Option<Located> {
    let path = trim_path(path);
    if path.split(['/', '\\']).any(|seg| seg == "..") {
        return None;
    }
    roots.iter().find_map(|root| {
        let root_t = trim_path(root);
        let sep = separator(root_t);
        let inside = path == root_t || path.strip_prefix(root_t).is_some_and(|rest| rest.starts_with(sep));
        inside.then(|| Located { path: path.to_owned(), root: root_t.to_owned(), sep })
    })
}

fn crumbs(loc: &Located) -> Vec<FolderCrumb> {
    let mut out = vec![FolderCrumb { name: loc.root.clone(), path: loc.root.clone() }];
    let rest = loc.path.strip_prefix(&loc.root).unwrap_or("");
    let mut current = loc.root.clone();
    for seg in rest.split(loc.sep).filter(|s| !s.is_empty()) {
        current.push(loc.sep);
        current.push_str(seg);
        out.push(FolderCrumb { name: seg.to_owned(), path: current.clone() });
    }
    out
}

async fn roots(s: &AppState) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar!("SELECT path FROM library_folders ORDER BY path").fetch_all(&s.pool).await
}

/// Egy mappa tartalma: almappák (összesítve) és a benne lévő számok. Út nélkül a figyelt
/// mappák listája.
#[utoipa::path(get, path = "/api/browse", tag = "Zenetár", operation_id = "browse_folder", params(BrowseQuery),
    responses((status = 200, body = BrowseResult), (status = 404, body = ErrorBody, description = "Nincs ilyen mappa a zenetárban")),
    security(("token" = []), ("cookie" = [])))]
pub async fn browse(State(s): State<AppState>, Query(q): Query<BrowseQuery>) -> ApiResult<Json<BrowseResult>> {
    let Some(path) = q.path.as_deref().filter(|p| !p.trim().is_empty()) else {
        let rows = sqlx::query!(
            r#"SELECT f.path, count(t.id) AS "track_count!", COALESCE(sum(t.file_size), 0)::bigint AS "total_bytes!",
                      (array_agg(t.codec ORDER BY quality_rank(t.quality) DESC, t.sample_rate DESC, t.bits DESC NULLS LAST)
                         FILTER (WHERE t.id IS NOT NULL))[1] AS codec,
                      (array_agg(t.sample_rate ORDER BY quality_rank(t.quality) DESC, t.sample_rate DESC, t.bits DESC NULLS LAST)
                         FILTER (WHERE t.id IS NOT NULL))[1] AS sample_rate,
                      (array_agg(t.bits ORDER BY quality_rank(t.quality) DESC, t.sample_rate DESC, t.bits DESC NULLS LAST)
                         FILTER (WHERE t.id IS NOT NULL))[1] AS bits,
                      (array_agg(t.dsd ORDER BY quality_rank(t.quality) DESC, t.sample_rate DESC, t.bits DESC NULLS LAST)
                         FILTER (WHERE t.id IS NOT NULL))[1] AS dsd,
                      (array_agg(t.quality ORDER BY quality_rank(t.quality) DESC) FILTER (WHERE t.id IS NOT NULL))[1] AS quality
               FROM library_folders f
               LEFT JOIN album_versions v ON v.folder_id = f.id
               LEFT JOIN tracks t ON t.version_id = v.id
               GROUP BY f.id ORDER BY f.path"#
        )
        .fetch_all(&s.pool)
        .await?;
        let folders = rows
            .into_iter()
            .map(|r| FolderEntry {
                name: r.path.clone(),
                format: r.codec.as_deref().zip(r.sample_rate).map(|(c, rate)| label(c, rate, r.bits, r.dsd.unwrap_or(false))),
                path: r.path,
                track_count: r.track_count,
                total_bytes: r.total_bytes,
                quality: r.quality,
                cover: None,
            })
            .collect();
        return Ok(Json(BrowseResult { path: None, parent: None, root: None, breadcrumbs: vec![], folders, tracks: vec![] }));
    };
    let loc = locate(path, &roots(&s).await?).ok_or_else(|| ApiError::not_found("mappa a zenetárban"))?;
    let prefix = format!("{}{}", loc.path, loc.sep);
    let sep = loc.sep.to_string();
    let rows = sqlx::query!(
        r#"SELECT d.name AS "name!", d.track_count AS "track_count!", d.total_bytes AS "total_bytes!", d.codec AS "codec!",
                  d.sample_rate AS "sample_rate!", d.bits, d.dsd AS "dsd!", d.quality AS "quality!",
                  (SELECT v.cover_hash FROM album_versions v
                   WHERE v.cover_hash IS NOT NULL AND (v.dir = $1 || d.name OR left(v.dir, length($1 || d.name || $2)) = $1 || d.name || $2)
                   ORDER BY length(v.dir), v.id LIMIT 1) AS cover
           FROM (SELECT split_part(substr(t.path, length($1) + 1), $2, 1) AS name, count(*) AS track_count,
                        COALESCE(sum(t.file_size), 0)::bigint AS total_bytes,
                        (array_agg(t.codec ORDER BY quality_rank(t.quality) DESC, t.sample_rate DESC, t.bits DESC NULLS LAST))[1] AS codec,
                        (array_agg(t.sample_rate ORDER BY quality_rank(t.quality) DESC, t.sample_rate DESC, t.bits DESC NULLS LAST))[1] AS sample_rate,
                        (array_agg(t.bits ORDER BY quality_rank(t.quality) DESC, t.sample_rate DESC, t.bits DESC NULLS LAST))[1] AS bits,
                        (array_agg(t.dsd ORDER BY quality_rank(t.quality) DESC, t.sample_rate DESC, t.bits DESC NULLS LAST))[1] AS dsd,
                        (array_agg(t.quality ORDER BY quality_rank(t.quality) DESC))[1] AS quality
                 FROM tracks t
                 WHERE left(t.path, length($1)) = $1 AND strpos(substr(t.path, length($1) + 1), $2) > 0
                 GROUP BY 1) d
           ORDER BY lower(d.name), d.name"#,
        prefix,
        sep
    )
    .fetch_all(&s.pool)
    .await?;
    let folders: Vec<FolderEntry> = rows
        .into_iter()
        .map(|r| FolderEntry {
            path: format!("{prefix}{}", r.name),
            format: Some(label(&r.codec, r.sample_rate, r.bits, r.dsd)),
            name: r.name,
            track_count: r.track_count,
            total_bytes: r.total_bytes,
            quality: Some(r.quality),
            cover: r.cover,
        })
        .collect();
    let track_ids = sqlx::query_scalar!(
        "SELECT id FROM tracks WHERE left(path, length($1)) = $1 AND strpos(substr(path, length($1) + 1), $2) = 0 ORDER BY path",
        prefix,
        sep
    )
    .fetch_all(&s.pool)
    .await?;
    let parent = (loc.path != loc.root).then(|| loc.path.rsplit_once(loc.sep).map_or_else(|| loc.root.clone(), |(p, _)| p.to_owned()));
    if loc.path != loc.root && folders.is_empty() && track_ids.is_empty() {
        return Err(ApiError::not_found("mappa a zenetárban"));
    }
    Ok(Json(BrowseResult {
        breadcrumbs: crumbs(&loc),
        path: Some(loc.path.clone()),
        parent,
        root: Some(loc.root.clone()),
        folders,
        tracks: track_details(&s.pool, &track_ids).await?,
    }))
}

/// Egy mappa összes száma az almappákkal együtt, elérési út szerint (egy mappa lejátszásához).
#[utoipa::path(get, path = "/api/browse/tracks", tag = "Zenetár", operation_id = "browse_folder_tracks", params(FolderTracksQuery),
    responses((status = 200, body = Vec<Track>), (status = 404, body = ErrorBody)), security(("token" = []), ("cookie" = [])))]
pub async fn folder_tracks(State(s): State<AppState>, Query(q): Query<FolderTracksQuery>) -> ApiResult<Json<Vec<Track>>> {
    let loc = locate(&q.path, &roots(&s).await?).ok_or_else(|| ApiError::not_found("mappa a zenetárban"))?;
    let prefix = format!("{}{}", loc.path, loc.sep);
    let ids = sqlx::query_scalar!("SELECT id FROM tracks WHERE left(path, length($1)) = $1 ORDER BY path LIMIT $2", prefix, MAX_FOLDER_TRACKS)
        .fetch_all(&s.pool)
        .await?;
    Ok(Json(track_details(&s.pool, &ids).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_inside_library_folders() {
        let roots = vec!["/zene".to_owned(), "D:\\Zene\\".to_owned()];
        let l = locate("/zene/Lidia Mare/", &roots).unwrap();
        assert_eq!((l.path.as_str(), l.root.as_str(), l.sep), ("/zene/Lidia Mare", "/zene", '/'));
        assert!(locate("/zenekar", &roots).is_none(), "csak egész mappanév egyezhet");
        assert!(locate("/zene/../etc", &roots).is_none());
        assert!(locate("/masik", &roots).is_none());
        let w = locate("D:\\Zene\\Muse", &roots).unwrap();
        assert_eq!((w.path.as_str(), w.root.as_str(), w.sep), ("D:\\Zene\\Muse", "D:\\Zene", '\\'));
        let c = crumbs(&locate("/zene/A/B", &roots).unwrap());
        assert_eq!(c.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["/zene", "/zene/A", "/zene/A/B"]);
        assert_eq!(c[2].name, "B");
    }
}
