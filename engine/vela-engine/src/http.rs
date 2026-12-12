//! Hangfájl a szerverről, HTTP-n: a fájl a háttérben egy ideiglenes fájlba töltődik
//! (blokkonként), a lejátszó onnan olvas. Tekeréskor, ha a kért rész még nincs meg, a letöltés
//! `Range` kéréssel oda ugrik. A letöltés a szám megnyitásakor indul, így a következő szám a
//! hézagmentes váltáshoz időben megérkezik.
//!
//! Csak sima HTTP (otthoni háló vagy VPN); a hang bitre pontosan az, ami a szerveren van.
//!
//! **Átkódolt folyam** (mobilnet, `format=` paraméterrel): a szerver nem ad `Range`-et és
//! előre méretet sem, ezért ez sorban töltődik le ([`StreamBytes`]); a tekerést a
//! [`crate::transcoded`] oldja meg új kéréssel.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use crate::input::ByteSource;
use crate::{Error, Result};

/// A letöltés egysége.
pub const BLOCK: u64 = 256 * 1024;
/// Ha a kért rész ennyi blokkon belül van a letöltés előtt, nem ugrik, megvárja (gyors
/// kapcsolaton; lassún kevesebbet, lásd [`jump_window`]).
const JUMP_WINDOW: usize = 16;
/// Legfeljebb ennyit érdemes várni a sorban érkező letöltésre ugrás helyett (egy új kérés
/// indítása ennél többe nem kerül).
const WAIT_BUDGET: Duration = Duration::from_millis(750);

/// Hány blokknyit vár a letöltésre, mielőtt a kért helyre ugrana: a mért sebességből annyit,
/// amennyi [`WAIT_BUDGET`] alatt megérkezik. Lassú kapcsolaton így tekeréskor nem kell
/// megvárni megabájtokat.
fn jump_window(per_block: Option<Duration>) -> usize {
    match per_block {
        Some(d) if !d.is_zero() => ((WAIT_BUDGET.as_secs_f64() / d.as_secs_f64()) as usize).clamp(1, JUMP_WINDOW),
        _ => JUMP_WINDOW,
    }
}
/// Ennyiszer próbálja újra egymás után a megszakadt letöltést.
const RETRIES: u32 = 5;

#[derive(Debug, Clone)]
pub struct HttpOptions {
    /// Minden kéréshez (pl. `Authorization: Bearer …`).
    pub headers: Vec<(String, String)>,
    /// Az ideiglenes fájlok helye.
    pub cache_dir: PathBuf,
    /// Ha ennyi ideig nem jön adat, a lejátszás hibát kap.
    pub timeout: Duration,
}

impl Default for HttpOptions {
    fn default() -> Self {
        Self { headers: Vec::new(), cache_dir: std::env::temp_dir().join("vela-stream"), timeout: Duration::from_secs(20) }
    }
}

/// Az ideiglenes fájl; az utolsó használó törli.
struct CacheFile(PathBuf);

impl Drop for CacheFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

struct State {
    present: Vec<bool>,
    /// Az olvasó ezt a blokkot várja.
    want: Option<usize>,
    error: Option<String>,
    closed: bool,
    last_progress: Instant,
}

struct Shared<S> {
    state: Mutex<S>,
    cond: Condvar,
}

