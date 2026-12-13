//! Átkódolás a lejátszáshoz (mobilnet, lassú távoli kapcsolat): az ffmpeg alakítja át a fájlt
//! menet közben, a kimenet rögtön megy a kliensnek.
//!
//! Profilok:
//! - `flac`: veszteségmentes, legfeljebb 16 bit / 48 kHz. A 44,1 kHz-es család 44,1 kHz-re, a
//!   48 kHz-es 48 kHz-re kerül (nincs 44,1 ↔ 48 átváltás); a bitmélység csökkentése ditheres.
//! - `opus256`, `opus128`: Opus Ogg-ban, 48 kHz, legfeljebb sztereó.
//!
//! A DSD minden profilban PCM-re alakul (44,1 kHz-es családba). Az eredeti fájl változatlanul,
//! a stream végponton jön (`format` nélkül).
//!
//! Az ffmpeg nincs a szerverben: a Docker-kép és a Windows-csomag a saját, csak LGPL-es
//! buildünket viszi (`tools/ffmpeg`), másutt a `VELA_FFMPEG` adja meg az útját. Ha nincs, az átkódolt kérések hibát adnak.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use anyhow::{Context, bail};
use tokio::io::AsyncReadExt;
use tokio::process::{ChildStdout, Command};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Egyszerre legfeljebb ennyi átkódolás fut (a mini PC-t ne terhelje túl).
pub const MAX_CONCURRENT: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Flac,
    Opus256,
    Opus128,
}

impl Profile {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "flac" => Some(Self::Flac),
            "opus256" => Some(Self::Opus256),
            "opus128" => Some(Self::Opus128),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Flac => "flac",
            Self::Opus256 => "opus256",
            Self::Opus128 => "opus128",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Flac => "audio/flac",
            Self::Opus256 | Self::Opus128 => "audio/ogg; codecs=opus",
        }
    }

    pub const ALL: [Self; 3] = [Self::Flac, Self::Opus256, Self::Opus128];
}

/// A forrás adatai (az adatbázisból).
#[derive(Debug, Clone, Copy)]
pub struct Source {
    pub sample_rate: u32,
    pub bits: Option<u32>,
    pub channels: u32,
    pub dsd: bool,
}

/// A kimenet formátuma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Output {
    pub sample_rate: u32,
    /// FLAC-nál a bitmélység; Opusnál nincs.
    pub bits: Option<u32>,
    pub channels: u32,
}

impl Output {
    /// Felirat a válasz fejlécébe és a jelúthoz, pl. „FLAC 16/44,1”, „Opus 256 kbps” (mint a
    /// zenetár formátumfeliratai).
    pub fn label(self, profile: Profile) -> String {
        match profile {
            Profile::Flac => {
                let khz = f64::from(self.sample_rate) / 1000.0;
                let khz = if (khz - khz.round()).abs() < 1e-9 { format!("{khz:.0}") } else { format!("{khz:.1}").replace('.', ",") };
                format!("FLAC {}/{khz}", self.bits.unwrap_or(16))
            }
            Profile::Opus256 => "Opus 256 kbps".into(),
            Profile::Opus128 => "Opus 128 kbps".into(),
        }
    }
}

/// A kimenet formátuma a forrásból és a profilból.
pub fn output(profile: Profile, src: Source) -> Output {
    match profile {
        Profile::Flac => {
            let rate = if src.dsd {
                44_100
            } else if src.sample_rate <= 48_000 {
                src.sample_rate
            } else if src.sample_rate.is_multiple_of(44_100) {
                44_100
            } else {
                48_000
            };
            let bits = if src.dsd { 16 } else { src.bits.unwrap_or(16).min(16) };
            Output { sample_rate: rate, bits: Some(bits), channels: src.channels }
        }
        Profile::Opus256 | Profile::Opus128 => Output { sample_rate: 48_000, bits: None, channels: src.channels.min(2) },
    }
}

