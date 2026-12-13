//! Windows kimenet: WASAPI kizárólagos mód (exclusive, eseményvezérelt).
//!
//! Kizárólagos módban a Windows keverője kimarad: amit a pufferbe írunk, az változatlanul
//! jut el a meghajtóig és a DAC-ig. A formátumot a forrás határozza meg (mintavétel,
//! bitmélység); ha a DAC nem támogatja, **nem** mintavételezünk át, hanem hibát adunk – az
//! átalakítás már nem lenne bit-perfect.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use wasapi::{
    Device, DeviceEnumerator, DeviceState, Direction, SampleType, StreamMode, WasapiError, WaveFormat,
    calculate_period_100ns, initialize_mta,
};

use super::feeder::Feeder;
use super::{DeviceInfo, PlaybackReport, Progress};
use crate::bitperfect::{self, PathFacts};
use crate::pack::{self, DeviceFormat};
use crate::source::AudioSource;
use crate::{Error, Result};

// IAudioClient::Initialize hibakódok (audioclient.h).
const AUDCLNT_E_UNSUPPORTED_FORMAT: u32 = 0x8889_0008;
const AUDCLNT_E_DEVICE_IN_USE: u32 = 0x8889_000A;
const AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED: u32 = 0x8889_000E;
const AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED: u32 = 0x8889_0019;

/// DoP előtt és után ennyi DSD csend, hogy a DAC biztosan DSD módban legyen az első hangnál.
const DOP_PREROLL: Duration = Duration::from_millis(50);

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
    let default_id = enumerator
        .get_default_device(Direction::Render)
        .and_then(|d| d.get_id())
        .ok();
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

/// Melyik eszközformátumot fogadja el a DAC kizárólagos módban ehhez a forráshoz.
fn negotiate(device: &Device, bits: u32, rate: u32, channels: usize) -> Result<(DeviceFormat, WaveFormat)> {
    let client = device.get_iaudioclient().map_err(win_err)?;
    let mut tried = Vec::new();
    for fmt in pack::candidates(bits) {
        let wf = WaveFormat::new(
            usize::from(fmt.container_bits),
            usize::from(fmt.valid_bits),
            SampleType::Int,
            rate as usize,
            channels,
            None,
        );
        match client.is_supported_exclusive_with_quirks(&wf) {
            Ok(accepted)
                if accepted.get_samplespersec() == rate
                    && accepted.get_bitspersample() == fmt.container_bits
                    && accepted.get_validbitspersample() == fmt.valid_bits =>
            {
                return Ok((fmt, accepted));
            }
            _ => tried.push(fmt.label()),
        }
    }
    Err(Error::FormatNotSupported(format!(
        "{rate} Hz, {channels} csatorna (próbált: {})",
        tried.join(", ")
    )))
}

/// Lejátszási beállítások.
#[derive(Debug, Clone, Default)]
pub struct PlayOptions {
    /// Eszköz neve (részlet) vagy azonosítója; `None` = alapértelmezett eszköz.
    pub device: Option<String>,
    /// Legfeljebb ennyi másodperc (teszteléshez).
    pub max_secs: Option<f64>,
}

