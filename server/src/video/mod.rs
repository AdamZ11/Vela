//! Videoklipek és koncertfelvételek: a videómappák szkennelése, a poszter, a hangsáv kivonása
//! (a Vela hangmotorja ezt játssza, a kép ehhez igazodik) és a koncertek számokra bontása.
//!
//! A videófájlhoz a szerver nem nyúl, nem kódolja át: a kliens az eredetit kapja (`Range`-dzsel).
//! A hangsáv kivonata veszteségmentes: a FLAC változatlanul megy át, a többi veszteségmentes
//! kodek (PCM, ALAC, TrueHD) bit-pontosan FLAC-ba, a veszteségesek (AAC, AC-3, DTS…)
//! dekódolva 24 bites FLAC-ba. A csatornák megmaradnak (a lekeverést a motor végzi).

pub mod chapters;
pub mod names;
pub mod probe;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{PgPool, Row};
use utoipa::ToSchema;

use crate::covers::CoverStore;
use crate::metadata::{MusicBrainz, SearchQuery};
use chapters::Span;

/// A koncertnek tekintett felvétel legkisebb hossza, ha nincsenek benne fejezetek.
const CONCERT_MIN_MS: i64 = 20 * 60_000;

/// Hol tart a videók feldolgozása.
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VideoScanStatus {
    pub running: bool,
    /// Az éppen feldolgozott videó.
    pub current: Option<String>,
    /// Mit csinál vele: `szkenneles`, `hang`, `fejezetek`.
    pub step: Option<String>,
    pub done: u32,
    pub total: u32,
    pub finished_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
}

pub struct VideoLibrary {
    pool: PgPool,
    covers: Arc<CoverStore>,
    musicbrainz: Arc<MusicBrainz>,
    ffmpeg: Option<PathBuf>,
    ffprobe: Option<PathBuf>,
    /// A kivont hangsávok mappája (`<adat>/videohang`).
    audio_dir: PathBuf,
    /// Az előnézeti képkockák tára (`<adat>/kepkocka`).
    frame_dir: PathBuf,
    /// Egyszerre ennyi képkocka készülhet (a többi kérés vár).
    frames_running: tokio::sync::Semaphore,
    status: Mutex<VideoScanStatus>,
}

/// Az előnézeti képkockák lépésköze: a kért időt erre kerekíti, hogy a gyorsítótár működjön.
pub const FRAME_STEP_MS: i64 = 5_000;
/// Az előnézeti képkocka szélessége (pixel).
const FRAME_WIDTH: u32 = 320;

/// Egy videómappa egy fájlja.
struct Found {
    path: PathBuf,
    size: i64,
    modified: DateTime<Utc>,
}

impl VideoLibrary {
    pub fn new(pool: PgPool, covers: Arc<CoverStore>, musicbrainz: Arc<MusicBrainz>, ffmpeg: Option<PathBuf>, ffprobe: Option<PathBuf>, data_dir: &Path) -> Arc<Self> {
        Arc::new(Self {
            pool,
            covers,
            musicbrainz,
            ffmpeg,
            ffprobe,
            audio_dir: data_dir.join("videohang"),
            frame_dir: data_dir.join("kepkocka"),
            frames_running: tokio::sync::Semaphore::new(2),
            status: Mutex::new(VideoScanStatus::default()),
        })
    }

    /// Van-e ffmpeg a képkockákhoz.
    pub fn frames_available(&self) -> bool {
        self.ffmpeg.is_some()
    }

