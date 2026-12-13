//! Az ASIO-szál és a megnyitott folyam (csak ASIO SDK-val fordul be).
//!
//! Minden ASIO-hívás a „vela-asio” szálon fut, csatornán küldött kérésekre. A megnyitott
//! folyamhoz azonosító tartozik: egy régi folyam késve érkező leállítása így nem zárhatja be
//! az újat.

use std::cell::UnsafeCell;
use std::ffi::{CString, c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::Thread;
use std::time::{Duration, Instant};

use super::{Caps, DSD_RATES, PCM_RATES, SampleType, deinterleave_channel};
use crate::dop::{DSD_SILENCE, MARKERS};
use crate::output::ring::Ring;
use crate::output::{Carrier, OpenFormat, OutputStream};
use crate::pack::DeviceFormat;
use crate::{Error, Result};

type FillFn = extern "C" fn(*mut c_void, i32);
type EventFn = extern "C" fn(*mut c_void, i32);

unsafe extern "C" {
    fn vela_asio_thread_init() -> c_int;
    fn vela_asio_driver_names(buf: *mut c_char, len: c_int) -> c_int;
    fn vela_asio_open(name: *const c_char, err: *mut c_char, errlen: c_int) -> c_int;
    fn vela_asio_close();
    fn vela_asio_output_channels(out: *mut c_int) -> c_int;
    fn vela_asio_can_rate(rate: f64) -> c_int;
    fn vela_asio_set_rate(rate: f64) -> c_int;
    fn vela_asio_get_rate(rate: *mut f64) -> c_int;
    fn vela_asio_buffer_size(min: *mut c_int, max: *mut c_int, preferred: *mut c_int, granularity: *mut c_int) -> c_int;
    fn vela_asio_channel_info(channel: c_int, kind: *mut c_int, name: *mut c_char, namelen: c_int) -> c_int;
    fn vela_asio_set_dsd(dsd: c_int) -> c_int;
    fn vela_asio_can_dsd() -> c_int;
    fn vela_asio_create(channels: c_int, frames: c_int, fill: FillFn, event: EventFn, user: *mut c_void) -> c_int;
    fn vela_asio_buffer(channel: c_int, index: c_int) -> *mut c_void;
    fn vela_asio_output_latency(frames: *mut c_int) -> c_int;
    fn vela_asio_start() -> c_int;
    fn vela_asio_stop() -> c_int;
    fn vela_asio_dispose() -> c_int;
}

const ASE_OK: c_int = 0;

fn asio_err(what: &str, code: c_int) -> Error {
    let why = match code {
        -1000 => "nincs jelen",
        -999 => "hardverhiba",
        -998 => "érvénytelen paraméter",
        -997 => "érvénytelen mód",
        -996 => "nem fut",
        -995 => "nincs órajel",
        -994 => "kevés a memória",
        _ => "hiba",
    };
    Error::Output(format!("ASIO: {what}: {why} ({code})"))
}

fn check(code: c_int, what: &str) -> Result<()> {
    if code == ASE_OK { Ok(()) } else { Err(asio_err(what, code)) }
}

// Kérések az ASIO-szálnak.

struct Opened {
    id: u64,
    shared: Arc<Shared>,
    latency: usize,
}

enum Cmd {
    Drivers(Sender<Result<Vec<String>>>),
    Probe(String, Sender<Result<Caps>>),
    Open(String, OpenFormat, SampleType, Sender<Result<Opened>>),
    Start(u64, Sender<Result<()>>),
    Stop(u64, Sender<Result<()>>),
    Close(u64, Sender<()>),
}

fn sender() -> Sender<Cmd> {
    static HOST: OnceLock<Mutex<Sender<Cmd>>> = OnceLock::new();
    HOST.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("vela-asio".into()).spawn(move || run(rx)).expect("az ASIO-szál indítása");
        Mutex::new(tx)
    })
    .lock()
    .unwrap_or_else(PoisonError::into_inner)
    .clone()
}

fn call<T>(make: impl FnOnce(Sender<T>) -> Cmd) -> Result<T> {
    let (tx, rx) = mpsc::channel();
    sender().send(make(tx)).map_err(|_| Error::Output("Az ASIO-szál leállt.".into()))?;
    rx.recv_timeout(Duration::from_secs(15)).map_err(|_| Error::Output("Az ASIO-meghajtó nem válaszol.".into()))
}

pub(super) fn drivers() -> Result<Vec<String>> {
    call(Cmd::Drivers)?
}

