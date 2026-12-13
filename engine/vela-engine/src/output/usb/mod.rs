//! Saját USB-meghajtó (Android): a USB Audio Class DAC-ot közvetlenül, a rendszer keverője
//! nélkül hajtja meg, így minden telefonon bit-perfect, akkor is, ha a rendszer nem ad rá
//! módot.
//!
//! - Az eszközt a Java-oldal nyitja meg a felhasználó engedélyével (`UsbManager`), és
//!   lefoglalja a hanginterfészeit (a rendszer meghajtóját leválasztja róluk). A motor a
//!   fájlleírót és a nyers leírókat kapja meg ([`UsbHost`]).
//! - A leírókból ([`desc`]) kiderül, milyen formátumokat fogad; a mintavételt a DAC órajelén
//!   (UAC2) vagy a végponton (UAC1) állítja be, majd izokron URB-kben küldi az adatot
//!   ([`stream`]), aszinkron DAC-nál a visszajelzés szerinti ütemben ([`pace`]).
//! - A DSD DoP-ként megy. Ha bármi nem sikerül, a lejátszás a rendszer útján (AAudio) szól.

pub mod desc;
pub mod pace;
#[cfg(any(target_os = "android", target_os = "linux"))]
mod stream;
#[cfg(any(target_os = "android", target_os = "linux"))]
mod usbfs;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use desc::{AltSetting, AudioDevice, Rates};
#[cfg(any(target_os = "android", target_os = "linux"))]
use desc::Uac;
use pace::{Pacer, Speed};

use super::{DeviceInfo, OpenFormat, OutputStream, StreamSpec};
use crate::pack::{self, DeviceFormat};
use crate::{Error, Result};

/// A DAC állapota a Java-oldal szerint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostState {
    /// Nincs csatlakoztatott USB hangeszköz.
    None,
    /// Van, de a felhasználó még nem engedélyezte.
    NeedsPermission,
    Ready,
}

/// A rendszeroldali rész (Java, `UsbManager`): engedély, megnyitás, lezárás.
pub trait UsbHost: Send + Sync {
    fn state(&self) -> HostState;
    /// A DAC neve a felületre.
    fn name(&self) -> String;
    /// A rendszer engedélykérő ablaka (egyszer).
    fn request_permission(&self);
    /// Megnyitás és a hanginterfészek lefoglalása: a fájlleíró és a nyers leírók.
    fn open(&self) -> Option<(i32, Vec<u8>)>;
    /// Az interfészek elengedése (a rendszer meghajtója visszakapja) és lezárás.
    fn close(&self);
}

static HOST: OnceLock<Box<dyn UsbHost>> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(true);

/// A rendszeroldali rész beállítása (egyszer, induláskor).
pub fn set_host(host: Box<dyn UsbHost>) {
    let _ = HOST.set(host);
}

pub fn host() -> Option<&'static dyn UsbHost> {
    HOST.get().map(|b| b.as_ref())
}

/// A saját meghajtó be- vagy kikapcsolása (a beállításokból).
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::SeqCst);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::SeqCst)
}

/// Egy megnyitott DAC.
pub(crate) struct Session {
    #[cfg_attr(not(any(target_os = "android", target_os = "linux")), allow(dead_code))]
    fd: i32,
    device: AudioDevice,
    speed: Speed,
    /// UAC2: az órajelforrások mintavétel-tartományai (egyszer kérdezi le).
    ranges: HashMap<u8, Vec<(u32, u32, u32)>>,
    /// Szól-e rajta folyam (ilyenkor nem zárható le).
    streaming: bool,
}

pub(crate) type SharedSession = Arc<Mutex<Option<Session>>>;

pub(crate) fn close_session(session: &SharedSession) {
    if let Ok(mut s) = session.lock()
        && s.take().is_some()
        && let Some(h) = host()
    {
        h.close();
    }
}

