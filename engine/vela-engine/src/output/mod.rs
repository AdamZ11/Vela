//! Kimenetek.
//!
//! - [`feeder`]: platformfüggetlen: egy szám → az eszköz bájtformátuma
//! - [`wasapi`]: Windows, WASAPI kizárólagos mód (csak Windowson)
//! - [`memory`]: memóriába író kimenet (tesztekhez, hardver nélkül)
//!
//! A lejátszó ([`crate::player`]) az [`OutputBackend`] / [`OutputStream`] felületen keresztül
//! használja őket, így a lejátszó logikája hardver nélkül is tesztelhető.

use std::fmt;
use std::time::Duration;

use crate::bitperfect::Transport;
use crate::pack::DeviceFormat;
use crate::{Result, SampleKind, StreamInfo};

pub mod fade;
pub mod feeder;
pub mod memory;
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

/// Egy megnyitott (vagy megnyitandó) kimenet formátuma.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpenFormat {
    pub rate: u32,
    pub channels: u16,
    pub format: DeviceFormat,
    pub dop: bool,
}

impl OpenFormat {
    /// Mehet-e ez a szám ezen a kimeneten újranyitás nélkül, bit-perfect módon.
    pub fn accepts(&self, spec: &StreamSpec) -> bool {
        self.rate == spec.rate
            && self.channels == spec.channels
            && self.dop == spec.dop
            && u32::from(self.format.valid_bits) >= spec.bits
    }

    pub fn bytes_per_frame(&self) -> usize {
        usize::from(self.channels) * self.format.bytes_per_sample()
    }

    pub fn transport(&self) -> Transport {
        if self.dop {
            Transport::Dop
        } else {
            Transport::Pcm { rate: self.rate, valid_bits: u32::from(self.format.valid_bits) }
        }
    }

    pub fn frames_for(&self, d: Duration) -> usize {
        (d.as_secs_f64() * f64::from(self.rate)).round() as usize
    }
}

impl fmt::Display for OpenFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = if self.dop { "DoP" } else { "PCM" };
        write!(f, "{kind} {} Hz · {} · {} csatorna", self.rate, self.format.label(), self.channels)
    }
}

/// Egy kimeneti eszköz (pl. a kiválasztott DAC). Több szálról is használható.
pub trait OutputBackend: Send + Sync {
    /// Melyik eszközformátumban játszható le bit-perfect módon ez a szám.
    fn negotiate(&self, spec: &StreamSpec) -> Result<OpenFormat>;

    /// A kimenet megnyitása. A visszaadott folyamot csak a megnyitó szál használja.
    fn open(&self, format: &OpenFormat) -> Result<(Box<dyn OutputStream>, DeviceInfo)>;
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

    /// Egész keretek írása (legfeljebb [`OutputStream::available`]).
    fn write(&mut self, bytes: &[u8]) -> Result<()>;

    fn start(&mut self) -> Result<()>;

    fn stop(&mut self) -> Result<()>;
}
