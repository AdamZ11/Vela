//! Tempóváltás hangmagasság-változás nélkül (WSOLA), az Automix tempóillesztéséhez.
//!
//! A bemenetből 40 ms-os, Hann-ablakos szeleteket vesz, és fél szeletenként (20 ms) átlapolva
//! rakja össze. A szeletek a kívánt sebesség szerinti helyről indulnak, de ±10 ms-on belül oda
//! igazodnak, ahol a hullámforma a legjobban illeszkedik az előzőhöz: így nincs kattogás, és
//! a hangmagasság nem változik. Csak kis tempóváltásra való (néhány százalék).
//!
//! **Pontos csatlakozás:** a Hann-ablakok összege 1, ezért ha a sebesség 1, a kimenet maga a
//! bemenet. Az indításkor a nyújtás a bemenet első mintájától kezdve változatlanul szól, és a
//! leállításkor ([`Stretch::finish`]) megmondja, melyik bemeneti mintától folytatódhat a hang
//! érintetlenül, ugrás nélkül. A minták `f64`-ben vannak, így a 32 bites egészek is pontosan
//! visszaalakíthatók.

use std::f64::consts::PI;

/// A szelet hossza és a keresési tartomány.
const WINDOW_SECS: f64 = 0.040;
const SEARCH_SECS: f64 = 0.010;
/// A hasonlóság keresése ennyi mintavételre ritkítva (a pontosítás teljes felbontással megy).
const COARSE_RATE: u32 = 11_025;

pub struct Stretch {
    channels: usize,
    /// Fél szelet (kimeneti lépés) keretben.
    hop: usize,
    search: usize,
    decimate: usize,
    window: Vec<f64>,
    /// A bemenet a `base`-edik kerettől (összefésült csatornák).
    input: Vec<f64>,
    base: u64,
    /// Az előző szelet tényleges kezdete és névleges helye (bemeneti keret). Induláskor egy
    /// képzeletbeli szelet a bemenet elé esik, ezért lehet negatív.
    prev: i64,
    nominal: f64,
    /// Az előző szelet második fele, ablakozva (a következővel adódik össze).
    tail: Vec<f64>,
    /// A bemenet első kerete: ennél korábbról nem vehet szeletet.
    first: u64,
    primed: bool,
}

/// Keret sorszáma előjelesen (a számok hossza bőven belefér).
fn signed(frame: u64) -> i64 {
    frame as i64
}

