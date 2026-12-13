//! Android kimenet: AAudio.
//!
//! - **Saját USB-meghajtó** ([`super::usb`]): ha be van kapcsolva és a felhasználó engedélyezte,
//!   a DAC-ot közvetlenül hajtja meg, bármely Androidon bit-perfect. Ha nem megy, jön a többi.
//! - **Bit-perfect USB DAC (Android 14-től):** ha a DAC az adott formátumot bit-perfect módon
//!   fogadja, a rendszer erre a formátumra állítja (`setPreferredMixerAttributes`, a Java-oldal
//!   teszi, lásd [`UsbBitPerfect`]), és a folyam pontosan a fájl formátumában megy az USB-eszközre.
//!   A DSD itt DoP-ként jut át.
//! - **Egyébként a rendszer keverőjén át** (megosztott mód): a rendszer átmintavételezhet, a
//!   jelút „Megosztott mód”-ot mutat; a DSD PCM-mé alakul ([`crate::dsd2pcm`]).
//!
//! Saját, vékony FFI a `libaaudio.so`-hoz (csak az API 26–28 függvényei), így a régebbi
//! Androidokon is betölt; a 24 és 32 bites formátum (API 31) hiányát a megnyitás jelzi.

use std::ffi::{CStr, c_char, c_long, c_void};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use super::usb::UsbBackend;
use super::{DeviceInfo, OpenFormat, OutputBackend, OutputStream, StreamSpec};
use crate::pack::{self, DeviceFormat};
use crate::{Error, Result};

/// Eszközazonosító: soha ne próbáljon bit-perfect USB-t (mindig a keverőn át).
pub const DEVICE_MIXER: &str = "android:mixer";

/// Egy választott kimenet azonosítója: `android:` és a fajtája (`speaker`, `wired`, `usb`,
/// `bluetooth`). Az USB-n bit-perfect, ha lehet; a többi a keverőn át szól.
pub const DEVICE_PREFIX: &str = "android:";

/// Egy választható kimenet (a beállítások listájához).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputChoice {
    /// `speaker`, `wired`, `usb` vagy `bluetooth`.
    pub kind: String,
    pub name: String,
    /// Megjegyzés a felületre (pl. az USB DAC bit-perfect állapota).
    pub note: String,
}

/// Egy USB-kimenet (az `AudioDeviceInfo` azonosítója és neve).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbDevice {
    pub id: i32,
    pub name: String,
}

/// Az Android 14+ bit-perfect USB-lejátszás rendszeroldali része (Java, `AudioManager`).
/// A Flutter-híd állítja be a [`set_usb_bit_perfect`] hívással.
pub trait UsbBitPerfect: Send + Sync {
    /// Van-e csatlakoztatott USB DAC, amely ezt a formátumot bit-perfect módon fogadja
    /// (`container_bits`: 16, 24 vagy 32 bites minták a pufferben).
    fn supports(&self, rate: u32, channels: u16, container_bits: u16) -> Option<UsbDevice>;
    /// A rendszer beállítása erre a formátumra; `None`, ha nem sikerült.
    fn apply(&self, rate: u32, channels: u16, container_bits: u16) -> Option<UsbDevice>;
    /// A beállítás visszavonása (a többi app hangja újra szólhat).
    fn release(&self);
    /// A csatlakoztatott, választható kimenetek.
    fn outputs(&self) -> Vec<OutputChoice> {
        Vec::new()
    }
    /// Egy fajta (`speaker`, `wired`, `usb`, `bluetooth`) csatlakoztatott kimenetének
    /// azonosítója (`AudioDeviceInfo.getId()`).
    fn device_id(&self, _kind: &str) -> Option<i32> {
        None
    }
}

