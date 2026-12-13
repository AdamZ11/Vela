//! A szkennelés eredményének mentése az adatbázisba.

use std::collections::HashMap;
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool};

use super::group::{AudioFile, Release};
use super::read::{FoundCover, ReadRelease};
use crate::edits;
use crate::text::{Quality, key};

/// Egy albumverzió borítója, ahogy a tárba került.
#[derive(Debug, Clone)]
pub struct SavedCover {
    pub id: String,
    pub found: FoundCover,
}

pub fn path_str(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

fn time(t: SystemTime) -> DateTime<Utc> {
    DateTime::<Utc>::from(t)
}

fn int(v: Option<u32>) -> Option<i32> {
    v.and_then(|v| i32::try_from(v).ok())
}

/// Egy fájl formátumadatai az adatbázis oszlopaihoz.
struct Format {
    codec: String,
    sample_rate: i32,
    bits: Option<i32>,
    channels: i32,
    dsd: bool,
    quality: Quality,
    duration_ms: Option<i64>,
}

impl Format {
    fn of(f: &AudioFile) -> Self {
        let (dsd, bits) = match f.stream.kind {
            vela_engine::SampleKind::Pcm { bits } => (false, Some(bits)),
            vela_engine::SampleKind::Dsd { .. } => (true, None),
        };
        Self {
            codec: f.stream.codec.clone(),
            sample_rate: i32::try_from(f.stream.sample_rate).unwrap_or(i32::MAX),
            bits: int(bits),
            channels: i32::from(f.stream.channels),
            dsd,
            quality: Quality::of(dsd, f.stream.sample_rate, bits),
            duration_ms: f.stream.duration_secs().map(|s| (s * 1000.0).round() as i64),
        }
    }

    fn rank(&self) -> (Quality, i32, i32) {
        (self.quality, self.sample_rate, self.bits.unwrap_or(0))
    }
}

/// A figyelt mappában már ismert kiadásmappák ujjlenyomata.
pub async fn fingerprints(pool: &PgPool, folder_id: i64) -> sqlx::Result<HashMap<String, String>> {
    let rows = sqlx::query!("SELECT DISTINCT dir, fingerprint FROM album_versions WHERE folder_id = $1", folder_id)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(|r| (r.dir, r.fingerprint)).collect())
}

/// Hány albumverzió van a figyelt mappában.
pub async fn version_count(pool: &PgPool, folder_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM album_versions WHERE folder_id = $1"#, folder_id)
        .fetch_one(pool)
        .await
}

