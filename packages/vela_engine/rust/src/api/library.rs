//! Fájlok, címkék, kimeneti eszközök.

use std::path::{Path, PathBuf};

use flutter_rust_bridge::frb;
use vela_engine::format::SampleKind;
use vela_engine::meta;

/// Egy forrás (fájl) hangformátuma.
#[derive(Debug, Clone)]
pub struct SourceFormat {
    /// Kodek rövid neve: `flac`, `alac`, `wav`, `aiff`, `dsf`, `dff` …
    pub codec: String,
    /// Rövid címke: „FLAC 24/96”, „DSD128”.
    pub label: String,
    /// PCM: mintavétel (Hz); DSD: bitráta csatornánként (Hz).
    pub sample_rate: u32,
    /// PCM bitmélység; DSD-nél `None` (1 bit).
    pub bits: Option<u32>,
    pub dsd: bool,
    pub channels: u16,
    pub duration_secs: Option<f64>,
}

impl SourceFormat {
    pub(crate) fn of(info: &vela_engine::StreamInfo) -> Self {
        let (bits, dsd) = match info.kind {
            SampleKind::Pcm { bits } => (Some(bits), false),
            SampleKind::Dsd { .. } => (None, true),
        };
        Self {
            codec: info.codec.clone(),
            label: info.label(),
            sample_rate: info.sample_rate,
            bits,
            dsd,
            channels: info.channels,
            duration_secs: info.duration_secs(),
        }
    }
}

/// Egy szám adatai a sorhoz: címkék, borító, formátum.
#[derive(Debug, Clone)]
pub struct TrackMeta {
    pub path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<u32>,
    /// Borítókép (JPEG / PNG bájtok), ha van a fájlban vagy a mappájában.
    pub cover: Option<Vec<u8>>,
    /// `None`, ha a fájl nem nyitható meg (a lejátszó ezt átugorja).
    pub format: Option<SourceFormat>,
    pub file_size: i64,
}

/// A szám címkéi, borítója és formátuma. A borító miatt nem azonnali: háttérszálon fut.
pub fn read_track(path: String) -> TrackMeta {
    let p = Path::new(&path);
    let tags = meta::read_tags(p).unwrap_or_else(|e| {
        log::debug!("címkék: {e}");
        meta::Tags { cover: p.parent().and_then(meta::folder_cover), ..Default::default() }
    });
    let format = vela_engine::open(p).ok().map(|s| SourceFormat::of(s.info()));
    TrackMeta {
        file_size: std::fs::metadata(p).map_or(0, |m| m.len() as i64),
        path,
        title: tags.title,
        artist: tags.artist,
        album: tags.album,
        album_artist: tags.album_artist,
        track: tags.track,
        disc: tags.disc,
        year: tags.year,
        cover: tags.cover.map(|c| c.data),
        format,
    }
}

/// Fájlok és mappák → a bennük lévő hangfájlok (mappákban rekurzívan, név szerint).
pub fn collect_audio_files(paths: Vec<String>) -> anyhow::Result<Vec<String>> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    Ok(vela_engine::source::collect_audio_files(&paths)?
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect())
}

/// Lejátszható hangfájl-e (kiterjesztés alapján).
#[frb(sync)]
pub fn is_audio_file(path: String) -> bool {
    vela_engine::source::is_audio_file(Path::new(&path))
}

/// Egy kimeneti eszköz.
#[derive(Debug, Clone)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    /// A Windows alapértelmezett kimenete.
    pub is_default: bool,
    /// ASIO-meghajtó (azonosítója `asio:`-szal kezdődik); egyébként WASAPI-eszköz.
    pub asio: bool,
    /// Androidon megjegyzés a kimenetről (pl. az USB DAC bit-perfect állapota).
    pub note: Option<String>,
}

/// Befordult-e az ASIO ebbe a buildbe (az ASIO SDK-val készült-e).
#[frb(sync)]
pub fn asio_available() -> bool {
    vela_engine::output::asio::AVAILABLE
}

/// A saját USB-meghajtó (Android) be- vagy kikapcsolása. Bekapcsolva az USB DAC-ot a Vela
/// közvetlenül hajtja meg (bit-perfect, a rendszer keverője nélkül); kikapcsolva a rendszer
/// útján szól. A következő megnyitott számtól érvényes.
#[frb(sync)]
pub fn set_usb_direct(enabled: bool) {
    vela_engine::output::usb::set_enabled(enabled);
}

