//! Automix-átmenet: két szám keverése az eszköz bájtformátumában, csak az átmenet idejére.
//!
//! A kimenő és a bejövő szám ugyanazon a megnyitott PCM-kimeneten szól (azonos mintavétel és
//! csatornaszám), ezért nincs átmintavételezés. A keverés az értékes bitekre kerekít. Az átmenet
//! előtt és után a lejátszó a számokat érintetlenül adja tovább, ott a jel bit-perfect marad.

use std::f64::consts::{FRAC_PI_2, PI};

use super::fade::{max, min, read, write};
use crate::pack::DeviceFormat;

/// Az átmenet görbéje.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Curve {
    /// Állandó teljesítményű (szinusz–koszinusz): két különböző szám összege középen sem
    /// halkul el.
    #[default]
    EqualPower,
    /// Lineáris: középen kissé halkabb, a kimenő gyorsabban tűnik el.
    Linear,
    /// Lágy (emelt koszinusz): az elején és a végén lassan változik, középen gyorsan.
    Smooth,
}

impl Curve {
    /// A kimenő és a bejövő szám erősítése az átmenet `t` (0…1) pontján.
    pub fn gains(self, t: f64) -> (f64, f64) {
        let t = t.clamp(0.0, 1.0);
        match self {
            Curve::EqualPower => {
                let a = t * FRAC_PI_2;
                (a.cos(), a.sin())
            }
            Curve::Linear => (1.0 - t, t),
            Curve::Smooth => {
                let up = 0.5 - 0.5 * (PI * t).cos();
                (1.0 - up, up)
            }
        }
    }
}

/// Az `outgoing` kereteit az `incoming` kereteihez keveri, helyben: az eredmény az `incoming`.
/// A `k`-adik keret a `total` hosszú átmenet `first + k`-adik pontja. A két puffer azonos
/// formátumú és hosszú (a kimenő szám vége után csend).
pub fn mix(incoming: &mut [u8], outgoing: &[u8], format: &DeviceFormat, channels: usize, first: u64, total: u64, curve: Curve) {
    debug_assert_eq!(incoming.len(), outgoing.len());
    let w = format.bytes_per_sample();
    let step = f64::from(1u32 << (format.container_bits - format.valid_bits));
    let (lo, hi) = ((min(w) as f64 / step).ceil(), (max(w) as f64 / step).floor());
    let frame = w * channels;
    for (k, (fi, fo)) in incoming.chunks_exact_mut(frame).zip(outgoing.chunks_exact(frame)).enumerate() {
        // A keret közepére számolt erősítés: `total` keret után pontosan a bejövő marad.
        let t = if total == 0 { 1.0 } else { (first as f64 + k as f64 + 0.5) / total as f64 };
        let (go, gi) = curve.gains(t);
        for (si, so) in fi.chunks_exact_mut(w).zip(fo.chunks_exact(w)) {
            let v = read(si) as f64 * gi + read(so) as f64 * go;
            let q = (v / step).round().clamp(lo, hi) * step;
            write(si, q as i64);
        }
    }
}

/// Az eszköz formátumú bájtok mintái (`f64`-ben pontosan, a tároló szerinti egészként).
pub fn to_samples(bytes: &[u8], format: &DeviceFormat, out: &mut Vec<f64>) {
    let w = format.bytes_per_sample();
    out.extend(bytes.chunks_exact(w).map(|s| read(s) as f64));
}

/// Minták vissza az eszköz formátumába, az értékes bitekre kerekítve (egész értékű minta
/// pontosan, változatlanul kerül vissza).
pub fn from_samples(samples: &[f64], format: &DeviceFormat, out: &mut Vec<u8>) {
    let w = format.bytes_per_sample();
    let step = f64::from(1u32 << (format.container_bits - format.valid_bits));
    let (lo, hi) = ((min(w) as f64 / step).ceil(), (max(w) as f64 / step).floor());
    let start = out.len();
    out.resize(start + samples.len() * w, 0);
    for (v, s) in samples.iter().zip(out[start..].chunks_exact_mut(w)) {
        write(s, ((v / step).round().clamp(lo, hi) * step) as i64);
    }
}

