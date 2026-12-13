//! A zenetár szkennelése: a figyelt mappák bejárása, a változott kiadásmappák beolvasása
//! (címkék, formátum, borító), mentés az adatbázisba, az eltűnt fájlok törlése.
//!
//! Egyszerre egy szkennelés fut. A kiadásmappákat az ujjlenyomatuk alapján csak akkor
//! olvassa újra, ha bennük valami változott (vagy kényszerített szkennelésnél).
//!
//! Biztonság hálózati meghajtóknál: ha a mappa nem érhető el, vagy üresnek látszik, de a
//! zenetárban vannak belőle albumok (pl. nincs csatolva a NAS), semmit nem töröl, csak hibát
//! jegyez fel a mappához.

pub mod group;
pub mod read;
pub mod store;
pub mod walk;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Local, NaiveTime, Utc};
use futures::StreamExt;
use serde::Serialize;
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;

use crate::covers::CoverStore;
use read::ReadRelease;
use store::{SavedCover, path_str};

/// Hol tart a szkennelés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum ScanPhase {
    /// Fájlok keresése a mappában.
    Walking,
    /// Metaadatok és borítók olvasása.
    Reading,
    /// Az eltűnt fájlok törlése.
    Cleaning,
}

/// A futó szkennelés állapota.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub id: i64,
    /// Ha csak egy mappát szkennel.
    pub folder_id: Option<i64>,
    /// Az éppen szkennelt mappa.
    pub current_folder: Option<String>,
    pub phase: ScanPhase,
    /// Az eddig talált hangfájlok (a mappák bejárásával nő).
    pub files_total: u64,
    /// Ebből már feldolgozva.
    pub files_done: u64,
    /// Újraolvasott (új vagy változott) fájlok.
    pub files_read: u64,
    pub files_failed: u64,
    pub started_at: DateTime<Utc>,
}

/// Egy befejezett szkennelés.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub id: i64,
    /// done | stopped | failed
    pub status: String,
    pub files_seen: u64,
    pub files_read: u64,
    pub files_failed: u64,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScanStatus {
    /// A futó szkennelés, ha van.
    pub running: Option<ScanProgress>,
    /// Az utolsó befejezett szkennelés.
    pub last: Option<ScanSummary>,
    /// A napi szkennelés ideje (szerveridő, `óó:pp`), ha be van kapcsolva.
    pub daily_at: Option<String>,
    /// A következő ütemezett szkennelés.
    pub next_run_at: Option<DateTime<Utc>>,
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("már fut egy szkennelés")]
    AlreadyRunning,
    #[error("nincs ilyen figyelt mappa")]
    UnknownFolder,
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

#[derive(Default)]
struct Counters {
    total: AtomicU64,
    done: AtomicU64,
    read: AtomicU64,
    failed: AtomicU64,
}

struct Running {
    id: i64,
    folder_id: Option<i64>,
    started_at: DateTime<Utc>,
    cancel: CancellationToken,
    counters: Arc<Counters>,
    current: Arc<Mutex<(Option<String>, ScanPhase)>>,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    last: Option<ScanSummary>,
}

pub struct Scanner {
    pool: PgPool,
    covers: Arc<CoverStore>,
    threads: usize,
    state: Mutex<State>,
}

impl Scanner {
    /// `threads`: egyszerre ennyi mappát olvas (a lemez és a processzor terhelése).
    pub fn new(pool: PgPool, covers: Arc<CoverStore>, threads: usize) -> Arc<Self> {
        Arc::new(Self { pool, covers, threads: threads.max(1), state: Mutex::default() })
    }

    pub fn status(&self) -> ScanStatus {
        let state = self.state.lock().expect("scan state");
        ScanStatus {
            running: state.running.as_ref().map(|r| {
                let (folder, phase) = r.current.lock().expect("scan current").clone();
                ScanProgress {
                    id: r.id,
                    folder_id: r.folder_id,
                    current_folder: folder,
                    phase,
                    files_total: r.counters.total.load(Ordering::Relaxed),
                    files_done: r.counters.done.load(Ordering::Relaxed),
                    files_read: r.counters.read.load(Ordering::Relaxed),
                    files_failed: r.counters.failed.load(Ordering::Relaxed),
                    started_at: r.started_at,
                }
            }),
            last: state.last.clone(),
            daily_at: None,
            next_run_at: None,
        }
    }

