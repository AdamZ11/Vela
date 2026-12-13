//! Windows kimenet: WASAPI kizárólagos mód (exclusive, eseményvezérelt).
//!
//! Kizárólagos módban a Windows keverője kimarad: amit a pufferbe írunk, az változatlanul
//! jut el a meghajtóig és a DAC-ig. A formátumot a forrás határozza meg (mintavétel,
//! bitmélység); ha a DAC nem támogatja, **nem** mintavételezünk át, hanem hibát adunk – az
//! átalakítás már nem lenne bit-perfect.
//!
//! Eseményvezérelt kizárólagos módban minden eseménynél pontosan egy teljes puffert kell
//! írni ([`OutputStream::available`] mindig a teljes pufferméret).

use std::time::Duration;

use wasapi::{
    AudioClient, AudioRenderClient, Device, DeviceEnumerator, DeviceState, Direction, Handle, SampleType,
    StreamMode, WasapiError, WaveFormat, calculate_period_100ns, initialize_mta,
};

use super::{DeviceInfo, OpenFormat, OutputBackend, OutputStream, StreamSpec};
use crate::pack::{self, DeviceFormat};
use crate::{Error, Result};

// IAudioClient::Initialize hibakódok (audioclient.h).
const AUDCLNT_E_UNSUPPORTED_FORMAT: u32 = 0x8889_0008;
const AUDCLNT_E_DEVICE_IN_USE: u32 = 0x8889_000A;
const AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED: u32 = 0x8889_000E;
const AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED: u32 = 0x8889_0019;
/// Megosztott módban a puffer hossza (100 ns egységben): 100 ms.
const SHARED_BUFFER_HNS: i64 = 1_000_000;

fn com_init() {
    // S_FALSE (már inicializálva) is rendben van; más szálmodell esetén a hívások hibáznak.
    let _ = initialize_mta();
}

fn win_err(e: WasapiError) -> Error {
    if let WasapiError::Windows(w) = &e {
        match w.code().0 as u32 {
            AUDCLNT_E_DEVICE_IN_USE => return Error::DeviceInUse,
            AUDCLNT_E_UNSUPPORTED_FORMAT => return Error::FormatNotSupported("a meghajtó elutasította".into()),
            AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED => {
                return Error::Output(
                    "A kizárólagos mód nincs engedélyezve ennél az eszköznél (Windows hangbeállítások → \
                     az eszköz tulajdonságai → Speciális → „Az alkalmazások kizárólagos irányítást kaphatnak”)."
                        .into(),
                );
            }
            _ => {}
        }
    }
    Error::Output(e.to_string())
}

/// Az aktív kimeneti eszközök.
pub fn list_devices() -> Result<Vec<DeviceInfo>> {
    com_init();
    let enumerator = DeviceEnumerator::new().map_err(win_err)?;
    let default_id = enumerator.get_default_device(Direction::Render).and_then(|d| d.get_id()).ok();
    let mut out = Vec::new();
    for dev in &enumerator.get_device_collection(Direction::Render).map_err(win_err)? {
        let dev = dev.map_err(win_err)?;
        if !matches!(dev.get_state(), Ok(DeviceState::Active)) {
            continue;
        }
        let id = dev.get_id().map_err(win_err)?;
        out.push(DeviceInfo {
            is_default: default_id.as_deref() == Some(id.as_str()),
            name: dev.get_friendlyname().map_err(win_err)?,
            id,
        });
    }
    Ok(out)
}

