//! Hány keret menjen egy-egy izokron csomagban.
//!
//! Az USB keretideje teljes sebességnél 1 ms, nagy sebességnél 125 µs (mikrokeret). A
//! mintavétel ritkán osztható vele (44 100 / 1000 = 44,1), ezért a csomagok mérete váltakozik
//! (44, 44, … 45), és összességében pontosan a mintavételt adja. Aszinkron DAC-nál a DAC
//! saját órája diktál: a visszajelző végponton megmondja, keretenként hány mintát kér, és a
//! csomagok ehhez igazodnak (különben idővel alul- vagy túlcsordulna a DAC puffere).

/// Az USB-busz sebessége.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    Full,
    High,
}

impl Speed {
    /// Buszkeretek másodpercenként (1 ms vagy 125 µs).
    pub fn frames_per_second(self) -> u64 {
        match self {
            Speed::Full => 1000,
            Speed::High => 8000,
        }
    }
}

/// A csomagméretek számolója. A tört részt 16 bites fixpontosan viszi tovább.
#[derive(Debug, Clone)]
pub struct Pacer {
    speed: Speed,
    /// Ennyi buszkeret egy csomag (nagy sebességnél 2^(bInterval-1)).
    period: u32,
    /// Névleges keret/csomag, 16.16 fixpontosan.
    nominal: u64,
    /// A DAC visszajelzése szerinti keret/csomag, 16.16; amíg nincs, a névleges megy.
    current: Option<u64>,
    acc: u64,
    /// A névleges ütem pontosan: `rate × period` osztva a buszkeretekkel (maradékkal).
    exact: (u64, u64),
    max_frames: usize,
}

impl Pacer {
    /// `interval`: az adatvégpont `bInterval` értéke; `max_packet`: a végpont csomagmérete
    /// bájtban; `frame_bytes`: egy keret (minden csatorna egy mintája) bájtban.
    pub fn new(rate: u32, speed: Speed, interval: u8, max_packet: usize, frame_bytes: usize) -> Self {
        let period = match speed {
            Speed::Full => 1,
            Speed::High => 1u32 << interval.clamp(1, 4).saturating_sub(1),
        };
        let nominal = (u64::from(rate) << 16) * u64::from(period) / speed.frames_per_second();
        let exact = (u64::from(rate) * u64::from(period), speed.frames_per_second());
        Self { speed, period, nominal, current: None, acc: 0, exact, max_frames: max_packet / frame_bytes.max(1) }
    }

    /// Csomagok másodpercenként.
    pub fn packets_per_second(&self) -> u64 {
        self.speed.frames_per_second() / u64::from(self.period)
    }

    /// Belefér-e a mintavétel a végpont csomagméretébe (egy keret ráhagyással).
    pub fn fits(&self) -> bool {
        (self.nominal >> 16) < self.max_frames as u64
    }

    /// A következő csomag keretszáma.
    pub fn next_packet(&mut self) -> usize {
        let n = match self.current {
            Some(q) => {
                self.acc += q;
                let n = self.acc >> 16;
                self.acc &= 0xFFFF;
                n
            }
            None => {
                let (num, den) = self.exact;
                self.acc += num;
                let n = self.acc / den;
                self.acc %= den;
                n
            }
        };
        (n as usize).min(self.max_frames)
    }

