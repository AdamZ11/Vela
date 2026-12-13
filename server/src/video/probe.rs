//! A videófájl adatai az ffprobe JSON-kimenetéből: konténer, hossz, kép (kodek, felbontás,
//! HDR), az első hangsáv és a beágyazott fejezetek.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

/// Egy videófájl adatai.
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    /// A konténer rövid neve (`matroska`, `mp4`, `webm`, `mpegts`).
    pub container: String,
    pub duration_ms: i64,
    pub video: Option<VideoStream>,
    pub audio: Option<AudioStream>,
    pub chapters: Vec<Chapter>,
    /// A fájl címkéi (kisbetűs kulccsal): `title`, `artist`, `date`…
    pub tags: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoStream {
    pub codec: String,
    pub width: i32,
    pub height: i32,
    pub fps: Option<f64>,
    /// `hdr10`, `hlg` vagy `dolby-vision`; `None` = SDR.
    pub hdr: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioStream {
    /// A sáv sorszáma a fájlban (az ffmpeg `-map 0:<index>`-éhez).
    pub index: u32,
    pub codec: String,
    pub sample_rate: i32,
    pub channels: i32,
    /// Értékes bitek, ha a kodek megadja (veszteségmentesnél).
    pub bits: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub start_ms: i64,
    pub end_ms: i64,
    pub title: Option<String>,
}

impl Probe {
    pub fn tag(&self, key: &str) -> Option<&str> {
        self.tags.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).filter(|v| !v.trim().is_empty())
    }
}