/// Az ffmpeg parancssori argumentumai (a bemenet után).
pub fn args(profile: Profile, src: Source, input: &Path, start_ms: u64) -> Vec<String> {
    let out = output(profile, src);
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostdin"].map(String::from).to_vec();
    if start_ms > 0 {
        a.extend(["-ss".into(), format!("{:.3}", start_ms as f64 / 1000.0)]);
    }
    a.extend(["-i".into(), input.to_string_lossy().into_owned()]);
    a.extend(["-map", "0:a:0", "-vn", "-sn", "-dn", "-map_metadata", "-1"].map(String::from));
    let mut resample = format!("aresample=osr={}:resampler=soxr:precision=28", out.sample_rate);
    match profile {
        Profile::Flac => {
            resample.push_str(":osf=s16:dither_method=triangular");
            a.extend(["-af".into(), resample]);
            a.extend(["-c:a", "flac", "-compression_level", "5", "-f", "flac", "pipe:1"].map(String::from));
        }
        Profile::Opus256 | Profile::Opus128 => {
            a.extend(["-af".into(), resample]);
            if src.channels > 2 {
                a.extend(["-ac".into(), "2".into()]);
            }
            let rate = if profile == Profile::Opus256 { "256k" } else { "128k" };
            a.extend(["-c:a", "libopus", "-b:a", rate, "-vbr", "on", "-application", "audio", "-f", "ogg", "pipe:1"].map(String::from));
        }
    }
    a
}

/// Az ffmpeg és a tudása (induláskor derül ki).
#[derive(Debug)]
pub struct Transcoder {
    ffmpeg: PathBuf,
    profiles: Vec<Profile>,
    slots: Arc<Semaphore>,
}

/// Egy futó átkódolás kimenete; amíg él, foglal egy helyet. Ha a kliens bontja a kapcsolatot
/// (a stream eldobódik), az ffmpeg a következő írásnál kilép.
pub struct Running {
    pub stdout: ChildStdout,
    pub output: Output,
    pub permit: OwnedSemaphorePermit,
}