    /// Egy előnézeti képkocka (JPEG, [`FRAME_WIDTH`] széles) a videó `ms` idejénél, [`FRAME_STEP_MS`]-re
    /// kerekítve. Az idősáv buborékja és a koncert számlistájának bélyegképei használják. Az
    /// eredményt a szerver megjegyzi; a fájl változásakor újat készít.
    pub async fn frame(&self, id: i64, file: &Path, hdr: bool, ms: i64) -> anyhow::Result<Vec<u8>> {
        use anyhow::Context;
        let ffmpeg = self.ffmpeg.as_ref().context("nincs ffmpeg")?;
        let meta = tokio::fs::metadata(file).await.with_context(|| format!("{} nem olvasható", file.display()))?;
        let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let at = frame_time(ms);
        let cached = self.frame_dir.join(format!("{id}-{}-{modified}-{at}.jpg", meta.len()));
        if let Ok(bytes) = tokio::fs::read(&cached).await {
            return Ok(bytes);
        }
        let _permit = self.frames_running.acquire().await?;
        if let Ok(bytes) = tokio::fs::read(&cached).await {
            return Ok(bytes);
        }
        let scale = format!("scale={FRAME_WIDTH}:-2");
        let filter = if hdr {
            format!("zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p,{scale}")
        } else {
            format!("{scale},format=yuvj420p")
        };
        let out = tokio::time::timeout(
            Duration::from_secs(30),
            tokio::process::Command::new(ffmpeg)
                .args(["-nostdin", "-v", "error", "-ss", &format!("{:.3}", at as f64 / 1000.0), "-i"])
                .arg(file)
                .args(["-frames:v", "1", "-vf", &filter, "-c:v", "mjpeg", "-q:v", "5", "-f", "image2pipe", "-"])
                .kill_on_drop(true)
                .output(),
        )
        .await
        .context("az ffmpeg nem végzett időben")??;
        if !out.status.success() || out.stdout.is_empty() {
            anyhow::bail!("ffmpeg: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        if tokio::fs::create_dir_all(&self.frame_dir).await.is_ok() {
            let tmp = cached.with_extension("tmp");
            if tokio::fs::write(&tmp, &out.stdout).await.is_ok() {
                let _ = tokio::fs::rename(&tmp, &cached).await;
            }
        }
        Ok(out.stdout)
    }

    pub fn status(&self) -> VideoScanStatus {
        self.status.lock().expect("állapot").clone()
    }

    /// Elérhető-e a videók feldolgozása (kell hozzá ffprobe és ffmpeg).
    pub fn available(&self) -> Result<(), &'static str> {
        match (&self.ffprobe, &self.ffmpeg) {
            (Some(_), Some(_)) => Ok(()),
            _ => Err("A videókhoz ffmpeg és ffprobe kell (VELA_FFMPEG, VELA_FFPROBE)."),
        }
    }

    /// A kivont hangsáv teljes útja.
    pub fn audio_file(&self, rel: &str) -> PathBuf {
        self.audio_dir.join(rel)
    }

    fn set(&self, f: impl FnOnce(&mut VideoScanStatus)) {
        f(&mut self.status.lock().expect("állapot"));
    }

    /// A szkennelés elindítása a háttérben. `false`, ha már fut.
    pub fn start(self: &Arc<Self>) -> bool {
        {
            let mut st = self.status.lock().expect("állapot");
            if st.running {
                return false;
            }
            *st = VideoScanStatus { running: true, ..Default::default() };
        }
        let me = self.clone();
        tokio::spawn(async move {
            let result = me.scan().await;
            me.set(|s| {
                s.running = false;
                s.current = None;
                s.step = None;
                s.finished_at = Some(Utc::now());
                s.error = result.err().map(|e| format!("{e:#}"));
            });
        });
        true
    }

    /// Egy videó fejezeteinek újrakeresése a háttérben (a kézzel beállítottakat is felülírja).
    pub fn redetect(self: &Arc<Self>, id: i64) {
        let me = self.clone();
        tokio::spawn(async move {
            if let Err(e) = me.detect_chapters(id, true).await {
                tracing::warn!("videó {id}: a fejezetek nem kereshetők: {e:#}");
            }
        });
    }