/// A csatlakoztatott, választható kimenetek (üres, ha a rendszeroldali rész nincs beállítva).
pub fn outputs() -> Vec<OutputChoice> {
    let mut list = usb().map(|u| u.outputs()).unwrap_or_default();
    // A saját USB-meghajtó: a DAC akkor is a listán, ha épp a Vela foglalja (a rendszer
    // ilyenkor nem látja), és a megjegyzés ezt mondja.
    if super::usb::enabled()
        && let Some(h) = super::usb::host()
    {
        let note = match h.state() {
            super::usb::HostState::Ready => Some("Saját USB-meghajtó: bit-perfect, a rendszer keverője nélkül."),
            super::usb::HostState::NeedsPermission => Some("Saját USB-meghajtó: lejátszáskor egyszer engedélyt kér."),
            super::usb::HostState::None => None,
        };
        if let Some(note) = note {
            let name = h.name();
            match list.iter_mut().find(|o| o.kind == "usb") {
                Some(o) => o.note = note.to_owned(),
                None => list.push(OutputChoice { kind: "usb".into(), name, note: note.to_owned() }),
            }
        }
    }
    list
}

static USB: OnceLock<Box<dyn UsbBitPerfect>> = OnceLock::new();

/// A rendszeroldali rész beállítása (egyszer, induláskor).
pub fn set_usb_bit_perfect(hook: Box<dyn UsbBitPerfect>) {
    let _ = USB.set(hook);
}

fn usb() -> Option<&'static dyn UsbBitPerfect> {
    USB.get().map(|b| b.as_ref())
}

/// A kimenet: bit-perfect USB, ha lehet (és engedélyezett), egyébként a keverő.
pub struct AAudioBackend {
    allow_bit_perfect: bool,
    /// A választott kimenet fajtája; `None`: ahová a rendszer küldi.
    route: Option<String>,
    /// A saját USB-meghajtó (USB-re vagy automatikus kimenetre).
    direct: Option<UsbBackend>,
}

impl AAudioBackend {
    /// `device`: `None` → bit-perfect USB, ha lehet, különben ahová a rendszer küldi;
    /// [`DEVICE_MIXER`] → mindig a keverőn át; `android:<fajta>` → arra a kimenetre (USB-n
    /// bit-perfect, ha lehet).
    pub fn new(device: Option<&str>) -> Self {
        match device {
            Some(DEVICE_MIXER) => Self { allow_bit_perfect: false, route: None, direct: None },
            Some(d) if d.starts_with(DEVICE_PREFIX) => {
                let kind = &d[DEVICE_PREFIX.len()..];
                let usb = kind == "usb";
                Self { allow_bit_perfect: usb, route: Some(kind.to_owned()), direct: usb.then(UsbBackend::new) }
            }
            _ => Self { allow_bit_perfect: true, route: None, direct: Some(UsbBackend::new()) },
        }
    }

    /// A választott kimenet azonosítója, ha most is csatlakoztatva van.
    fn routed_device(&self) -> Option<(i32, String)> {
        let kind = self.route.as_deref()?;
        let id = usb()?.device_id(kind)?;
        let name = outputs().into_iter().find(|o| o.kind == kind).map_or_else(|| kind.to_owned(), |o| o.name);
        Some((id, name))
    }

    /// A saját meghajtón megy-e (be van kapcsolva, van engedélyezett DAC, és fogadja).
    fn direct_format(&self, spec: &StreamSpec) -> Option<OpenFormat> {
        let d = self.direct.as_ref()?;
        if !UsbBackend::available() {
            log::info!(
                "USB-meghajtó: nem használható (bekapcsolva: {}, állapot: {:?})",
                super::usb::enabled(),
                super::usb::host().map(|h| h.state())
            );
            return None;
        }
        let f = d.negotiate(spec);
        log::info!("USB-meghajtó: {spec} → {f:?}");
        f
    }

    /// Az első eszközformátum, amelyben az USB DAC bit-perfect módon fogadja a számot.
    fn bit_perfect_format(&self, spec: &StreamSpec) -> Option<DeviceFormat> {
        if !self.allow_bit_perfect {
            return None;
        }
        let usb = usb()?;
        pack::candidates(spec.bits)
            .into_iter()
            .find(|f| usb.supports(spec.rate, spec.channels, f.container_bits).is_some())
    }
}