/// A saját meghajtó mint kimenet.
pub struct UsbBackend {
    session: SharedSession,
    asked: AtomicBool,
}

impl Default for UsbBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl UsbBackend {
    pub fn new() -> Self {
        Self { session: Arc::new(Mutex::new(None)), asked: AtomicBool::new(false) }
    }

    /// Használható-e egyáltalán (van rendszeroldal, be van kapcsolva, van DAC).
    pub fn available() -> bool {
        enabled() && host().is_some_and(|h| h.state() != HostState::None)
    }

    /// A DAC megnyitása, ha még nincs. Engedély híján egyszer megkéri.
    fn ensure(&self, s: &mut Option<Session>) -> bool {
        if s.is_some() {
            return true;
        }
        let Some(h) = host() else { return false };
        match h.state() {
            HostState::Ready => {}
            HostState::NeedsPermission => {
                log::info!("USB-meghajtó: engedély kell");
                if !self.asked.swap(true, Ordering::SeqCst) {
                    h.request_permission();
                }
                return false;
            }
            HostState::None => return false,
        }
        let Some((fd, raw)) = h.open() else {
            log::warn!("USB-meghajtó: a DAC nem nyitható meg");
            return false;
        };
        let Some(device) = desc::parse(&raw) else {
            log::info!("USB-meghajtó: a csatlakoztatott eszközön nincs hangkimenet");
            h.close();
            return false;
        };
        log::info!("USB-meghajtó: {device}");
        *s = Some(Session { fd, device, speed: speed(fd), ranges: HashMap::new(), streaming: false });
        true
    }

    /// Az első formátum, amelyben a DAC bit-perfect módon fogadja a számot.
    pub fn negotiate(&self, spec: &StreamSpec) -> Option<OpenFormat> {
        let mut guard = self.session.lock().ok()?;
        if !self.ensure(&mut guard) {
            return None;
        }
        let s = guard.as_mut()?;
        let found = choose(s, spec).map(|(_, f)| OpenFormat::pcm(spec.rate, spec.channels, f, spec.dop));
        if found.is_none() && !s.streaming {
            // Nem ezen megy: a DAC vissza a rendszernek, hogy az AAudio elérje.
            log::info!("USB-meghajtó: {spec} nem megy rajta, a rendszer útján szól");
            drop(guard);
            close_session(&self.session);
        }
        found
    }

    /// Ez a formátum a saját meghajtón nyílik-e meg (a [`UsbBackend::negotiate`] adta).
    pub fn can_open(&self, f: &OpenFormat) -> bool {
        if f.shared || f.native_dsd {
            return false;
        }
        let Ok(mut guard) = self.session.lock() else { return false };
        // Számváltáskor az előző folyam lezárta (és elengedte) a DAC-ot: újra megnyitja.
        if !self.ensure(&mut guard) {
            return false;
        }
        let Some(s) = guard.as_mut() else { return false };
        let spec = StreamSpec { rate: f.rate, channels: f.channels, bits: u32::from(f.format.valid_bits), dop: f.dop };
        choose(s, &spec).is_some_and(|(_, df)| df == f.format)
    }

    pub fn open(&self, f: &OpenFormat) -> Result<(Box<dyn OutputStream>, DeviceInfo)> {
        let mut guard = self.session.lock().map_err(|_| Error::Output("USB-meghajtó: zár".into()))?;
        if !self.ensure(&mut guard) {
            return Err(Error::Output("az USB DAC nem érhető el".into()));
        }
        let s = guard.as_mut().expect("megnyitva");
        let spec = StreamSpec { rate: f.rate, channels: f.channels, bits: u32::from(f.format.valid_bits), dop: f.dop };
        let (alt, _) = choose(s, &spec).ok_or_else(|| Error::FormatNotSupported(format!("{spec}: a DAC nem fogadja")))?;
        let name = host().map(|h| h.name()).unwrap_or_else(|| "USB DAC".into());
        let info = DeviceInfo { id: format!("usbdirect:{:04x}:{:04x}", s.device.vendor, s.device.product), name, is_default: false };
        let stream = open_stream(self.session.clone(), s, alt, f.rate)?;
        s.streaming = true;
        Ok((stream, info))
    }
}

