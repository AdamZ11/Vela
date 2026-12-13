//! Az adminban javított album- és számadatok (`album_edits`, `track_edits`).
//!
//! A szerver a zenei mappába nem ír (Dockerben csak olvasásra kapja meg). A javítás az
//! adatbázisban van, és két helyen kerül rá a zenetárra: mentéskor, és minden szkennelés után,
//! amikor a fájlokból újraolvasott adatok felülírnák.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};
use sqlx::PgConnection;

use crate::scan::store;
use crate::text::key;

/// Egy mező javítása: `None` – nincs javítva (a fájl szerint); `Some(None)` – szándékosan üres;
/// `Some(Some(v))` – javított érték.
pub type Edit<T> = Option<Option<T>>;

/// A JSON-ban szereplő `null` is javítás (üresre állítva), ezért a hiányzó mezőtől el kell
/// választani.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Edit<T>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumEdit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub year: Edit<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub genre: Edit<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub label: Edit<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub catalog_number: Edit<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub musicbrainz_release_id: Edit<String>,
    /// album | live | ep | single
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<CoverEdit>,
}

/// A borító cseréje: a borítótárba mentett kép.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverEdit {
    pub hash: String,
    /// `musicbrainz` (Cover Art Archive) vagy `upload` (az adminból feltöltve).
    pub source: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

impl AlbumEdit {
    /// A javított mezők neve (az admin így jelöli őket).
    pub fn fields(&self) -> Vec<&'static str> {
        [
            ("title", self.title.is_some()),
            ("artist", self.artist.is_some()),
            ("year", self.year.is_some()),
            ("genre", self.genre.is_some()),
            ("label", self.label.is_some()),
            ("catalogNumber", self.catalog_number.is_some()),
            ("musicbrainzReleaseId", self.musicbrainz_release_id.is_some()),
            ("releaseType", self.release_type.is_some()),
            ("cover", self.cover.is_some()),
        ]
        .into_iter()
        .filter_map(|(name, set)| set.then_some(name))
        .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.fields().is_empty()
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackEdit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub artist: Edit<String>,
}

impl TrackEdit {
    pub fn is_empty(&self) -> bool {
        self.title.is_none() && self.artist.is_none()
    }
}

/// A javított érték, ha van; különben a mostani.
fn pick<T: Clone>(edit: &Edit<T>, current: Option<T>) -> Option<T> {
    match edit {
        Some(v) => v.clone(),
        None => current,
    }
}

pub async fn album_edit(conn: &mut PgConnection, album_id: i64) -> sqlx::Result<AlbumEdit> {
    let fields = sqlx::query_scalar!("SELECT fields FROM album_edits WHERE album_id = $1", album_id).fetch_optional(&mut *conn).await?;
    Ok(fields.and_then(|f| serde_json::from_value(f).ok()).unwrap_or_default())
}