impl Transcoder {
    /// Az ffmpeg megkeresése és kipróbálása: tud-e FLAC-ot, Opust és soxr-es átmintavételezést.
    pub async fn detect(ffmpeg: &Path) -> anyhow::Result<Self> {
        let run = |args: &'static [&'static str]| {
            let ffmpeg = ffmpeg.to_path_buf();
            async move {
                let out = Command::new(&ffmpeg).args(args).stdin(Stdio::null()).output().await.with_context(|| format!("{} nem indítható", ffmpeg.display()))?;
                if !out.status.success() {
                    bail!("{} hibával lépett ki", ffmpeg.display());
                }
                Ok::<_, anyhow::Error>(String::from_utf8_lossy(&out.stdout).into_owned())
            }
        };
        let version = run(&["-hide_banner", "-version"]).await?;
        let encoders = run(&["-hide_banner", "-encoders"]).await?;
        if !version.contains("--enable-libsoxr") {
            bail!("az ffmpeg soxr nélkül fordult (--enable-libsoxr kell a jó minőségű átmintavételezéshez)");
        }
        let has = |name: &str| encoders.lines().any(|l| l.split_whitespace().nth(1) == Some(name));
        let mut profiles = Vec::new();
        if has("flac") {
            profiles.push(Profile::Flac);
        }
        if has("libopus") {
            profiles.extend([Profile::Opus256, Profile::Opus128]);
        }
        if profiles.is_empty() {
            bail!("az ffmpeg nem tud sem FLAC-ot, sem Opust kódolni");
        }
        let first = version.lines().next().unwrap_or("ffmpeg").to_owned();
        tracing::info!("átkódolás: {first} ({})", profiles.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(", "));
        Ok(Self { ffmpeg: ffmpeg.to_path_buf(), profiles, slots: Arc::new(Semaphore::new(MAX_CONCURRENT)) })
    }

    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    pub fn supports(&self, p: Profile) -> bool {
        self.profiles.contains(&p)
    }

    /// Átkódolás indítása; `None`, ha épp minden hely foglalt.
    pub fn start(&self, profile: Profile, src: Source, input: &Path, start_ms: u64) -> anyhow::Result<Option<Running>> {
        let Ok(permit) = self.slots.clone().try_acquire_owned() else { return Ok(None) };
        let mut child = Command::new(&self.ffmpeg)
            .args(args(profile, src, input, start_ms))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("{} nem indítható", self.ffmpeg.display()))?;
        let stdout = child.stdout.take().context("az ffmpeg kimenete nem olvasható")?;
        let mut stderr = child.stderr.take();
        let name = input.display().to_string();
        // A folyamat bevárása és a hibaüzenete a naplóba (a kliens bontásakor ez nem hiba).
        tokio::spawn(async move {
            let mut err = String::new();
            if let Some(e) = stderr.as_mut() {
                let _ = e.read_to_string(&mut err).await;
            }
            match child.wait().await {
                Ok(status) if !status.success() && !err.contains("Broken pipe") && !err.trim().is_empty() => {
                    tracing::warn!("átkódolás hiba ({name}): {}", err.trim().lines().last().unwrap_or(""));
                }
                Err(e) => tracing::warn!("átkódolás ({name}): {e}"),
                _ => {}
            }
        });
        Ok(Some(Running { stdout, output: output(profile, src), permit }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(rate: u32, bits: Option<u32>, dsd: bool) -> Source {
        Source { sample_rate: rate, bits, channels: 2, dsd }
    }

    #[test]
    fn flac_targets() {
        assert_eq!(output(Profile::Flac, src(44_100, Some(16), false)), Output { sample_rate: 44_100, bits: Some(16), channels: 2 });
        assert_eq!(output(Profile::Flac, src(96_000, Some(24), false)).sample_rate, 48_000);
        assert_eq!(output(Profile::Flac, src(88_200, Some(24), false)).sample_rate, 44_100);
        assert_eq!(output(Profile::Flac, src(176_400, Some(24), false)).sample_rate, 44_100);
        assert_eq!(output(Profile::Flac, src(48_000, Some(24), false)), Output { sample_rate: 48_000, bits: Some(16), channels: 2 });
        assert_eq!(output(Profile::Flac, src(32_000, Some(16), false)).sample_rate, 32_000);
        assert_eq!(output(Profile::Flac, src(5_644_800, Some(1), true)), Output { sample_rate: 44_100, bits: Some(16), channels: 2 });
        assert_eq!(output(Profile::Opus128, Source { sample_rate: 96_000, bits: Some(24), channels: 6, dsd: false }).channels, 2);
    }

    #[test]
    fn labels() {
        assert_eq!(output(Profile::Flac, src(96_000, Some(24), false)).label(Profile::Flac), "FLAC 16/48");
        assert_eq!(output(Profile::Flac, src(88_200, Some(24), false)).label(Profile::Flac), "FLAC 16/44,1");
        assert_eq!(output(Profile::Opus256, src(44_100, Some(16), false)).label(Profile::Opus256), "Opus 256 kbps");
        assert_eq!(Profile::parse(" OPUS128 "), Some(Profile::Opus128));
        assert_eq!(Profile::parse("mp3"), None);
    }

    #[test]
    fn ffmpeg_arguments() {
        let a = args(Profile::Flac, src(96_000, Some(24), false), Path::new("/zene/a.flac"), 61_500);
        let s = a.join(" ");
        assert!(s.contains("-ss 61.500 -i /zene/a.flac"), "{s}");
        assert!(s.contains("aresample=osr=48000:resampler=soxr:precision=28:osf=s16:dither_method=triangular"), "{s}");
        assert!(s.ends_with("-c:a flac -compression_level 5 -f flac pipe:1"), "{s}");
        let o = args(Profile::Opus256, Source { sample_rate: 44_100, bits: Some(16), channels: 6, dsd: false }, Path::new("x.wav"), 0).join(" ");
        assert!(!o.contains("-ss"));
        assert!(o.contains("-ac 2") && o.contains("libopus -b:a 256k") && o.ends_with("-f ogg pipe:1"), "{o}");
    }
}