/// A választott alternatív beállítás és eszközformátum.
fn choose(s: &mut Session, spec: &StreamSpec) -> Option<(AltSetting, DeviceFormat)> {
    for f in pack::candidates(spec.bits) {
        let hit = s.device.alts.clone().into_iter().find(|a| {
            u16::from(a.channels) == spec.channels
                && u16::from(a.subslot_bytes) * 8 == f.container_bits
                && u16::from(a.bit_resolution) == f.valid_bits
                && Pacer::new(spec.rate, s.speed, a.endpoint.interval, a.endpoint.max_packet, a.frame_bytes()).fits()
                && rate_supported(s, a, spec.rate)
        });
        if let Some(a) = hit {
            return Some((a, f));
        }
    }
    None
}

fn rate_supported(s: &mut Session, a: &AltSetting, rate: u32) -> bool {
    match &a.rates {
        Rates::Discrete(list) => list.contains(&rate),
        Rates::Continuous(lo, hi) => (*lo..=*hi).contains(&rate),
        Rates::FromClock => {
            let Some(clock) = a.clock else { return false };
            if !s.ranges.contains_key(&clock) {
                let r = clock_ranges(s, clock);
                log::info!("USB-meghajtó: a(z) {clock}. óra mintavételei: {r:?}");
                s.ranges.insert(clock, r);
            }
            desc::in_ranges(&s.ranges[&clock], rate)
        }
    }
}

#[cfg(any(target_os = "android", target_os = "linux"))]
fn speed(fd: i32) -> Speed {
    usbfs::speed(fd)
}

#[cfg(not(any(target_os = "android", target_os = "linux")))]
fn speed(_fd: i32) -> Speed {
    Speed::High
}

/// UAC2 GET RANGE a mintavétel-vezérlőre: előbb a darabszám, aztán a teljes lista.
#[cfg(any(target_os = "android", target_os = "linux"))]
fn clock_ranges(s: &Session, clock: u8) -> Vec<(u32, u32, u32)> {
    let index = (u16::from(clock) << 8) | u16::from(s.device.control_interface);
    let mut head = [0u8; 2];
    if usbfs::control(s.fd, 0xA1, 0x02, 0x0100, index, &mut head).is_err() {
        return Vec::new();
    }
    let n = usize::from(u16::from_le_bytes(head)).min(64);
    let mut full = vec![0u8; 2 + 12 * n];
    match usbfs::control(s.fd, 0xA1, 0x02, 0x0100, index, &mut full) {
        Ok(len) => desc::parse_ranges(&full[..len]),
        Err(_) => Vec::new(),
    }
}

#[cfg(not(any(target_os = "android", target_os = "linux")))]
fn clock_ranges(_s: &Session, _clock: u8) -> Vec<(u32, u32, u32)> {
    Vec::new()
}