/// Az album javítását ráteszi minden verziójára.
pub async fn apply_album(conn: &mut PgConnection, artists: &mut HashMap<String, i64>, album_id: i64) -> sqlx::Result<()> {
    let edit = album_edit(conn, album_id).await?;
    if edit.is_empty() {
        return Ok(());
    }
    let versions = sqlx::query!(
        r#"SELECT v.id, v.title, ar.name AS artist, v.year, v.genre, v.label, v.catalog_number, v.musicbrainz_release_id, v.release_type
           FROM album_versions v JOIN artists ar ON ar.id = v.artist_id WHERE v.album_id = $1"#,
        album_id
    )
    .fetch_all(&mut *conn)
    .await?;
    for v in versions {
        let title = edit.title.clone().unwrap_or(v.title);
        let artist = edit.artist.clone().unwrap_or(v.artist);
        let artist_id = store::artist_id(conn, artists, &artist).await?;
        sqlx::query!(
            "UPDATE album_versions SET title = $2, title_key = $3, artist_id = $4, year = $5, genre = $6, label = $7,
                 catalog_number = $8, musicbrainz_release_id = $9, search_key = $10, release_type = $11
             WHERE id = $1",
            v.id,
            title,
            key(&title),
            artist_id,
            pick(&edit.year, v.year),
            pick(&edit.genre, v.genre),
            pick(&edit.label, v.label),
            pick(&edit.catalog_number, v.catalog_number),
            pick(&edit.musicbrainz_release_id, v.musicbrainz_release_id),
            key(&format!("{title} {artist}")),
            edit.release_type.clone().unwrap_or(v.release_type),
        )
        .execute(&mut *conn)
        .await?;
        if let Some(c) = &edit.cover {
            sqlx::query!(
                "UPDATE album_versions SET cover_hash = $2, cover_source = $3, cover_file = NULL, cover_width = $4, cover_height = $5 WHERE id = $1",
                v.id,
                c.hash,
                c.source,
                c.width,
                c.height
            )
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

/// A számok javítása a megadott verziókban, és a keresőkulcsuk újraszámolása (az album
/// előadója is benne van, ami változhatott).
pub async fn apply_tracks(conn: &mut PgConnection, artists: &mut HashMap<String, i64>, version_ids: &[i64]) -> sqlx::Result<()> {
    let rows = sqlx::query!(
        r#"SELECT t.id, t.title, t.artist, t.artist_id, ar.name AS album_artist, e.fields AS "fields?"
           FROM tracks t JOIN album_versions v ON v.id = t.version_id JOIN artists ar ON ar.id = v.artist_id
           LEFT JOIN track_edits e ON e.track_id = t.id
           WHERE t.version_id = ANY($1)"#,
        version_ids
    )
    .fetch_all(&mut *conn)
    .await?;
    for t in rows {
        let edit: TrackEdit = t.fields.and_then(|f| serde_json::from_value(f).ok()).unwrap_or_default();
        let title = edit.title.clone().unwrap_or(t.title);
        let artist = pick(&edit.artist, t.artist.clone());
        let artist_id = match (&edit.artist, &artist) {
            (None, _) => t.artist_id,
            (Some(_), Some(name)) => Some(store::artist_id(conn, artists, name).await?),
            (Some(_), None) => None,
        };
        let search = key(&format!("{title} {}", artist.as_deref().unwrap_or(&t.album_artist)));
        sqlx::query!("UPDATE tracks SET title = $2, artist = $3, artist_id = $4, search_key = $5 WHERE id = $1", t.id, title, artist, artist_id, search)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// Szkennelés után: a mappa albumainak és számainak javítása.
pub async fn apply_dir(conn: &mut PgConnection, artists: &mut HashMap<String, i64>, dir: &str) -> sqlx::Result<()> {
    let versions = sqlx::query!("SELECT id, album_id FROM album_versions WHERE dir = $1", dir).fetch_all(&mut *conn).await?;
    let mut albums: Vec<i64> = versions.iter().map(|v| v.album_id).collect();
    albums.sort_unstable();
    albums.dedup();
    let edited: Vec<i64> = sqlx::query_scalar!("SELECT album_id FROM album_edits WHERE album_id = ANY($1)", &albums).fetch_all(&mut *conn).await?;
    for album in edited {
        apply_album(conn, artists, album).await?;
    }
    let ids: Vec<i64> = versions.iter().map(|v| v.id).collect();
    let any_track_edit = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM track_edits e JOIN tracks t ON t.id = e.track_id WHERE t.version_id = ANY($1)) AS "e!""#,
        &ids
    )
    .fetch_one(&mut *conn)
    .await?;
    let album_edit = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM album_edits e JOIN album_versions v ON v.album_id = e.album_id WHERE v.id = ANY($1)) AS "e!""#,
        &ids
    )
    .fetch_one(&mut *conn)
    .await?;
    if any_track_edit || album_edit {
        apply_tracks(conn, artists, &ids).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_is_an_edit_missing_is_not() {
        let e: AlbumEdit = serde_json::from_str(r#"{"genre": "Jazz", "label": null}"#).unwrap();
        assert_eq!((e.genre.clone(), e.label.clone(), e.year), (Some(Some("Jazz".into())), Some(None), None));
        assert_eq!(e.fields(), ["genre", "label"]);
        assert_eq!(serde_json::to_value(&e).unwrap(), serde_json::json!({ "genre": "Jazz", "label": null }));
        assert!(AlbumEdit::default().is_empty());
        let t: TrackEdit = serde_json::from_str(r#"{"artist": null}"#).unwrap();
        assert_eq!(t.artist, Some(None));
        assert!(!t.is_empty());
    }

    #[test]
    fn picks_the_edit_or_the_current_value() {
        assert_eq!(pick(&None, Some(1999)), Some(1999));
        assert_eq!(pick(&Some(None), Some(1999)), None);
        assert_eq!(pick(&Some(Some(2001)), None), Some(2001));
    }
}
