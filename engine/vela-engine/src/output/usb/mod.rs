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

use desc::{AltSetting, AudioDevice, Rates, Uac};
use pace::{Pacer, Speed};

use super::dacinfo::{self, InfoRow, row};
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
    /// A gyártó neve, ha a DAC megadja.
    fn manufacturer(&self) -> Option<String> {
        None
    }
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
    /// A hangerő tartománya 1/256 dB-ben (min, max, lépés), ha a DAC felkínálja.
    volume_range: Option<(i16, i16, i16)>,
}

pub(crate) type SharedSession = Arc<Mutex<Option<Session>>>;

/// Egyszerre egy DAC-ot foglal a Vela: a munkamenet közös (a hangerő is ezt éri el).
fn shared() -> SharedSession {
    static SESSION: OnceLock<SharedSession> = OnceLock::new();
    SESSION.get_or_init(|| Arc::new(Mutex::new(None))).clone()
}

/// A hasznos hangerő-tartomány a csúszkán (a DAC maximumától lefelé).
const VOLUME_SPAN: i32 = 60 * 256;

/// A csúszka (0,0–1,0) a DAC hangerejére (1/256 dB): a felső 60 dB lineárisan dB-ben, a 0 a
/// DAC minimuma.
pub fn level_to_db(level: f32, (min, max, res): (i16, i16, i16)) -> i16 {
    if level <= 0.0 {
        return min;
    }
    let lo = i32::from(min).max(i32::from(max) - VOLUME_SPAN);
    let db = lo + ((i32::from(max) - lo) as f32 * level.min(1.0)).round() as i32;
    let res = i32::from(res).max(1);
    let snapped = lo + ((db - lo) / res) * res;
    snapped.clamp(i32::from(min), i32::from(max)) as i16
}

/// A DAC hangereje (1/256 dB) a csúszkára.
pub fn db_to_level(db: i16, (min, max, _): (i16, i16, i16)) -> f32 {
    let lo = i32::from(min).max(i32::from(max) - VOLUME_SPAN);
    if i32::from(db) <= i32::from(min) || max as i32 <= lo {
        return 0.0;
    }
    ((i32::from(db) - lo) as f32 / (i32::from(max) - lo) as f32).clamp(0.0, 1.0)
}

/// A most használt DAC hardveres hangereje (0,0–1,0). `None`: nincs nálunk DAC, vagy nem
/// kínál hangerőt.
pub fn volume() -> Option<f32> {
    let session = shared();
    let mut guard = session.lock().ok()?;
    let s = guard.as_mut()?;
    let range = volume_range(s)?;
    let ctl = s.device.volume.clone()?;
    let db = get_volume(s, ctl.unit, ctl.channels[0])?;
    Some(db_to_level(db, range))
}

/// A DAC órájának mért aránya a névlegeshez (a legutóbbi lejátszás visszajelzése szerint).
static MEASURED_CLOCK: Mutex<Option<f64>> = Mutex::new(None);

#[cfg_attr(not(any(target_os = "android", target_os = "linux")), allow(dead_code))]
pub(crate) fn set_measured_clock(ratio: f64) {
    if let Ok(mut m) = MEASURED_CLOCK.lock() {
        *m = Some(ratio);
    }
}

/// A DAC adatlapja a saját meghajtó szerint. `None`, ha nincs USB-s DAC, vagy a saját meghajtó
/// ki van kapcsolva. Ha a DAC épp nincs a Velánál, egy pillanatra megnyitja (a rendszer
/// közben nem éri el), majd visszaadja.
pub fn info() -> Option<Vec<InfoRow>> {
    let h = host()?;
    if !enabled() || h.state() == HostState::None {
        return None;
    }
    let mut rows = vec![row("Eszköz", h.name())];
    if let Some(m) = h.manufacturer() {
        rows.push(row("Gyártó", m));
    }
    let backend = UsbBackend::new();
    let session = shared();
    let mut guard = session.lock().ok()?;
    let was_open = guard.is_some();
    if !backend.ensure(&mut guard) {
        rows.push(row("Hajtás", "Saját USB-meghajtó: az első lejátszáskor engedélyt kér"));
        return Some(rows);
    }
    let s = guard.as_mut()?;
    describe(s, &mut rows);
    if !was_open {
        drop(guard);
        close_session(&session);
    }
    Some(rows)
}