/// A változatlan kiadásmappák megjelölése: ebben a szkennelésben is megvoltak.
pub async fn mark_seen(pool: &PgPool, dirs: &[String], scan_id: i64) -> sqlx::Result<()> {
    for chunk in dirs.chunks(1000) {
        sqlx::query!("UPDATE album_versions SET seen_scan = $1 WHERE dir = ANY($2)", scan_id, chunk)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// Az előadó azonosítója (ha még nincs, létrehozza). A `cache` a szkennelés alatt kíméli az
/// adatbázist.
pub(crate) async fn artist_id(conn: &mut PgConnection, cache: &mut HashMap<String, i64>, name: &str) -> sqlx::Result<i64> {
    let k = key(name);
    if let Some(id) = cache.get(&k) {
        return Ok(*id);
    }
    let id = match sqlx::query_scalar!("SELECT id FROM artists WHERE name_key = $1", k).fetch_optional(&mut *conn).await? {
        Some(id) => id,
        None => {
            sqlx::query_scalar!(
                "INSERT INTO artists (name, name_key) VALUES ($1, $2)
                 ON CONFLICT (name_key) DO UPDATE SET name = artists.name
                 RETURNING id",
                name.trim(),
                k
            )
            .fetch_one(&mut *conn)
            .await?
        }
    };
    cache.insert(k, id);
    Ok(id)
}

/// Egy beolvasott kiadásmappa mentése: az albumverziók és számaik frissítése, az eltűntek
/// törlése, az olvashatatlan fájlok feljegyzése. Egy tranzakció.
pub async fn save_release_dir(
    pool: &PgPool,
    artists: &mut HashMap<String, i64>,
    folder_id: i64,
    scan_id: i64,
    read: &ReadRelease,
    covers: &[Option<SavedCover>],
) -> sqlx::Result<()> {
    let dir = path_str(&read.dir.dir);
    let mut tx = pool.begin().await?;

    let existing: HashMap<String, i64> = sqlx::query!("SELECT id, group_key FROM album_versions WHERE dir = $1", dir)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|r| (r.group_key, r.id))
        .collect();

    let mut keys = Vec::new();
    for ((release, _), cover) in read.releases.iter().zip(covers) {
        keys.push(release.group_key.clone());
        let version_id =
            save_version(&mut tx, artists, folder_id, scan_id, &dir, &read.dir.fingerprint, release, &read.files, cover.as_ref(), existing.get(&release.group_key).copied())
                .await?;

        let mut paths = Vec::with_capacity(release.tracks.len());
        for t in &release.tracks {
            let f = &read.files[t.file];
            let fmt = Format::of(f);
            let track_artist = match f.tags.artist.as_deref() {
                Some(a) => Some(artist_id(&mut tx, artists, a).await?),
                None => None,
            };
            let path = path_str(&f.path);
            let search = key(&format!("{} {}", t.title, f.tags.artist.as_deref().unwrap_or(&release.artist)));
            sqlx::query!(
                "INSERT INTO tracks (version_id, path, file_size, modified_at, title, artist, artist_id, track_no, disc_no,
                                     year, genre, duration_ms, codec, sample_rate, bits, channels, dsd, quality, tagged, search_key,
                                     mqa, mqa_original_rate, explicit)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23)
                 ON CONFLICT (path) DO UPDATE SET
                     version_id = EXCLUDED.version_id, file_size = EXCLUDED.file_size, modified_at = EXCLUDED.modified_at,
                     title = EXCLUDED.title, artist = EXCLUDED.artist, artist_id = EXCLUDED.artist_id,
                     track_no = EXCLUDED.track_no, disc_no = EXCLUDED.disc_no, year = EXCLUDED.year, genre = EXCLUDED.genre,
                     duration_ms = EXCLUDED.duration_ms, codec = EXCLUDED.codec, sample_rate = EXCLUDED.sample_rate,
                     bits = EXCLUDED.bits, channels = EXCLUDED.channels, dsd = EXCLUDED.dsd, quality = EXCLUDED.quality,
                     tagged = EXCLUDED.tagged, search_key = EXCLUDED.search_key, mqa = EXCLUDED.mqa,
                     mqa_original_rate = EXCLUDED.mqa_original_rate, explicit = EXCLUDED.explicit, updated_at = now()",
                version_id,
                path,
                i64::try_from(f.size).unwrap_or(i64::MAX),
                time(f.modified),
                t.title,
                f.tags.artist,
                track_artist,
                int(t.track_no),
                int(t.disc_no),
                int(f.tags.year),
                f.tags.genre,
                fmt.duration_ms,
                fmt.codec,
                fmt.sample_rate,
                fmt.bits,
                fmt.channels,
                fmt.dsd,
                fmt.quality.as_str(),
                f.tagged,
                search,
                f.mqa.is_some(),
                f.mqa.and_then(|m| m.original_rate).and_then(|r| i32::try_from(r).ok()),
                f.tags.explicit,
            )
            .execute(&mut *tx)
            .await?;
            paths.push(path);
        }
        sqlx::query!("DELETE FROM tracks WHERE version_id = $1 AND NOT (path = ANY($2))", version_id, &paths)
            .execute(&mut *tx)
            .await?;
    }

    // Ami ebben a mappában már nincs meg (pl. átcímkézett album régi verziója).
    sqlx::query!("DELETE FROM album_versions WHERE dir = $1 AND NOT (group_key = ANY($2))", dir, &keys)
        .execute(&mut *tx)
        .await?;

    // Az adminban javított adatok újra rákerülnek a fájlokból olvasottakra.
    edits::apply_dir(&mut tx, artists, &dir).await?;

    sqlx::query!("DELETE FROM scan_problems WHERE dir = $1", dir).execute(&mut *tx).await?;
    for (path, message) in &read.failed {
        sqlx::query!(
            "INSERT INTO scan_problems (path, folder_id, dir, message) VALUES ($1, $2, $3, $4)
             ON CONFLICT (path) DO UPDATE SET folder_id = EXCLUDED.folder_id, dir = EXCLUDED.dir,
                 message = EXCLUDED.message, seen_at = now()",
            path_str(path),
            folder_id,
            dir,
            message
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

#[allow(clippy::too_many_arguments)]
async fn save_version(
    conn: &mut PgConnection,
    artists: &mut HashMap<String, i64>,
    folder_id: i64,
    scan_id: i64,
    dir: &str,
    fingerprint: &str,
    release: &Release,
    files: &[AudioFile],
    cover: Option<&SavedCover>,
    existing: Option<i64>,
) -> sqlx::Result<i64> {
    let artist_id = artist_id(conn, artists, &release.artist).await?;
    let formats: Vec<Format> = release.tracks.iter().map(|t| Format::of(&files[t.file])).collect();
    let best = formats.iter().max_by_key(|f| f.rank()).expect("a kiadásnak van száma");
    let duration_ms: i64 = formats.iter().filter_map(|f| f.duration_ms).sum();
    let total_bytes: i64 = release.tracks.iter().map(|t| i64::try_from(files[t.file].size).unwrap_or(0)).sum();
    let track_count = i32::try_from(release.tracks.len()).unwrap_or(i32::MAX);
    let mqa = release.tracks.iter().any(|t| files[t.file].mqa.is_some());
    let explicit = release.tracks.iter().any(|t| files[t.file].tags.explicit);
    let search = key(&format!("{} {}", release.title, release.artist));
    let (cover_id, cover_source, cover_file, cover_w, cover_h) = match cover {
        Some(c) => (Some(c.id.clone()), Some(c.found.source.as_str()), c.found.file.clone(), int(c.found.width), int(c.found.height)),
        None => (None, None, None, None, None),
    };

    if let Some(id) = existing {
        sqlx::query!(
            "UPDATE album_versions SET folder_id = $2, title = $3, title_key = $4, artist_id = $5, year = $6, genre = $7,
                 label = $8, catalog_number = $9, musicbrainz_release_id = $10, codec = $11, sample_rate = $12, bits = $13,
                 dsd = $14, channels = $15, quality = $16, track_count = $17, duration_ms = $18, total_bytes = $19,
                 cover_hash = $20, cover_source = $21, cover_file = $22, cover_width = $23, cover_height = $24,
                 fingerprint = $25, seen_scan = $26, search_key = $27, release_type = $28, mqa = $29, explicit = $30, updated_at = now()
             WHERE id = $1",
            id,
            folder_id,
            release.title,
            key(&release.title),
            artist_id,
            int(release.year),
            release.genre,
            release.label,
            release.catalog_number,
            release.musicbrainz_release_id,
            best.codec,
            best.sample_rate,
            best.bits,
            best.dsd,
            best.channels,
            best.quality.as_str(),
            track_count,
            duration_ms,
            total_bytes,
            cover_id,
            cover_source,
            cover_file,
            cover_w,
            cover_h,
            fingerprint,
            scan_id,
            search,
            release.release_type.as_str(),
            mqa,
            explicit,
        )
        .execute(&mut *conn)
        .await?;
        return Ok(id);
    }

    let album_id = sqlx::query_scalar!("INSERT INTO albums DEFAULT VALUES RETURNING id").fetch_one(&mut *conn).await?;
    sqlx::query_scalar!(
        "INSERT INTO album_versions (album_id, folder_id, dir, group_key, title, title_key, artist_id, year, genre, label,
             catalog_number, musicbrainz_release_id, codec, sample_rate, bits, dsd, channels, quality, track_count,
             duration_ms, total_bytes, cover_hash, cover_source, cover_file, cover_width, cover_height, fingerprint,
             seen_scan, search_key, release_type, mqa, explicit)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23,
             $24, $25, $26, $27, $28, $29, $30, $31, $32)
         RETURNING id",
        album_id,
        folder_id,
        dir,
        release.group_key,
        release.title,
        key(&release.title),
        artist_id,
        int(release.year),
        release.genre,
        release.label,
        release.catalog_number,
        release.musicbrainz_release_id,
        best.codec,
        best.sample_rate,
        best.bits,
        best.dsd,
        best.channels,
        best.quality.as_str(),
        track_count,
        duration_ms,
        total_bytes,
        cover_id,
        cover_source,
        cover_file,
        cover_w,
        cover_h,
        fingerprint,
        scan_id,
        search,
        release.release_type.as_str(),
        mqa,
        explicit,
    )
    .fetch_one(&mut *conn)
    .await
}

