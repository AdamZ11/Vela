//! Memóriába író kimenet: amit a lejátszó az eszköznek küldene, azt eltárolja. Tesztekhez:
//! így hardver nélkül ellenőrizhető, hogy pontosan mi menne a DAC-ra (hézagmentesség,
//! tekerés, formátumváltás).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{DeviceInfo, OpenFormat, OutputBackend, OutputStream, StreamSpec};
use crate::pack;
use crate::{Error, Result};

/// Egy esemény a kimeneten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    Opened(OpenFormat),
    Data(Vec<u8>),
    Closed,
}

#[derive(Clone, Default)]
pub struct MemoryBackend {
    log: Arc<Mutex<Vec<Recorded>>>,
    /// Ezeket a mintavételeket „nem támogatja” az eszköz.
    pub refuse_rates: Vec<u32>,
    pub buffer_frames: usize,
    /// Ha meg van adva, az írás ennyiszeres sebességű valós időt szimulál (egyébként azonnali).
    pub pace: Option<f64>,
    /// A DSD-t natívan fogadja (mint egy ASIO DSD-módú meghajtó), DoP helyett.
    pub native_dsd: bool,
    /// Megosztott módú kimenet ezzel a formátummal (mint az Android keverője): a DSD-t PCM-mé
    /// kell alakítani, a nagyobb bitmélység ditherrel csökken.
    pub shared: Option<pack::DeviceFormat>,
    /// Legfeljebb ennyi csatornát fogad (mint egy sztereó DAC); a többit a motor keveri le.
    pub max_channels: Option<u16>,
}

impl MemoryBackend {
    pub fn new() -> Self {
        Self { buffer_frames: 1024, ..Default::default() }
    }

    /// Az eddig rögzített események.
    pub fn log(&self) -> Vec<Recorded> {
        self.log.lock().unwrap().clone()
    }

    /// Az összes kiírt bájt egymás után.
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for r in self.log.lock().unwrap().iter() {
            if let Recorded::Data(d) = r {
                out.extend_from_slice(d);
            }
        }
        out
    }

    /// Megnyitások listája.
    pub fn opens(&self) -> Vec<OpenFormat> {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter_map(|r| if let Recorded::Opened(f) = r { Some(*f) } else { None })
            .collect()
    }
}

impl OutputBackend for MemoryBackend {
    fn negotiate(&self, spec: &StreamSpec) -> Result<OpenFormat> {
        if self.refuse_rates.contains(&spec.rate) {
            return Err(Error::FormatNotSupported(format!("{} Hz", spec.rate)));
        }
        if let Some(f) = self.shared {
            if spec.dop {
                return Err(Error::FormatNotSupported("a keverőn át csak PCM mehet".into()));
            }
            return Ok(OpenFormat::pcm(spec.rate, spec.channels, f, false).into_shared());
        }
        if let Some(max) = self.max_channels
            && spec.channels > max
            && !spec.dop
        {
            let f = pack::candidates(16)[0];
            return Ok(OpenFormat::pcm(spec.rate, max, f, false).into_downmix(spec.channels));
        }
        let format = pack::candidates(spec.bits)
            .into_iter()
            .next()
            .ok_or_else(|| Error::FormatNotSupported(spec.to_string()))?;
        if spec.dop && self.native_dsd {
            return Ok(OpenFormat::native(spec.rate * 16, spec.channels));
        }
        Ok(OpenFormat::pcm(spec.rate, spec.channels, format, spec.dop))
    }

    fn open(&self, format: &OpenFormat) -> Result<(Box<dyn OutputStream>, DeviceInfo)> {
        self.log.lock().unwrap().push(Recorded::Opened(*format));
        let info = DeviceInfo { id: "memory".into(), name: "Memória".into(), is_default: true };
        let stream = MemoryStream {
            log: self.log.clone(),
            buffer: self.buffer_frames,
            bpf: format.bytes_per_frame(),
            rate: format.rate,
            pace: self.pace,
        };
        Ok((Box::new(stream), info))
    }

    fn convert_dsd(&self, spec: &StreamSpec) -> bool {
        spec.dop && self.shared.is_some()
    }
}

struct MemoryStream {
    log: Arc<Mutex<Vec<Recorded>>>,
    buffer: usize,
    bpf: usize,
    rate: u32,
    pace: Option<f64>,
}

impl OutputStream for MemoryStream {
    fn buffer_frames(&self) -> usize {
        self.buffer
    }

    fn realtime(&self) -> bool {
        false
    }

    fn wait(&mut self, timeout: Duration) -> Result<()> {
        // Nincs valódi óra: egy rövid szünet, hogy a többi szál is szóhoz jusson.
        std::thread::sleep(timeout.min(Duration::from_millis(1)));
        Ok(())
    }

    fn available(&mut self) -> Result<usize> {
        Ok(self.buffer)
    }

    fn padding(&mut self) -> Result<usize> {
        Ok(0)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        assert_eq!(bytes.len() % self.bpf, 0, "csak egész keretek");
        assert!(bytes.len() / self.bpf <= self.buffer, "több, mint amennyi elfér");
        if !bytes.is_empty() {
            self.log.lock().unwrap().push(Recorded::Data(bytes.to_vec()));
            if let Some(speed) = self.pace {
                let secs = (bytes.len() / self.bpf) as f64 / f64::from(self.rate) / speed;
                std::thread::sleep(Duration::from_secs_f64(secs));
            }
        }
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Drop for MemoryStream {
    fn drop(&mut self) {
        if let Ok(mut log) = self.log.lock() {
            log.push(Recorded::Closed);
        }
    }
}
