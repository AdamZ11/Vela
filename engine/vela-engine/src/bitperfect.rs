//! A jelút bit-perfect állapota (funkcióspecifikáció 4.5).
//!
//! A „Bit-perfect” jelzés csak akkor jár, ha **minden** igaz: kizárólagos / bit-perfect
//! kimenet, nincs EQ, nincs hangerő-kiegyenlítés, nincs szoftveres hangerő (vagy 100%),
//! nincs Automix-átmenet, és a kimeneti formátum megegyezik a fájléval (a natív DSD és a
//! DoP is bit-perfect). Ha nem, a felület megmondja, **miért** nem – ezt adják az okok.

use std::fmt;

use crate::format::SampleKind;

/// Hogyan jut el a jel a DAC-ig.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    /// PCM, a kimenet mintavétele és értékes bitjei.
    Pcm { rate: u32, valid_bits: u32 },
    /// DSD PCM keretekben (DoP).
    Dop,
    /// Natív DSD (ASIO).
    NativeDsd,
    /// DSD átalakítva PCM-mé (pl. Automixhez, EQ-hoz).
    DsdToPcm,
    /// Bluetooth – mindig veszteséges vagy újrakódolt.
    Bluetooth { codec: String },
}

/// A jelút tényei.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathFacts {
    pub source_kind: SampleKind,
    pub source_rate: u32,
    pub transport: Transport,
    /// Kizárólagos mód (WASAPI exclusive, ASIO, Android bit-perfect USB).
    pub exclusive: bool,
    /// Szoftveres hangerő 100%-on vagy kikapcsolva (hardveres hangerő nem számít).
    pub software_volume_unity: bool,
    pub eq_active: bool,
    pub replaygain_active: bool,
    pub automix_transition: bool,
    /// Többcsatornás forrás lekeverve: (forrás, kimenet) csatornaszám.
    pub downmix: Option<(u16, u16)>,
}

/// Miért nem bit-perfect a lejátszás.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    SharedMode,
    Resampled { from: u32, to: u32 },
    BitDepthReduced { from: u32, to: u32 },
    Downmix { from: u16, to: u16 },
    SoftwareVolume,
    Equalizer,
    ReplayGain,
    Automix,
    DsdConvertedToPcm,
    Bluetooth { codec: String },
}

impl fmt::Display for Reason {
    /// A jelút-chipen megjelenő rövid szöveg.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::SharedMode => write!(f, "Megosztott mód"),
            Reason::Resampled { from, to } => write!(f, "Átmintavételezve · {} → {} Hz", from, to),
            Reason::BitDepthReduced { from, to } => write!(f, "Bitmélység csökkentve · {from} → {to} bit"),
            Reason::Downmix { from, to } => write!(f, "Lekeverés · {} → {}", channel_layout(*from), channel_layout(*to)),
            Reason::SoftwareVolume => write!(f, "Szoftveres hangerő"),
            Reason::Equalizer => write!(f, "EQ aktív"),
            Reason::ReplayGain => write!(f, "Hangerő-kiegyenlítés"),
            Reason::Automix => write!(f, "Automix · PCM"),
            Reason::DsdConvertedToPcm => write!(f, "DSD → PCM"),
            Reason::Bluetooth { codec } => write!(f, "Bluetooth · {codec}"),
        }
    }
}