/// A szkennelés végén: ami a mappából eltűnt, az kikerül a zenetárból.
pub async fn remove_unseen(pool: &PgPool, folder_id: i64, scan_id: i64, seen_dirs: &[String]) -> sqlx::Result<u64> {
    let removed = sqlx::query!("DELETE FROM album_versions WHERE folder_id = $1 AND seen_scan <> $2", folder_id, scan_id)
        .execute(pool)
        .await?
        .rows_affected();
    sqlx::query!("DELETE FROM scan_problems WHERE folder_id = $1 AND NOT (dir = ANY($2))", folder_id, seen_dirs)
        .execute(pool)
        .await?;
    Ok(removed)
}

/// Verzió nélküli albumok és sehol nem szereplő előadók törlése.
pub async fn remove_orphans(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::query!("DELETE FROM albums a WHERE NOT EXISTS (SELECT 1 FROM album_versions v WHERE v.album_id = a.id)")
        .execute(pool)
        .await?;
    sqlx::query!(
        "DELETE FROM artists ar
         WHERE NOT EXISTS (SELECT 1 FROM album_versions v WHERE v.artist_id = ar.id)
           AND NOT EXISTS (SELECT 1 FROM tracks t WHERE t.artist_id = ar.id)"
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn set_folder_result(pool: &PgPool, folder_id: i64, error: Option<&str>) -> sqlx::Result<()> {
    sqlx::query!("UPDATE library_folders SET last_scan_at = now(), last_scan_error = $2 WHERE id = $1", folder_id, error)
        .execute(pool)
        .await?;
    Ok(())
}
