//! Egy koncertfelvétel számokra bontása.
//!
//! 1. Ha a fájlban vannak fejezetek, azok.
//! 2. Különben a MusicBrainz számlistája (a kiadás, amelyik a videóhoz illik), a számok
//!    hosszával; a határokat a hanganyag halk pontjaihoz igazítja: [`align`].
//! 3. Az adminban kézzel javítható.

use crate::metadata::ReleaseTrack;

/// Egy fejezet (szám) a videóban.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub start_ms: i64,
    pub end_ms: i64,
    pub title: String,
}

/// A hangerő-görbe lépésköze (ms): ennyi időnként egy hangosságérték.
pub const STEP_MS: i64 = 500;

/// A legkevesebb szám, amire egy koncertet bont (a videókiadások gyakran egy tételként
/// tartalmazzák az egész koncertet: az nem számlista).
pub const MIN_TRACKS: usize = 3;

/// A számlistából az, amelyik a videóhoz illik: egy lemez, vagy az összes együtt (a koncert
/// lehet 2 CD-n is; a CD + DVD kiadásoknál ugyanazok a számok kétszer vannak). Legalább
/// [`MIN_TRACKS`] szám, mind ismert hosszal, együtt a videó hosszának fele és 105%-a között; ezek
/// közül a videó hosszához legközelebbi. A második érték az eltérés (ms).
pub fn pick_tracks(tracks: &[ReleaseTrack], duration_ms: i64) -> Option<(Vec<ReleaseTrack>, i64)> {
    let mut discs: Vec<u32> = tracks.iter().map(|t| t.disc).collect();
    discs.sort_unstable();
    discs.dedup();
    let mut options: Vec<Vec<ReleaseTrack>> = discs.iter().map(|d| tracks.iter().filter(|t| t.disc == *d).cloned().collect()).collect();
    if discs.len() > 1 {
        options.push(tracks.to_vec());
    }
    let limit = duration_ms + duration_ms / 20;
    options
        .into_iter()
        .filter(|o| o.len() >= MIN_TRACKS && o.iter().all(|t| t.length_ms.is_some_and(|l| l > 0)))
        .map(|o| {
            let total: i64 = o.iter().filter_map(|t| t.length_ms).sum();
            (o, total)
        })
        .filter(|(_, total)| *total <= limit && *total >= duration_ms / 2)
        .min_by_key(|(_, total)| (duration_ms - total).abs())
        .map(|(o, total)| (o, duration_ms - total))
}

/// A számhatárok a hangerő-görbe szerint. `lengths`: a számok várt hossza (ms); `loudness`:
/// [`STEP_MS`] lépésenként a hangosság (dB, minél kisebb, annál halkabb); `duration_ms`: a videó
/// hossza. A határok a halk pontokra esnek, a számok hossza a lehető legközelebb marad a
/// várthoz (dinamikus programozás). Az első szám előtt és az utolsó után lehet bevezető és
/// levezetés (beszéd, taps). `None`, ha a számok nem férnek bele a videóba.
pub fn align(lengths: &[i64], loudness: &[f32], duration_ms: i64) -> Option<Vec<(i64, i64)>> {
    let n = lengths.len();
    let steps = usize::try_from(duration_ms / STEP_MS).ok()?.min(loudness.len().max(1));
    if n == 0 || steps < 2 || lengths.iter().any(|l| *l <= 0) {
        return None;
    }
    let expected: Vec<usize> = lengths.iter().map(|l| (*l / STEP_MS).max(1) as usize).collect();
    let sum: usize = expected.iter().sum();
    if sum > steps + steps / 10 {
        return None;
    }
    // Egy pont költsége: a környezete (±1 mp) átlagos hangossága, 0–1 közé normálva.
    let (lo, hi) = loudness.iter().take(steps).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let span = (hi - lo).max(1e-3);
    let quiet: Vec<f64> = (0..=steps)
        .map(|t| {
            let (a, b) = (t.saturating_sub(2), (t + 2).min(steps));
            let w = &loudness[a.min(loudness.len() - 1)..b.min(loudness.len())];
            if w.is_empty() { 1.0 } else { f64::from((w.iter().sum::<f32>() / w.len() as f32 - lo) / span) }
        })
        .collect();
    // A hossztól való eltérés büntetése (relatív), és a tűrés: ±(20 mp + 10%).
    const LENGTH_WEIGHT: f64 = 4.0;
    let tol = |e: usize| 40 + e / 10;
    let slack = steps.saturating_sub(sum);
    // dp[i][t]: a legkisebb költség, ha az i-edik határ (0 = az első szám eleje) a t pontra esik.
    let inf = f64::INFINITY;
    let mut dp = vec![vec![inf; steps + 1]; n + 1];
    let mut from = vec![vec![0usize; steps + 1]; n + 1];
    // Az első szám legkésőbb a teljes ráhagyás + 1 perc után kezdődik.
    for t in 0..=(slack + 120).min(steps) {
        dp[0][t] = quiet[t] + if t == 0 { -0.2 } else { 0.0 };
    }
    for i in 1..=n {
        let e = expected[i - 1];
        let d = tol(e);
        for t in 0..=steps {
            let (min_len, max_len) = (e.saturating_sub(d).max(1), e + d);
            if t < min_len {
                continue;
            }
            let mut best = inf;
            let mut arg = 0;
            for len in min_len..=max_len.min(t) {
                let prev = dp[i - 1][t - len];
                if prev == inf {
                    continue;
                }
                let c = prev + LENGTH_WEIGHT * (len as f64 - e as f64).abs() / e as f64;
                if c < best {
                    best = c;
                    arg = t - len;
                }
            }
            if best < inf {
                // Az utolsó határ (a vége) a videó végére is eshet: az ott nem kell halk legyen.
                let end_bonus = if i == n && t == steps { -0.2 } else { 0.0 };
                dp[i][t] = best + quiet[t] + end_bonus;
                from[i][t] = arg;
            }
        }
    }
    let (mut t, _) = dp[n].iter().enumerate().filter(|(_, c)| c.is_finite()).min_by(|a, b| a.1.total_cmp(b.1))?;
    let mut bounds = vec![0usize; n + 1];
    for i in (0..=n).rev() {
        bounds[i] = t;
        if i > 0 {
            t = from[i][t];
        }
    }
    let ms = |s: usize| (s as i64 * STEP_MS).min(duration_ms);
    Some((0..n).map(|i| (ms(bounds[i]), ms(bounds[i + 1]))).collect())
}