impl Stretch {
    /// `start`: a bemenet első keretének sorszáma a számban (a [`Stretch::finish`] ehhez képest ad
    /// pozíciót).
    pub fn new(rate: u32, channels: usize, start: u64) -> Self {
        let hop = ((WINDOW_SECS * f64::from(rate)) as usize / 2).max(16);
        let n = 2 * hop;
        // Periodikus Hann-ablak: 50%-os átlapolással az összege pontosan 1.
        let window = (0..n).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / n as f64).cos()).collect();
        Self {
            channels: channels.max(1),
            hop,
            search: ((SEARCH_SECS * f64::from(rate)) as usize).max(1),
            decimate: (rate / COARSE_RATE).max(1) as usize,
            window,
            input: Vec::new(),
            base: start,
            prev: signed(start) - hop as i64,
            nominal: (signed(start) - hop as i64) as f64,
            tail: Vec::new(),
            first: start,
            primed: false,
        }
    }

    /// Fél szelet keretben: egy [`Stretch::step`] ennyi kimeneti keretet ad.
    pub fn hop(&self) -> usize {
        self.hop
    }

    /// Bemenet hozzáfűzése (összefésült csatornák, egész keretek).
    pub fn push(&mut self, samples: &[f64]) {
        self.input.extend_from_slice(samples);
    }

    /// `frames` keretnyi csend a bemenet végére (a forrás vége után).
    pub fn pad(&mut self, frames: usize) {
        self.input.resize(self.input.len() + frames * self.channels, 0.0);
    }

    fn frames(&self) -> u64 {
        self.base + (self.input.len() / self.channels) as u64
    }

    /// Hány bemeneti keret kell még a következő lépéshez (0: mehet).
    pub fn needs(&self, speed: f64) -> usize {
        let next = (self.nominal + self.hop as f64 * speed).round() as i64;
        let want = (next + (self.search + 2 * self.hop) as i64).max(signed(self.first) + 2 * self.hop as i64);
        (want - signed(self.frames())).max(0) as usize
    }

    /// A következő `hop` kimeneti keret `speed` sebességgel (bemeneti keret / kimeneti keret).
    /// `None`, ha kevés a bemenet ([`Stretch::needs`]); a forrás végén a hiányt csenddel kell
    /// pótolni.
    pub fn step(&mut self, speed: f64) -> Option<Vec<f64>> {
        if self.needs(speed) > 0 {
            return None;
        }
        let (c, h) = (self.channels, self.hop);
        if !self.primed {
            // Mintha az előző szelet a bemenet elé esett volna: a második fele a bemenet első
            // fél szelete, így a kimenet a bemenettel kezdődik, ugrás nélkül.
            self.primed = true;
            let at = self.offset(self.first);
            self.tail = (0..h * c).map(|i| self.input[at + i] * self.window[h + i / c]).collect();
        }
        self.nominal += h as f64 * speed;
        let target = (self.prev + h as i64) as u64;
        let x = self.best_match(self.nominal.round() as i64, target);
        let at = self.offset(x);
        let mut out = std::mem::take(&mut self.tail);
        for (i, o) in out.iter_mut().enumerate() {
            *o += self.input[at + i] * self.window[i / c];
        }
        self.tail = (0..h * c).map(|i| self.input[at + h * c + i] * self.window[h + i / c]).collect();
        self.prev = signed(x);
        self.trim();
        Some(out)
    }

    /// Leállítás: a hang a visszaadott bemeneti kerettől folytatódhat érintetlenül (ennyi
    /// bemenetet használt fel a nyújtás), és a visszaadott minták a már beolvasott, de fel nem
    /// használt bemenet ettől a kerettől.
    pub fn finish(self) -> (u64, Vec<f64>) {
        let resume = (self.prev + self.hop as i64).max(signed(self.first)) as u64;
        let at = self.offset(resume.max(self.base)).min(self.input.len());
        (resume, self.input[at..].to_vec())
    }

    fn offset(&self, frame: u64) -> usize {
        (frame - self.base) as usize * self.channels
    }

    /// A `nominal` körüli kezdőpont, ahol a szelet eleje a legjobban hasonlít a `target`-nél
    /// kezdődő bemenetre (az előző szelet természetes folytatására).
    fn best_match(&self, nominal: i64, target: u64) -> u64 {
        let lo = (nominal - self.search as i64).max(signed(self.first)) as u64;
        let hi = ((nominal + self.search as i64) as u64).min(self.frames().saturating_sub(2 * self.hop as u64));
        if hi <= lo {
            return lo.min(hi.max(self.first));
        }
        let d = self.decimate;
        // A névleges hely az alap; másik csak akkor, ha egyértelműen jobban illeszkedik (egy
        // tiszta hangnál egy periódussal arrébb ugyanolyan jó, de minek ugrani).
        let home = (nominal.max(0) as u64).clamp(lo, hi);
        let better = |s: f64, x: u64, best: (f64, u64)| {
            s > best.0 + 1e-9 * best.0.abs().max(1.0) || (s >= best.0 && x.abs_diff(home) < best.1.abs_diff(home))
        };
        let mut best = (self.similarity(home, target, 1), home);
        let mut coarse = (f64::MIN, home);
        let mut x = lo;
        while x <= hi {
            let s = self.similarity(x, target, d);
            if s > coarse.0 {
                coarse = (s, x);
            }
            x += d as u64;
        }
        let (from, to) = (coarse.1.saturating_sub(d as u64).max(lo), (coarse.1 + d as u64).min(hi));
        for x in from..=to {
            let s = self.similarity(x, target, 1);
            if better(s, x, best) {
                best = (s, x);
            }
        }
        best.1
    }

    /// Normált keresztkorreláció a csatornák átlagán, minden `step`-edik keretet nézve.
    fn similarity(&self, x: u64, target: u64, step: usize) -> f64 {
        let (c, a, b) = (self.channels, self.offset(x), self.offset(target));
        let (mut dot, mut energy) = (0.0, 0.0);
        let mut i = 0;
        while i < self.hop {
            let (mut u, mut v) = (0.0, 0.0);
            for ch in 0..c {
                u += self.input[a + i * c + ch];
                v += self.input[b + i * c + ch];
            }
            dot += u * v;
            energy += u * u;
            i += step;
        }
        if energy <= f64::EPSILON { 0.0 } else { dot / energy.sqrt() }
    }

    /// A már nem kellő bemenet eldobása.
    fn trim(&mut self) {
        let low = self.prev.min(self.nominal.round() as i64) - self.search as i64 - 1;
        let keep = (low.max(0) as u64).max(self.base);
        let drop = (keep - self.base) as usize * self.channels;
        if drop > self.input.len() / 2 && drop > 0 {
            self.input.drain(..drop);
            self.base = keep;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(frames: usize, freq: f64, rate: f64, channels: usize) -> Vec<f64> {
        (0..frames).flat_map(|i| std::iter::repeat_n((2.0 * PI * freq * i as f64 / rate).sin() * 1e6, channels)).collect()
    }

    fn run(input: &[f64], channels: usize, speed: f64, steps: usize) -> (Stretch, Vec<f64>) {
        let mut s = Stretch::new(44_100, channels, 0);
        let mut fed = 0;
        let mut out = Vec::new();
        for _ in 0..steps {
            while s.needs(speed) > 0 {
                let n = (s.needs(speed) * channels).min(input.len() - fed);
                assert!(n > 0, "elfogyott a bemenet");
                s.push(&input[fed..fed + n]);
                fed += n;
            }
            out.extend(s.step(speed).unwrap());
        }
        (s, out)
    }

    #[test]
    fn unity_speed_is_the_input_itself() {
        let input = sine(44_100, 440.0, 44_100.0, 2);
        let (s, out) = run(&input, 2, 1.0, 40);
        for (a, b) in out.iter().zip(&input) {
            assert!((a - b).abs() < 1e-6);
        }
        // A folytatás pontosan ott van, ameddig a kimenet tartott.
        let (resume, rest) = s.finish();
        assert_eq!(resume as usize, out.len() / 2);
        assert_eq!(&rest[..20], &input[resume as usize * 2..resume as usize * 2 + 20]);
    }

    #[test]
    fn faster_speed_consumes_more_input_and_keeps_pitch() {
        let rate = 44_100.0;
        let input = sine(3 * 44_100, 441.0, rate, 1);
        let (s, out) = run(&input, 1, 1.05, 80);
        let (resume, _) = s.finish();
        let produced = out.len() as f64;
        let ratio = resume as f64 / produced;
        assert!((ratio - 1.05).abs() < 0.01, "felhasznált/kiadott: {ratio}");
        // A hangmagasság marad: a nulla-átmenetek száma a kiadott hosszhoz képest ugyanannyi.
        let crossings = out.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f64;
        let freq = crossings / (produced / rate);
        assert!((freq - 441.0).abs() < 6.0, "{freq} Hz");
    }

    #[test]
    fn starts_seamlessly_from_the_first_input_frame() {
        let input = sine(44_100, 300.0, 44_100.0, 2);
        let mut s = Stretch::new(44_100, 2, 1000);
        s.push(&input[2000..]);
        let first = s.step(1.03).unwrap();
        // Az első minták a bemenet elejével egyeznek (az ablak ott még szinte csak az eredetit adja).
        for i in 0..8 {
            assert!((first[i] - input[2000 + i]).abs() < 1e3, "{i}: {} ≠ {}", first[i], input[2000 + i]);
        }
    }
}