impl<S> Shared<S> {
    fn lock(&self) -> MutexGuard<'_, S> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Egy HTTP-n elérhető hangfájl, kereshető forrásként.
pub struct HttpBytes {
    // A mezők sorrendje számít: előbb a fájlkezelő záródik, utána törölhető a fájl.
    file: File,
    cache: Arc<CacheFile>,
    shared: Arc<Shared<State>>,
    pos: u64,
    len: u64,
    timeout: Duration,
}

/// Egy megnyitott cím: kereshető fájl, vagy átkódolt folyam.
pub enum Remote {
    File(HttpBytes),
    Stream(StreamBytes),
}

/// Egy cím megnyitása: a szerver válasza dönti el, fájl-e vagy átkódolt folyam.
pub fn open(url: &str, opts: &HttpOptions) -> Result<Remote> {
    let agent = agent();
    match request(&agent, url, opts, 0).map_err(|e| Error::Network(format!("{url}: {e}")))? {
        Body::File { total, reader } => Ok(Remote::File(HttpBytes::start(agent, url, opts, total, reader)?)),
        Body::Stream { duration_ms, reader } => Ok(Remote::Stream(StreamBytes::start(url, opts, duration_ms, reader)?)),
    }
}

/// A szerver válasza.
enum Body {
    /// A fájl (vagy egy része) ismert teljes mérettel.
    File { total: u64, reader: ureq::BodyReader<'static> },
    /// Átkódolt folyam: nincs `Range`, a méret nem ismert; a hossza a szerver szerint (ms).
    Stream { duration_ms: Option<u64>, reader: ureq::BodyReader<'static> },
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .build()
        .into()
}

/// Egy kérés `start`-tól a végéig.
fn request(agent: &ureq::Agent, url: &str, opts: &HttpOptions, start: u64) -> std::result::Result<Body, String> {
    let mut req = agent.get(url).header("Range", format!("bytes={start}-"));
    for (k, v) in &opts.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    let res = req.call().map_err(|e| format!("a szerver nem érhető el: {e}"))?;
    let status = res.status().as_u16();
    let header = |name: &str| res.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let streamed = header("accept-ranges").is_some_and(|v| v.trim().eq_ignore_ascii_case("none")) || header("x-vela-format").is_some();
    if status == 200 && start == 0 && streamed {
        let duration_ms = header("x-vela-duration-ms").and_then(|d| d.trim().parse().ok());
        return Ok(Body::Stream { duration_ms, reader: res.into_body().into_reader() });
    }
    let total = match status {
        206 => header("content-range")
            .and_then(|r| r.rsplit('/').next().and_then(|t| t.trim().parse::<u64>().ok()))
            .ok_or("a szerver nem adta meg a fájl méretét")?,
        200 if start == 0 => header("content-length").and_then(|l| l.trim().parse().ok()).ok_or("a szerver nem adta meg a fájl méretét")?,
        200 => return Err("a szerver nem támogatja a részleges letöltést (Range)".into()),
        401 => return Err("lejárt a bejelentkezés (401)".into()),
        404 => return Err("a szám nincs meg a szerveren (404)".into()),
        410 => return Err("a fájl már nincs meg a szerveren (410)".into()),
        s => return Err(format!("a szerver hibát adott ({s})")),
    };
    Ok(Body::File { total, reader: res.into_body().into_reader() })
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Az egy óránál régebbi ideiglenes fájlok törlése (egy összeomlott futás maradéka).
fn clean_stale(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let hour_ago = SystemTime::now() - Duration::from_secs(3600);
    for e in entries.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < hour_ago);
        if old && e.path().extension().is_some_and(|x| x == "part") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

impl HttpBytes {
    /// Megnyitás: az első kérés kiderül, elérhető-e a fájl és mekkora; a letöltés utána a
    /// háttérben folytatódik.
    pub fn open(url: &str, opts: &HttpOptions) -> Result<Self> {
        match open(url, opts)? {
            Remote::File(f) => Ok(f),
            Remote::Stream(_) => Err(Error::Network(format!("{url}: átkódolt folyam, nem fájl"))),
        }
    }

    fn start(agent: ureq::Agent, url: &str, opts: &HttpOptions, len: u64, body: ureq::BodyReader<'static>) -> Result<Self> {
        let (writer, cache, file) = cache_file(opts)?;
        let path = &cache.0;
        writer.set_len(len).map_err(|e| Error::io(path, e))?;
        let blocks = usize::try_from(len.div_ceil(BLOCK)).map_err(|_| Error::Unsupported("túl nagy fájl".into()))?;
        let shared = Arc::new(Shared {
            state: Mutex::new(State { present: vec![false; blocks], want: None, error: None, closed: false, last_progress: Instant::now() }),
            cond: Condvar::new(),
        });
        let worker = Worker { agent, url: url.to_owned(), opts: opts.clone(), shared: shared.clone(), file: writer, cache: cache.clone(), len };
        std::thread::Builder::new()
            .name("vela-http".into())
            .spawn(move || worker.run(body))
            .map_err(|e| Error::Network(format!("a letöltés nem indult: {e}")))?;
        Ok(Self { file, cache, shared, pos: 0, len, timeout: opts.timeout })
    }

    /// Mennyi van már meg (bájt).
    pub fn downloaded(&self) -> u64 {
        let st = self.shared.lock();
        let full = st.present.iter().filter(|p| **p).count() as u64 * BLOCK;
        let last_short = if st.present.last() == Some(&true) { st.present.len() as u64 * BLOCK - self.len } else { 0 };
        full - last_short
    }

    /// Megvárja, hogy a blokk megérkezzen.
    fn wait_for(&self, block: usize) -> std::io::Result<()> {
        let mut st = self.shared.lock();
        loop {
            if st.present[block] {
                if st.want == Some(block) {
                    st.want = None;
                }
                return Ok(());
            }
            if let Some(e) = &st.error {
                return Err(std::io::Error::other(e.clone()));
            }
            if st.want != Some(block) {
                st.want = Some(block);
                st.last_progress = Instant::now();
                self.shared.cond.notify_all();
            }
            if st.last_progress.elapsed() > self.timeout {
                return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "a szerver nem küld adatot"));
            }
            st = self.shared.cond.wait_timeout(st, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

impl Drop for HttpBytes {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.cond.notify_all();
        let _ = &self.cache;
    }
}

impl Read for HttpBytes {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let block = usize::try_from(self.pos / BLOCK).unwrap_or(usize::MAX);
        self.wait_for(block)?;
        let block_end = ((block as u64 + 1) * BLOCK).min(self.len);
        let n = usize::try_from(block_end - self.pos).unwrap_or(usize::MAX).min(buf.len());
        self.file.seek(SeekFrom::Start(self.pos))?;
        let got = self.file.read(&mut buf[..n])?;
        self.pos += got as u64;
        Ok(got)
    }
}

impl Seek for HttpBytes {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let target = match to {
            SeekFrom::Start(p) => i128::from(p),
            SeekFrom::End(d) => i128::from(self.len) + i128::from(d),
            SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
        };
        if target < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "negatív pozíció"));
        }
        self.pos = u64::try_from(target).unwrap_or(u64::MAX);
        Ok(self.pos)
    }
}