    /// A visszajelző végpont értéke (3 vagy 4 bájt). A szabvány szerint teljes sebességnél
    /// 10.14, nagy sebességnél 16.16 fixpontos keret/buszkeret; sok DAC mégis a másikat küldi,
    /// ezért ha az érték nagyon messze van a névlegestől, eltolva is megpróbálja (mint a Linux
    /// meghajtója). Csak a névlegestől legfeljebb 1%-ra eső értéket fogad el: egy DAC órája
    /// ezreléknyit tér el, a nagyobb eltérés elavult érték (pl. mintavétel-váltás után még a
    /// régi ütem). Igaz, ha elfogadta.
    pub fn feedback(&mut self, raw: &[u8]) -> bool {
        let v = match raw.len() {
            3 => u64::from(u32::from_le_bytes([raw[0], raw[1], raw[2], 0])),
            n if n >= 4 => u64::from(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])),
            _ => return false,
        };
        if v == 0 {
            return false;
        }
        let per_frame = self.nominal / u64::from(self.period);
        let standard = if self.speed == Speed::Full && raw.len() == 3 { v << 2 } else { v };
        let close = |x: u64| x * 100 >= per_frame * 99 && x * 100 <= per_frame * 101;
        let value = std::iter::once(standard)
            .chain((1..=4).flat_map(|s| [v << s, v >> s]))
            .find(|&x| close(x));
        match value {
            Some(x) => {
                if self.current.is_none() {
                    self.acc = 0;
                }
                self.current = Some(x * u64::from(self.period));
                true
            }
            None => false,
        }
    }

    /// A DAC órájának aránya a névlegeshez (a visszajelzés szerint); `None`, amíg nincs.
    pub fn clock_ratio(&self) -> Option<f64> {
        let q = self.current? as f64 / 65536.0;
        Some(q * self.exact.1 as f64 / self.exact.0 as f64)
    }

    /// A most használt keret/csomag (teszthez, naplóhoz).
    pub fn frames_per_packet(&self) -> f64 {
        match self.current {
            Some(q) => q as f64 / 65536.0,
            None => self.exact.0 as f64 / self.exact.1 as f64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(p: &mut Pacer, packets: usize) -> usize {
        (0..packets).map(|_| p.next_packet()).sum()
    }

    #[test]
    fn full_speed_44k1_alternates_and_sums_exactly() {
        let mut p = Pacer::new(44_100, Speed::Full, 1, 1024, 8);
        assert_eq!(p.packets_per_second(), 1000);
        let sizes: Vec<usize> = (0..10).map(|_| p.next_packet()).collect();
        assert!(sizes.iter().all(|&n| n == 44 || n == 45), "{sizes:?}");
        let mut p = Pacer::new(44_100, Speed::Full, 1, 1024, 8);
        assert_eq!(total(&mut p, 1000), 44_100, "egy másodperc pontosan");
    }

    #[test]
    fn high_speed_uses_microframes_and_interval() {
        let mut p = Pacer::new(384_000, Speed::High, 1, 1024, 8);
        assert_eq!(p.packets_per_second(), 8000);
        assert_eq!(total(&mut p, 8000), 384_000);
        let mut p = Pacer::new(96_000, Speed::High, 3, 1024, 8); // 4 mikrokeretenként
        assert_eq!(p.packets_per_second(), 2000);
        assert_eq!(p.next_packet(), 48);
        assert!(p.fits());
        assert!(!Pacer::new(768_000, Speed::Full, 1, 1024, 8).fits(), "768 kHz nem fér teljes sebességen");
    }

    #[test]
    fn follows_dac_feedback() {
        // A DAC órája kicsit gyorsabb: 44,11 keret/ms (10.14 teljes sebességnél, 3 bájt).
        let mut p = Pacer::new(44_100, Speed::Full, 1, 1024, 8);
        let v = (44.11 * 16384.0) as u32;
        assert!(p.feedback(&v.to_le_bytes()[..3]));
        assert!((p.frames_per_packet() - 44.11).abs() < 0.001);
        assert!((4410..=4411).contains(&total(&mut p, 100)));

        // Nagy sebesség, 16.16, mikrokeretenként 48,0 → 4 mikrokeretes csomag 192.
        let mut p = Pacer::new(192_000, Speed::High, 3, 1024, 8);
        assert!(p.feedback(&((24u32 << 16).to_le_bytes())));
        assert!((p.frames_per_packet() - 96.0).abs() < 0.001);
    }

    #[test]
    fn tolerates_misformatted_feedback_and_rejects_nonsense() {
        // Teljes sebességen 16.16-ot küld 3 helyett 4 bájton: elfogadja.
        let mut p = Pacer::new(48_000, Speed::Full, 1, 1024, 8);
        assert!(p.feedback(&((48u32 << 16).to_le_bytes())));
        assert!((p.frames_per_packet() - 48.0).abs() < 0.001);
        // Nagy sebességen 10.14-et küld: eltolva megtalálja.
        let mut p = Pacer::new(48_000, Speed::High, 1, 1024, 8);
        assert!(p.feedback(&((6u32 << 14).to_le_bytes())));
        assert!((p.frames_per_packet() - 6.0).abs() < 0.001);
        // Mintavétel-váltás után még a régi ütem (44,1 kHz 48 kHz helyett): marad a névleges.
        let mut p = Pacer::new(48_000, Speed::High, 1, 1024, 8);
        assert!(!p.feedback(&(((5.5125 * 65536.0) as u32).to_le_bytes())));
        assert!((p.frames_per_packet() - 6.0).abs() < 0.001);
        // Képtelen érték: marad a névleges.
        let mut p = Pacer::new(48_000, Speed::Full, 1, 1024, 8);
        assert!(!p.feedback(&[0xFF, 0xFF, 0xFF, 0x7F]));
        assert!(!p.feedback(&[0, 0, 0]));
        assert!(!p.feedback(&[1]));
        assert!((p.frames_per_packet() - 48.0).abs() < 0.001);
    }
}
