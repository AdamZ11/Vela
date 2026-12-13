//! Minták csomagolása a kimeneti eszköz bájtformátumába, **veszteség nélkül**.
//!
//! A forrás mintái jobbra igazított egészek (`bits` értékes bit). A kimeneti tároló lehet
//! 16, 24 vagy 32 bites; ha nagyobb a forrásnál, a minta a tároló felső bitjeire kerül, az
//! alsók nullák (így szabványos a WASAPI-nak és a DAC-nak). Ez nem változtat a hangon: a
//! DAC pontosan ugyanazt az értéket kapja. Kisebb tárolóba csomagolni **nem** engedünk,
//! mert az bitvesztés lenne.

use crate::{Error, Result};

/// A kimeneti eszköz mintaformátuma (egész PCM, kis-endian).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceFormat {
    /// Bitek mintánként a pufferben (16, 24 vagy 32).
    pub container_bits: u16,
    /// Ebből értékes bit (≤ container_bits).
    pub valid_bits: u16,
}

impl DeviceFormat {
    pub const fn new(container_bits: u16, valid_bits: u16) -> Self {
        Self { container_bits, valid_bits }
    }

    pub const fn bytes_per_sample(self) -> usize {
        self.container_bits as usize / 8
    }

    /// A felületen: „24 bit”, „24/32 bit”.
    pub fn label(self) -> String {
        if self.container_bits == self.valid_bits {
            format!("{} bit", self.valid_bits)
        } else {
            format!("{} bit ({} bites tárolóban)", self.valid_bits, self.container_bits)
        }
    }
}

/// Az eszközformátumok, amelyekben a `source_bits` bites forrás bit-perfect módon
/// lejátszható, a javasolt első.
///
/// A 24 bit 32 bites tárolóban az első: ebbe minden 24 bites vagy kisebb forrás belefér, így
/// egy 16 és egy 24 bites szám ugyanazon a megnyitott kimeneten, hézag nélkül követheti
/// egymást (a DAC-ot nem kell újranyitni). A kisebb tárolók csak tartalékok a régebbi
/// eszközöknek.
pub fn candidates(source_bits: u32) -> Vec<DeviceFormat> {
    const ALL: [DeviceFormat; 4] = [
        DeviceFormat::new(32, 24),
        DeviceFormat::new(32, 32),
        DeviceFormat::new(24, 24),
        DeviceFormat::new(16, 16),
    ];
    ALL.into_iter().filter(|f| u32::from(f.valid_bits) >= source_bits).collect()
}

/// `samples` (jobbra igazított, `source_bits` bites) → `out` bájtjai `fmt` formátumban.
/// Az `out` végéhez fűz.
pub fn pack(samples: &[i32], source_bits: u32, fmt: DeviceFormat, out: &mut Vec<u8>) -> Result<()> {
    if source_bits == 0 || source_bits > 32 {
        return Err(Error::Unsupported(format!("{source_bits} bites forrás")));
    }
    if u32::from(fmt.valid_bits) < source_bits || fmt.valid_bits > fmt.container_bits {
        return Err(Error::FormatNotSupported(format!(
            "{source_bits} bites forrás nem fér el veszteség nélkül {} formátumban",
            fmt.label()
        )));
    }
    let shift = u32::from(fmt.container_bits) - source_bits;
    let width = fmt.bytes_per_sample();
    out.reserve(samples.len() * width);
    match width {
        2 => {
            for &s in samples {
                out.extend_from_slice(&((s << shift) as i16).to_le_bytes());
            }
        }
        3 => {
            for &s in samples {
                out.extend_from_slice(&(s << shift).to_le_bytes()[..3]);
            }
        }
        4 => {
            for &s in samples {
                out.extend_from_slice(&(s << shift).to_le_bytes());
            }
        }
        _ => return Err(Error::Unsupported(format!("{} bites tároló", fmt.container_bits))),
    }
    Ok(())
}

/// Bitmélység csökkentése `from` bitről `to` bitre, háromszög-eloszlású (TPDF) ditherrel.
/// **Veszteséges**: csak megosztott módú kimenethez (pl. Android 10–11 keverője csak 16 bitet
/// fogad), ahol a lejátszás úgysem bit-perfect. `state`: a véletlenszám-generátor állapota.
pub fn reduce(samples: &mut [i32], from: u32, to: u32, state: &mut u32) {
    if from <= to {
        return;
    }
    let shift = from - to;
    let max = (1i64 << (to - 1)) - 1;
    let lsb = 1i64 << shift;
    let mut rnd = || {
        // xorshift32
        *state ^= *state << 13;
        *state ^= *state >> 17;
        *state ^= *state << 5;
        i64::from(*state) % lsb
    };
    for s in samples {
        let d = rnd() - rnd();
        let v = (i64::from(*s) + d + lsb / 2) >> shift;
        *s = v.clamp(-max - 1, max) as i32;
    }
}

