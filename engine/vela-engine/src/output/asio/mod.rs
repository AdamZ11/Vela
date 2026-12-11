//! ASIO kimenet (Windows): a meghajtó közvetlenül kapja a mintákat, natív DSD-t is.
//!
//! Csak akkor működik, ha fordításkor a `VELA_ASIO_SDK` környezeti változó a Steinberg ASIO
//! SDK mappájára mutatott (az SDK licence miatt nem lehet a repóban). Nélküle [`AVAILABLE`]
//! hamis, és nincs ASIO-eszköz.
//!
//! Az ASIO visszahívásos: a meghajtó saját szála kéri a következő félpuffert, csatornánként
//! külön. A lejátszó ezzel szemben összefésült kereteket ír, amikor van hely. A kettő között
//! egy gyűrűpuffer áll ([`super::ring`]); a visszahívás onnan olvas, szétválogatja a
//! csatornákat, és felébreszti a lejátszót, ha elfogyott egy félpuffernyi.
//!
//! Az ASIO-hívások egyetlen saját szálon futnak (a meghajtók COM-objektumok, és egyszerre
//! csak egy lehet betöltve), a formátumot a lejátszó szálai ennek küldött kérésekkel
//! egyeztetik.

use std::fmt;
use std::sync::Mutex;

use super::{DeviceInfo, OpenFormat, OutputBackend, OutputStream, StreamSpec};
use crate::pack::DeviceFormat;
use crate::{Error, Result};

#[cfg(vela_asio)]
mod host;

/// Befordult-e az ASIO ebbe a buildbe.
pub const AVAILABLE: bool = cfg!(vela_asio);

/// Az ASIO-eszközök azonosítójának előtagja (a WASAPI-eszközökétől így különböznek).
pub const DEVICE_PREFIX: &str = "asio:";

/// A vizsgált PCM mintavételek.
pub const PCM_RATES: [u32; 12] =
    [44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000, 705_600, 768_000, 1_411_200, 1_536_000];

/// A vizsgált DSD bitráták (DSD64 … DSD1024).
pub const DSD_RATES: [u32; 5] = [2_822_400, 5_644_800, 11_289_600, 22_579_200, 45_158_400];

/// A támogatott ASIO mintatípusok (asio.h, `ASIOSampleType`). A többinél (lebegőpontos,
/// nagy-endian, jobbra igazított 32 bites) nem tudnánk bit-perfect módon írni.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SampleType {
    Int16,
    Int24,
    Int32,
    /// DSD, 8 minta bájtonként, a legrégebbi a legalsó biten.
    DsdLsb,
    /// DSD, 8 minta bájtonként, a legrégebbi a legfelső biten (a mi belső sorrendünk).
    DsdMsb,
}

impl SampleType {
    pub fn from_raw(v: i32) -> Option<Self> {
        Some(match v {
            16 => Self::Int16,
            17 => Self::Int24,
            18 => Self::Int32,
            32 => Self::DsdLsb,
            33 => Self::DsdMsb,
            _ => return None,
        })
    }

    pub fn is_dsd(self) -> bool {
        matches!(self, Self::DsdLsb | Self::DsdMsb)
    }

    /// Bájt mintánként a meghajtó pufferében (DSD-nél egy bájt = 8 minta).
    pub fn bytes(self) -> usize {
        match self {
            Self::Int16 => 2,
            Self::Int24 => 3,
            Self::Int32 => 4,
            Self::DsdLsb | Self::DsdMsb => 1,
        }
    }

    /// Egy `bits` bites PCM-forrás eszközformátuma ezen a típuson; `None`, ha nem fér el.
    pub fn pcm_format(self, bits: u32) -> Option<DeviceFormat> {
        match self {
            Self::Int16 => (bits <= 16).then_some(DeviceFormat::new(16, 16)),
            Self::Int24 => (bits <= 24).then_some(DeviceFormat::new(24, 24)),
            // Mint WASAPI-n: a 24 bit 32 bites tárolóban, így a 16 és 24 bites számok
            // újranyitás nélkül követhetik egymást.
            Self::Int32 if bits <= 24 => Some(DeviceFormat::new(32, 24)),
            Self::Int32 => (bits <= 32).then_some(DeviceFormat::new(32, 32)),
            Self::DsdLsb | Self::DsdMsb => None,
        }
    }
}

impl fmt::Display for SampleType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Int16 => "16 bit",
            Self::Int24 => "24 bit",
            Self::Int32 => "32 bit",
            Self::DsdLsb => "DSD (LSB)",
            Self::DsdMsb => "DSD (MSB)",
        })
    }
}

/// Összefésült keretek (`w` bájt mintánként) → csatornánkénti pufferek. `reverse_bits`: a
/// bájtok bitsorrendje megfordul (LSB-elsős DSD).
pub fn deinterleave(src: &[u8], w: usize, reverse_bits: bool, outs: &mut [&mut [u8]]) {
    let channels = outs.len();
    for (c, out) in outs.iter_mut().enumerate() {
        deinterleave_channel(src, w, channels, c, reverse_bits, out);
    }
}