    async fn scan(&self) -> anyhow::Result<()> {
        self.available().map_err(|e| anyhow::anyhow!(e))?;
        let ffprobe = self.ffprobe.clone().expect("ellenőrizve");
        let generation = Utc::now().timestamp_millis();
        let folders: Vec<(i64, String)> = sqlx::query_as("SELECT id, path FROM video_folders ORDER BY path").fetch_all(&self.pool).await?;
        for (folder_id, root) in folders {
            let root = PathBuf::from(root);
            let walked = {
                let root = root.clone();
                tokio::task::spawn_blocking(move || walk(&root)).await?
            };
            let files = match walked {
                Ok(f) => f,
                Err(e) => {
                    sqlx::query("UPDATE video_folders SET last_scan_error = $2 WHERE id = $1").bind(folder_id).bind(format!("A mappa nem olvasható: {e}")).execute(&self.pool).await?;
                    continue;
                }
            };
            // Ha a mappa üresnek látszik, de vannak belőle videók (pl. nincs csatolva a meghajtó),
            // nem töröl semmit.
            let known: i64 = sqlx::query_scalar("SELECT count(*) FROM videos WHERE folder_id = $1").bind(folder_id).fetch_one(&self.pool).await?;
            if files.is_empty() && known > 0 {
                sqlx::query("UPDATE video_folders SET last_scan_error = 'A mappa üres vagy nem elérhető; a videói megmaradtak.' WHERE id = $1").bind(folder_id).execute(&self.pool).await?;
                continue;
            }
            self.set(|s| s.total += u32::try_from(files.len()).unwrap_or(u32::MAX));
            let video_count = files.len();
            for f in files {
                let p = crate::scan::store::path_str(&f.path);
                self.set(|s| {
                    s.current = Some(p.clone());
                    s.step = Some("szkenneles".into());
                });
                let unchanged: Option<i64> = sqlx::query_scalar("UPDATE videos SET seen_scan = $4 WHERE path = $1 AND file_size = $2 AND modified_at = $3 RETURNING id")
                    .bind(&p)
                    .bind(f.size)
                    .bind(f.modified)
                    .bind(generation)
                    .fetch_optional(&self.pool)
                    .await?;
                if unchanged.is_none()
                    && let Err(e) = self.read_video(&ffprobe, folder_id, &root, &f, generation, video_count == 1).await
                {
                    tracing::warn!("videó: {p}: {e:#}");
                }
                self.set(|s| s.done += 1);
            }
            sqlx::query("DELETE FROM videos WHERE folder_id = $1 AND seen_scan <> $2").bind(folder_id).bind(generation).execute(&self.pool).await?;
            sqlx::query("UPDATE video_folders SET last_scan_at = now(), last_scan_error = NULL WHERE id = $1").bind(folder_id).execute(&self.pool).await?;
        }
        self.remove_orphan_audio().await;
        // A hangsávok és a fejezetek: a lassú rész, egyenként.
        let pending: Vec<(i64, String, String, Option<String>)> = sqlx::query_as(
            "SELECT id, path, audio_state, chapters_source FROM videos WHERE audio_state = 'varakozik' OR (chapters_source IS NULL AND chapters_error IS NULL AND kind = 'koncert') ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await?;
        self.set(|s| {
            s.done = 0;
            s.total = u32::try_from(pending.len()).unwrap_or(u32::MAX);
        });
        for (id, path, audio_state, chapters_source) in pending {
            self.set(|s| s.current = Some(path.clone()));
            if audio_state == "varakozik" {
                self.set(|s| s.step = Some("hang".into()));
                if let Err(e) = self.extract_audio(id).await {
                    tracing::warn!("videó {id}: a hangsáv nem vonható ki: {e:#}");
                    sqlx::query("UPDATE videos SET audio_state = 'hiba', audio_error = $2 WHERE id = $1").bind(id).bind(format!("{e:#}")).execute(&self.pool).await?;
                }
            }
            if chapters_source.is_none() {
                self.set(|s| s.step = Some("fejezetek".into()));
                if let Err(e) = self.detect_chapters(id, false).await {
                    tracing::warn!("videó {id}: a fejezetek nem kereshetők: {e:#}");
                }
            }
            self.set(|s| s.done += 1);
        }
        Ok(())
    }

    async fn read_video(&self, ffprobe: &Path, folder_id: i64, root: &Path, f: &Found, generation: i64, only_in_dir: bool) -> anyhow::Result<()> {
        let p = probe::run(ffprobe, &f.path).await?;
        let file_names = names::from_path(&f.path, root);
        let n = names::merge(file_names, p.tag("artist"), p.tag("title"), p.tag("date").or(p.tag("year")));
        let artist_id: Option<i64> = match &n.artist {
            Some(a) => sqlx::query_scalar("SELECT id FROM artists WHERE name_key = $1").bind(crate::text::key(a)).fetch_optional(&self.pool).await?,
            None => None,
        };
        let kind = if p.chapters.len() >= 3 || p.duration_ms >= CONCERT_MIN_MS { "koncert" } else { "klip" };
        let poster = self.poster(&f.path, &p, only_in_dir).await;
        let (v, a) = (p.video.as_ref(), p.audio.as_ref());
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO videos (folder_id, path, file_size, modified_at, title, artist, artist_id, year, kind, duration_ms, container,
                                 video_codec, width, height, fps, hdr, audio_codec, audio_rate, audio_bits, audio_channels, poster, seen_scan)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22)
             ON CONFLICT (path) DO UPDATE SET file_size = $3, modified_at = $4, title = $5, artist = $6, artist_id = $7, year = $8,
                 kind = $9, duration_ms = $10, container = $11, video_codec = $12, width = $13, height = $14, fps = $15, hdr = $16,
                 audio_codec = $17, audio_rate = $18, audio_bits = $19, audio_channels = $20, poster = COALESCE($21, videos.poster),
                 seen_scan = $22, audio_state = 'varakozik', audio_error = NULL,
                 chapters_source = CASE WHEN videos.chapters_source = 'kezi' THEN 'kezi' END, chapters_error = NULL
             RETURNING id",
        )
        .bind(folder_id)
        .bind(crate::scan::store::path_str(&f.path))
        .bind(f.size)
        .bind(f.modified)
        .bind(&n.title)
        .bind(&n.artist)
        .bind(artist_id)
        .bind(n.year)
        .bind(kind)
        .bind(p.duration_ms)
        .bind(&p.container)
        .bind(v.map(|v| v.codec.clone()))
        .bind(v.map(|v| v.width))
        .bind(v.map(|v| v.height))
        .bind(v.and_then(|v| v.fps))
        .bind(v.and_then(|v| v.hdr))
        .bind(a.map(|a| a.codec.clone()))
        .bind(a.map(|a| a.sample_rate))
        .bind(a.and_then(|a| a.bits))
        .bind(a.map(|a| a.channels))
        .bind(poster)
        .bind(generation)
        .fetch_one(&self.pool)
        .await?;
        if a.is_none() {
            sqlx::query("UPDATE videos SET audio_state = 'hiba', audio_error = 'A videóban nincs hangsáv.' WHERE id = $1").bind(id).execute(&self.pool).await?;
        }
        // A fájl saját fejezetei rögtön (a kézzel beállítottakat nem írja felül).
        if !p.chapters.is_empty() {
            let manual: Option<String> = sqlx::query_scalar("SELECT chapters_source FROM videos WHERE id = $1").bind(id).fetch_one(&self.pool).await?;
            if manual.as_deref() != Some("kezi") {
                let spans: Vec<Span> = p
                    .chapters
                    .iter()
                    .enumerate()
                    .map(|(i, c)| Span { start_ms: c.start_ms, end_ms: c.end_ms, title: c.title.clone().unwrap_or_else(|| format!("{}. rész", i + 1)) })
                    .collect();
                self.save_chapters(id, &spans, "fajl").await?;
            }
        }
        Ok(())
    }

    /// A poszter: a videó melletti kép, vagy egy képkocka a videó 10%-ánál (HDR-nél SDR-re
    /// tónusleképezve).
    async fn poster(&self, file: &Path, p: &probe::Probe, only_in_dir: bool) -> Option<String> {
        if let Some(side) = names::sidecar_poster(file, only_in_dir)
            && let Ok(data) = tokio::fs::read(&side).await
            && let Ok(id) = self.covers.save(&data)
        {
            return Some(id);
        }
        let ffmpeg = self.ffmpeg.as_ref()?;
        let video = p.video.as_ref()?;
        let at = format!("{:.3}", (p.duration_ms as f64 * 0.1 / 1000.0).min(600.0));
        let scale = "scale='min(1280,iw)':-2";
        let filter = if video.hdr.is_some() {
            format!("zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p,{scale}")
        } else {
            format!("{scale},format=yuvj420p")
        };
        let out = tokio::time::timeout(
            Duration::from_secs(60),
            tokio::process::Command::new(ffmpeg)
                .args(["-nostdin", "-v", "error", "-ss", &at, "-i"])
                .arg(file)
                .args(["-frames:v", "1", "-vf", &filter, "-c:v", "mjpeg", "-q:v", "3", "-f", "image2pipe", "-"])
                .kill_on_drop(true)
                .output(),
        )
        .await
        .ok()?
        .ok()?;
        if !out.status.success() || out.stdout.is_empty() {
            tracing::info!("videó: nem készült poszter: {}: {}", file.display(), String::from_utf8_lossy(&out.stderr).trim());
            return None;
        }
        self.covers.save(&out.stdout).ok()
    }

    /// A hangsáv kivonata FLAC-ba (lásd a modul leírását).
    async fn extract_audio(&self, id: i64) -> anyhow::Result<()> {
        let ffmpeg = self.ffmpeg.as_ref().ok_or_else(|| anyhow::anyhow!("nincs ffmpeg"))?;
        let ffprobe = self.ffprobe.as_ref().ok_or_else(|| anyhow::anyhow!("nincs ffprobe"))?;
        let row = sqlx::query("SELECT path, audio_path FROM videos WHERE id = $1").bind(id).fetch_one(&self.pool).await?;
        let path: String = row.get("path");
        let old: Option<String> = row.get("audio_path");
        // A sáv adatai frissen (a szkennelés óta változhatott).
        let p = probe::run(ffprobe, Path::new(&path)).await?;
        let a = p.audio.ok_or_else(|| anyhow::anyhow!("a videóban nincs hangsáv"))?;
        tokio::fs::create_dir_all(&self.audio_dir).await?;
        let rel = format!("{id}-{}.flac", &blake3::hash(path.as_bytes()).to_hex()[..12]);
        let target = self.audio_dir.join(&rel);
        let tmp = self.audio_dir.join(format!("{rel}.uj"));
        let args = extract_args(&a);
        let started = std::time::Instant::now();
        let out = tokio::process::Command::new(ffmpeg)
            .args(["-nostdin", "-v", "error", "-y", "-i"])
            .arg(&path)
            .args(["-map", &format!("0:{}", a.index), "-vn", "-sn", "-dn", "-map_metadata", "-1", "-map_chapters", "-1"])
            .args(&args)
            .args(["-f", "flac"])
            .arg(&tmp)
            .kill_on_drop(true)
            .output()
            .await?;
        if !out.status.success() {
            let _ = tokio::fs::remove_file(&tmp).await;
            anyhow::bail!("ffmpeg: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        tokio::fs::rename(&tmp, &target).await?;
        if let Some(old) = old.filter(|o| *o != rel) {
            let _ = tokio::fs::remove_file(self.audio_dir.join(old)).await;
        }
        tracing::info!("videó {id}: hangsáv kivonva ({}, {:.0} mp): {}", a.codec, started.elapsed().as_secs_f64(), target.display());
        sqlx::query("UPDATE videos SET audio_path = $2, audio_state = 'kesz', audio_error = NULL, audio_codec = $3, audio_rate = $4, audio_bits = $5, audio_channels = $6 WHERE id = $1")
            .bind(id)
            .bind(&rel)
            .bind(&a.codec)
            .bind(a.sample_rate)
            .bind(a.bits.or(Some(24)))
            .bind(a.channels)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// A kivont hangsávok közül azok törlése, amelyekhez már nincs videó.
    async fn remove_orphan_audio(&self) {
        let Ok(known) = sqlx::query_scalar::<_, String>("SELECT audio_path FROM videos WHERE audio_path IS NOT NULL").fetch_all(&self.pool).await else {
            return;
        };
        let Ok(mut dir) = tokio::fs::read_dir(&self.audio_dir).await else {
            return;
        };
        while let Ok(Some(e)) = dir.next_entry().await {
            let name = e.file_name().to_string_lossy().into_owned();
            if !known.contains(&name) {
                let _ = tokio::fs::remove_file(e.path()).await;
            }
        }
    }

    /// A koncert számokra bontása (ha a fájlban nincsenek fejezetek): a MusicBrainz
    /// számlistája, a hanganyag halk pontjaihoz igazítva. Csak ha az online metaadatok be
    /// vannak kapcsolva. `force`: a kézzel beállítottakat is felülírja.
    async fn detect_chapters(&self, id: i64, force: bool) -> anyhow::Result<()> {
        let row = sqlx::query("SELECT title, artist, duration_ms, audio_path, audio_state, chapters_source, path FROM videos WHERE id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await?;
        let source: Option<String> = row.get("chapters_source");
        if source.as_deref() == Some("kezi") && !force {
            return Ok(());
        }
        if force && let Some(ffprobe) = &self.ffprobe {
            let path: String = row.get("path");
            let p = probe::run(ffprobe, Path::new(&path)).await?;
            if !p.chapters.is_empty() {
                let spans: Vec<Span> =
                    p.chapters.iter().enumerate().map(|(i, c)| Span { start_ms: c.start_ms, end_ms: c.end_ms, title: c.title.clone().unwrap_or_else(|| format!("{}. rész", i + 1)) }).collect();
                return self.save_chapters(id, &spans, "fajl").await;
            }
        } else if source.as_deref() == Some("fajl") {
            return Ok(());
        }
        let fail = |msg: &str| {
            let msg = msg.to_owned();
            async move {
                sqlx::query("UPDATE videos SET chapters_error = $2 WHERE id = $1").bind(id).bind(&msg).execute(&self.pool).await?;
                anyhow::Ok(())
            }
        };
        if !crate::settings::load(&self.pool).await?.online_metadata {
            return fail("A számlistához be kell kapcsolni az online metaadatokat (Beállítások), vagy kézzel add meg a számokat.").await;
        }
        let title: String = row.get("title");
        let Some(artist) = row.get::<Option<String>, _>("artist") else {
            return fail("Nincs előadó: add meg, aztán keresd újra a számokat.").await;
        };
        let duration_ms: i64 = row.get("duration_ms");
        let mb = self.musicbrainz.clone();
        let query = SearchQuery { title: concert_title(&title), artist: Some(artist.clone()), track_count: None };
        let found = tokio::task::spawn_blocking(move || -> Result<Option<(String, Vec<crate::metadata::ReleaseTrack>)>, String> {
            let candidates = mb.search(&query)?;
            let mut best: Option<(i64, String, Vec<crate::metadata::ReleaseTrack>)> = None;
            // A legjobb néhány találat közül az, amelyiknek a számlistája a legjobban illik a videó hosszához.
            for c in candidates.iter().filter(|c| c.score >= 70).take(8) {
                let Some(details) = mb.release(&c.id)? else { continue };
                let Some((tracks, miss)) = chapters::pick_tracks(&details.tracks, duration_ms) else { continue };
                if best.as_ref().is_none_or(|(m, ..)| miss.abs() < m.abs()) {
                    best = Some((miss, format!("{} – {}", details.artist, details.title), tracks));
                }
            }
            Ok(best.map(|(_, name, tracks)| (name, tracks)))
        })
        .await?
        .map_err(|e| anyhow::anyhow!(e))?;
        let Some((release, tracks)) = found else {
            return fail("A MusicBrainzen nincs a videóhoz illő számlista; add meg kézzel a számokat.").await;
        };
        let lengths: Vec<i64> = tracks.iter().filter_map(|t| t.length_ms).collect();
        let audio: Option<String> = row.get("audio_path");
        let ready = row.get::<String, _>("audio_state") == "kesz";
        let loudness = match (audio.filter(|_| ready), &self.ffmpeg) {
            (Some(rel), Some(ffmpeg)) => loudness_curve(ffmpeg, &self.audio_dir.join(rel)).await.inspect_err(|e| tracing::warn!("videó {id}: hangerő-görbe: {e:#}")).ok(),
            _ => None,
        };
        let bounds = loudness.and_then(|l| chapters::align(&lengths, &l, duration_ms)).unwrap_or_else(|| chapters::proportional(&lengths, duration_ms));
        let spans: Vec<Span> = tracks.iter().zip(bounds).map(|(t, (start_ms, end_ms))| Span { start_ms, end_ms, title: t.title.clone() }).collect();
        tracing::info!("videó {id}: {} szám a MusicBrainzről ({release})", spans.len());
        self.save_chapters(id, &spans, "musicbrainz").await
    }

    /// A fejezetek mentése, a zenetár számaihoz kötve (ugyanaz az előadó, ugyanaz a cím).
    pub async fn save_chapters(&self, id: i64, spans: &[Span], source: &str) -> anyhow::Result<()> {
        let artist_id: Option<i64> = sqlx::query_scalar("SELECT artist_id FROM videos WHERE id = $1").bind(id).fetch_one(&self.pool).await?;
        // A legjobb minőségű változat elöl (a kapcsolt szám azt játssza).
        let library: Vec<(i64, String)> = sqlx::query_as(
            "SELECT t.id, t.title FROM tracks t JOIN album_versions v ON v.id = t.version_id
             WHERE $1::bigint IS NOT NULL AND (t.artist_id = $1 OR v.artist_id = $1)
             ORDER BY quality_rank(t.quality) DESC, t.id",
        )
        .bind(artist_id)
        .fetch_all(&self.pool)
        .await?;
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM video_chapters WHERE video_id = $1").bind(id).execute(&mut *tx).await?;
        for (i, s) in spans.iter().enumerate() {
            let k = song_key(&s.title);
            let track = library.iter().find(|(_, t)| song_key(t) == k).map(|(tid, _)| *tid);
            sqlx::query("INSERT INTO video_chapters (video_id, idx, start_ms, end_ms, title, track_id) VALUES ($1, $2, $3, $4, $5, $6)")
                .bind(id)
                .bind(i32::try_from(i).unwrap_or(i32::MAX))
                .bind(s.start_ms)
                .bind(s.end_ms)
                .bind(&s.title)
                .bind(track)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("UPDATE videos SET chapters_source = $2, chapters_error = NULL WHERE id = $1").bind(id).bind(source).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}

/// A `VELA_VIDEOS` mappái: felveszi őket, ha még nincsenek meg.
pub async fn ensure_folders(pool: &PgPool, paths: &[PathBuf]) -> sqlx::Result<()> {
    for p in paths {
        let path = crate::scan::store::path_str(&crate::api::folders::clean(&p.to_string_lossy()));
        let added = sqlx::query("INSERT INTO video_folders (path) VALUES ($1) ON CONFLICT (path) DO NOTHING").bind(&path).execute(pool).await?.rows_affected();
        if added > 0 {
            tracing::info!("új videómappa: {path}");
        }
    }
    Ok(())
}

/// A képkocka ideje: [`FRAME_STEP_MS`]-re lefelé kerekítve, nem negatív.
pub fn frame_time(ms: i64) -> i64 {
    ms.max(0) / FRAME_STEP_MS * FRAME_STEP_MS
}

/// Az ffmpeg kimeneti beállításai a hangsáv kivonatához.
pub fn extract_args(a: &probe::AudioStream) -> Vec<String> {
    let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
    if a.codec == "flac" {
        // Változatlanul (bit-pontos, újrakódolás nélkül).
        return s(&["-c:a", "copy"]);
    }
    if probe::lossless(Some(&a.codec)) {
        // Veszteségmentes forrás: ugyanannyi értékes bittel.
        return match a.bits {
            Some(b) if b <= 16 => s(&["-c:a", "flac", "-sample_fmt", "s16"]),
            Some(b) if b > 24 => s(&["-c:a", "flac", "-sample_fmt", "s32", "-strict", "experimental"]),
            _ => s(&["-c:a", "flac", "-sample_fmt", "s32", "-bits_per_raw_sample", "24"]),
        };
    }
    // Veszteséges forrás: a dekódolt jel 24 biten (a lebegőpontos kimenet így nem veszít).
    s(&["-c:a", "flac", "-sample_fmt", "s32", "-bits_per_raw_sample", "24"])
}

/// A hangerő-görbe: [`chapters::STEP_MS`] lépésenként a hangosság (dB, RMS), egy csatornára
/// lekeverve, 4 kHz-en (a számhatárok kereséséhez ennyi elég).
async fn loudness_curve(ffmpeg: &Path, audio: &Path) -> anyhow::Result<Vec<f32>> {
    const RATE: usize = 4000;
    let out = tokio::process::Command::new(ffmpeg)
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(audio)
        .args(["-ac", "1", "-ar", "4000", "-c:a", "pcm_s16le", "-f", "s16le", "-"])
        .kill_on_drop(true)
        .output()
        .await?;
    if !out.status.success() {
        anyhow::bail!("ffmpeg: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let per_step = RATE * usize::try_from(chapters::STEP_MS).unwrap_or(500) / 1000;
    let samples: Vec<i16> = out.stdout.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
    Ok(samples
        .chunks(per_step)
        .map(|c| {
            let sum: f64 = c.iter().map(|v| f64::from(*v) * f64::from(*v)).sum();
            let rms = (sum / c.len() as f64).sqrt() / 32768.0;
            (20.0 * rms.max(1e-6).log10()) as f32
        })
        .collect())
}

/// A koncert címe a kereséshez: a „Live at …” cím marad, a minőségi címkék már nincsenek benne.
fn concert_title(title: &str) -> String {
    title.trim().to_owned()
}

/// A dal címe összehasonlításhoz: a zárójeles kiegészítők („(Live)”, „[Remastered]”) nélkül.
fn song_key(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let k = crate::text::key(&out);
    if k.is_empty() { crate::text::key(title) } else { k }
}

/// A mappa videófájljai (rekurzívan, a rejtett mappák nélkül).
fn walk(root: &Path) -> std::io::Result<Vec<Found>> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    std::fs::read_dir(root)?;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                stack.push(path);
            } else if names::is_video(&path) {
                let modified = meta.modified().map(DateTime::<Utc>::from).unwrap_or_else(|_| Utc::now());
                // Az adatbázis mikroszekundumig tárol: így az összevetés pontos.
                let modified = DateTime::from_timestamp_micros(modified.timestamp_micros()).unwrap_or(modified);
                out.push(Found { path, size: i64::try_from(meta.len()).unwrap_or(i64::MAX), modified });
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audio(codec: &str, bits: Option<i32>) -> probe::AudioStream {
        probe::AudioStream { index: 1, codec: codec.into(), sample_rate: 48_000, channels: 6, bits }
    }

    #[test]
    fn hangkivonat_beallitasai() {
        assert_eq!(extract_args(&audio("flac", Some(24))), ["-c:a", "copy"]);
        assert_eq!(extract_args(&audio("pcm_s16le", Some(16))), ["-c:a", "flac", "-sample_fmt", "s16"]);
        assert_eq!(extract_args(&audio("truehd", Some(24))), ["-c:a", "flac", "-sample_fmt", "s32", "-bits_per_raw_sample", "24"]);
        assert_eq!(extract_args(&audio("pcm_s32le", Some(32))), ["-c:a", "flac", "-sample_fmt", "s32", "-strict", "experimental"]);
        assert_eq!(extract_args(&audio("ac3", None)), ["-c:a", "flac", "-sample_fmt", "s32", "-bits_per_raw_sample", "24"]);
    }

    #[test]
    fn kepkocka_ideje() {
        assert_eq!(frame_time(-20), 0);
        assert_eq!(frame_time(4_999), 0);
        assert_eq!(frame_time(5_000), 5_000);
        assert_eq!(frame_time(61_234), 60_000);
    }

    #[test]
    fn dalcim_kulcsa() {
        assert_eq!(song_key("Só és szél (Live)"), song_key("So es Szel"));
        assert_eq!(song_key("Fekete tenger [Remastered 2016]"), "fekete tenger");
        assert_eq!(song_key("(Intro)"), "intro");
    }

    #[test]
    fn mappabejaras() {
        let dir = std::env::temp_dir().join(format!("vela-videok-{}", std::process::id()));
        let sub = dir.join("Argo Kvartett");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(dir.join(".rejtett")).unwrap();
        std::fs::write(sub.join("Csillagtérkép.mkv"), b"x").unwrap();
        std::fs::write(dir.join("Lidia Mare - Fekete tenger.mp4"), b"xy").unwrap();
        std::fs::write(dir.join("borito.jpg"), b"j").unwrap();
        std::fs::write(dir.join(".rejtett").join("titok.mkv"), b"z").unwrap();
        let found = walk(&dir).unwrap();
        let names: Vec<String> = found.iter().map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(names.contains(&"Csillagtérkép.mkv".to_owned()));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(walk(&dir).is_err(), "a nem létező mappa hiba");
    }
}