/// Többcsatornás minták lekeverése `out` csatornára (a gyakorlatban sztereóra), az ITU-R
/// BS.775 szerinti együtthatókkal: a középső és a hátsó/oldalsó csatornák −3 dB-lel kerülnek a
/// bal és jobb oldalra, az LFE kimarad. A szokásos csatornasorrendet feltételezi (WAV/FLAC:
/// FL FR FC LFE BL BR SL SR). Hogy ne torzuljon, a kimenet a legrosszabb esethez van
/// normálva (≈ −7,7 dB 5.1-nél). `from_bits` bites mintákból `to_bits` biteset ad, TPDF
/// ditherrel. **Veszteséges**: a jelútban „Lekeverés” jelzi.
pub fn downmix(samples: &mut Vec<i32>, channels: usize, out: usize, from_bits: u32, to_bits: u32, state: &mut u32) {
    if channels <= out || channels == 0 || out == 0 {
        return;
    }
    const H: f64 = std::f64::consts::FRAC_1_SQRT_2;
    // (bal, jobb) együttható csatornánként.
    let coef: Vec<(f64, f64)> = (0..channels)
        .map(|c| match (channels, c) {
            (_, 0) => (1.0, 0.0),
            (_, 1) => (0.0, 1.0),
            // 3: FL FR FC
            (3, 2) => (H, H),
            // 4: FL FR BL BR (kvadro)
            (4, 2) => (H, 0.0),
            (4, 3) => (0.0, H),
            // 5: FL FR FC BL BR
            (5, 2) => (H, H),
            (5, 3) => (H, 0.0),
            (5, 4) => (0.0, H),
            // 6 (5.1) és több: FL FR FC LFE BL BR [SL SR]
            (_, 2) => (H, H),
            (_, 3) => (0.0, 0.0),
            (_, c) if c % 2 == 0 => (H, 0.0),
            _ => (0.0, H),
        })
        .collect();
    let norm = coef.iter().map(|c| c.0).sum::<f64>().max(coef.iter().map(|c| c.1).sum::<f64>()).max(1.0);
    let scale = 2f64.powi(to_bits as i32 - from_bits as i32) / norm;
    let max = f64::from(((1i64 << (to_bits - 1)) - 1) as i32);
    let mut rnd = || {
        *state ^= *state << 13;
        *state ^= *state >> 17;
        *state ^= *state << 5;
        f64::from(*state) / f64::from(u32::MAX) - 0.5
    };
    let frames = samples.len() / channels;
    let mut w = 0;
    for f in 0..frames {
        let frame = &samples[f * channels..(f + 1) * channels];
        let (mut l, mut r) = (0.0, 0.0);
        for (s, (cl, cr)) in frame.iter().zip(&coef) {
            l += f64::from(*s) * cl;
            r += f64::from(*s) * cr;
        }
        let mixed = [l, r];
        for &m in mixed.iter().take(out) {
            let v = (m * scale + rnd() + rnd()).round().clamp(-max - 1.0, max);
            samples[w] = v as i32;
            w += 1;
        }
        // 2-nél több kimeneti csatornánál (nem fordul elő) a többi csend.
        for _ in 2..out {
            samples[w] = 0;
            w += 1;
        }
    }
    samples.truncate(w);
}

/// A [`pack`] fordítottja (tesztekhez és ellenőrzéshez).
pub fn unpack(bytes: &[u8], source_bits: u32, fmt: DeviceFormat) -> Vec<i32> {
    let width = fmt.bytes_per_sample();
    let shift = u32::from(fmt.container_bits) - source_bits;
    bytes
        .chunks_exact(width)
        .map(|b| {
            let v = match width {
                2 => i32::from(i16::from_le_bytes([b[0], b[1]])),
                3 => (i32::from_le_bytes([0, b[0], b[1], b[2]])) >> 8,
                _ => i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            };
            v >> shift
        })
        .collect()
}

#[cfg(test)]
mod tests {