fn describe(s: &mut Session, rows: &mut Vec<InfoRow>) {
    let d = s.device.clone();
    rows.push(row("Azonosító (VID:PID)", format!("{:04x}:{:04x}", d.vendor, d.product)));
    rows.push(row(
        "Kapcsolat",
        match s.speed {
            Speed::High => "USB 2.0, nagy sebesség (480 Mbit/s)",
            Speed::Full => "USB, teljes sebesség (12 Mbit/s)",
        },
    ));
    rows.push(row("Szabvány", if d.uac == Uac::V2 { "USB Audio Class 2.0" } else { "USB Audio Class 1.0" }));
    rows.push(row("Hajtás", "Saját USB-meghajtó: bit-perfect, a rendszer keverője nélkül"));
    // Mintavételek: a formátumok (és UAC2-nél az óra) szerint.
    let mut all = Vec::new();
    for a in d.alts.clone() {
        match &a.rates {
            Rates::Discrete(list) => all.extend(list),
            Rates::Continuous(lo, hi) => all.extend([*lo, *hi]),
            Rates::FromClock => {
                if let Some(clock) = a.clock {
                    if !s.ranges.contains_key(&clock) {
                        let r = clock_ranges(s, clock);
                        s.ranges.insert(clock, r);
                    }
                    all.extend(s.ranges[&clock].iter().flat_map(|&(lo, hi, _)| [lo, hi]));
                }
            }
        }
    }
    rows.push(row("Mintavételek", dacinfo::rates(&all)));
    rows.push(row("Bitmélység", dacinfo::bits(&d.alts.iter().map(|a| u16::from(a.bit_resolution)).collect::<Vec<_>>())));
    let dsd = dacinfo::dop_levels(&all).unwrap_or_else(|| "nincs".into());
    rows.push(row("DSD", if d.native_dsd { format!("{dsd} (a DAC natív DSD-t is hirdet)") } else { dsd }));
    if let Some(a) = d.alts.first() {
        rows.push(row(
            "Szinkronizálás",
            match a.endpoint.sync {
                desc::Sync::Async => "aszinkron: a DAC saját órája diktál",
                desc::Sync::Adaptive => "adaptív: a DAC a telefon ütemét követi",
                desc::Sync::Synchronous => "szinkron",
                desc::Sync::None => "nincs megadva",
            },
        ));
    }
    if let Some((rate, valid)) = clock_state(s) {
        rows.push(row("Most", format!("{} kHz", dacinfo::khz(rate))));
        if let Some(v) = valid {
            rows.push(row("Órajel", if v { "stabil (zárt)" } else { "nem zárt" }));
        }
    }
    if let Some(r) = MEASURED_CLOCK.lock().ok().and_then(|m| *m) {
        let ppm = (r - 1.0) * 1e6;
        rows.push(row("A DAC órája (mért)", format!("{ppm:+.0} ppm a névlegeshez (a legutóbbi lejátszás alatt)").replace('-', "−")));
    }
    if let Some(t) = d.output_terminal {
        let kind = match t {
            0x0301 => "hangszóró",
            0x0302 => "fejhallgató",
            0x0304..=0x0306 => "fejhallgató vagy hangszóró",
            0x0601 => "analóg csatlakozó",
            0x0602 => "digitális kimenet",
            0x0603 => "vonalkimenet",
            0x0605 => "S/PDIF",
            _ => "egyéb",
        };
        rows.push(row("Kimenet", kind));
    }
    let volume = match (d.volume.clone(), volume_range(s)) {
        (Some(ctl), Some(range)) => {
            let now = get_volume(s, ctl.unit, ctl.channels[0]).map(|v| format!(", most {}", dacinfo::db(v))).unwrap_or_default();
            format!("hardveres, {} … {}{now}", dacinfo::db(range.0), dacinfo::db(range.1))
        }
        _ => "nincs: a DAC gombjával állítható".into(),
    };
    rows.push(row("Hangerő", volume));
}

/// UAC2: az óra beállított mintavétele és zártsága.
#[cfg(any(target_os = "android", target_os = "linux"))]
fn clock_state(s: &Session) -> Option<(u32, Option<bool>)> {
    if s.device.uac != Uac::V2 {
        return None;
    }
    let clock = s.device.alts.iter().find_map(|a| a.clock)?;
    let index = (u16::from(clock) << 8) | u16::from(s.device.control_interface);
    let mut rate = [0u8; 4];
    usbfs::control(s.fd, 0xA1, 0x01, 0x0100, index, &mut rate).ok()?;
    let mut valid = [0u8; 1];
    let v = usbfs::control(s.fd, 0xA1, 0x01, 0x0200, index, &mut valid).ok().map(|_| valid[0] != 0);
    Some((u32::from_le_bytes(rate), v))
}