/// Egy csatorna mintái az összefésült keretekből (memóriafoglalás nélkül, a visszahíváshoz).
pub fn deinterleave_channel(src: &[u8], w: usize, channels: usize, channel: usize, reverse_bits: bool, out: &mut [u8]) {
    let frame = w * channels;
    debug_assert_eq!(src.len() % frame, 0);
    for (f, dst) in src.chunks_exact(frame).zip(out.chunks_exact_mut(w)) {
        dst.copy_from_slice(&f[channel * w..(channel + 1) * w]);
        if reverse_bits {
            for b in dst {
                *b = b.reverse_bits();
            }
        }
    }
}

/// Egy meghajtó képességei (a megnyitás előtt felmérve).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caps {
    pub driver: String,
    pub channels: usize,
    /// Az első kimeneti csatorna mintatípusa PCM módban.
    pub pcm_type: Option<SampleType>,
    pub pcm_rates: Vec<u32>,
    /// DSD módban (ha a meghajtó tudja).
    pub dsd_type: Option<SampleType>,
    pub dsd_rates: Vec<u32>,
}

impl Caps {
    /// A szám formátuma ezen a meghajtón. DSD-nél `prefer_native` esetén natívan, ha a meghajtó
    /// tudja ezt a rátát; különben DoP-pal, és ha az sem megy, mégis natívan.
    pub fn negotiate(&self, spec: &StreamSpec, prefer_native: bool) -> Result<OpenFormat> {
        if usize::from(spec.channels) > self.channels {
            return Err(Error::FormatNotSupported(format!(
                "{} csatorna (a meghajtónak {} kimenete van)",
                spec.channels, self.channels
            )));
        }
        let native = spec.dop && self.dsd_type.is_some() && self.dsd_rates.contains(&(spec.rate * 16));
        if native && prefer_native {
            return Ok(OpenFormat::native(spec.rate * 16, spec.channels));
        }
        let pcm = self
            .pcm_type
            .filter(|_| self.pcm_rates.contains(&spec.rate))
            .and_then(|t| t.pcm_format(spec.bits))
            .map(|f| OpenFormat::pcm(spec.rate, spec.channels, f, spec.dop));
        match pcm {
            Some(f) => Ok(f),
            None if native => Ok(OpenFormat::native(spec.rate * 16, spec.channels)),
            None => Err(Error::FormatNotSupported(format!(
                "{spec} ({}: {})",
                self.driver,
                match self.pcm_type {
                    Some(t) => format!("{t}, {} mintavétel", self.pcm_rates.len()),
                    None => "nem támogatott mintatípus".into(),
                }
            ))),
        }
    }
}

/// A telepített ASIO-meghajtók.
pub fn list_drivers() -> Result<Vec<String>> {
    #[cfg(vela_asio)]
    {
        host::drivers()
    }
    #[cfg(not(vela_asio))]
    {
        Ok(Vec::new())
    }
}

/// A meghajtók eszközként (azonosító: [`DEVICE_PREFIX`] + név).
pub fn list_devices() -> Result<Vec<DeviceInfo>> {
    Ok(list_drivers()?
        .into_iter()
        .map(|name| DeviceInfo { id: format!("{DEVICE_PREFIX}{name}"), name, is_default: false })
        .collect())
}

/// Egy meghajtó képességeinek felmérése. Betölti és elindítja a meghajtót, de nem játszik le
/// semmit; ha épp szól rajta valami, hibát ad.
pub fn probe(driver: &str) -> Result<Caps> {
    #[cfg(vela_asio)]
    {
        host::probe(driver)
    }
    #[cfg(not(vela_asio))]
    {
        Err(not_available(driver))
    }
}

#[cfg(not(vela_asio))]
fn not_available(driver: &str) -> Error {
    Error::DeviceNotFound(format!("{driver} (ez a build ASIO nélkül készült)"))
}

/// ASIO kimenet egy meghajtón.
pub struct AsioBackend {
    driver: String,
    prefer_native: bool,
    caps: Mutex<Option<Caps>>,
}

impl AsioBackend {
    /// `device`: a meghajtó neve, [`DEVICE_PREFIX`]-szel vagy anélkül.
    pub fn new(device: &str, prefer_native: bool) -> Self {
        let driver = device.strip_prefix(DEVICE_PREFIX).unwrap_or(device).to_owned();
        Self { driver, prefer_native, caps: Mutex::new(None) }
    }

    pub fn driver(&self) -> &str {
        &self.driver
    }

    fn caps(&self) -> Result<Caps> {
        let mut cached = self.caps.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(c) = cached.as_ref() {
            return Ok(c.clone());
        }
        let caps = probe(&self.driver)?;
        log::info!(
            "ASIO {}: {} csatorna · PCM {:?} {:?} · DSD {:?} {:?}",
            caps.driver,
            caps.channels,
            caps.pcm_type,
            caps.pcm_rates,
            caps.dsd_type,
            caps.dsd_rates
        );
        *cached = Some(caps.clone());
        Ok(caps)
    }
}

impl OutputBackend for AsioBackend {
    fn negotiate(&self, spec: &StreamSpec) -> Result<OpenFormat> {
        self.caps()?.negotiate(spec, self.prefer_native)
    }