impl OutputBackend for AAudioBackend {
    fn negotiate(&self, spec: &StreamSpec) -> Result<OpenFormat> {
        if let Some(f) = self.direct_format(spec) {
            return Ok(f);
        }
        if let Some(f) = self.bit_perfect_format(spec) {
            return Ok(OpenFormat::pcm(spec.rate, spec.channels, f, spec.dop));
        }
        if spec.dop {
            return Err(Error::FormatNotSupported(format!("{spec}: a keverőn át csak PCM mehet")));
        }
        // A keverő: 32 bites egész az API 31-től, előtte csak 16 bit.
        let format = if api_level() >= 31 {
            if spec.bits > 24 { DeviceFormat::new(32, 32) } else { DeviceFormat::new(32, 24) }
        } else {
            DeviceFormat::new(16, 16)
        };
        Ok(OpenFormat::pcm(spec.rate, spec.channels, format, false).into_shared())
    }

    fn open(&self, format: &OpenFormat) -> Result<(Box<dyn OutputStream>, DeviceInfo)> {
        if let Some(d) = &self.direct
            && d.can_open(format)
        {
            return d.open(format);
        }
        if !format.shared {
            let usb = usb().ok_or_else(|| Error::Output("nincs USB-kimenet".into()))?;
            let dev = usb
                .apply(format.rate, format.channels, format.format.container_bits)
                .ok_or_else(|| Error::Output("a DAC nem fogadja ezt a formátumot bit-perfect módon".into()))?;
            return match AAudioStream::open(format, Some(dev.id), false) {
                Ok(s) => {
                    let info = DeviceInfo { id: format!("usb:{}", dev.id), name: dev.name, is_default: false };
                    Ok((Box::new(Stream { inner: s, release_usb: true }), info))
                }
                Err(e) => {
                    usb.release();
                    Err(e)
                }
            };
        }
        // A keverőn át ne maradjon bent a bit-perfect beállítás egy korábbi számról.
        if let Some(usb) = usb() {
            usb.release();
        }
        let routed = self.routed_device();
        let s = AAudioStream::open(format, routed.as_ref().map(|(id, _)| *id), true)?;
        let info = match routed {
            Some((id, name)) => DeviceInfo { id: format!("android:{id}"), name, is_default: false },
            None => DeviceInfo { id: "android:default".into(), name: "Android-kimenet".into(), is_default: true },
        };
        Ok((Box::new(Stream { inner: s, release_usb: false }), info))
    }

    fn convert_dsd(&self, spec: &StreamSpec) -> bool {
        spec.dop && self.direct_format(spec).is_none() && self.bit_perfect_format(spec).is_none()
    }
}

/// Közös a backendek között (pl. a lejátszó újranyitásakor).
pub fn backend(device: Option<String>) -> Arc<dyn OutputBackend> {
    Arc::new(AAudioBackend::new(device.as_deref()))
}

struct Stream {
    inner: AAudioStream,
    release_usb: bool,
}

impl Drop for Stream {
    fn drop(&mut self) {
        if self.release_usb
            && let Some(usb) = usb()
        {
            usb.release();
        }
    }
}

impl OutputStream for Stream {
    fn buffer_frames(&self) -> usize {
        self.inner.buffer_frames
    }

    fn wait(&mut self, timeout: Duration) -> Result<()> {
        let deadline = Instant::now() + timeout;
        let step = self.inner.burst_duration();
        while self.available()? == 0 && Instant::now() < deadline {
            std::thread::sleep(step.min(deadline.saturating_duration_since(Instant::now())));
        }
        Ok(())
    }

    fn available(&mut self) -> Result<usize> {
        Ok(self.inner.buffer_frames.saturating_sub(self.padding()?))
    }