#[cfg(not(any(target_os = "android", target_os = "linux")))]
fn clock_state(_s: &Session) -> Option<(u32, Option<bool>)> {
    None
}

/// Az utoljára beállított hangerő: a DAC újranyitásakor visszaállítja (számváltáskor a
/// rendszer egy pillanatra visszakapja a DAC-ot, és maximumra állíthatja).
static LAST_VOLUME: Mutex<Option<f32>> = Mutex::new(None);

/// A hardveres hangerő beállítása (0,0–1,0) minden csatornán; a jel bit-perfect marad.
pub fn set_volume(level: f32) -> Result<()> {
    let session = shared();
    let mut guard = session.lock().map_err(|_| Error::Output("USB-meghajtó: zár".into()))?;
    let s = guard.as_mut().ok_or_else(|| Error::Output("a DAC most nincs a Velánál".into()))?;
    apply_volume(s, level)?;
    if let Ok(mut last) = LAST_VOLUME.lock() {
        *last = Some(level);
    }
    Ok(())
}

fn apply_volume(s: &mut Session, level: f32) -> Result<()> {
    let range = volume_range(s).ok_or_else(|| Error::Output("a DAC-on nem állítható a hangerő".into()))?;
    let ctl = s.device.volume.clone().expect("van tartomány");
    let db = level_to_db(level, range);
    for ch in ctl.channels {
        set_volume_db(s, ctl.unit, ch, db)?;
    }
    Ok(())
}

fn volume_range(s: &mut Session) -> Option<(i16, i16, i16)> {
    if s.volume_range.is_none() {
        let ctl = s.device.volume.clone()?;
        s.volume_range = get_volume_range(s, ctl.unit, ctl.channels[0]);
        log::info!("USB-meghajtó: hangerő a(z) {}. egységen, tartomány (1/256 dB): {:?}", ctl.unit, s.volume_range);
    }
    s.volume_range.filter(|(min, max, _)| min < max)
}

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

/// A hangerő-vezérlő értéke: `wValue` (vezérlő 2 = hangerő, csatorna) és `wIndex` (egység,
/// AudioControl interfész).
#[cfg(any(target_os = "android", target_os = "linux"))]
fn volume_address(s: &Session, unit: u8, ch: u8) -> (u16, u16) {
    (0x0200 | u16::from(ch), (u16::from(unit) << 8) | u16::from(s.device.control_interface))
}

#[cfg(any(target_os = "android", target_os = "linux"))]
fn get_volume_range(s: &Session, unit: u8, ch: u8) -> Option<(i16, i16, i16)> {
    let (value, index) = volume_address(s, unit, ch);
    let get = |req: u8| -> Option<i16> {
        let mut b = [0u8; 2];
        usbfs::control(s.fd, 0xA1, req, value, index, &mut b).ok()?;
        Some(i16::from_le_bytes(b))
    };
    match s.device.uac {
        Uac::V2 => {
            // GET RANGE: wNumSubRanges, majd (min, max, lépés); az első és az utolsó sor.
            let mut b = [0u8; 2 + 6 * 8];
            let n = usbfs::control(s.fd, 0xA1, 0x02, value, index, &mut b).ok()?;
            let count = usize::from(u16::from_le_bytes([b[0], b[1]])).min((n.saturating_sub(2)) / 6);
            if count == 0 {
                return None;
            }
            let w = |o: usize| i16::from_le_bytes([b[o], b[o + 1]]);
            let last = 2 + 6 * (count - 1);
            Some((w(2), w(last + 2), w(4).max(1)))
        }
        Uac::V1 => Some((get(0x82)?, get(0x83)?, get(0x84).unwrap_or(1).max(1))),
    }
}

#[cfg(any(target_os = "android", target_os = "linux"))]
fn get_volume(s: &Session, unit: u8, ch: u8) -> Option<i16> {
    let (value, index) = volume_address(s, unit, ch);
    let req = if s.device.uac == Uac::V2 { 0x01 } else { 0x81 };
    let mut b = [0u8; 2];
    usbfs::control(s.fd, 0xA1, req, value, index, &mut b).ok()?;
    Some(i16::from_le_bytes(b))
}

