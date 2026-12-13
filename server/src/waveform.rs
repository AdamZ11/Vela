//! A számok hullámformája a lejátszó idősávjához.
//!
//! Az ffmpeg monóra és 1 kHz-re alakítja a hangot, ebből [`BARS`] darab sáv lesz: mindegyik a
//! saját szakaszának hangereje (RMS, decibelben, 0–255-re skálázva). Az eredményt a szerver az
//! adatmappában (`hullamforma/`) megjegyzi; a fájl méretének vagy idejének változásakor
//! újraszámolja. Ha nincs ffmpeg, a végpont 503-at ad, és az appok sima idősávot mutatnak.

use std::path::{Path, PathBuf};

use anyhow::Context;
use tokio::sync::Semaphore;

/// Ennyi sávból áll a hullámforma.
pub const BARS: usize = 200;
/// Ennyi ffmpeg futhat egyszerre (a többi kérés vár).
const PARALLEL: usize = 2;
/// A mintavétel (Hz): a hangerőhöz ennyi is bőven elég.
const RATE: u32 = 1000;
/// Ez alatt (dBFS) a sáv üres; 0 dBFS a teteje.
const FLOOR_DB: f64 = -48.0;

pub struct Waveforms {
    ffmpeg: Option<PathBuf>,
    dir: PathBuf,
    running: Semaphore,
}

impl Waveforms {
    pub fn new(ffmpeg: Option<PathBuf>, data_dir: &Path) -> Self {
        Self { ffmpeg, dir: data_dir.join("hullamforma"), running: Semaphore::new(PARALLEL) }
    }

    pub fn available(&self) -> bool {
        self.ffmpeg.is_some()
    }

    /// A szám hullámformája: a tárolt, vagy ha nincs (vagy elavult), most számolja ki.
    pub async fn get(&self, track_id: i64, file: &Path) -> anyhow::Result<Vec<u8>> {
        let ffmpeg = self.ffmpeg.as_ref().context("nincs ffmpeg")?;
        let meta = tokio::fs::metadata(file).await.with_context(|| format!("{} nem olvasható", file.display()))?;
        let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let cached = self.dir.join(format!("{track_id}-{}-{modified}.bin", meta.len()));
        if let Ok(bytes) = tokio::fs::read(&cached).await
            && bytes.len() == BARS
        {
            return Ok(bytes);
        }
        let _permit = self.running.acquire().await?;
        // Amíg vártunk, más kérés kiszámolhatta.
        if let Ok(bytes) = tokio::fs::read(&cached).await
            && bytes.len() == BARS
        {
            return Ok(bytes);
        }
        let out = tokio::process::Command::new(ffmpeg)
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(file)
            .args(["-vn", "-ac", "1", "-ar", &RATE.to_string(), "-c:a", "pcm_s16le", "-f", "s16le", "-"])
            .kill_on_drop(true)
            .output()
            .await
            .context("az ffmpeg nem indítható")?;
        if !out.status.success() {
            anyhow::bail!("ffmpeg: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        let samples: Vec<i16> = out.stdout.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
        let bars = bars(&samples);
        // A régi változatokat (más méret vagy idő) töröljük.
        let _ = tokio::fs::create_dir_all(&self.dir).await;
        if let Ok(mut dir) = tokio::fs::read_dir(&self.dir).await {
            let prefix = format!("{track_id}-");
            while let Ok(Some(e)) = dir.next_entry().await {
                if e.file_name().to_string_lossy().starts_with(&prefix) {
                    let _ = tokio::fs::remove_file(e.path()).await;
                }
            }
        }
        let tmp = cached.with_extension("tmp");
        if tokio::fs::write(&tmp, &bars).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, &cached).await;
        }
        Ok(bars)
    }
}

/// A minták [`BARS`] sávra osztva: sávonként az RMS decibelben, [`FLOOR_DB`]..0 → 0..255.
pub fn bars(samples: &[i16]) -> Vec<u8> {
    if samples.is_empty() {
        return vec![0; BARS];
    }
    (0..BARS)
        .map(|i| {
            let from = i * samples.len() / BARS;
            let to = ((i + 1) * samples.len() / BARS).max(from + 1).min(samples.len());
            let chunk = &samples[from..to];
            let sum: f64 = chunk.iter().map(|v| f64::from(*v) * f64::from(*v)).sum();
            let rms = (sum / chunk.len() as f64).sqrt() / 32768.0;
            let db = 20.0 * rms.max(1e-9).log10();
            let level = ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0);
            (level * 255.0).round() as u8
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csend_es_teljes_hangero() {
        assert_eq!(bars(&[]), vec![0; BARS]);
        assert!(bars(&vec![0i16; 4000]).iter().all(|b| *b == 0));
        // Négyszögjel teljes kitéréssel: 0 dBFS → a sáv teteje.
        let loud: Vec<i16> = (0..4000).map(|i| if i % 2 == 0 { i16::MAX } else { -i16::MAX }).collect();
        assert!(bars(&loud).iter().all(|b| *b >= 254));
    }

    #[test]
    fn halkabb_resz_alacsonyabb_sav() {
        let mut s = vec![8000i16; 2000];
        s.extend(vec![800i16; 2000]);
        let b = bars(&s);
        assert_eq!(b.len(), BARS);
        assert!(b[10] > b[BARS - 10]);
        // −20 dB különbség: a 48 dB-es skálán kb. 106 lépés.
        assert!((i32::from(b[10]) - i32::from(b[BARS - 10]) - 106).abs() <= 2);
    }

    #[test]
    fn rovid_fajl_is_teljes_hosszu() {
        assert_eq!(bars(&[1000, 2000, 3000]).len(), BARS);
    }
}