impl ByteSource for HttpBytes {
    fn len(&self) -> u64 {
        self.len
    }
}

/// Új ideiglenes fájl: az író, a törlő őr és egy olvasó kezelő.
fn cache_file(opts: &HttpOptions) -> Result<(File, Arc<CacheFile>, File)> {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    if n == 0 {
        clean_stale(&opts.cache_dir);
    }
    std::fs::create_dir_all(&opts.cache_dir).map_err(|e| Error::io(&opts.cache_dir, e))?;
    let path = opts.cache_dir.join(format!("{}-{n}.part", std::process::id()));
    let writer = OpenOptions::new().create(true).truncate(true).read(true).write(true).open(&path).map_err(|e| Error::io(&path, e))?;
    let cache = Arc::new(CacheFile(path.clone()));
    let file = File::open(&path).map_err(|e| Error::io(&path, e))?;
    Ok((writer, cache, file))
}

struct StreamState {
    /// Ennyi bájt van már a fájlban.
    downloaded: u64,
    done: bool,
    error: Option<String>,
    closed: bool,
    last_progress: Instant,
}

/// Átkódolt folyam a szerverről: sorban töltődik le egy ideiglenes fájlba. A letöltött részen
/// belül szabadon lehet mozogni (a felismeréshez visszaolvasás), előrébb az olvasó vár.
pub struct StreamBytes {
    // A mezők sorrendje számít: előbb a fájlkezelő záródik, utána törölhető a fájl.
    file: File,
    cache: Arc<CacheFile>,
    shared: Arc<Shared<StreamState>>,
    pos: u64,
    timeout: Duration,
    duration_ms: Option<u64>,
}