    fn padding(&mut self) -> Result<usize> {
        self.inner.check()?;
        let (written, read) = self.inner.frames();
        Ok(written.saturating_sub(read).max(0) as usize)
    }

    fn delay(&mut self) -> Result<usize> {
        match self.inner.presentation_delay() {
            Some(d) => Ok(d as usize),
            None => self.padding(),
        }
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.inner.write(bytes)
    }

    fn start(&mut self) -> Result<()> {
        self.inner.start()
    }

    fn stop(&mut self) -> Result<()> {
        self.inner.stop()
    }
}

// ---- FFI ----

#[repr(C)]
struct RawBuilder {
    _p: [u8; 0],
}
#[repr(C)]
struct RawStream {
    _p: [u8; 0],
}

const DIRECTION_OUTPUT: i32 = 0;
const FORMAT_I16: i32 = 1;
const FORMAT_I24_PACKED: i32 = 3;
const FORMAT_I32: i32 = 4;
const SHARING_SHARED: i32 = 1;
const PERFORMANCE_NONE: i32 = 10;
const USAGE_MEDIA: i32 = 1;
const CONTENT_MUSIC: i32 = 2;
const STATE_DISCONNECTED: i32 = 13;

#[link(name = "aaudio")]
unsafe extern "C" {
    fn AAudio_createStreamBuilder(builder: *mut *mut RawBuilder) -> i32;
    fn AAudio_convertResultToText(result: i32) -> *const c_char;
    fn AAudioStreamBuilder_setDeviceId(b: *mut RawBuilder, id: i32);
    fn AAudioStreamBuilder_setDirection(b: *mut RawBuilder, d: i32);
    fn AAudioStreamBuilder_setSampleRate(b: *mut RawBuilder, rate: i32);
    fn AAudioStreamBuilder_setChannelCount(b: *mut RawBuilder, n: i32);
    fn AAudioStreamBuilder_setFormat(b: *mut RawBuilder, f: i32);
    fn AAudioStreamBuilder_setSharingMode(b: *mut RawBuilder, m: i32);
    fn AAudioStreamBuilder_setPerformanceMode(b: *mut RawBuilder, m: i32);
    fn AAudioStreamBuilder_setBufferCapacityInFrames(b: *mut RawBuilder, n: i32);
    fn AAudioStreamBuilder_setUsage(b: *mut RawBuilder, u: i32);
    fn AAudioStreamBuilder_setContentType(b: *mut RawBuilder, c: i32);
    fn AAudioStreamBuilder_openStream(b: *mut RawBuilder, s: *mut *mut RawStream) -> i32;
    fn AAudioStreamBuilder_delete(b: *mut RawBuilder) -> i32;
    fn AAudioStream_close(s: *mut RawStream) -> i32;
    fn AAudioStream_requestStart(s: *mut RawStream) -> i32;
    fn AAudioStream_requestStop(s: *mut RawStream) -> i32;
    fn AAudioStream_write(s: *mut RawStream, buffer: *const c_void, frames: i32, timeout_ns: i64) -> i32;
    fn AAudioStream_getBufferSizeInFrames(s: *mut RawStream) -> i32;
    fn AAudioStream_setBufferSizeInFrames(s: *mut RawStream, n: i32) -> i32;
    fn AAudioStream_getBufferCapacityInFrames(s: *mut RawStream) -> i32;
    fn AAudioStream_getFramesPerBurst(s: *mut RawStream) -> i32;
    fn AAudioStream_getFramesWritten(s: *mut RawStream) -> i64;
    fn AAudioStream_getFramesRead(s: *mut RawStream) -> i64;
    fn AAudioStream_getTimestamp(s: *mut RawStream, clock: i32, frame: *mut i64, nanos: *mut i64) -> i32;
    fn AAudioStream_getSampleRate(s: *mut RawStream) -> i32;
    fn AAudioStream_getChannelCount(s: *mut RawStream) -> i32;
    fn AAudioStream_getFormat(s: *mut RawStream) -> i32;
    fn AAudioStream_getState(s: *mut RawStream) -> i32;
}

