//! Kimenetek.
//!
//! - [`feeder`]: platformfüggetlen: egy szám → az eszköz bájtformátuma
//! - [`wasapi`]: Windows, WASAPI kizárólagos mód (csak Windowson)
//! - [`asio`]: Windows, ASIO (csak ha a fordításkor megvolt az ASIO SDK); natív DSD is
//! - `aaudio`: Android, AAudio; Android 14-től bit-perfect USB DAC-kal, egyébként a rendszer
//!   keverőjén át (csak Androidon)
//! - [`ring`]: gyűrűpuffer a visszahívásos kimenetekhez (ASIO)
//! - [`memory`]: memóriába író kimenet (tesztekhez, hardver nélkül)
//!
//! A lejátszó ([`crate::player`]) az [`OutputBackend`] / [`OutputStream`] felületen keresztül
//! használja őket, így a lejátszó logikája hardver nélkül is tesztelhető.

use std::fmt;
use std::time::Duration;

use crate::bitperfect::Transport;
use crate::pack::DeviceFormat;
use crate::{Result, SampleKind, StreamInfo};

#[cfg(target_os = "android")]
pub mod aaudio;
pub mod asio;
pub mod crossfade;
/// A DAC-adatlap sorai (Windows és Android).
pub mod dacinfo;
pub mod fade;
pub mod feeder;
pub mod memory;
pub mod ring;
/// Saját USB-meghajtó (Android): a leírók és az ütemezés mindenhol fordul (teszt).
pub mod usb;
#[cfg(windows)]
pub mod wasapi;

/// Egy kimeneti eszköz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Amit egy szám a kimenettől igényel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StreamSpec {
    /// Kimeneti mintavétel (DoP-nál a DSD ráta tizenhatoda).
    pub rate: u32,
    pub channels: u16,
    /// Értékes bitek mintánként (DoP-nál 24).
    pub bits: u32,
    /// DSD DoP-ként.
    pub dop: bool,
}

impl StreamSpec {
    pub fn of(info: &StreamInfo) -> Self {
        match info.kind {
            SampleKind::Pcm { bits } => Self { rate: info.sample_rate, channels: info.channels, bits, dop: false },
            SampleKind::Dsd { rate } => {
                Self { rate: crate::dop::pcm_rate(rate), channels: info.channels, bits: 24, dop: true }
            }
        }
    }
}

impl fmt::Display for StreamSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = if self.dop { "DoP" } else { "PCM" };
        write!(f, "{kind} {} Hz / {} bit / {} csatorna", self.rate, self.bits, self.channels)
    }
}

/// Hogyan jut el a jel a kimenetre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Carrier {
    Pcm,
    /// DSD PCM keretekben.
    Dop,
    /// DSD bájtok változatlanul (ASIO DSD mód); egy keret csatornánként egy bájt (8 DSD minta).
    NativeDsd,
}

/// Egy megnyitott (vagy megnyitandó) kimenet formátuma.
///
/// Natív DSD-nél a `rate` a bájtkeretek száma másodpercenként (a DSD ráta nyolcada), a
/// `format` 8 bites: így a keretekkel számoló kód (pozíció, pufferméret) változatlanul működik.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpenFormat {
    pub rate: u32,
    pub channels: u16,
    pub format: DeviceFormat,
    pub dop: bool,
    pub native_dsd: bool,
    /// A rendszer keverőjén át megy (megosztott mód): nem bit-perfect, a rendszer
    /// átmintavételezhet. Ilyenkor kisebb bitmélység is elfogadott (lásd [`OpenFormat::accepts`]).
    pub shared: bool,
    /// Többcsatornás (pl. 5.1) forrás a motorban sztereóra (a kimenet csatornáira) keverve,
    /// mert az eszköz ennyi csatornát nem fogad: a forrás csatornaszáma. Kizárólagos módban
    /// marad, a Windows keverője nélkül, de nem bit-perfect.
    pub downmix_from: Option<u16>,
}

impl OpenFormat {
    /// PCM vagy DoP kimenet.
    pub fn pcm(rate: u32, channels: u16, format: DeviceFormat, dop: bool) -> Self {
        Self { rate, channels, format, dop, native_dsd: false, shared: false, downmix_from: None }
    }

    /// Natív DSD kimenet `dsd_rate` bitrátával (pl. 2 822 400 a DSD64).
    pub fn native(dsd_rate: u32, channels: u16) -> Self {
        Self { rate: dsd_rate / 8, channels, format: DeviceFormat::new(8, 8), dop: false, native_dsd: true, shared: false, downmix_from: None }
    }

    /// Ugyanez megosztott módban (a rendszer keverőjén át).
    pub fn into_shared(self) -> Self {
        Self { shared: true, ..self }
    }

    /// Ugyanez úgy, hogy a `from` csatornás forrást a motor keveri le a kimenet csatornáira.
    pub fn into_downmix(self, from: u16) -> Self {
        Self { downmix_from: Some(from), ..self }
    }

    pub fn carrier(&self) -> Carrier {
        if self.native_dsd {
            Carrier::NativeDsd
        } else if self.dop {
            Carrier::Dop
        } else {
            Carrier::Pcm
        }
    }

    /// DSD megy-e rajta (DoP vagy natív): ilyenkor nincs halkítás, a csend DSD-csend.
    pub fn is_dsd(&self) -> bool {
        self.dop || self.native_dsd
    }