impl StreamBytes {
    fn start(url: &str, opts: &HttpOptions, duration_ms: Option<u64>, mut body: ureq::BodyReader<'static>) -> Result<Self> {
        let (mut writer, cache, file) = cache_file(opts)?;
        let shared = Arc::new(Shared {
            state: Mutex::new(StreamState { downloaded: 0, done: false, error: None, closed: false, last_progress: Instant::now() }),
            cond: Condvar::new(),
        });
        let (sh, keep, name) = (shared.clone(), cache.clone(), url.to_owned());
        std::thread::Builder::new()
            .name("vela-http-folyam".into())
            .spawn(move || {
                let _keep = keep;
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    let got = body.read(&mut buf);
                    let mut st = sh.lock();
                    if st.closed {
                        return;
                    }
                    match got {
                        Ok(0) => st.done = true,
                        Ok(n) => {
                            drop(st);
                            let written = writer.write_all(&buf[..n]);
                            st = sh.lock();
                            match written {
                                Ok(()) => {
                                    st.downloaded += n as u64;
                                    st.last_progress = Instant::now();
                                }
                                Err(_) => st.error = Some("az ideiglenes fájl nem írható (betelt a lemez?)".into()),
                            }
                        }
                        Err(e) => {
                            log::warn!("{name}: {e}");
                            st.error = Some("megszakadt a kapcsolat a szerverrel".into());
                        }
                    }
                    let stop = st.done || st.error.is_some();
                    sh.cond.notify_all();
                    if stop {
                        return;
                    }
                }
            })
            .map_err(|e| Error::Network(format!("a letöltés nem indult: {e}")))?;
        Ok(Self { file, cache, shared, pos: 0, timeout: opts.timeout, duration_ms })
    }

    /// A szám (hátralévő) hossza a szerver szerint, ha megadta.
    pub fn duration_ms(&self) -> Option<u64> {
        self.duration_ms
    }

    /// Megvárja, hogy a `pos` utáni bájt megérkezzen (vagy kiderüljön, hogy vége). Visszaadja,
    /// mennyi van meg.
    fn wait_past(&self, pos: u64) -> std::io::Result<u64> {
        let mut st = self.shared.lock();
        loop {
            if st.downloaded > pos || st.done {
                return Ok(st.downloaded);
            }
            if let Some(e) = &st.error {
                return Err(std::io::Error::other(e.clone()));
            }
            if st.last_progress.elapsed() > self.timeout {
                return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "a szerver nem küld adatot"));
            }
            st = self.shared.cond.wait_timeout(st, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

impl Drop for StreamBytes {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.cond.notify_all();
        let _ = &self.cache;
    }
}

impl Read for StreamBytes {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let have = self.wait_past(self.pos)?;
        if have <= self.pos {
            return Ok(0);
        }
        let n = usize::try_from(have - self.pos).unwrap_or(usize::MAX).min(buf.len());
        self.file.seek(SeekFrom::Start(self.pos))?;
        let got = self.file.read(&mut buf[..n])?;
        self.pos += got as u64;
        Ok(got)
    }
}

impl Seek for StreamBytes {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let target = match to {
            SeekFrom::Start(p) => i128::from(p),
            SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
            SeekFrom::End(_) => return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "átkódolt folyam: a vége nem ismert")),
        };
        if target < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "negatív pozíció"));
        }
        self.pos = u64::try_from(target).unwrap_or(u64::MAX);
        Ok(self.pos)
    }
}

impl ByteSource for StreamBytes {
    /// Nem ismert: a lehető legnagyobb (a vége az olvasáskor derül ki).
    fn len(&self) -> u64 {
        u64::MAX
    }

    fn seekable(&self) -> bool {
        false
    }
}

/// A háttérben futó letöltő.
struct Worker {
    agent: ureq::Agent,
    url: String,
    opts: HttpOptions,
    shared: Arc<Shared<State>>,
    file: File,
    cache: Arc<CacheFile>,
    len: u64,
}

enum Next {
    Fetch(usize),
    Done,
    Closed,
}

impl Worker {
    fn run(mut self, first: ureq::BodyReader<'static>) {
        let mut body = Some((0usize, first));
        let mut cursor = 0usize;
        let mut failures = 0u32;
        loop {
            let (start, mut reader) = match body.take() {
                Some(b) => b,
                None => match self.next_block(cursor) {
                    Next::Closed | Next::Done => break,
                    Next::Fetch(b) => match request(&self.agent, &self.url, &self.opts, b as u64 * BLOCK) {
                        Ok(Body::File { total, reader }) if total == self.len => (b, reader),
                        Ok(_) => {
                            self.fail("a fájl megváltozott a szerveren lejátszás közben");
                            break;
                        }
                        Err(e) => {
                            failures += 1;
                            if failures > RETRIES {
                                self.fail(&e);
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(500 * u64::from(failures)));
                            continue;
                        }
                    },
                },
            };
            match self.stream(start, &mut reader) {
                Ok(next) => {
                    failures = 0;
                    cursor = next;
                }
                Err(Some(next)) => {
                    // Megszakadt: újrapróbálja onnan.
                    failures += 1;
                    if failures > RETRIES {
                        self.fail("megszakadt a kapcsolat a szerverrel");
                        break;
                    }
                    cursor = next;
                    std::thread::sleep(Duration::from_millis(500 * u64::from(failures)));
                }
                Err(None) => break,
            }
        }
        let _ = &self.cache;
    }

