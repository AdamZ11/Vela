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