/// Eszköz keresése a név részlete alapján (kis- és nagybetű nem számít); `None` = alapértelmezett.
fn find_device(query: Option<&str>) -> Result<(Device, DeviceInfo)> {
    com_init();
    let enumerator = DeviceEnumerator::new().map_err(win_err)?;
    let default_id = enumerator.get_default_device(Direction::Render).and_then(|d| d.get_id()).ok();
    let needle = query.map(str::to_lowercase);
    for dev in &enumerator.get_device_collection(Direction::Render).map_err(win_err)? {
        let dev = dev.map_err(win_err)?;
        if !matches!(dev.get_state(), Ok(DeviceState::Active)) {
            continue;
        }
        let id = dev.get_id().map_err(win_err)?;
        let name = dev.get_friendlyname().map_err(win_err)?;
        let is_default = default_id.as_deref() == Some(id.as_str());
        let hit = match &needle {
            Some(n) => name.to_lowercase().contains(n) || id.to_lowercase() == *n,
            None => is_default,
        };
        if hit {
            return Ok((dev, DeviceInfo { id, name, is_default }));
        }
    }
    Err(Error::DeviceNotFound(query.unwrap_or("alapértelmezett").into()))
}

fn wave_format(rate: u32, channels: u16, fmt: DeviceFormat) -> WaveFormat {
    WaveFormat::new(
        usize::from(fmt.container_bits),
        usize::from(fmt.valid_bits),
        SampleType::Int,
        rate as usize,
        usize::from(channels),
        None,
    )
}

/// A WASAPI kimenet egy kiválasztott eszközön.
#[derive(Debug, Clone, Default)]
pub struct WasapiBackend {
    /// Eszköz neve (részlet) vagy azonosítója; `None` = az alapértelmezett eszköz.
    pub device: Option<String>,
}

impl WasapiBackend {
    pub fn new(device: Option<String>) -> Self {
        Self { device }
    }
}

impl OutputBackend for WasapiBackend {
    fn negotiate(&self, spec: &StreamSpec) -> Result<OpenFormat> {
        let (device, _) = find_device(self.device.as_deref())?;
        let client = device.get_iaudioclient().map_err(win_err)?;
        let mut tried = Vec::new();
        for fmt in pack::candidates(spec.bits) {
            let wf = wave_format(spec.rate, spec.channels, fmt);
            match client.is_supported_exclusive_with_quirks(&wf) {
                Ok(acc)
                    if acc.get_samplespersec() == spec.rate
                        && acc.get_bitspersample() == fmt.container_bits
                        && acc.get_validbitspersample() == fmt.valid_bits =>
                {
                    return Ok(OpenFormat::pcm(spec.rate, spec.channels, fmt, spec.dop));
                }
                _ => tried.push(fmt.label()),
            }
        }
        // Kizárólagos módban egyik formátum sem megy (pl. HDMI vagy Bluetooth, amelyik nem tud
        // 44,1 kHz-et, vagy a kizárólagos mód tiltva van): a Windows keverőjén át szól, nem
        // bit-perfect módon. DoP így nem mehet (a keverő tönkretenné a jelölőket).
        if !spec.dop
            && let Some(fmt) = pack::candidates(spec.bits).into_iter().next()
        {
            log::warn!("WASAPI: kizárólagos módban nem megy ({spec}; próbált: {}), megosztott mód", tried.join(", "));
            return Ok(OpenFormat::pcm(spec.rate, spec.channels, fmt, false).into_shared());
        }
        Err(Error::FormatNotSupported(format!("{spec} (próbált: {})", tried.join(", "))))
    }

