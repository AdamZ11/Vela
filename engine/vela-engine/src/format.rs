//! Az adatfolyamok leírása.

use std::fmt;

/// A minták fajtája.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleKind {
    /// Egész PCM, `bits` értékes bittel (16, 24, 32 …).
    Pcm { bits: u32 },
    /// 1 bites DSD; a `rate` a bitráta csatornánként (pl. 2 822 400 = DSD64).
    Dsd { rate: u32 },
}

/// A veszteséges kodekek rövid nevei (a Symphonia szerint).
pub const LOSSY_CODECS: [&str; 4] = ["opus", "vorbis", "mp3", "aac"];

/// Egy megnyitott forrás jellemzői.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamInfo {
    /// PCM-nél a mintavétel (Hz); DSD-nél ugyanaz, mint a [`SampleKind::Dsd`] rátája.
    pub sample_rate: u32,
    pub channels: u16,
    pub kind: SampleKind,
    /// Keretek száma (PCM: mintavételek csatornánként, DSD: bitek csatornánként), ha ismert.
    pub total_frames: Option<u64>,
    /// Kodek rövid neve (pl. „flac”, „dsf”).
    pub codec: String,
}

impl StreamInfo {
    /// Időtartam másodpercben, ha ismert.
    pub fn duration_secs(&self) -> Option<f64> {
        self.total_frames
            .map(|f| f as f64 / f64::from(self.sample_rate))
    }

    /// A felületen használt formátumcímke, pl. „FLAC 24/96”, „DSD128”.
    /// Veszteséges kodek (a szerver mobilnetes Opusa): a bitmélység itt nem a forrásé.
    pub fn lossy(&self) -> bool {
        LOSSY_CODECS.contains(&self.codec.as_str())
    }

    pub fn label(&self) -> String {
        match self.kind {
            SampleKind::Pcm { .. } if self.lossy() => {
                let mut c = self.codec.chars();
                let name: String = c.next().map(|f| f.to_ascii_uppercase()).into_iter().chain(c).collect();
                format!("{name} {}", khz_short(self.sample_rate))
            }
            SampleKind::Pcm { bits } => {
                format!("{} {}/{}", self.codec.to_uppercase(), bits, khz_short(self.sample_rate))
            }
            SampleKind::Dsd { rate } => dsd_name(rate),
        }
    }
}

impl fmt::Display for StreamInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} · {} csatorna", self.label(), self.channels)
    }
}

/// 44100 → „44,1”, 96000 → „96” (a formátumcímkében a kHz nem szerepel).
pub fn khz_short(rate: u32) -> String {
    if rate.is_multiple_of(1000) {
        (rate / 1000).to_string()
    } else {
        format!("{:.1}", f64::from(rate) / 1000.0).replace('.', ",")
    }
}

/// DSD bitráta → név (DSD64, DSD128, …). A DSD64 = 64 × 44 100 Hz.
pub fn dsd_name(rate: u32) -> String {
    if rate.is_multiple_of(44_100) {
        format!("DSD{}", rate / 44_100)
    } else if rate.is_multiple_of(48_000) {
        format!("DSD{} (48k)", rate / 48_000)
    } else {
        format!("DSD ({} Hz)", rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        let info = StreamInfo {
            sample_rate: 96_000,
            channels: 2,
            kind: SampleKind::Pcm { bits: 24 },
            total_frames: Some(96_000 * 3),
            codec: "flac".into(),
        };
        assert_eq!(info.label(), "FLAC 24/96");
        assert_eq!(info.duration_secs(), Some(3.0));
        assert_eq!(khz_short(44_100), "44,1");
        assert_eq!(dsd_name(2_822_400), "DSD64");
        assert_eq!(dsd_name(5_644_800), "DSD128");
        assert_eq!(dsd_name(22_579_200), "DSD512");
    }
}
