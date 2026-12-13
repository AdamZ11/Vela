//! Kimenetek.
//!
//! - [`feeder`]: platformfüggetlen: forrás → (DoP) → az eszköz bájtformátuma
//! - [`wasapi`]: Windows, WASAPI kizárólagos mód (csak Windowson)

pub mod feeder;
#[cfg(windows)]
pub mod wasapi;

/// Egy kimeneti eszköz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Lejátszás közbeni állapot a felületnek.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// Az eszköznek már átadott és lejátszott idő (másodperc).
    pub played_secs: f64,
}

/// A lejátszás összefoglalója.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackReport {
    pub device: DeviceInfo,
    pub rate: u32,
    pub format: crate::pack::DeviceFormat,
    pub transport: crate::bitperfect::Transport,
    pub verdict: crate::bitperfect::Verdict,
    /// Lejátszott forráskeretek (a kimeneti mintavételen).
    pub frames: u64,
    /// Megszakította-e a hívó.
    pub stopped: bool,
}