/// A mintavétel beállítása és az interfész bekapcsolása, majd a folyam.
#[cfg(any(target_os = "android", target_os = "linux"))]
fn open_stream(session: SharedSession, s: &Session, alt: AltSetting, rate: u32) -> Result<Box<dyn OutputStream>> {
    let err = |what: &str, e: std::io::Error| Error::Output(format!("USB DAC: {what}: {e}"));
    usbfs::set_interface(s.fd, alt.interface, 0).map_err(|e| err("interfész", e))?;
    match s.device.uac {
        Uac::V2 => {
            if let Some(clock) = alt.clock {
                let index = (u16::from(clock) << 8) | u16::from(s.device.control_interface);
                let mut data = rate.to_le_bytes();
                usbfs::control(s.fd, 0x21, 0x01, 0x0100, index, &mut data).map_err(|e| err("mintavétel", e))?;
                let mut now = [0u8; 4];
                if usbfs::control(s.fd, 0xA1, 0x01, 0x0100, index, &mut now).is_ok() && u32::from_le_bytes(now) != rate {
                    return Err(Error::FormatNotSupported(format!("a DAC nem állt át {rate} Hz-re ({} Hz)", u32::from_le_bytes(now))));
                }
            }
            usbfs::set_interface(s.fd, alt.interface, alt.alt).map_err(|e| err("formátum", e))?;
        }
        Uac::V1 => {
            usbfs::set_interface(s.fd, alt.interface, alt.alt).map_err(|e| err("formátum", e))?;
            if alt.uac1_rate_control {
                let b = rate.to_le_bytes();
                let mut data = [b[0], b[1], b[2]];
                usbfs::control(s.fd, 0x22, 0x01, 0x0100, u16::from(alt.endpoint.address), &mut data)
                    .map_err(|e| err("mintavétel", e))?;
            }
        }
    }
    Ok(Box::new(stream::UsbStream::new(session, s, alt, rate)))
}

#[cfg(not(any(target_os = "android", target_os = "linux")))]
fn open_stream(_session: SharedSession, _s: &Session, _alt: AltSetting, _rate: u32) -> Result<Box<dyn OutputStream>> {
    Err(Error::Output("a saját USB-meghajtó csak Androidon működik".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(raw: Vec<u8>, speed: Speed) -> Session {
        let mut s = Session { fd: -1, device: desc::parse(&raw).unwrap(), speed, ranges: HashMap::new(), streaming: false };
        // Az órajel tartományai (a valóságban GET RANGE): 44,1–768 kHz mindkét sorban.
        s.ranges.insert(0x29, vec![(44_100, 705_600, 44_100), (48_000, 768_000, 48_000)]);
        s
    }

    fn spec(rate: u32, bits: u32, dop: bool) -> StreamSpec {
        StreamSpec { rate, channels: 2, bits, dop }
    }

    #[test]
    fn picks_the_matching_alt_setting() {
        let mut s = session(desc::tests::uac2_dac(), Speed::High);
        // 16 bites forrás: a 32/24 és 32/32 előtt a… pack sorrendje szerint az első, amit a DAC tud.
        let (alt, f) = choose(&mut s, &spec(44_100, 16, false)).unwrap();
        assert_eq!((alt.alt, f), (2, DeviceFormat::new(32, 32)), "a 32/32 beállítás a jelöltek közt előbb van");
        let (alt, f) = choose(&mut s, &spec(96_000, 24, false)).unwrap();
        assert_eq!((alt.alt, f), (2, DeviceFormat::new(32, 32)));
        // DoP: 176,4 kHz 24 bit a 32 bites beállításban.
        assert!(choose(&mut s, &spec(176_400, 24, true)).is_some());
        // Ismeretlen mintavétel: nem megy.
        assert!(choose(&mut s, &spec(50_000, 16, false)).is_none());
        // 768 kHz nagy sebességen, 1024 bájtos csomagban: 96 keret × 8 bájt = 768, belefér.
        assert!(choose(&mut s, &spec(768_000, 24, false)).is_some());
        // Teljes sebességen nem fér bele.
        let mut fs = session(desc::tests::uac2_dac(), Speed::Full);
        assert!(choose(&mut fs, &spec(768_000, 24, false)).is_none());
        assert!(choose(&mut fs, &spec(44_100, 16, false)).is_some());
    }

    #[test]
    fn falls_back_when_no_host() {
        let b = UsbBackend::new();
        assert!(b.negotiate(&spec(44_100, 16, false)).is_none());
        assert!(!b.can_open(&OpenFormat::pcm(44_100, 2, DeviceFormat::new(32, 32), false)));
    }
}