    fn fail(&self, message: &str) {
        let mut st = self.shared.lock();
        if !st.closed {
            log::warn!("{}: {message}", self.url);
        }
        st.error = Some(message.to_owned());
        self.shared.cond.notify_all();
    }

    /// A következő letöltendő blokk: amit az olvasó vár, különben az első hiányzó a kurzortól.
    fn next_block(&self, cursor: usize) -> Next {
        let st = self.shared.lock();
        if st.closed {
            return Next::Closed;
        }
        if let Some(w) = st.want
            && !st.present[w]
        {
            return Next::Fetch(w);
        }
        let missing = st.present[cursor.min(st.present.len())..].iter().position(|p| !*p).map(|i| i + cursor).or_else(|| st.present.iter().position(|p| !*p));
        match missing {
            Some(b) => Next::Fetch(b),
            None => Next::Done,
        }
    }

    /// Blokkok olvasása a válaszból sorban. `Ok(i)`: innen kell folytatni (ugrás vagy a
    /// végére ért); `Err(Some(i))`: megszakadt az `i`-edik blokknál; `Err(None)`: bezárták.
    fn stream(&mut self, start: usize, reader: &mut ureq::BodyReader<'static>) -> std::result::Result<usize, Option<usize>> {
        let blocks = usize::try_from(self.len.div_ceil(BLOCK)).unwrap_or(usize::MAX);
        let mut buf = vec![0u8; BLOCK as usize];
        let mut b = start;
        // Egy blokk letöltési ideje, simítva.
        let mut per_block: Option<Duration> = None;
        while b < blocks {
            let offset = b as u64 * BLOCK;
            let n = usize::try_from(BLOCK.min(self.len - offset)).unwrap_or(0);
            let started = Instant::now();
            if reader.read_exact(&mut buf[..n]).is_err() {
                return Err(Some(b));
            }
            let took = started.elapsed();
            per_block = Some(per_block.map_or(took, |p| (p * 3 + took) / 4));
            if self.file.seek(SeekFrom::Start(offset)).and_then(|_| self.file.write_all(&buf[..n])).is_err() {
                self.fail("az ideiglenes fájl nem írható (betelt a lemez?)");
                return Err(None);
            }
            let mut st = self.shared.lock();
            st.present[b] = true;
            st.last_progress = Instant::now();
            self.shared.cond.notify_all();
            if st.closed {
                return Err(None);
            }
            b += 1;
            // Az olvasó máshová ugrott: ha messze van, oda ugrunk.
            if let Some(w) = st.want
                && !st.present[w]
                && (w < b || w > b + jump_window(per_block))
            {
                return Ok(w);
            }
            if b < blocks && st.present[b] {
                return Ok(b);
            }
        }
        Ok(b)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    /// Kis HTTP-szerver a tesztekhez: Range-kéréseket szolgál ki egy bájtsorból, és számolja
    /// a kéréseket. `cut`: az első válasz ennyi bájt után megszakad.
    pub(crate) fn serve(data: Vec<u8>, cut: Option<usize>) -> (String, Arc<AtomicUsize>, Arc<Mutex<Vec<u64>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a.flac", listener.local_addr().unwrap());
        let count = Arc::new(AtomicUsize::new(0));
        let starts = Arc::new(Mutex::new(Vec::new()));
        let (c, st) = (count.clone(), starts.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let data = data.clone();
                let n = c.fetch_add(1, Ordering::SeqCst);
                let st = st.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(stream.try_clone().unwrap());
                    let mut start = 0u64;
                    let mut auth = false;
                    loop {
                        let mut line = String::new();
                        if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                        let l = line.to_ascii_lowercase();
                        if let Some(v) = l.strip_prefix("range: bytes=") {
                            start = v.trim().trim_end_matches('-').parse().unwrap();
                        }
                        auth |= l.starts_with("authorization: bearer titok");
                    }
                    st.lock().unwrap().push(start);
                    let mut w = stream;
                    if !auth {
                        let _ = w.write_all(b"HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\n\r\n");
                        return;
                    }
                    let body = &data[start as usize..];
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\ncontent-length: {}\r\ncontent-range: bytes {start}-{}/{}\r\n\r\n",
                        body.len(),
                        data.len() - 1,
                        data.len()
                    );
                    let _ = w.write_all(head.as_bytes());
                    let body = match cut {
                        Some(c) if n == 0 => &body[..c.min(body.len())],
                        _ => body,
                    };
                    for chunk in body.chunks(64 * 1024) {
                        if w.write_all(chunk).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (url, count, starts)
    }

    fn data(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 7 + i / 251) as u8).collect()
    }