unsafe extern "C" {
    fn android_get_device_api_level() -> i32;
    fn clock_gettime(clock: i32, ts: *mut Timespec) -> i32;
}

#[repr(C)]
struct Timespec {
    tv_sec: c_long,
    tv_nsec: c_long,
}

const CLOCK_MONOTONIC: i32 = 1;

// 32 bites ARM-on a `c_long` 32 bites, ott kell az átalakítás.
#[allow(clippy::useless_conversion)]
fn monotonic_nanos() -> Option<i64> {
    let mut ts = Timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: érvényes kimeneti mutató.
    (unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) } == 0).then(|| i64::from(ts.tv_sec) * 1_000_000_000 + i64::from(ts.tv_nsec))
}

/// Az eszköz Android API-szintje.
pub fn api_level() -> i32 {
    // SAFETY: argumentum nélküli libc-függvény (API 29-től mindig van).
    unsafe { android_get_device_api_level() }
}

fn check(r: i32, what: &str) -> Result<()> {
    if r >= 0 {
        return Ok(());
    }
    // SAFETY: statikus, nullával lezárt szöveget ad vissza.
    let text = unsafe { CStr::from_ptr(AAudio_convertResultToText(r)) }.to_string_lossy();
    Err(Error::Output(format!("AAudio {what}: {text} ({r})")))
}

/// Egy megnyitott AAudio kimeneti folyam (csak a megnyitó szál használja).
struct AAudioStream {
    raw: *mut RawStream,
    bytes_per_frame: usize,
    rate: u32,
    burst: usize,
    buffer_frames: usize,
}

// SAFETY: a folyamot egyszerre csak egy szál használja (a lejátszó kimeneti szála).
unsafe impl Send for AAudioStream {}

impl AAudioStream {
    fn open(format: &OpenFormat, device: Option<i32>, shared: bool) -> Result<Self> {
        let fmt = match (format.format.container_bits, format.format.valid_bits) {
            (16, _) => FORMAT_I16,
            (24, _) => FORMAT_I24_PACKED,
            (32, _) => FORMAT_I32,
            (c, _) => return Err(Error::FormatNotSupported(format!("{c} bites tároló"))),
        };
        let mut b: *mut RawBuilder = std::ptr::null_mut();
        // SAFETY: a hívások az AAudio API szerint; a builder a végén törlődik.
        unsafe {
            check(AAudio_createStreamBuilder(&mut b), "builder")?;
            AAudioStreamBuilder_setDirection(b, DIRECTION_OUTPUT);
            if let Some(id) = device {
                AAudioStreamBuilder_setDeviceId(b, id);
            }
            AAudioStreamBuilder_setSampleRate(b, format.rate as i32);
            AAudioStreamBuilder_setChannelCount(b, i32::from(format.channels));
            AAudioStreamBuilder_setFormat(b, fmt);
            AAudioStreamBuilder_setSharingMode(b, SHARING_SHARED);
            AAudioStreamBuilder_setPerformanceMode(b, PERFORMANCE_NONE);
            AAudioStreamBuilder_setUsage(b, USAGE_MEDIA);
            AAudioStreamBuilder_setContentType(b, CONTENT_MUSIC);
            // Kb. negyed másodperc puffer: a hálózatról jövő szám is egyenletesen szól.
            AAudioStreamBuilder_setBufferCapacityInFrames(b, (format.rate / 4) as i32);
            let mut s: *mut RawStream = std::ptr::null_mut();
            let r = AAudioStreamBuilder_openStream(b, &mut s);
            AAudioStreamBuilder_delete(b);
            check(r, "megnyitás")?;
            let mut stream = Self {
                raw: s,
                bytes_per_frame: format.bytes_per_frame(),
                rate: format.rate,
                burst: AAudioStream_getFramesPerBurst(s).max(64) as usize,
                buffer_frames: 0,
            };
            let (rate, ch, got) = (AAudioStream_getSampleRate(s), AAudioStream_getChannelCount(s), AAudioStream_getFormat(s));
            if rate != format.rate as i32 || ch != i32::from(format.channels) || got != fmt {
                return Err(Error::FormatNotSupported(format!(
                    "AAudio: {rate} Hz / {ch} csatorna / {got} formátum nyílt a kért {format} helyett"
                )));
            }
            let capacity = AAudioStream_getBufferCapacityInFrames(s);
            AAudioStream_setBufferSizeInFrames(s, capacity);
            stream.buffer_frames = AAudioStream_getBufferSizeInFrames(s).max(1) as usize;
            log::info!(
                "AAudio: {format}, puffer {} keret, {}",
                stream.buffer_frames,
                if shared { "keverőn át" } else { "bit-perfect USB" }
            );
            Ok(stream)
        }
    }

