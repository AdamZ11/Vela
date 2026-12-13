//! Rövid le- és felhalkítás kézi műveleteknél (tekerés, ugrás, szünet, leállítás).
//!
//! Ha a hangot a hullámforma közepén vágjuk el, az kattanásként vagy megakadásként hallatszik.
//! Ezért a kézi átmeneteknél a régi hang néhány ms alatt elhalkul, az új felhangosodik
//! (raised-cosine görbe). A folyamatos lejátszáshoz és a hézagmentes számváltáshoz ez nem nyúl:
//! ott a jel bit-perfect marad. DoP-nál nem használható (a DSD-t nem lehet így halkítani).

use crate::pack::DeviceFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
}

/// Az erősítés a fade `x` (0…1) pontján.
fn gain(x: f64, dir: Direction) -> f64 {
    let x = x.clamp(0.0, 1.0);
    let up = 0.5 - 0.5 * (std::f64::consts::PI * x).cos();
    match dir {
        Direction::Up => up,
        Direction::Down => 1.0 - up,
    }
}

/// A `bytes` kereteire alkalmazza a fade-et: a `k`-adik keret a teljes `total` hosszú fade
/// `first + k`-adik pontja. `Up` után 1-es, `Down` után 0-s erősítés jár.
/// A minták az eszköz formátumában vannak; az eredmény az értékes bitekre kerekítve.
pub fn apply(bytes: &mut [u8], format: &DeviceFormat, channels: usize, first: usize, total: usize, dir: Direction) {
    let w = format.bytes_per_sample();
    let shift = u32::from(format.container_bits - format.valid_bits);
    let frame_bytes = w * channels;
    for (k, frame) in bytes.chunks_exact_mut(frame_bytes).enumerate() {
        let i = first + k;
        if dir == Direction::Up && i >= total {
            break;
        }
        // A keret közepére számolt erősítés, hogy `total` keret után pontosan 0 / 1 legyen.
        let g = if total == 0 { 1.0 } else { gain((i as f64 + 0.5) / total as f64, dir) };
        for s in frame.chunks_exact_mut(w) {
            let v = read(s);
            let scaled = (v as f64 * g).round() as i64;
            let q = ((scaled >> shift) << shift).clamp(min(w), max(w));
            write(s, q);
        }
    }
}

pub(super) fn read(s: &[u8]) -> i64 {
    match s.len() {
        2 => i64::from(i16::from_le_bytes([s[0], s[1]])),
        3 => i64::from(i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8),
        _ => i64::from(i32::from_le_bytes([s[0], s[1], s[2], s[3]])),
    }
}

pub(super) fn write(s: &mut [u8], v: i64) {
    let b = (v as i32).to_le_bytes();
    match s.len() {
        2 => s.copy_from_slice(&b[..2]),
        3 => s.copy_from_slice(&b[..3]),
        _ => s.copy_from_slice(&b),
    }
}

pub(super) fn max(w: usize) -> i64 {
    (1i64 << (8 * w - 1)) - 1
}

pub(super) fn min(w: usize) -> i64 {
    -(1i64 << (8 * w - 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack;

    #[test]
    fn ramps_reach_zero_and_unity_and_keep_valid_bits() {
        let fmt = DeviceFormat::new(32, 24);
        let samples: Vec<i32> = (0..200).map(|i| if i % 2 == 0 { 8_000_000 } else { -8_000_000 }).collect();
        let mut down = Vec::new();
        pack::pack(&samples, 24, fmt, &mut down).unwrap();
        let mut up = down.clone();

        apply(&mut down, &fmt, 2, 0, 100, Direction::Down);
        let d = pack::unpack(&down, 24, fmt);
        assert!(d[0].abs() > 7_990_000, "az elején még szinte teljes");
        assert!(d[198].abs() < 2_000, "a végén szinte csend");
        assert!(d.windows(4).step_by(2).all(|w| w[2].abs() <= w[0].abs()), "monoton halkul");

        apply(&mut up, &fmt, 2, 0, 50, Direction::Up);
        let u = pack::unpack(&up, 24, fmt);
        assert!(u[0].abs() < 8_000);
        assert_eq!(&u[100..], &samples[100..], "a fade után változatlan");
        // az alsó 8 bit (a 24 bites értéken kívül) nulla marad
        assert!(up.as_chunks::<4>().0.iter().all(|s| s[0] == 0));
    }

    #[test]
    fn split_application_matches_whole() {
        let fmt = DeviceFormat::new(24, 24);
        let samples: Vec<i32> = (0..120).map(|i| (i * 70_001) % 8_000_000 - 4_000_000).collect();
        let mut whole = Vec::new();
        pack::pack(&samples, 24, fmt, &mut whole).unwrap();
        let mut parts = whole.clone();
        apply(&mut whole, &fmt, 2, 0, 60, Direction::Up);
        let (a, b) = parts.split_at_mut(20 * 6);
        apply(a, &fmt, 2, 0, 60, Direction::Up);
        apply(b, &fmt, 2, 20, 60, Direction::Up);
        assert_eq!(whole, parts);
    }
}