    /// Leállítja a futó szkennelést (a már mentett mappák megmaradnak, törlés nem történik).
    /// Igaz, ha futott.
    pub fn stop(&self) -> bool {
        let state = self.state.lock().expect("scan state");
        state.running.as_ref().map(|r| r.cancel.cancel()).is_some()
    }

    /// Kiadásmappák azonnali újraolvasása szkennelés nélkül (pl. a metaadat-javítások
    /// visszaállítása után). `dirs`: (zenetármappa, kiadásmappa, utoljára látó szkennelés).
    /// Hamis, ha épp fut egy szkennelés, vagy valamelyik mappa nem olvasható: azt a következő
    /// szkennelés olvassa be.
    pub async fn reread(&self, dirs: Vec<(i64, String, i64)>) -> sqlx::Result<bool> {
        if self.state.lock().expect("scan state").running.is_some() {
            return Ok(false);
        }
        let mut artists = HashMap::new();
        for (folder_id, dir, seen_scan) in dirs {
            let root = PathBuf::from(&dir);
            let walked = tokio::task::spawn_blocking(move || walk::walk(&root, &CancellationToken::new())).await;
            let found = walked.ok().and_then(|w| w.ok().flatten()).and_then(|w| w.dirs.into_iter().find(|d| d.dir == Path::new(&dir)));
            let Some(found) = found else {
                tracing::warn!(dir, "a mappa nem olvasható újra");
                return Ok(false);
            };
            let covers = self.covers.clone();
            let Ok((read, saved)) = tokio::task::spawn_blocking(move || read_and_store_covers(found, &covers)).await else {
                return Ok(false);
            };
            store::save_release_dir(&self.pool, &mut artists, folder_id, seen_scan, &read, &saved).await?;
        }
        store::remove_orphans(&self.pool).await?;
        Ok(true)
    }

    /// Szkennelés indítása a háttérben: egy mappáé (`folder_id`) vagy mindegyiké. `force`:
    /// a változatlan mappákat is újraolvassa. A szkennelés azonosítóját adja.
    pub async fn start(self: &Arc<Self>, folder_id: Option<i64>, force: bool) -> Result<i64, StartError> {
        let folders: Vec<(i64, String)> = sqlx::query!("SELECT id, path FROM library_folders WHERE $1::bigint IS NULL OR id = $1 ORDER BY path", folder_id)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(|r| (r.id, r.path))
            .collect();
        if folder_id.is_some() && folders.is_empty() {
            return Err(StartError::UnknownFolder);
        }

        let cancel = CancellationToken::new();
        let counters = Arc::new(Counters::default());
        let current = Arc::new(Mutex::new((None, ScanPhase::Walking)));
        {
            let mut state = self.state.lock().expect("scan state");
            if state.running.is_some() {
                return Err(StartError::AlreadyRunning);
            }
            state.running = Some(Running {
                id: 0,
                folder_id,
                started_at: Utc::now(),
                cancel: cancel.clone(),
                counters: counters.clone(),
                current: current.clone(),
            });
        }
        let id = match sqlx::query_scalar!("INSERT INTO scans (folder_id, forced) VALUES ($1, $2) RETURNING id", folder_id, force)
            .fetch_one(&self.pool)
            .await
        {
            Ok(id) => id,
            Err(e) => {
                self.state.lock().expect("scan state").running = None;
                return Err(e.into());
            }
        };
        if let Some(r) = self.state.lock().expect("scan state").running.as_mut() {
            r.id = id;
        }
        tracing::info!(scan = id, folders = folders.len(), force, "szkennelés indul");

        let this = self.clone();
        tokio::spawn(async move {
            let started_at = Utc::now();
            let ctx = Ctx { scan_id: id, force, cancel, counters: counters.clone(), current };
            let (status, error) = match this.run(&ctx, folders).await {
                Ok(true) => ("done", None),
                Ok(false) => ("stopped", None),
                Err(e) => {
                    tracing::error!("a szkennelés hibával leállt: {e:#}");
                    ("failed", Some(format!("{e:#}")))
                }
            };
            let summary = ScanSummary {
                id,
                status: status.into(),
                files_seen: counters.done.load(Ordering::Relaxed),
                files_read: counters.read.load(Ordering::Relaxed),
                files_failed: counters.failed.load(Ordering::Relaxed),
                started_at,
                finished_at: Utc::now(),
                error,
            };
            let as_int = |n: u64| i32::try_from(n).unwrap_or(i32::MAX);
            if let Err(e) = sqlx::query!(
                "UPDATE scans SET finished_at = now(), status = $2, files_seen = $3, files_read = $4, files_failed = $5, error = $6 WHERE id = $1",
                id,
                summary.status,
                as_int(summary.files_seen),
                as_int(summary.files_read),
                as_int(summary.files_failed),
                summary.error
            )
            .execute(&this.pool)
            .await
            {
                tracing::warn!("a szkennelés eredménye nem menthető: {e}");
            }
            tracing::info!(scan = id, status, seen = summary.files_seen, read = summary.files_read, failed = summary.files_failed, "szkennelés vége");
            let mut state = this.state.lock().expect("scan state");
            state.running = None;
            state.last = Some(summary);
        });
        Ok(id)
    }