    fn burst_duration(&self) -> Duration {
        Duration::from_secs_f64(self.burst as f64 / f64::from(self.rate)).max(Duration::from_millis(1))
    }

    fn frames(&self) -> (i64, i64) {
        // SAFETY: érvényes, nyitott folyam.
        unsafe { (AAudioStream_getFramesWritten(self.raw), AAudioStream_getFramesRead(self.raw)) }
    }

    /// A kiírt és a ténylegesen megszólaló keret közti különbség a rendszer időbélyegéből: a
    /// keverő, a hardver és (ha a rendszer tudja) a Bluetooth késleltetése is benne van.
    /// `None`, ha nincs még időbélyeg (pl. az indulás után), vagy nem hihető.
    fn presentation_delay(&self) -> Option<i64> {
        let (mut frame, mut nanos) = (0i64, 0i64);
        // SAFETY: érvényes, nyitott folyam, érvényes kimeneti mutatók.
        if unsafe { AAudioStream_getTimestamp(self.raw, CLOCK_MONOTONIC, &mut frame, &mut nanos) } != 0 {
            return None;
        }
        let age = monotonic_nanos()? - nanos;
        if !(0..1_000_000_000).contains(&age) {
            return None;
        }
        let now = frame + age * i64::from(self.rate) / 1_000_000_000;
        let delay = self.frames().0 - now;
        (0..i64::from(self.rate) * 2).contains(&delay).then_some(delay)
    }

    fn check(&self) -> Result<()> {
        // SAFETY: érvényes, nyitott folyam.
        if unsafe { AAudioStream_getState(self.raw) } == STATE_DISCONNECTED {
            return Err(Error::Output("a kimenet lecsatlakozott".into()));
        }
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let mut frames = bytes.len() / self.bytes_per_frame;
        let mut at = 0usize;
        while frames > 0 {
            // SAFETY: a puffer `frames` egész keretet tartalmaz `at`-tól.
            let n = unsafe {
                AAudioStream_write(self.raw, bytes[at..].as_ptr().cast(), frames as i32, 200_000_000)
            };
            check(n, "írás")?;
            if n == 0 {
                return Err(Error::Output("AAudio: az eszköz nem vesz át adatot".into()));
            }
            frames -= n as usize;
            at += n as usize * self.bytes_per_frame;
        }
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        // SAFETY: érvényes, nyitott folyam.
        check(unsafe { AAudioStream_requestStart(self.raw) }, "indítás")
    }

    fn stop(&mut self) -> Result<()> {
        // SAFETY: érvényes, nyitott folyam.
        check(unsafe { AAudioStream_requestStop(self.raw) }, "leállítás")
    }
}

impl Drop for AAudioStream {
    fn drop(&mut self) {
        // SAFETY: a folyamot csak itt zárjuk be, egyszer.
        unsafe {
            AAudioStream_close(self.raw);
        }
    }
}