/// Ha nincs hangerő-görbe: a számlista hosszai arányosan a videóra vetítve (a ráhagyás a
/// végére kerül).
pub fn proportional(lengths: &[i64], duration_ms: i64) -> Vec<(i64, i64)> {
    let sum: i64 = lengths.iter().sum();
    let scale = if sum > duration_ms && sum > 0 { duration_ms as f64 / sum as f64 } else { 1.0 };
    let mut at = 0i64;
    lengths
        .iter()
        .map(|l| {
            let start = at;
            at = (at + (*l as f64 * scale) as i64).min(duration_ms);
            (start, at)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(disc: u32, number: u32, title: &str, secs: i64) -> ReleaseTrack {
        ReleaseTrack { disc, number, title: title.into(), artist: "Lidia Mare".into(), length_ms: Some(secs * 1000) }
    }

    #[test]
    fn a_videohoz_illo_lemez() {
        // CD (50 perc) + DVD (80 perc, több számmal): a 82 perces videóhoz a DVD illik.
        let mut t: Vec<ReleaseTrack> = (1..=10).map(|i| track(1, i, &format!("CD {i}"), 300)).collect();
        t.extend((1..=16).map(|i| track(2, i, &format!("DVD {i}"), 300)));
        let (picked, miss) = pick_tracks(&t, 82 * 60_000).unwrap();
        assert_eq!((picked.len(), miss), (16, 2 * 60_000));
        assert!(picked.iter().all(|x| x.disc == 2));
        // Egy lemez: az összes.
        assert_eq!(pick_tracks(&t[..10], 82 * 60_000).unwrap().0.len(), 10);
        // Két CD-n a koncert: együtt.
        let two: Vec<ReleaseTrack> = (1..=8).map(|i| track(1, i, "a", 300)).chain((1..=7).map(|i| track(2, i, "b", 300))).collect();
        assert_eq!(pick_tracks(&two, 80 * 60_000).unwrap().0.len(), 15);
        // A videókiadás egyetlen, egész koncertnyi tétele nem számlista.
        let whole = [track(1, 1, "Live", 84 * 60), track(1, 2, "Extra", 120)];
        assert_eq!(pick_tracks(&whole, 84 * 60_000), None);
    }

    /// Szintetikus koncert: bevezető, számok közti halk szünetek, levezetés.
    fn concert(lengths_s: &[i64], intro_s: i64, gap_s: i64, outro_s: i64) -> (Vec<f32>, i64, Vec<i64>) {
        let mut loud = Vec::new();
        let steps = |s: i64| (s * 1000 / STEP_MS) as usize;
        loud.extend(std::iter::repeat_n(-35.0, steps(intro_s)));
        let mut starts = Vec::new();
        for (i, l) in lengths_s.iter().enumerate() {
            if i > 0 {
                loud.extend(std::iter::repeat_n(-40.0, steps(gap_s)));
            }
            starts.push(loud.len() as i64 * STEP_MS);
            // Szám közben is vannak halkabb részek, de nem annyira, mint a szünet.
            loud.extend((0..steps(*l)).map(|k| if k % 97 == 50 { -28.0 } else { -12.0 }));
        }
        loud.extend(std::iter::repeat_n(-30.0, steps(outro_s)));
        let duration = loud.len() as i64 * STEP_MS;
        (loud, duration, starts)
    }

    #[test]
    fn a_hatarok_a_szunetekre_esnek() {
        let real = [240, 305, 198, 412, 260];
        let (loud, duration, starts) = concert(&real, 45, 8, 90);
        // A számlista hosszai eltérnek az élőtől (±15 mp).
        let listed: Vec<i64> = [252, 290, 210, 400, 248].iter().map(|s| s * 1000).collect();
        let spans = align(&listed, &loud, duration).expect("belefér");
        assert_eq!(spans.len(), 5);
        for (i, ((s, _), real_start)) in spans.iter().zip(&starts).enumerate() {
            // A határ a szünetben van (a szám kezdete előtt legfeljebb a szünetnyivel).
            assert!((real_start - s).abs() <= 9_000, "{i}. szám: {s} ms, valódi kezdet {real_start} ms");
        }
        assert!(spans.windows(2).all(|w| w[0].1 == w[1].0), "folytonos");
    }

    #[test]
    fn ha_nem_fer_bele() {
        let (loud, duration, _) = concert(&[100, 100], 0, 2, 0);
        assert_eq!(align(&[400_000, 400_000], &loud, duration), None);
    }

    #[test]
    fn aranyos_vetites() {
        assert_eq!(proportional(&[60_000, 40_000], 200_000), vec![(0, 60_000), (60_000, 100_000)]);
        // Ha hosszabb a lista, mint a videó: arányosan összenyomva.
        assert_eq!(proportional(&[100_000, 100_000], 100_000), vec![(0, 50_000), (50_000, 100_000)]);
    }
}