/// A kimeneti eszköz hardveres hangereje (0,0–1,0), ha a DAC felkínálja; `None`: a hangerő a
/// DAC gombjával állítható (ASIO-meghajtónál mindig). Androidon a saját USB-meghajtó adja,
/// amíg a Vela használja a DAC-ot. [device]: az eszköz azonosítója vagy neve; `None` az
/// alapértelmezett.
pub fn device_volume(device: Option<String>) -> anyhow::Result<Option<f32>> {
    #[cfg(windows)]
    {
        if device.as_deref().is_some_and(vela_engine::output::is_asio_device) {
            return Ok(None);
        }
        Ok(vela_engine::output::wasapi::hardware_volume(device.as_deref())?)
    }
    #[cfg(target_os = "android")]
    {
        if !android_usb_route(device.as_deref()) {
            return Ok(None);
        }
        Ok(vela_engine::output::usb::volume())
    }
    #[cfg(not(any(windows, target_os = "android")))]
    {
        let _ = device;
        Ok(None)
    }
}

/// Androidon a kimenet a saját USB-meghajtón mehet-e (automatikus vagy USB kimenet).
#[cfg(target_os = "android")]
fn android_usb_route(device: Option<&str>) -> bool {
    matches!(device, None | Some("android:usb"))
}

/// Egy kimenet adatai a választóhoz (a felismert DAC jelöléséhez).
#[derive(Debug, Clone)]
pub struct DeviceProfile {
    /// `usb`, `display`, `spdif`, `bluetooth`, `virtual`, `internal`, `asio`, `android`.
    pub kind: String,
    /// Felismert DAC: külső USB-eszköz, kizárólagos módban legalább 88,2 kHz-cel.
    pub dac: bool,
    /// A legnagyobb bit-perfect mintavétel és bitmélység.
    pub max_rate: Option<u32>,
    pub max_bits: Option<u32>,
    /// DSD DoP-pal.
    pub dop: bool,
}

/// Az eszköz fajtája és képessége (lassú: formátum-próbák; eszközönként egyszer kérd).
pub fn device_profile(device: String) -> anyhow::Result<DeviceProfile> {
    #[cfg(windows)]
    {
        use vela_engine::output::wasapi::{self, DeviceKind};
        if vela_engine::output::is_asio_device(&device) {
            // Az ASIO-meghajtót a DAC gyártója adja: mindig a DAC-hoz tartozik.
            return Ok(DeviceProfile { kind: "asio".into(), dac: true, max_rate: None, max_bits: None, dop: false });
        }
        let p = wasapi::device_profile(Some(&device))?;
        let kind = match p.kind {
            DeviceKind::Usb => "usb",
            DeviceKind::Display => "display",
            DeviceKind::Spdif => "spdif",
            DeviceKind::Bluetooth => "bluetooth",
            DeviceKind::Virtual => "virtual",
            DeviceKind::Internal => "internal",
        };
        Ok(DeviceProfile { kind: kind.into(), dac: p.is_dac(), max_rate: p.max_rate, max_bits: p.max_bits.map(u32::from), dop: p.dop })
    }
    #[cfg(not(windows))]
    {
        let dac = device.contains("usb");
        Ok(DeviceProfile { kind: if dac { "usb" } else { "android" }.into(), dac, max_rate: None, max_bits: None, dop: false })
    }
}

/// Egy sor a DAC-adatlapon.
#[derive(Debug, Clone)]
pub struct DacInfoRow {
    pub label: String,
    pub value: String,
}

/// A kimenet (DAC) adatlapja: mit tud, és hogyan hajtja a Vela. Üres, ha nincs mit mondani.
/// Lassú lehet (formátum-próbák; Androidon a DAC egy pillanatra megnyílik), egyszer kérd.
pub fn dac_info(device: Option<String>) -> anyhow::Result<Vec<DacInfoRow>> {
    let rows = dac_rows(device)?;
    Ok(rows.into_iter().map(|r| DacInfoRow { label: r.label, value: r.value }).collect())
}