#[cfg(any(target_os = "android", target_os = "linux"))]
fn set_volume_db(s: &Session, unit: u8, ch: u8, db: i16) -> Result<()> {
    let (value, index) = volume_address(s, unit, ch);
    let mut b = db.to_le_bytes();
    usbfs::control(s.fd, 0x21, 0x01, value, index, &mut b)
        .map(|_| ())
        .map_err(|e| Error::Output(format!("USB DAC hangerő: {e}")))
}

#[cfg(not(any(target_os = "android", target_os = "linux")))]
fn get_volume_range(_s: &Session, _unit: u8, _ch: u8) -> Option<(i16, i16, i16)> {
    None
}

#[cfg(not(any(target_os = "android", target_os = "linux")))]
fn get_volume(_s: &Session, _unit: u8, _ch: u8) -> Option<i16> {
    None
}

#[cfg(not(any(target_os = "android", target_os = "linux")))]
fn set_volume_db(_s: &Session, _unit: u8, _ch: u8, _db: i16) -> Result<()> {
    Err(Error::Output("a saját USB-meghajtó csak Androidon működik".into()))
}

impl Default for UsbBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl UsbBackend {
    pub fn new() -> Self {
        Self { session: shared(), asked: AtomicBool::new(false) }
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
        let mut session = Session { fd, device, speed: speed(fd), ranges: HashMap::new(), streaming: false, volume_range: None };
        if let Some(level) = LAST_VOLUME.lock().ok().and_then(|l| *l)
            && let Err(e) = apply_volume(&mut session, level)
        {
            log::warn!("USB-meghajtó: a hangerő nem állítható vissza: {e}");
        }
        *s = Some(session);
        true
    }

    /// Az első formátum, amelyben a DAC bit-perfect módon fogadja a számot.
    pub fn negotiate(&self, spec: &StreamSpec) -> Option<OpenFormat> {
        let mut guard = self.session.lock().ok()?;
        if !self.ensure(&mut guard) {
            return None;
        }
        let s = guard.as_mut()?;
        let mut found = choose(s, spec).map(|(_, f)| OpenFormat::pcm(spec.rate, spec.channels, f, spec.dop));
        if found.is_none() && spec.channels > 2 && !spec.dop {
            // Többcsatornás (pl. 5.1) forrás sztereó DAC-on: a motor keveri le, a saját
            // meghajtón marad (a rendszer keverője átmintavételezne is).
            found = [32, 24, 16].into_iter().find_map(|bits| {
                let stereo = StreamSpec { channels: 2, bits, ..*spec };
                choose(s, &stereo).map(|(_, f)| OpenFormat::pcm(spec.rate, 2, f, false).into_downmix(spec.channels))
            });
            if let Some(f) = &found {
                log::info!("USB-meghajtó: {} csatorna → lekeverés ({f})", spec.channels);
            }
        }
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
        let mut s = Session { fd: -1, device: desc::parse(&raw).unwrap(), speed, ranges: HashMap::new(), streaming: false, volume_range: None };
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
    fn maps_slider_to_decibels() {
        // -127 … 0 dB, 1/256 dB lépés (tipikus FiiO): a csúszka a felső 60 dB.
        let r = (-127 * 256, 0, 1);
        assert_eq!(level_to_db(1.0, r), 0);
        assert_eq!(level_to_db(0.0, r), -127 * 256, "0: a DAC minimuma");
        assert_eq!(level_to_db(0.5, r), -30 * 256);
        assert!((db_to_level(-30 * 256, r) - 0.5).abs() < 0.001);
        assert_eq!(db_to_level(-127 * 256, r), 0.0);
        assert_eq!(db_to_level(-90 * 256, r), 0.0, "a csúszka alja alatt");
        // 1 dB-es lépés: kerekít a lépésre.
        let r = (-60 * 256, 0, 256);
        assert_eq!(level_to_db(0.51, r) % 256, 0);
        // Szűk tartomány (-20 … +6 dB): az egész tartomány a csúszkán.
        let r = (-20 * 256, 6 * 256, 1);
        assert_eq!(level_to_db(1.0, r), 6 * 256);
        assert!((db_to_level(-7 * 256, r) - 0.5).abs() < 0.001);
    }

    #[test]
    fn falls_back_when_no_host() {
        let b = UsbBackend::new();
        assert!(b.negotiate(&spec(44_100, 16, false)).is_none());
        assert!(!b.can_open(&OpenFormat::pcm(44_100, 2, DeviceFormat::new(32, 32), false)));
    }
}