/// Lejátszás kizárólagos módban, a forrás végéig vagy amíg a `stop` igaz nem lesz.
/// Blokkol; a hívó külön szálon futtassa.
pub fn play_exclusive(
    source: &mut dyn AudioSource,
    opts: &PlayOptions,
    stop: &AtomicBool,
    mut on_progress: impl FnMut(Progress),
) -> Result<PlaybackReport> {
    com_init();
    let info = source.info().clone();
    let (device, dev_info) = find_device(opts.device.as_deref())?;

    // Formátum-egyeztetés: a forrás (DoP-nál a DoP) mintavételén és bitmélységén.
    let probe_bits = match info.kind {
        crate::SampleKind::Pcm { bits } => bits,
        crate::SampleKind::Dsd { .. } => 24,
    };
    let rate = match info.kind {
        crate::SampleKind::Pcm { .. } => info.sample_rate,
        crate::SampleKind::Dsd { rate } => crate::dop::pcm_rate(rate),
    };
    let channels = usize::from(info.channels);
    let (dev_fmt, wave_fmt) = negotiate(&device, probe_bits, rate, channels)?;

    let mut feeder = Feeder::new(source, dev_fmt, opts.max_secs)?;
    let bpf = feeder.bytes_per_frame();
    debug_assert_eq!(bpf as u32, wave_fmt.get_blockalign());

    // Kliens inicializálása az alapértelmezett periódussal; igazítatlan puffer esetén a
    // Microsoft által leírt módon újrapróbáljuk.
    let mut client = device.get_iaudioclient().map_err(win_err)?;
    let (def_period, _min_period) = client.get_device_period().map_err(win_err)?;
    let mode = StreamMode::EventsExclusive { period_hns: def_period };
    match client.initialize_client(&wave_fmt, Direction::Render, mode, None) {
        Ok(()) => {}
        Err(WasapiError::Windows(w)) if w.code().0 as u32 == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED => {
            let frames = client.get_buffer_size().map_err(win_err)?;
            let aligned = calculate_period_100ns(i64::from(frames), i64::from(rate));
            client = device.get_iaudioclient().map_err(win_err)?;
            client
                .initialize_client(&wave_fmt, Direction::Render, StreamMode::EventsExclusive { period_hns: aligned }, None)
                .map_err(win_err)?;
        }
        Err(e) => return Err(win_err(e)),
    }
    let event = client.set_get_eventhandle().map_err(win_err)?;
    let render = client.get_audiorenderclient().map_err(win_err)?;
    let buffer_frames = client.get_buffer_size().map_err(win_err)? as usize;

    log::info!(
        "WASAPI kizárólagos: {} · {} Hz · {} · puffer {} keret ({:.1} ms)",
        dev_info.name,
        rate,
        dev_fmt.label(),
        buffer_frames,
        buffer_frames as f64 * 1000.0 / f64::from(rate)
    );

    let transport = feeder.transport();
    let is_dop = matches!(transport, crate::bitperfect::Transport::Dop);
    let mut buf = Vec::with_capacity(buffer_frames * bpf);
    let mut real_frames: u64 = 0;
    let mut written_frames: u64 = 0;

    // Kezdő feltöltés: DoP-nál előtte DSD csend.
    let preroll_total = if is_dop { (DOP_PREROLL.as_secs_f64() * f64::from(rate)) as u64 } else { 0 };
    let mut preroll = preroll_total as usize;
    let write = |feeder: &mut Feeder<'_>, frames: usize, preroll: &mut usize, buf: &mut Vec<u8>| -> Result<u64> {
        buf.clear();
        let silent = (*preroll).min(frames);
        if silent > 0 {
            feeder.silence(silent, buf)?;
            *preroll -= silent;
        }
        let real = feeder.fill(frames - silent, buf)?;
        render.write_to_device(buf, None).map_err(win_err)?;
        Ok(real as u64)
    };

    let avail = client.get_available_space_in_frames().map_err(win_err)? as usize;
    real_frames += write(&mut feeder, avail, &mut preroll, &mut buf)?;
    written_frames += avail as u64;
    client.start_stream().map_err(win_err)?;

    let mut last_report = Instant::now();
    let mut stopped = false;
    loop {
        if stop.load(Ordering::Relaxed) {
            stopped = true;
            break;
        }
        event.wait_for_event(2000).map_err(|e| Error::Output(format!("a kimenet nem válaszol: {e}")))?;
        let avail = client.get_available_space_in_frames().map_err(win_err)? as usize;
        if avail == 0 {
            continue;
        }
        if feeder.finished() {
            // Vége: csenddel töltünk, amíg minden valódi keret le nem játszódott.
            let padding = client.get_current_padding().map_err(win_err)? as u64;
            if written_frames.saturating_sub(padding) >= preroll_total + real_frames {
                break;
            }
            buf.clear();
            feeder.silence(avail, &mut buf)?;
            render.write_to_device(&buf, None).map_err(win_err)?;
            written_frames += avail as u64;
            continue;
        }
        real_frames += write(&mut feeder, avail, &mut preroll, &mut buf)?;
        written_frames += avail as u64;

        if last_report.elapsed() >= Duration::from_millis(250) {
            last_report = Instant::now();
            let padding = client.get_current_padding().map_err(win_err)? as u64;
            let played = written_frames.saturating_sub(padding);
            on_progress(Progress {
                played_secs: played.saturating_sub(preroll_total) as f64 / f64::from(rate),
            });
        }
    }
    client.stop_stream().map_err(win_err)?;

    let verdict = bitperfect::evaluate(&PathFacts {
        source_kind: info.kind,
        source_rate: info.sample_rate,
        transport: transport.clone(),
        exclusive: true,
        software_volume_unity: true,
        eq_active: false,
        replaygain_active: false,
        automix_transition: false,
    });

    Ok(PlaybackReport {
        device: dev_info,
        rate,
        format: dev_fmt,
        transport,
        verdict,
        frames: real_frames,
        stopped,
    })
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
        for fmt in pack::candidates(16) {
            let wf = WaveFormat::new(
                usize::from(fmt.container_bits),
                usize::from(fmt.valid_bits),
                SampleType::Int,
                rate as usize,
                channels,
                None,
            );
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