    #[test]
    fn lekeveres_51_rol_sztereora() {
        // Egy 5.1-es keret: csak a bal első szól, teljes 16 bites kitéréssel → bal oldalon
        // normálva (1 / 2,414), a jobb néma (±1 LSB dither).
        let mut s = vec![20000, 0, 0, 30000, 0, 0];
        let mut st = 1;
        downmix(&mut s, 6, 2, 16, 16, &mut st);
        assert_eq!(s.len(), 2);
        assert!((s[0] - 8284).abs() <= 1, "{s:?}");
        assert!(s[1].abs() <= 1, "az LFE kimarad: {s:?}");
        // A középső mindkét oldalra −3 dB-lel; 16 → 24 bit.
        let mut s = vec![0, 0, 10000, 0, 0, 0, 0, 0, 10000, 0, 0, 0];
        downmix(&mut s, 6, 2, 16, 24, &mut st);
        assert_eq!(s.len(), 4);
        let want = (10000.0 * 256.0 * std::f64::consts::FRAC_1_SQRT_2 / (1.0 + 2.0 * std::f64::consts::FRAC_1_SQRT_2)).round() as i32;
        assert!(s.iter().all(|v| (v - want).abs() <= 1), "{s:?} != {want}");
        // Teljes kitérés minden csatornán sem csordul túl.
        let mut s = vec![32767; 6];
        downmix(&mut s, 6, 2, 16, 16, &mut st);
        assert!(s.iter().all(|v| *v <= 32767 && *v > 32000), "{s:?}");
    }

    #[test]
    fn reduce_ditherrel_csokkent_es_nem_csordul_tul() {
        let mut state = 1;
        let mut v = vec![0i32; 4000];
        reduce(&mut v, 24, 16, &mut state);
        assert!(v.iter().all(|s| s.abs() <= 1), "a csend csend marad (±1 LSB dither)");
        let mut v = vec![(1 << 23) - 1, -(1 << 23)];
        reduce(&mut v, 24, 16, &mut state);
        assert_eq!(v, [32767, -32768]);
        // Átlagban a pontos érték (a dither nem torzít): 1000,5 LSB.
        let mut v = vec![1000 * 256 + 128; 20000];
        reduce(&mut v, 24, 16, &mut state);
        let mean = v.iter().map(|&s| f64::from(s)).sum::<f64>() / v.len() as f64;
        assert!((mean - 1000.5).abs() < 0.05, "{mean}");
    }
    use super::*;

    fn extremes(bits: u32) -> Vec<i32> {
        let max = (1i64 << (bits - 1)) - 1;
        let min = -(1i64 << (bits - 1));
        vec![0, 1, -1, max as i32, min as i32, (max / 3) as i32, (min / 7) as i32]
    }

    #[test]
    fn roundtrip_every_allowed_combination() {
        for bits in [16, 20, 24, 32] {
            for fmt in candidates(bits) {
                let input = extremes(bits);
                let mut bytes = Vec::new();
                pack(&input, bits, fmt, &mut bytes).unwrap();
                assert_eq!(bytes.len(), input.len() * fmt.bytes_per_sample());
                assert_eq!(unpack(&bytes, bits, fmt), input, "{bits} bit → {fmt:?}");
            }
        }
    }

    #[test]
    fn left_justified_in_larger_container() {
        let mut out = Vec::new();
        pack(&[0x12_3456], 24, DeviceFormat::new(32, 24), &mut out).unwrap();
        assert_eq!(out, [0x00, 0x56, 0x34, 0x12]);
        out.clear();
        pack(&[0x1234], 16, DeviceFormat::new(24, 24), &mut out).unwrap();
        assert_eq!(out, [0x00, 0x34, 0x12]);
        out.clear();
        pack(&[-1], 16, DeviceFormat::new(32, 32), &mut out).unwrap();
        assert_eq!(out, [0x00, 0x00, 0xFF, 0xFF]);
    }

    #[test]
    fn exact_24_bit_packed() {
        let mut out = Vec::new();
        pack(&[-2, 0x7F_FFFF], 24, DeviceFormat::new(24, 24), &mut out).unwrap();
        assert_eq!(out, [0xFE, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F]);
    }

    #[test]
    fn lossy_targets_are_refused() {
        let mut out = Vec::new();
        assert!(pack(&[0], 24, DeviceFormat::new(16, 16), &mut out).is_err());
        assert!(pack(&[0], 32, DeviceFormat::new(32, 24), &mut out).is_err());
        assert!(out.is_empty());
        assert_eq!(candidates(24), vec![DeviceFormat::new(32, 24), DeviceFormat::new(32, 32), DeviceFormat::new(24, 24)]);
        assert_eq!(candidates(16)[0], DeviceFormat::new(32, 24));
        assert_eq!(candidates(32), vec![DeviceFormat::new(32, 32)]);
    }
}