    /// Natív DSD-nél a DSD bitráta.
    pub fn dsd_rate(&self) -> Option<u32> {
        self.native_dsd.then_some(self.rate * 8)
    }

    /// Mehet-e ez a szám ezen a kimeneten újranyitás nélkül, bit-perfect módon.
    pub fn accepts(&self, spec: &StreamSpec) -> bool {
        if self.native_dsd {
            // A spec DoP-ként írja le a DSD-t (ráta / 16); natívan bájtkeret = ráta / 8.
            return spec.dop && self.channels == spec.channels && self.rate == spec.rate * 2;
        }
        if let Some(from) = self.downmix_from {
            // Lekeverésnél a minták úgyis újraszámolódnak: a bitmélység mindegy.
            return !spec.dop && spec.channels == from && self.rate == spec.rate;
        }
        if self.shared {
            // A keverő úgyis átalakít: a nagyobb bitmélység ditherrel csökken.
            return !spec.dop && !self.dop && self.rate == spec.rate && self.channels == spec.channels;
        }
        self.rate == spec.rate
            && self.channels == spec.channels
            && self.dop == spec.dop
            && u32::from(self.format.valid_bits) >= spec.bits
    }

    pub fn bytes_per_frame(&self) -> usize {
        usize::from(self.channels) * self.format.bytes_per_sample()
    }

    pub fn transport(&self) -> Transport {
        match self.carrier() {
            Carrier::NativeDsd => Transport::NativeDsd,
            Carrier::Dop => Transport::Dop,
            Carrier::Pcm => Transport::Pcm { rate: self.rate, valid_bits: u32::from(self.format.valid_bits) },
        }
    }

    pub fn frames_for(&self, d: Duration) -> usize {
        (d.as_secs_f64() * f64::from(self.rate)).round() as usize
    }
}

impl fmt::Display for OpenFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(rate) = self.dsd_rate() {
            return write!(f, "natív DSD {rate} Hz · {} csatorna", self.channels);
        }
        let kind = if self.dop { "DoP" } else { "PCM" };
        write!(f, "{kind} {} Hz · {} · {} csatorna", self.rate, self.format.label(), self.channels)?;
        if let Some(from) = self.downmix_from {
            write!(f, " · lekeverve {from} csatornáról")?;
        }
        if self.shared {
            write!(f, " · megosztott mód")?;
        }
        Ok(())
    }
}

/// Egy kimeneti eszköz (pl. a kiválasztott DAC). Több szálról is használható.
pub trait OutputBackend: Send + Sync {
    /// Melyik eszközformátumban játszható le bit-perfect módon ez a szám.
    fn negotiate(&self, spec: &StreamSpec) -> Result<OpenFormat>;

    /// A kimenet megnyitása. A visszaadott folyamot csak a megnyitó szál használja.
    fn open(&self, format: &OpenFormat) -> Result<(Box<dyn OutputStream>, DeviceInfo)>;

    /// Ezt a DSD számot PCM-mé kell-e alakítani, mert DSD-ként (DoP, natív) nem jut át
    /// változatlanul (pl. Androidon a rendszer keverőjén át).
    fn convert_dsd(&self, _spec: &StreamSpec) -> bool {
        false
    }
}

/// A kimenet az eszköz azonosítója szerint: ha [`asio::DEVICE_PREFIX`]-szel kezdődik, ASIO,
/// egyébként WASAPI kizárólagos mód (`None`: a Windows alapértelmezettje).
/// `prefer_native_dsd`: ASIO-n a DSD natívan menjen, ha a meghajtó tudja (különben DoP).
#[cfg(windows)]
pub fn backend_for(device: Option<String>, prefer_native_dsd: bool) -> std::sync::Arc<dyn OutputBackend> {
    match device {
        Some(d) if is_asio_device(&d) => std::sync::Arc::new(asio::AsioBackend::new(&d, prefer_native_dsd)),
        d => std::sync::Arc::new(wasapi::WasapiBackend::new(d)),
    }
}

/// ASIO-eszköz azonosítója-e.
pub fn is_asio_device(id: &str) -> bool {
    id.starts_with(asio::DEVICE_PREFIX)
}

/// Egy megnyitott kimeneti folyam (kizárólagos mód).
pub trait OutputStream {
    /// Az eszköz pufferének mérete keretben.
    fn buffer_frames(&self) -> usize;

    /// Valós idejű-e (hangkártya), vagy azonnal „lejátssza” amit kap (teszt). Valós időben a
    /// lejátszó adathiány esetén csenddel tölt, hogy a folyam ne akadjon meg.
    fn realtime(&self) -> bool {
        true
    }

    /// Várakozás, amíg az eszköz újabb adatot kér (legfeljebb `timeout` ideig).
    fn wait(&mut self, timeout: Duration) -> Result<()>;

    /// Ennyi keret írható most.
    fn available(&mut self) -> Result<usize>;

    /// Ennyi keret vár még lejátszásra a pufferben.
    fn padding(&mut self) -> Result<usize>;

    /// Ennyi keret választja el a kiírt hangot attól, ami épp szól: a puffer tartalma, és ha
    /// a kimenet tudja, a saját késleltetése is (keverő, Bluetooth). Alapból a puffer tartalma.
    fn delay(&mut self) -> Result<usize> {
        self.padding()
    }

    /// Egész keretek írása (legfeljebb [`OutputStream::available`]).
    fn write(&mut self, bytes: &[u8]) -> Result<()>;

    fn start(&mut self) -> Result<()>;

    fn stop(&mut self) -> Result<()>;
}