pub(super) fn probe(driver: &str) -> Result<Caps> {
    call(|tx| Cmd::Probe(driver.to_owned(), tx))?
}

pub(super) fn open(driver: &str, format: &OpenFormat, caps: &Caps) -> Result<AsioStream> {
    let kind = if format.native_dsd { caps.dsd_type } else { caps.pcm_type }
        .ok_or_else(|| Error::FormatNotSupported(format!("{format} ({driver})")))?;
    let o = call(|tx| Cmd::Open(driver.to_owned(), *format, kind, tx))??;
    Ok(AsioStream { id: o.id, shared: o.shared, latency: o.latency })
}

// Az ASIO-szál.

struct Session {
    id: u64,
    _shared: Arc<Shared>,
    running: bool,
}

fn run(rx: Receiver<Cmd>) {
    // SAFETY: egyszerű FFI-hívás; a szál végéig érvényes.
    let hr = unsafe { vela_asio_thread_init() };
    if hr != 0 {
        log::warn!("ASIO: COM-inicializálás: {hr:#x}");
    }
    let mut session: Option<Session> = None;
    let mut next_id = 1u64;
    for cmd in rx {
        match cmd {
            Cmd::Drivers(tx) => {
                let _ = tx.send(Ok(driver_names()));
            }
            Cmd::Probe(name, tx) => {
                let r = if session.is_some() { Err(Error::DeviceInUse) } else { probe_now(&name) };
                let _ = tx.send(r);
            }
            Cmd::Open(name, format, kind, tx) => {
                close(&mut session);
                let r = open_now(&name, &format, kind).map(|(shared, latency)| {
                    let id = next_id;
                    next_id += 1;
                    session = Some(Session { id, _shared: shared.clone(), running: false });
                    Opened { id, shared, latency }
                });
                let _ = tx.send(r);
            }
            Cmd::Start(id, tx) => {
                let r = match session.as_mut().filter(|s| s.id == id) {
                    Some(s) => {
                        // SAFETY: a pufferek létrejöttek (Open), a visszahívás érvényes Shared-re mutat.
                        let r = check(unsafe { vela_asio_start() }, "indítás");
                        s.running = r.is_ok();
                        r
                    }
                    None => Err(Error::Output("ASIO: a folyam már le van zárva".into())),
                };
                let _ = tx.send(r);
            }
            Cmd::Stop(id, tx) => {
                let r = match session.as_mut().filter(|s| s.id == id) {
                    Some(s) if s.running => {
                        s.running = false;
                        // SAFETY: fut a folyam.
                        check(unsafe { vela_asio_stop() }, "leállítás")
                    }
                    _ => Ok(()),
                };
                let _ = tx.send(r);
            }
            Cmd::Close(id, tx) => {
                if session.as_ref().is_some_and(|s| s.id == id) {
                    close(&mut session);
                }
                let _ = tx.send(());
            }
        }
    }
}

fn close(session: &mut Option<Session>) {
    if let Some(s) = session.take() {
        // SAFETY: a megnyitott meghajtón; a dispose után a visszahívás már nem fut, ezért a
        // Shared (s._shared) csak ezután engedhető el.
        unsafe {
            if s.running {
                vela_asio_stop();
            }
            vela_asio_dispose();
            vela_asio_close();
        }
    }
}