    /// Igaz, ha végigért (nem állították le).
    async fn run(&self, ctx: &Ctx, folders: Vec<(i64, String)>) -> anyhow::Result<bool> {
        let mut any_completed = false;
        for (folder_id, path) in folders {
            if ctx.cancel.is_cancelled() {
                return Ok(false);
            }
            match self.scan_folder(ctx, folder_id, &path).await? {
                FolderResult::Done => any_completed = true,
                FolderResult::Skipped => {}
                FolderResult::Stopped => return Ok(false),
            }
        }
        if any_completed {
            ctx.set(None, ScanPhase::Cleaning);
            store::remove_orphans(&self.pool).await?;
        }
        Ok(true)
    }

    async fn scan_folder(&self, ctx: &Ctx, folder_id: i64, root: &str) -> anyhow::Result<FolderResult> {
        ctx.set(Some(root.to_owned()), ScanPhase::Walking);
        let walked = {
            let (root, cancel) = (PathBuf::from(root), ctx.cancel.clone());
            tokio::task::spawn_blocking(move || walk::walk(&root, &cancel)).await?
        };
        let walked = match walked {
            Ok(Some(w)) => w,
            Ok(None) => return Ok(FolderResult::Stopped),
            Err(e) => {
                let msg = format!("A mappa nem érhető el: {e}");
                tracing::warn!(folder = root, "{msg}");
                store::set_folder_result(&self.pool, folder_id, Some(&msg)).await?;
                return Ok(FolderResult::Skipped);
            }
        };
        for (path, err) in &walked.errors {
            tracing::warn!("nem olvasható: {}: {err}", path.display());
        }
        if walked.dirs.is_empty() && store::version_count(&self.pool, folder_id).await? > 0 {
            let msg = "A mappa üresnek látszik, de a zenetárban vannak belőle albumok – nincs csatolva a meghajtó? A zenetár nem változott.";
            tracing::warn!(folder = root, "{msg}");
            store::set_folder_result(&self.pool, folder_id, Some(msg)).await?;
            return Ok(FolderResult::Skipped);
        }

        ctx.counters.total.fetch_add(walked.file_count() as u64, Ordering::Relaxed);
        ctx.set(Some(root.to_owned()), ScanPhase::Reading);
        let known = store::fingerprints(&self.pool, folder_id).await?;
        let seen_dirs: Vec<String> = walked.dirs.iter().map(|d| path_str(&d.dir)).collect();
        let (unchanged, changed): (Vec<_>, Vec<_>) =
            walked.dirs.into_iter().partition(|d| !ctx.force && known.get(&path_str(&d.dir)) == Some(&d.fingerprint));

        let unchanged_files: usize = unchanged.iter().map(|d| d.files.len()).sum();
        store::mark_seen(&self.pool, &unchanged.iter().map(|d| path_str(&d.dir)).collect::<Vec<_>>(), ctx.scan_id).await?;
        ctx.counters.done.fetch_add(unchanged_files as u64, Ordering::Relaxed);

        let mut artists: HashMap<String, i64> = HashMap::new();
        let mut reads = futures::stream::iter(changed.into_iter().map(|dir| {
            let covers = self.covers.clone();
            tokio::task::spawn_blocking(move || read_and_store_covers(dir, &covers))
        }))
        .buffer_unordered(self.threads);
        while let Some(joined) = reads.next().await {
            if ctx.cancel.is_cancelled() {
                return Ok(FolderResult::Stopped);
            }
            let (read, covers) = joined?;
            store::save_release_dir(&self.pool, &mut artists, folder_id, ctx.scan_id, &read, &covers).await?;
            ctx.counters.done.fetch_add(read.dir.files.len() as u64, Ordering::Relaxed);
            ctx.counters.read.fetch_add(read.dir.files.len() as u64, Ordering::Relaxed);
            ctx.counters.failed.fetch_add(read.failed.len() as u64, Ordering::Relaxed);
        }
        if ctx.cancel.is_cancelled() {
            return Ok(FolderResult::Stopped);
        }

        ctx.set(Some(root.to_owned()), ScanPhase::Cleaning);
        let removed = store::remove_unseen(&self.pool, folder_id, ctx.scan_id, &seen_dirs).await?;
        if removed > 0 {
            tracing::info!(folder = root, removed, "eltűnt albumverziók törölve");
        }
        store::set_folder_result(&self.pool, folder_id, None).await?;
        Ok(FolderResult::Done)
    }
}