    fn open(&self, format: &OpenFormat) -> Result<(Box<dyn OutputStream>, DeviceInfo)> {
        let (device, info) = find_device(self.device.as_deref())?;
        let wf = wave_format(format.rate, format.channels, format.format);

        // Az alapértelmezett periódussal; igazítatlan puffer esetén a Microsoft által leírt
        // módon újrapróbáljuk.
        let mut client = device.get_iaudioclient().map_err(win_err)?;
        if format.shared {
            // A Windows keverője alakítja át (mintavétel, bitmélység): nem bit-perfect.
            client
                .initialize_client(&wf, Direction::Render, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: SHARED_BUFFER_HNS }, None)
                .map_err(win_err)?;
            let event = client.set_get_eventhandle().map_err(win_err)?;
            let render = client.get_audiorenderclient().map_err(win_err)?;
            let buffer = client.get_buffer_size().map_err(win_err)? as usize;
            log::info!("WASAPI megosztott (keverőn át): {} · {} · puffer {} keret", info.name, format, buffer);
            return Ok((Box::new(WasapiStream { client, render, event, buffer, running: false }), info));
        }
        let (def_period, _min_period) = client.get_device_period().map_err(win_err)?;
        match client.initialize_client(&wf, Direction::Render, StreamMode::EventsExclusive { period_hns: def_period }, None) {
            Ok(()) => {}
            Err(WasapiError::Windows(w)) if w.code().0 as u32 == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED => {
                let frames = client.get_buffer_size().map_err(win_err)?;
                let aligned = calculate_period_100ns(i64::from(frames), i64::from(format.rate));
                client = device.get_iaudioclient().map_err(win_err)?;
                client
                    .initialize_client(&wf, Direction::Render, StreamMode::EventsExclusive { period_hns: aligned }, None)
                    .map_err(win_err)?;
            }
            Err(e) => return Err(win_err(e)),
        }
        let event = client.set_get_eventhandle().map_err(win_err)?;
        let render = client.get_audiorenderclient().map_err(win_err)?;
        let buffer = client.get_buffer_size().map_err(win_err)? as usize;
        log::info!(
            "WASAPI kizárólagos: {} · {} · puffer {} keret ({:.1} ms)",
            info.name,
            format,
            buffer,
            buffer as f64 * 1000.0 / f64::from(format.rate)
        );
        Ok((Box::new(WasapiStream { client, render, event, buffer, running: false }), info))
    }
}

struct WasapiStream {
    client: AudioClient,
    render: AudioRenderClient,
    event: Handle,
    buffer: usize,
    running: bool,
}

impl OutputStream for WasapiStream {
    fn buffer_frames(&self) -> usize {
        self.buffer
    }

    fn wait(&mut self, timeout: Duration) -> Result<()> {
        match self.event.wait_for_event(timeout.as_millis() as u32) {
            Ok(()) | Err(WasapiError::EventTimeout) => Ok(()),
            Err(e) => Err(win_err(e)),
        }
    }

    fn available(&mut self) -> Result<usize> {
        Ok(self.client.get_available_space_in_frames().map_err(win_err)? as usize)
    }

    fn padding(&mut self) -> Result<usize> {
        Ok(self.client.get_current_padding().map_err(win_err)? as usize)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.render.write_to_device(bytes, None).map_err(win_err)
    }

    fn start(&mut self) -> Result<()> {
        self.client.start_stream().map_err(win_err)?;
        self.running = true;
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        if self.running {
            self.client.stop_stream().map_err(win_err)?;
            self.running = false;
        }
        Ok(())
    }
}

impl Drop for WasapiStream {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

/// A kizárólagos módban elfogadott PCM formátumok egy eszközön (képességfelmérés).
pub fn probe_capabilities(device_query: Option<&str>, channels: usize) -> Result<(DeviceInfo, Vec<(u32, DeviceFormat)>)> {
    const RATES: [u32; 12] = [
        44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000, 705_600, 768_000, 1_411_200, 1_536_000,
    ];
    let (device, info) = find_device(device_query)?;
    let client = device.get_iaudioclient().map_err(win_err)?;
    let mut supported = Vec::new();
    for rate in RATES {
        for fmt in [DeviceFormat::new(16, 16), DeviceFormat::new(24, 24), DeviceFormat::new(32, 24), DeviceFormat::new(32, 32)] {
            let wf = wave_format(rate, channels as u16, fmt);
            if let Ok(acc) = client.is_supported_exclusive_with_quirks(&wf)
                && acc.get_samplespersec() == rate
                && acc.get_validbitspersample() == fmt.valid_bits
            {
                supported.push((rate, fmt));
            }
        }
    }
    Ok((info, supported))
}