fn driver_names() -> Vec<String> {
    let mut buf = vec![0u8; 4096];
    // SAFETY: a puffer hossza helyes; a C oldal nullával zárja.
    let n = unsafe { vela_asio_driver_names(buf.as_mut_ptr().cast(), buf.len() as c_int) };
    if n <= 0 {
        return Vec::new();
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    // A meghajtónevek a rendszer kódlapján jönnek; a szokásos nevek ASCII-k.
    String::from_utf8_lossy(&buf[..end]).split('\n').filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

fn load(name: &str) -> Result<()> {
    let c = CString::new(name).map_err(|_| Error::DeviceNotFound(name.into()))?;
    let mut err = vec![0u8; 256];
    // SAFETY: nullával zárt név; a hibapuffer hossza helyes.
    let code = unsafe { vela_asio_open(c.as_ptr(), err.as_mut_ptr().cast(), err.len() as c_int) };
    if code == ASE_OK {
        return Ok(());
    }
    let end = err.iter().position(|&b| b == 0).unwrap_or(err.len());
    let msg = String::from_utf8_lossy(&err[..end]).trim().to_owned();
    if code == -1000 {
        return Err(Error::DeviceNotFound(format!("{name}{}", if msg.is_empty() { String::new() } else { format!(": {msg}") })));
    }
    Err(Error::Output(format!("ASIO: {name} nem indul: {}", if msg.is_empty() { format!("hiba ({code})") } else { msg })))
}

fn channel_type(channel: c_int) -> Option<SampleType> {
    let mut kind = 0;
    let mut name = [0 as c_char; 64];
    // SAFETY: betöltött meghajtón; a névpuffer hossza helyes.
    let code = unsafe { vela_asio_channel_info(channel, &mut kind, name.as_mut_ptr(), name.len() as c_int) };
    if code != ASE_OK {
        return None;
    }
    SampleType::from_raw(kind)
}

fn can_rate(rate: u32) -> bool {
    // SAFETY: betöltött meghajtón.
    unsafe { vela_asio_can_rate(f64::from(rate)) == ASE_OK }
}

fn set_dsd(on: bool) -> bool {
    // SAFETY: betöltött meghajtón, a pufferek létrehozása előtt.
    unsafe { vela_asio_set_dsd(c_int::from(on)) == 1 }
}

fn probe_now(name: &str) -> Result<Caps> {
    load(name)?;
    let caps = (|| {
        let mut channels = 0;
        // SAFETY: betöltött meghajtón.
        check(unsafe { vela_asio_output_channels(&mut channels) }, "a csatornák lekérdezése")?;
        set_dsd(false);
        let pcm_type = channel_type(0);
        let pcm_rates = PCM_RATES.into_iter().filter(|r| can_rate(*r)).collect();
        // SAFETY: betöltött meghajtón.
        let (dsd_type, dsd_rates) = if unsafe { vela_asio_can_dsd() } == 1 && set_dsd(true) {
            let t = channel_type(0).filter(|t| t.is_dsd());
            let rates = if t.is_some() { DSD_RATES.into_iter().filter(|r| can_rate(*r)).collect() } else { Vec::new() };
            set_dsd(false);
            (t, rates)
        } else {
            (None, Vec::new())
        };
        Ok(Caps { driver: name.to_owned(), channels: channels.max(0) as usize, pcm_type, pcm_rates, dsd_type, dsd_rates })
    })();
    // SAFETY: betöltött meghajtón.
    unsafe { vela_asio_close() };
    caps
}

fn open_now(name: &str, format: &OpenFormat, kind: SampleType) -> Result<(Arc<Shared>, usize)> {
    load(name)?;
    let r = prepare(name, format, kind);
    if r.is_err() {
        // SAFETY: betöltött meghajtón (a dispose pufferek nélkül is ártalmatlan).
        unsafe {
            vela_asio_dispose();
            vela_asio_close();
        }
    }
    r
}

fn prepare(name: &str, format: &OpenFormat, kind: SampleType) -> Result<(Arc<Shared>, usize)> {
    if !set_dsd(format.native_dsd) && format.native_dsd {
        return Err(Error::FormatNotSupported(format!("{name}: a meghajtó nem vált DSD módba")));
    }
    let rate = format.dsd_rate().unwrap_or(format.rate);
    // SAFETY: betöltött meghajtón.
    check(unsafe { vela_asio_set_rate(f64::from(rate)) }, "a mintavétel beállítása")
        .map_err(|_| Error::FormatNotSupported(format!("{name}: {rate} Hz")))?;
    let mut actual = 0.0;
    // SAFETY: betöltött meghajtón.
    if unsafe { vela_asio_get_rate(&mut actual) } == ASE_OK && (actual - f64::from(rate)).abs() > 0.5 {
        return Err(Error::FormatNotSupported(format!("{name}: {rate} Hz helyett {actual} Hz")));
    }
    let actual_kind = channel_type(0);
    if actual_kind != Some(kind) || (!kind.is_dsd() && kind.bytes() != format.format.bytes_per_sample()) {
        return Err(Error::FormatNotSupported(format!("{name}: a mintatípus {actual_kind:?}, nem {kind}")));
    }

    let (mut min, mut max, mut preferred, mut gran) = (0, 0, 0, 0);
    // SAFETY: betöltött meghajtón.
    check(unsafe { vela_asio_buffer_size(&mut min, &mut max, &mut preferred, &mut gran) }, "a pufferméret lekérdezése")?;
    let samples = if preferred > 0 { preferred } else { max.max(min).max(512) };
    // DSD módban egy „minta” egy bit: a bájtok száma a minták nyolcada.
    let per_byte = if format.native_dsd { 8 } else { 1 };
    if !(samples as usize).is_multiple_of(per_byte) {
        // DSD-ben a puffer bitben értendő; csak egész bájtokkal tudunk dolgozni.
        return Err(Error::FormatNotSupported(format!("{name}: a DSD-puffer ({samples} bit) nem egész bájt")));
    }
    let half = samples as usize / per_byte;
    if half == 0 {
        return Err(Error::Output(format!("ASIO: {name}: túl kicsi puffer ({samples})")));
    }
    let channels = usize::from(format.channels);
    let bpf = format.bytes_per_frame();
    // A gyűrű legalább négy félpuffer és 80 ms: a lejátszó szála így bőven utoléri a meghajtót.
    let ring_frames = (half * 4).max(format.frames_for(Duration::from_millis(80)).div_ceil(half) * half);
    let shared = Arc::new(Shared {
        ring: Ring::new(ring_frames * bpf),
        bpf,
        w: kind.bytes(),
        channels,
        half,
        reverse: kind == SampleType::DsdLsb,
        carrier: format.carrier(),
        format: format.format,
        buffers: OnceLock::new(),
        cb: UnsafeCell::new(CallbackState { scratch: vec![0; half * bpf], marker: 0 }),
        waiter: OnceLock::new(),
        reset: AtomicBool::new(false),
        underflows: AtomicU64::new(0),
        overloads: AtomicU64::new(0),
    });
    let user = Arc::as_ptr(&shared).cast_mut().cast::<c_void>();
    // SAFETY: a Shared a folyam bezárásáig (dispose) él: a Session őrzi.
    check(unsafe { vela_asio_create(channels as c_int, samples, on_fill, on_event, user) }, "a pufferek létrehozása")?;
    let mut buffers = Vec::with_capacity(channels);
    for c in 0..channels as c_int {
        // SAFETY: a pufferek létrejöttek.
        let (a, b) = unsafe { (vela_asio_buffer(c, 0), vela_asio_buffer(c, 1)) };
        if a.is_null() || b.is_null() {
            return Err(Error::Output(format!("ASIO: {name}: hiányzó puffer a(z) {c}. csatornán")));
        }
        buffers.push([a as usize, b as usize]);
    }
    let _ = shared.buffers.set(buffers);
    let mut latency = 0;
    // SAFETY: betöltött meghajtón.
    unsafe { vela_asio_output_latency(&mut latency) };
    let latency = latency.max(0) as usize / per_byte;
    log::info!(
        "ASIO: {name} · {format} · {kind} · félpuffer {half} keret ({:.1} ms) · késleltetés {latency} keret",
        half as f64 * 1000.0 / f64::from(format.rate)
    );
    Ok((shared, latency))
}

// A meghajtó szála és a lejátszó közös állapota.

struct CallbackState {
    scratch: Vec<u8>,
    /// A következő DoP-jelölő indexe (adathiánykor a csend ezzel folytatja a váltakozást).
    marker: usize,
}

pub(super) struct Shared {
    ring: Ring,
    bpf: usize,
    /// Bájt mintánként a meghajtó pufferében.
    w: usize,
    channels: usize,
    /// Keret félpufferenként.
    half: usize,
    reverse: bool,
    carrier: Carrier,
    format: DeviceFormat,
    buffers: OnceLock<Vec<[usize; 2]>>,
    /// Csak a meghajtó szála használja (a visszahívásban).
    cb: UnsafeCell<CallbackState>,
    waiter: OnceLock<Thread>,
    reset: AtomicBool,
    underflows: AtomicU64,
    overloads: AtomicU64,
}

// A `cb`-hez csak a meghajtó szála nyúl (egyszerre egy visszahívás fut), a többi mező atomikus
// vagy a létrehozás után változatlan.
unsafe impl Sync for Shared {}
unsafe impl Send for Shared {}

impl Shared {
    fn fill(&self, index: usize) {
        let Some(buffers) = self.buffers.get() else { return };
        // SAFETY: lásd a `cb` mezőt.
        let st = unsafe { &mut *self.cb.get() };
        let want = self.half * self.bpf;
        let got = self.ring.pop(&mut st.scratch[..want]);
        if self.carrier == Carrier::Dop && got >= self.bpf {
            let m = st.scratch[got - self.bpf + self.format.bytes_per_sample() - 1];
            st.marker = usize::from(m == MARKERS[0]);
        }
        if got < want {
            self.underflows.fetch_add(1, Ordering::Relaxed);
            self.silence(&mut st.scratch[got..want], &mut st.marker);
        }
        for (c, bufs) in buffers.iter().enumerate().take(self.channels) {
            // SAFETY: a meghajtó félpuffere `half` minta (`w` bájt) méretű, és most a miénk.
            let out = unsafe { std::slice::from_raw_parts_mut(bufs[index & 1] as *mut u8, self.half * self.w) };
            deinterleave_channel(&st.scratch[..want], self.w, self.channels, c, self.reverse, out);
        }
        if let Some(t) = self.waiter.get() {
            t.unpark();
        }
    }

    /// Adathiánykor: csend a kimenet formátumában (DSD-nél DSD-csend, a DoP-jelölők folytatva).
    fn silence(&self, out: &mut [u8], marker: &mut usize) {
        match self.carrier {
            Carrier::Pcm => out.fill(0),
            Carrier::NativeDsd => out.fill(DSD_SILENCE),
            Carrier::Dop => {
                let w = self.format.bytes_per_sample();
                for frame in out.chunks_exact_mut(self.bpf) {
                    frame.fill(0);
                    for s in frame.chunks_exact_mut(w) {
                        // A 24 bites DoP minta a tároló felső bájtjain: jelölő, majd két DSD bájt.
                        s[w - 1] = MARKERS[*marker];
                        s[w - 2] = DSD_SILENCE;
                        s[w - 3] = DSD_SILENCE;
                    }
                    *marker ^= 1;
                }
            }
        }
    }
}

extern "C" fn on_fill(user: *mut c_void, index: i32) {
    // SAFETY: a `user` a folyam Shared-jére mutat, amely a dispose-ig él.
    let shared = unsafe { &*(user as *const Shared) };
    let _ = catch_unwind(AssertUnwindSafe(|| shared.fill(index as usize)));
}

extern "C" fn on_event(user: *mut c_void, what: i32) {
    // SAFETY: lásd `on_fill`.
    let shared = unsafe { &*(user as *const Shared) };
    match what {
        // Mintavétel-váltás vagy újraindítási kérés (pl. a meghajtó vezérlőpultjáról).
        1 | 2 => {
            shared.reset.store(true, Ordering::Release);
            if let Some(t) = shared.waiter.get() {
                t.unpark();
            }
        }
        3 => {
            shared.overloads.fetch_add(1, Ordering::Relaxed);
        }
        _ => {}
    }
}

/// Egy megnyitott ASIO-folyam. Csak a megnyitó (lejátszó) szál használja.
pub(super) struct AsioStream {
    id: u64,
    shared: Arc<Shared>,
    latency: usize,
}

impl AsioStream {
    fn alive(&self) -> Result<()> {
        if self.shared.reset.load(Ordering::Acquire) {
            return Err(Error::Output(
                "Az ASIO-meghajtó újraindítást kért (például a vezérlőpultján átállították). Indítsd újra a lejátszást.".into(),
            ));
        }
        Ok(())
    }
}

impl OutputStream for AsioStream {
    fn buffer_frames(&self) -> usize {
        self.shared.ring.capacity() / self.shared.bpf
    }

    fn wait(&mut self, timeout: Duration) -> Result<()> {
        self.alive()?;
        let _ = self.shared.waiter.set(std::thread::current());
        let want = self.shared.half * self.shared.bpf;
        let end = Instant::now() + timeout;
        while self.shared.ring.free() < want {
            let now = Instant::now();
            if now >= end {
                break;
            }
            std::thread::park_timeout(end - now);
            self.alive()?;
        }
        Ok(())
    }

    fn available(&mut self) -> Result<usize> {
        self.alive()?;
        Ok(self.shared.ring.free() / self.shared.bpf)
    }

    fn padding(&mut self) -> Result<usize> {
        Ok(self.shared.ring.len() / self.shared.bpf + self.latency)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.alive()?;
        if self.shared.ring.push(bytes) < bytes.len() {
            return Err(Error::Output("ASIO: több adat jött, mint amennyi hely volt".into()));
        }
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        call(|tx| Cmd::Start(self.id, tx))?
    }

    fn stop(&mut self) -> Result<()> {
        call(|tx| Cmd::Stop(self.id, tx))?
    }
}

impl Drop for AsioStream {
    fn drop(&mut self) {
        let under = self.shared.underflows.load(Ordering::Relaxed);
        let over = self.shared.overloads.load(Ordering::Relaxed);
        if under > 0 || over > 0 {
            log::info!("ASIO: lezárva · adathiány {under} félpufferben · túlterhelés {over}");
        }
        let _ = call(|tx| Cmd::Close(self.id, tx));
    }
}