#[cfg(windows)]
fn dac_rows(device: Option<String>) -> anyhow::Result<Vec<vela_engine::output::dacinfo::InfoRow>> {
    use vela_engine::output::dacinfo::{self, row};
    use vela_engine::output::wasapi::{self, DeviceKind};
    let id = device.as_deref();
    if id.is_some_and(vela_engine::output::is_asio_device) {
        let name = id.unwrap_or_default().trim_start_matches("asio:").to_owned();
        return Ok(vec![
            row("Eszköz", name),
            row("Hajtás", "ASIO: a DAC gyártójának meghajtója, bit-perfect"),
            row("DSD", "natívan, ha a meghajtó tudja (különben DoP)"),
            row("Hangerő", "a DAC gombjával vagy a gyártó programjában"),
        ]);
    }
    let (info, list) = wasapi::probe_capabilities(id, 2)?;
    let profile = wasapi::device_profile(id)?;
    let kind = match profile.kind {
        DeviceKind::Usb => "USB",
        DeviceKind::Display => "HDMI / DisplayPort",
        DeviceKind::Spdif => "S/PDIF (optikai vagy koax)",
        DeviceKind::Bluetooth => "Bluetooth",
        DeviceKind::Virtual => "virtuális eszköz",
        DeviceKind::Internal => "beépített",
    };
    let rates: Vec<u32> = list.iter().map(|(r, _)| *r).collect();
    let bits: Vec<u16> = list.iter().map(|(_, f)| f.valid_bits).collect();
    let volume = match wasapi::hardware_volume(id).ok().flatten() {
        Some(v) => format!("hardveres, most {}%", (v * 100.0).round()),
        None => "nincs: a DAC gombjával állítható".into(),
    };
    Ok(vec![
        row("Eszköz", info.name),
        row("Kapcsolat", kind),
        row("Hajtás", "WASAPI kizárólagos mód: bit-perfect, a Windows keverője nélkül"),
        row("Mintavételek", dacinfo::rates(&rates)),
        row("Bitmélység", if bits.is_empty() { "nincs adat".into() } else { dacinfo::bits(&bits) }),
        row("DSD", dacinfo::dop_levels(&rates).unwrap_or_else(|| "nincs".into())),
        row("Hangerő", volume),
    ])
}

#[cfg(target_os = "android")]
fn dac_rows(device: Option<String>) -> anyhow::Result<Vec<vela_engine::output::dacinfo::InfoRow>> {
    if !android_usb_route(device.as_deref()) {
        return Ok(Vec::new());
    }
    Ok(vela_engine::output::usb::info().unwrap_or_default())
}

#[cfg(not(any(windows, target_os = "android")))]
fn dac_rows(_device: Option<String>) -> anyhow::Result<Vec<vela_engine::output::dacinfo::InfoRow>> {
    Ok(Vec::new())
}

/// A hardveres hangerő beállítása (0,0–1,0); a jel bit-perfect marad.
pub fn set_device_volume(device: Option<String>, level: f32) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        Ok(vela_engine::output::wasapi::set_hardware_volume(device.as_deref(), level)?)
    }
    #[cfg(target_os = "android")]
    {
        if !android_usb_route(device.as_deref()) {
            anyhow::bail!("ezen a kimeneten a hangerő a telefonon állítható");
        }
        Ok(vela_engine::output::usb::set_volume(level)?)
    }
    #[cfg(not(any(windows, target_os = "android")))]
    {
        let _ = (device, level);
        anyhow::bail!("ezen a rendszeren a hangerő a DAC-on állítható")
    }
}

/// Az aktív kimeneti eszközök, utánuk a telepített ASIO-meghajtók.
pub fn list_devices() -> anyhow::Result<Vec<AudioDevice>> {
    #[cfg(windows)]
    {
        let wasapi = vela_engine::output::wasapi::list_devices()?
            .into_iter()
            .map(|d| AudioDevice { id: d.id, name: d.name, is_default: d.is_default, asio: false, note: None });
        // Ha az ASIO-meghajtók listája nem olvasható, attól még a WASAPI-eszközök kellenek.
        let asio = vela_engine::output::asio::list_devices().unwrap_or_else(|e| {
            log::warn!("ASIO-meghajtók: {e}");
            Vec::new()
        });
        Ok(wasapi
            .chain(asio.into_iter().map(|d| AudioDevice { id: d.id, name: d.name, is_default: false, asio: true, note: None }))
            .collect())
    }
    #[cfg(target_os = "android")]
    {
        use vela_engine::output::aaudio;
        Ok(aaudio::outputs()
            .into_iter()
            .map(|o| AudioDevice {
                id: format!("{}{}", aaudio::DEVICE_PREFIX, o.kind),
                name: o.name,
                is_default: false,
                asio: false,
                note: (!o.note.is_empty()).then_some(o.note),
            })
            .collect())
    }
    #[cfg(not(any(windows, target_os = "android")))]
    {
        Ok(Vec::new())
    }
}