/// Az ffprobe futtatása a fájlon.
pub async fn run(ffprobe: &Path, file: &Path) -> anyhow::Result<Probe> {
    let out = tokio::time::timeout(
        Duration::from_secs(120),
        tokio::process::Command::new(ffprobe)
            .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams", "-show_chapters"])
            .arg(file)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| anyhow::anyhow!("az ffprobe nem végzett 2 perc alatt"))??;
    if !out.status.success() {
        anyhow::bail!("ffprobe: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    parse(&String::from_utf8_lossy(&out.stdout))
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    streams: Vec<RawStream>,
    #[serde(default)]
    chapters: Vec<RawChapter>,
    format: Option<RawFormat>,
}

#[derive(Deserialize, Default)]
struct RawStream {
    index: u32,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<i32>,
    height: Option<i32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    color_transfer: Option<String>,
    sample_rate: Option<String>,
    channels: Option<i32>,
    bits_per_raw_sample: Option<String>,
    sample_fmt: Option<String>,
    #[serde(default)]
    side_data_list: Vec<serde_json::Value>,
    #[serde(default)]
    disposition: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct RawChapter {
    start_time: Option<String>,
    end_time: Option<String>,
    #[serde(default)]
    tags: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct RawFormat {
    format_name: Option<String>,
    duration: Option<String>,
    #[serde(default)]
    tags: serde_json::Map<String, serde_json::Value>,
}

fn secs_ms(s: Option<&str>) -> Option<i64> {
    s.and_then(|s| s.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v >= 0.0).map(|v| (v * 1000.0).round() as i64)
}

fn rate(s: Option<&str>) -> Option<f64> {
    let (n, d) = s?.split_once('/')?;
    let (n, d) = (n.parse::<f64>().ok()?, d.parse::<f64>().ok()?);
    (d > 0.0 && n > 0.0).then(|| (n / d * 1000.0).round() / 1000.0)
}

fn tags(map: &serde_json::Map<String, serde_json::Value>) -> Vec<(String, String)> {
    map.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.to_lowercase(), v.trim().to_owned()))).collect()
}

pub fn parse(json: &str) -> anyhow::Result<Probe> {
    let raw: Raw = serde_json::from_str(json)?;
    let format = raw.format.ok_or_else(|| anyhow::anyhow!("az ffprobe nem adta meg a formátumot"))?;
    // A „matroska,webm” és a „mov,mp4,m4a,3gp,3g2,mj2” közül az első név a lényeg.
    let container = format.format_name.as_deref().and_then(|n| n.split(',').next()).unwrap_or("ismeretlen").to_owned();
    let is_cover = |s: &RawStream| s.disposition.get("attached_pic").and_then(serde_json::Value::as_i64) == Some(1);
    let video = raw.streams.iter().find(|s| s.codec_type.as_deref() == Some("video") && !is_cover(s)).map(|s| {
        let dovi = s.side_data_list.iter().any(|d| d.get("side_data_type").and_then(|t| t.as_str()).is_some_and(|t| t.contains("DOVI")));
        let hdr = if dovi {
            Some("dolby-vision")
        } else {
            match s.color_transfer.as_deref() {
                Some("smpte2084") => Some("hdr10"),
                Some("arib-std-b67") => Some("hlg"),
                _ => None,
            }
        };
        VideoStream {
            codec: s.codec_name.clone().unwrap_or_default(),
            width: s.width.unwrap_or(0),
            height: s.height.unwrap_or(0),
            fps: rate(s.avg_frame_rate.as_deref()).or_else(|| rate(s.r_frame_rate.as_deref())),
            hdr,
        }
    });
    // Az alapértelmezett hangsáv, ha meg van jelölve; különben az első.
    let audios: Vec<&RawStream> = raw.streams.iter().filter(|s| s.codec_type.as_deref() == Some("audio")).collect();
    let default = audios.iter().find(|s| s.disposition.get("default").and_then(serde_json::Value::as_i64) == Some(1)).or(audios.first());
    let audio = default.map(|s| {
        let bits = s.bits_per_raw_sample.as_deref().and_then(|b| b.parse::<i32>().ok()).filter(|b| *b > 0).or_else(|| match s.sample_fmt.as_deref() {
            // A veszteségmentes kodekeknél a mintaformátumból (a veszteségeseknél nincs értelme).
            Some("s16" | "s16p") if lossless(s.codec_name.as_deref()) => Some(16),
            Some("s32" | "s32p") if lossless(s.codec_name.as_deref()) => Some(24),
            _ => None,
        });
        AudioStream {
            index: s.index,
            codec: s.codec_name.clone().unwrap_or_default(),
            sample_rate: s.sample_rate.as_deref().and_then(|r| r.parse().ok()).unwrap_or(0),
            channels: s.channels.unwrap_or(0),
            bits,
        }
    });
    let chapters = raw
        .chapters
        .iter()
        .filter_map(|c| {
            let start_ms = secs_ms(c.start_time.as_deref())?;
            let end_ms = secs_ms(c.end_time.as_deref())?;
            let title = c.tags.get("title").and_then(|t| t.as_str()).map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
            (end_ms > start_ms).then_some(Chapter { start_ms, end_ms, title })
        })
        .collect();
    Ok(Probe {
        container,
        duration_ms: secs_ms(format.duration.as_deref()).unwrap_or(0),
        video,
        audio,
        chapters,
        tags: tags(&format.tags),
    })
}

/// Veszteségmentes hangkodek-e.
pub fn lossless(codec: Option<&str>) -> bool {
    matches!(codec, Some(c) if c == "flac" || c == "alac" || c == "truehd" || c == "mlp" || c.starts_with("pcm_"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KONCERT: &str = r#"{
      "streams": [
        {"index": 0, "codec_name": "h264", "codec_type": "video", "width": 1920, "height": 1080,
         "avg_frame_rate": "25/1", "r_frame_rate": "25/1", "color_transfer": "bt709", "disposition": {"default": 1}},
        {"index": 1, "codec_name": "flac", "codec_type": "audio", "sample_fmt": "s32", "sample_rate": "48000",
         "channels": 6, "bits_per_raw_sample": "24", "disposition": {"default": 1}, "tags": {"language": "eng"}},
        {"index": 2, "codec_name": "mjpeg", "codec_type": "video", "width": 600, "height": 600, "disposition": {"attached_pic": 1}}
      ],
      "chapters": [],
      "format": {"format_name": "matroska,webm", "duration": "5042.120000", "tags": {"TITLE": "Élő a Partvonalon", "ARTIST": "Lidia Mare"}}
    }"#;

    #[test]
    fn koncertfelvetel() {
        let p = parse(KONCERT).unwrap();
        assert_eq!(p.container, "matroska");
        assert_eq!(p.duration_ms, 5_042_120);
        let v = p.video.as_ref().unwrap();
        assert_eq!((v.codec.as_str(), v.width, v.height, v.fps, v.hdr), ("h264", 1920, 1080, Some(25.0), None));
        let a = p.audio.as_ref().unwrap();
        assert_eq!((a.index, a.codec.as_str(), a.sample_rate, a.channels, a.bits), (1, "flac", 48_000, 6, Some(24)));
        assert_eq!(p.tag("artist"), Some("Lidia Mare"));
        assert!(p.chapters.is_empty());
    }

    #[test]
    fn hdr_es_fejezetek() {
        let json = r#"{
          "streams": [
            {"index": 0, "codec_name": "hevc", "codec_type": "video", "width": 3840, "height": 2160,
             "avg_frame_rate": "24000/1001", "color_transfer": "smpte2084"},
            {"index": 1, "codec_name": "eac3", "codec_type": "audio", "sample_fmt": "fltp", "sample_rate": "48000", "channels": 6},
            {"index": 2, "codec_name": "truehd", "codec_type": "audio", "sample_fmt": "s32", "sample_rate": "48000", "channels": 8,
             "disposition": {"default": 1}}
          ],
          "chapters": [
            {"start_time": "0.000000", "end_time": "245.500000", "tags": {"title": "Só és szél"}},
            {"start_time": "245.500000", "end_time": "500.000000", "tags": {"title": " "}}
          ],
          "format": {"format_name": "matroska,webm", "duration": "500.0"}
        }"#;
        let p = parse(json).unwrap();
        let v = p.video.unwrap();
        assert_eq!((v.hdr, v.fps), (Some("hdr10"), Some(23.976)));
        // Az alapértelmezett sáv, és a TrueHD 32 bites mintaformátuma 24 értékes bit.
        let a = p.audio.unwrap();
        assert_eq!((a.index, a.codec.as_str(), a.channels, a.bits), (2, "truehd", 8, Some(24)));
        assert_eq!(p.chapters.len(), 2);
        assert_eq!(p.chapters[0], Chapter { start_ms: 0, end_ms: 245_500, title: Some("Só és szél".into()) });
        assert_eq!(p.chapters[1].title, None);
    }

    #[test]
    fn dolby_vision_es_veszteseges_hang() {
        let json = r#"{
          "streams": [
            {"index": 0, "codec_name": "hevc", "codec_type": "video", "width": 3840, "height": 2160,
             "color_transfer": "smpte2084", "side_data_list": [{"side_data_type": "DOVI configuration record"}]},
            {"index": 1, "codec_name": "aac", "codec_type": "audio", "sample_fmt": "fltp", "sample_rate": "44100", "channels": 2}
          ],
          "format": {"format_name": "mov,mp4,m4a,3gp,3g2,mj2", "duration": "212.4"}
        }"#;
        let p = parse(json).unwrap();
        assert_eq!(p.container, "mov");
        assert_eq!(p.video.unwrap().hdr, Some("dolby-vision"));
        assert_eq!(p.audio.unwrap().bits, None, "veszteséges kodeknél nincs bitmélység");
    }
}