enum FolderResult {
    Done,
    /// Nem elérhető vagy gyanúsan üres: nem nyúlt hozzá.
    Skipped,
    Stopped,
}

struct Ctx {
    scan_id: i64,
    force: bool,
    cancel: CancellationToken,
    counters: Arc<Counters>,
    current: Arc<Mutex<(Option<String>, ScanPhase)>>,
}

impl Ctx {
    fn set(&self, folder: Option<String>, phase: ScanPhase) {
        let mut c = self.current.lock().expect("scan current");
        if folder.is_some() {
            c.0 = folder;
        }
        c.1 = phase;
    }
}

fn read_and_store_covers(dir: walk::ReleaseDir, covers: &CoverStore) -> (ReadRelease, Vec<Option<SavedCover>>) {
    let read = read::read_release(dir);
    let saved = read
        .releases
        .iter()
        .map(|(_, found)| {
            let found = found.as_ref()?;
            match covers.save(&found.data) {
                Ok(id) => Some(SavedCover { id, found: read::FoundCover { data: Vec::new(), ..found.clone() } }),
                Err(e) => {
                    tracing::warn!("borító nem menthető ({}): {e}", read.dir.dir.display());
                    None
                }
            }
        })
        .collect();
    (read, saved)
}

/// A következő napi szkennelés ideje (helyi idő szerint): ma, ha még nem múlt el, különben holnap.
pub fn next_daily_run(at: NaiveTime, now: chrono::NaiveDateTime) -> chrono::NaiveDateTime {
    let today = now.date().and_time(at);
    if today > now { today } else { today + chrono::Duration::days(1) }
}

/// Naponta egyszer, a megadott helyi időpontban elindítja a szkennelést (ha épp nem fut).
pub async fn run_daily(scanner: Arc<Scanner>, at: NaiveTime) {
    loop {
        let now = Local::now();
        let next = next_daily_run(at, now.naive_local());
        let wait = (next - now.naive_local()).to_std().unwrap_or_default();
        tokio::time::sleep(wait).await;
        match scanner.start(None, false).await {
            Ok(_) | Err(StartError::AlreadyRunning) => {}
            Err(e) => tracing::warn!("az ütemezett szkennelés nem indult: {e}"),
        }
        // Ne induljon kétszer ugyanabban a percben.
        tokio::time::sleep(std::time::Duration::from_secs(61)).await;
    }
}

#[cfg(test)]
mod daily_tests {
    use chrono::{NaiveDate, NaiveTime};

    use super::next_daily_run;

    #[test]
    fn next_run_today_or_tomorrow() {
        let at = NaiveTime::from_hms_opt(4, 0, 0).unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        assert_eq!(next_daily_run(at, day.and_hms_opt(3, 59, 0).unwrap()), day.and_time(at));
        assert_eq!(next_daily_run(at, day.and_hms_opt(4, 0, 0).unwrap()), day.succ_opt().unwrap().and_time(at));
        assert_eq!(next_daily_run(at, day.and_hms_opt(23, 0, 0).unwrap()), day.succ_opt().unwrap().and_time(at));
    }
}