    fn open(&self, format: &OpenFormat) -> Result<(Box<dyn OutputStream>, DeviceInfo)> {
        #[cfg(vela_asio)]
        {
            let caps = self.caps()?;
            let stream = host::open(&self.driver, format, &caps)?;
            let info = DeviceInfo { id: format!("{DEVICE_PREFIX}{}", self.driver), name: self.driver.clone(), is_default: false };
            Ok((Box::new(stream), info))
        }
        #[cfg(not(vela_asio))]
        {
            let _ = format;
            Err(not_available(&self.driver))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps() -> Caps {
        Caps {
            driver: "Próba ASIO".into(),
            channels: 2,
            pcm_type: Some(SampleType::Int32),
            pcm_rates: vec![44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000],
            dsd_type: Some(SampleType::DsdMsb),
            dsd_rates: vec![2_822_400, 5_644_800, 11_289_600, 22_579_200],
        }
    }

    fn pcm(rate: u32, bits: u32) -> StreamSpec {
        StreamSpec { rate, channels: 2, bits, dop: false }
    }

    fn dsd(dsd_rate: u32) -> StreamSpec {
        StreamSpec { rate: dsd_rate / 16, channels: 2, bits: 24, dop: true }
    }

    #[test]
    fn pcm_goes_into_the_driver_container() {
        let f = caps().negotiate(&pcm(96_000, 24), true).unwrap();
        assert_eq!(f, OpenFormat::pcm(96_000, 2, DeviceFormat::new(32, 24), false));
        assert!(f.accepts(&pcm(96_000, 16)), "a 16 bites szám is mehet rajta újranyitás nélkül");
        let f = caps().negotiate(&pcm(44_100, 32), true).unwrap();
        assert_eq!(f.format, DeviceFormat::new(32, 32));

        let mut c = caps();
        c.pcm_type = Some(SampleType::Int16);
        assert!(c.negotiate(&pcm(44_100, 24), true).is_err(), "24 bit nem fér 16 bitbe");
        assert!(caps().negotiate(&pcm(32_000, 16), true).is_err(), "nem támogatott mintavétel");
        let three = StreamSpec { channels: 3, ..pcm(44_100, 16) };
        assert!(caps().negotiate(&three, true).is_err());
    }

    #[test]
    fn dsd_natively_or_as_dop() {
        let f = caps().negotiate(&dsd(5_644_800), true).unwrap();
        assert_eq!(f, OpenFormat::native(5_644_800, 2));
        assert_eq!(f.rate, 705_600, "bájtkeret másodpercenként");
        assert_eq!(f.dsd_rate(), Some(5_644_800));
        assert!(f.accepts(&dsd(5_644_800)));
        assert!(!f.accepts(&dsd(2_822_400)));
        assert!(!f.accepts(&pcm(705_600, 24)));

        // DoP-ot kértek: 352,8 kHz-es PCM keretekben.
        let f = caps().negotiate(&dsd(5_644_800), false).unwrap();
        assert!(f.dop && !f.native_dsd);
        assert_eq!(f.rate, 352_800);

        // DSD512 DoP-pal 1,4112 MHz kellene, azt a meghajtó nem tudja: marad a natív.
        let f = caps().negotiate(&dsd(22_579_200), false).unwrap();
        assert!(f.native_dsd);

        // DSD mód nélküli meghajtó: csak DoP.
        let mut c = caps();
        c.dsd_type = None;
        assert!(c.negotiate(&dsd(2_822_400), true).unwrap().dop);
        assert!(c.negotiate(&dsd(22_579_200), true).is_err());
    }

    #[test]
    fn channels_are_split_per_buffer() {
        // Két csatorna, 24 bit 32 bites tárolóban: L0 R0 L1 R1.
        let src: Vec<u8> = (0..16).collect();
        let mut l = [0u8; 8];
        let mut r = [0u8; 8];
        deinterleave(&src, 4, false, &mut [&mut l, &mut r]);
        assert_eq!(l, [0, 1, 2, 3, 8, 9, 10, 11]);
        assert_eq!(r, [4, 5, 6, 7, 12, 13, 14, 15]);

        // LSB-elsős DSD: a bájtok bitsorrendje megfordul.
        let mut l = [0u8; 2];
        let mut r = [0u8; 2];
        deinterleave(&[0b1000_0000, 0b0000_0011, 0x69, 0x96], 1, true, &mut [&mut l, &mut r]);
        assert_eq!(l, [0b0000_0001, 0x96]);
        assert_eq!(r, [0b1100_0000, 0x69]);
    }

    #[test]
    fn device_ids_carry_the_prefix() {
        let b = AsioBackend::new("asio:FiiO ASIO Driver", true);
        assert_eq!(b.driver(), "FiiO ASIO Driver");
        assert_eq!(AsioBackend::new("Más meghajtó", false).driver(), "Más meghajtó");
        assert_eq!(SampleType::from_raw(18), Some(SampleType::Int32));
        assert_eq!(SampleType::from_raw(19), None, "lebegőpontos: nem bit-perfect");
    }
}