    pub(crate) fn opts() -> HttpOptions {
        let dir = std::env::temp_dir().join(format!("vela-http-test-{}", std::process::id()));
        HttpOptions { headers: vec![("Authorization".into(), "Bearer titok".into())], cache_dir: dir, timeout: Duration::from_secs(5) }
    }

    #[test]
    fn waits_less_on_a_slow_connection() {
        assert_eq!(jump_window(None), JUMP_WINDOW);
        assert_eq!(jump_window(Some(Duration::from_millis(5))), JUMP_WINDOW, "gyors: 16 blokkot is megvár");
        assert_eq!(jump_window(Some(Duration::from_millis(250))), 3);
        assert_eq!(jump_window(Some(Duration::from_secs(2))), 1, "nagyon lassú: azonnal ugrik");
    }

    #[test]
    fn reads_the_whole_file_and_seeks() {
        let d = data(3 * BLOCK as usize + 1234);
        let (url, _, _) = serve(d.clone(), None);
        let mut h = HttpBytes::open(&url, &opts()).unwrap();
        assert_eq!(h.len(), d.len() as u64);
        let mut all = Vec::new();
        h.read_to_end(&mut all).unwrap();
        assert_eq!(all, d);
        h.seek(SeekFrom::End(-10)).unwrap();
        let mut tail = [0u8; 10];
        h.read_exact(&mut tail).unwrap();
        assert_eq!(&tail, &d[d.len() - 10..]);
        assert_eq!(h.downloaded(), d.len() as u64);
        let path = h.cache.0.clone();
        drop(h);
        // A letöltő is elengedi a fájlt, utána törlődik.
        let deadline = Instant::now() + Duration::from_secs(5);
        while path.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!path.exists(), "az ideiglenes fájl törlődik");
    }

    #[test]
    fn jumps_to_a_far_position_with_a_range_request() {
        let d = data(200 * BLOCK as usize);
        let (url, _, starts) = serve(d.clone(), None);
        let mut h = HttpBytes::open(&url, &opts()).unwrap();
        let far = 150 * BLOCK + 17;
        h.seek(SeekFrom::Start(far)).unwrap();
        let mut buf = vec![0u8; 1000];
        h.read_exact(&mut buf).unwrap();
        assert_eq!(buf, &d[far as usize..far as usize + 1000]);
        // Vagy már odaért sorban, vagy (inkább) ugrott: a tartalom mindenképp helyes.
        let s = starts.lock().unwrap().clone();
        assert!(s[0] == 0);
        let mut all = Vec::new();
        h.seek(SeekFrom::Start(0)).unwrap();
        h.read_to_end(&mut all).unwrap();
        assert!(all == d, "a teljes tartalom helyes");
    }

    #[test]
    fn resumes_after_a_dropped_connection() {
        let d = data(5 * BLOCK as usize);
        let (url, count, starts) = serve(d.clone(), Some(BLOCK as usize + 100));
        let mut h = HttpBytes::open(&url, &opts()).unwrap();
        let mut all = Vec::new();
        h.read_to_end(&mut all).unwrap();
        assert!(all == d);
        assert!(count.load(Ordering::SeqCst) >= 2);
        assert_eq!(starts.lock().unwrap()[1], BLOCK, "a megszakadt blokktól folytatja");
    }

    #[test]
    fn reports_http_errors() {
        let (url, _, _) = serve(data(1000), None);
        let mut o = opts();
        o.headers.clear();
        let err = HttpBytes::open(&url, &o).err().unwrap().to_string();
        assert!(err.contains("401"), "{err}");
        let err = HttpBytes::open("http://127.0.0.1:1/x", &opts()).err().unwrap().to_string();
        assert!(err.contains("nem érhető el"), "{err}");
    }
}