/// A csatornaszám szokásos neve (6 → „5.1”).
fn channel_layout(channels: u16) -> String {
    match channels {
        1 => "mono".into(),
        2 => "2.0".into(),
        6 => "5.1".into(),
        8 => "7.1".into(),
        n => format!("{n} csatorna"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub reasons: Vec<Reason>,
}

impl Verdict {
    pub fn is_bit_perfect(&self) -> bool {
        self.reasons.is_empty()
    }

    /// A chip szövege: „Bit-perfect”, vagy az okok „ · ”-tal elválasztva.
    pub fn chip_text(&self) -> String {
        if self.is_bit_perfect() {
            "Bit-perfect".into()
        } else {
            self.reasons.iter().map(ToString::to_string).collect::<Vec<_>>().join(" · ")
        }
    }
}

pub fn evaluate(facts: &PathFacts) -> Verdict {
    let mut reasons = Vec::new();

    if let Transport::Bluetooth { codec } = &facts.transport {
        reasons.push(Reason::Bluetooth { codec: codec.clone() });
    } else if !facts.exclusive {
        reasons.push(Reason::SharedMode);
    }

    match (&facts.source_kind, &facts.transport) {
        (SampleKind::Pcm { bits }, Transport::Pcm { rate, valid_bits }) => {
            if *rate != facts.source_rate {
                reasons.push(Reason::Resampled { from: facts.source_rate, to: *rate });
            }
            if let Some((from, to)) = facts.downmix {
                reasons.push(Reason::Downmix { from, to });
            } else if valid_bits < bits {
                reasons.push(Reason::BitDepthReduced { from: *bits, to: *valid_bits });
            }
        }
        (SampleKind::Dsd { .. }, Transport::Dop | Transport::NativeDsd) => {}
        (SampleKind::Dsd { .. }, _) => {
            if !facts.automix_transition {
                reasons.push(Reason::DsdConvertedToPcm);
            }
        }
        (SampleKind::Pcm { .. }, _) => {}
    }

    if !facts.software_volume_unity {
        reasons.push(Reason::SoftwareVolume);
    }
    if facts.eq_active {
        reasons.push(Reason::Equalizer);
    }
    if facts.replaygain_active {
        reasons.push(Reason::ReplayGain);
    }
    if facts.automix_transition {
        reasons.push(Reason::Automix);
    }
    Verdict { reasons }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean_pcm() -> PathFacts {
        PathFacts {
            source_kind: SampleKind::Pcm { bits: 24 },
            source_rate: 96_000,
            transport: Transport::Pcm { rate: 96_000, valid_bits: 24 },
            exclusive: true,
            software_volume_unity: true,
            eq_active: false,
            replaygain_active: false,
            automix_transition: false,
            downmix: None,
        }
    }

    #[test]
    fn clean_exclusive_pcm_is_bit_perfect() {
        let v = evaluate(&clean_pcm());
        assert!(v.is_bit_perfect());
        assert_eq!(v.chip_text(), "Bit-perfect");
    }

    #[test]
    fn larger_container_is_still_bit_perfect() {
        let mut f = clean_pcm();
        f.source_kind = SampleKind::Pcm { bits: 16 };
        f.transport = Transport::Pcm { rate: 96_000, valid_bits: 24 };
        assert!(evaluate(&f).is_bit_perfect());
    }

    #[test]
    fn each_condition_breaks_it_with_a_reason() {
        let mut f = clean_pcm();
        f.exclusive = false;
        f.eq_active = true;
        f.replaygain_active = true;
        f.software_volume_unity = false;
        f.transport = Transport::Pcm { rate: 48_000, valid_bits: 16 };
        let v = evaluate(&f);
        assert_eq!(
            v.reasons,
            vec![
                Reason::SharedMode,
                Reason::Resampled { from: 96_000, to: 48_000 },
                Reason::BitDepthReduced { from: 24, to: 16 },
                Reason::SoftwareVolume,
                Reason::Equalizer,
                Reason::ReplayGain,
            ]
        );
        assert!(v.chip_text().starts_with("Megosztott mód · Átmintavételezve"));
    }

    #[test]
    fn dsd_paths() {
        let mut f = clean_pcm();
        f.source_kind = SampleKind::Dsd { rate: 5_644_800 };
        f.source_rate = 5_644_800;
        f.transport = Transport::Dop;
        assert!(evaluate(&f).is_bit_perfect());
        f.transport = Transport::NativeDsd;
        assert!(evaluate(&f).is_bit_perfect());

        f.transport = Transport::DsdToPcm;
        assert_eq!(evaluate(&f).chip_text(), "DSD → PCM");
        f.automix_transition = true;
        assert_eq!(evaluate(&f).chip_text(), "Automix · PCM");
    }

    #[test]
    fn bluetooth_is_never_bit_perfect() {
        let mut f = clean_pcm();
        f.transport = Transport::Bluetooth { codec: "LDAC 990 kbps".into() };
        assert_eq!(evaluate(&f).chip_text(), "Bluetooth · LDAC 990 kbps");
    }
}