/// Mint a [`mix`], mintákon: az `incoming` helyben az eredmény.
pub fn mix_samples(incoming: &mut [f64], outgoing: &[f64], channels: usize, first: u64, total: u64, curve: Curve) {
    for (k, (fi, fo)) in incoming.chunks_exact_mut(channels).zip(outgoing.chunks_exact(channels)).enumerate() {
        let t = if total == 0 { 1.0 } else { (first as f64 + k as f64 + 0.5) / total as f64 };
        let (go, gi) = curve.gains(t);
        for (i, o) in fi.iter_mut().zip(fo) {
            *i = *i * gi + o * go;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack;

    #[test]
    fn curves_start_with_outgoing_and_end_with_incoming() {
        for c in [Curve::EqualPower, Curve::Linear, Curve::Smooth] {
            assert_eq!(c.gains(0.0), (1.0, 0.0), "{c:?}");
            let (o, i) = c.gains(1.0);
            assert!(o.abs() < 1e-12 && (i - 1.0).abs() < 1e-12, "{c:?}");
        }
        // Az állandó teljesítményű görbénél középen is 1 az összteljesítmény.
        let (o, i) = Curve::EqualPower.gains(0.5);
        assert!((o * o + i * i - 1.0).abs() < 1e-12);
        assert_eq!(Curve::Linear.gains(0.25), (0.75, 0.25));
    }

    #[test]
    fn mix_moves_from_outgoing_to_incoming_on_valid_bits() {
        let f = DeviceFormat::new(32, 24);
        let frames = 1000;
        let a: Vec<i32> = vec![1_000_000; frames * 2];
        let b: Vec<i32> = vec![-2_000_000; frames * 2];
        let (mut inc, mut out) = (Vec::new(), Vec::new());
        pack::pack(&b, 24, f, &mut inc).unwrap();
        pack::pack(&a, 24, f, &mut out).unwrap();
        mix(&mut inc, &out, &f, 2, 0, frames as u64, Curve::Linear);
        let got = pack::unpack(&inc, 24, f);
        // Az elején szinte csak a kimenő, a végén szinte csak a bejövő szól.
        assert!((got[0] - 1_000_000).abs() < 4_000);
        assert!((got[got.len() - 1] + 2_000_000).abs() < 4_000);
        // Folyamatosan csökken (a kimenő pozitív, a bejövő negatív).
        assert!(got.chunks(2).zip(got.chunks(2).skip(1)).all(|(x, y)| y[0] <= x[0]));
        // A 32 bites tároló alsó 8 bitje nulla marad.
        assert!(inc.chunks(4).all(|s| s[0] == 0));
    }

    #[test]
    fn samples_round_trip_exactly() {
        for f in [DeviceFormat::new(16, 16), DeviceFormat::new(24, 24), DeviceFormat::new(32, 24), DeviceFormat::new(32, 32)] {
            let bits = u32::from(f.valid_bits);
            let src: Vec<i32> = (0..200).map(|i| ((i * 7919) % (1 << 15)) - (1 << 14)).map(|v| v << (bits - 16)).collect();
            let mut bytes = Vec::new();
            pack::pack(&src, bits, f, &mut bytes).unwrap();
            let mut samples = Vec::new();
            to_samples(&bytes, &f, &mut samples);
            let mut back = Vec::new();
            from_samples(&samples, &f, &mut back);
            assert_eq!(back, bytes, "{f:?}");
        }
    }

    #[test]
    fn mix_can_be_split_into_blocks_and_clamps() {
        let f = DeviceFormat::new(16, 16);
        let frames = 64;
        let a: Vec<i32> = vec![i32::from(i16::MAX); frames];
        let b: Vec<i32> = vec![i32::from(i16::MAX); frames];
        let (mut whole, mut out) = (Vec::new(), Vec::new());
        pack::pack(&b, 16, f, &mut whole).unwrap();
        pack::pack(&a, 16, f, &mut out).unwrap();
        let mut split = whole.clone();
        mix(&mut whole, &out, &f, 1, 0, frames as u64, Curve::EqualPower);
        let half = frames;
        let (s1, s2) = split.split_at_mut(half);
        mix(s1, &out[..half], &f, 1, 0, frames as u64, Curve::EqualPower);
        mix(s2, &out[half..], &f, 1, frames as u64 / 2, frames as u64, Curve::EqualPower);
        assert_eq!(whole, split);
        // Két teljes kivezérlésű jel összege sem csordul túl.
        assert!(pack::unpack(&whole, 16, f).iter().all(|&v| v <= i32::from(i16::MAX)));
    }
}
