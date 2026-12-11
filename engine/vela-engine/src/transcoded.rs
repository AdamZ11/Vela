//! Átkódolt szám a szerverről (mobilnet, `format=` paraméterrel). A hang sorban jön
//! ([`StreamBytes`]); tekeréskor új kérés indul a `start` paraméterrel (ms), és a forrás onnan
//! folytatódik. A hosszt a szerver fejlécben adja meg (a folyamból nem derül ki előre).

use crate::format::StreamInfo;
use crate::http::{HttpOptions, Remote, StreamBytes};
use crate::source::{AudioSource, Chunk};
use crate::{Error, Result};

pub struct Transcoded {
    url: String,
    http: HttpOptions,
    inner: Box<dyn AudioSource>,
    info: StreamInfo,
    at_end: bool,
}

impl Transcoded {
    pub fn new(bytes: StreamBytes, url: &str, http: &HttpOptions) -> Result<Self> {
        let duration_ms = bytes.duration_ms();
        let inner = crate::source::open_bytes(Box::new(bytes), None, url)?;
        let mut info = inner.info().clone();
        if let Some(ms) = duration_ms {
            info.total_frames = Some(ms * u64::from(info.sample_rate) / 1000);
        }
        Ok(Self { url: url.to_owned(), http: http.clone(), inner, info, at_end: false })
    }
}

impl AudioSource for Transcoded {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn next_chunk(&mut self) -> Result<Option<Chunk<'_>>> {
        if self.at_end {
            return Ok(None);
        }
        self.inner.next_chunk()
    }

    fn seek(&mut self, frame: u64) -> Result<u64> {
        if let Some(total) = self.info.total_frames
            && frame >= total
        {
            self.at_end = true;
            return Ok(total);
        }
        self.at_end = false;
        let rate = u64::from(self.info.sample_rate);
        let ms = frame * 1000 / rate;
        let url = with_start(&self.url, ms);
        let bytes = match crate::http::open(&url, &self.http)? {
            Remote::Stream(s) => s,
            Remote::File(_) => return Err(Error::Network(format!("{url}: átkódolt folyam helyett fájl jött"))),
        };
        let inner = crate::source::open_bytes(Box::new(bytes), None, &url)?;
        let (a, b) = (inner.info(), &self.info);
        if a.sample_rate != b.sample_rate || a.channels != b.channels || a.kind != b.kind {
            return Err(Error::Decode("tekerés: az átkódolt formátum megváltozott".into()));
        }
        self.inner = inner;
        Ok(ms * rate / 1000)
    }
}

/// A cím a `start` paraméterrel (a régi `start` helyett).
fn with_start(url: &str, ms: u64) -> String {
    let (base, query) = url.split_once('?').unwrap_or((url, ""));
    let mut params: Vec<&str> = query.split('&').filter(|p| !p.is_empty() && !p.starts_with("start=")).collect();
    let start = format!("start={ms}");
    params.push(&start);
    format!("{base}?{}", params.join("&"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::feeder::tests::wav;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const RATE: u32 = 8000;
    const SECS: u32 = 2;

    /// Kis „átkódoló” szerver: 24 bites sztereó WAV-ot küld `Range` nélkül, a `start` (ms)
    /// helyétől; a bal csatorna mintája a keret sorszáma. Feljegyzi a kért `start`-okat.
    fn serve() -> (String, Arc<Mutex<Vec<u64>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/api/tracks/7/stream?format=flac", listener.local_addr().unwrap());
        let starts = Arc::new(Mutex::new(Vec::new()));
        let st = starts.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let st = st.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(stream.try_clone().unwrap());
                    let mut first = String::new();
                    r.read_line(&mut first).unwrap();
                    loop {
                        let mut line = String::new();
                        if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                    }
                    let start: u64 = first.split("start=").nth(1).and_then(|v| v.split([' ', '&']).next()).map_or(0, |v| v.parse().unwrap());
                    st.lock().unwrap().push(start);
                    let from = (start * u64::from(RATE) / 1000) as i32;
                    let total = (RATE * SECS) as i32;
                    let samples: Vec<i32> = (from..total).flat_map(|i| [i, -i]).collect();
                    let body = wav(RATE, 24, &samples);
                    let left = u64::from(SECS) * 1000 - start;
                    let head = format!(
                        "HTTP/1.1 200 OK\r\naccept-ranges: none\r\nx-vela-format: FLAC 24/8\r\nx-vela-duration-ms: {left}\r\ntransfer-encoding: chunked\r\n\r\n"
                    );
                    let mut w = stream;
                    let _ = w.write_all(head.as_bytes());
                    for chunk in body.chunks(1000) {
                        if w.write_all(format!("{:x}\r\n", chunk.len()).as_bytes()).and_then(|_| w.write_all(chunk)).and_then(|_| w.write_all(b"\r\n")).is_err() {
                            return;
                        }
                    }
                    let _ = w.write_all(b"0\r\n\r\n");
                });
            }
        });
        (url, starts)
    }

    fn first_left(src: &mut dyn AudioSource) -> i32 {
        match src.next_chunk().unwrap() {
            Some(Chunk::Pcm(s)) => s[0],
            _ => panic!("nincs hang"),
        }
    }

    #[test]
    fn sorban_jon_es_tekereskor_uj_kerest_indit() {
        let (url, starts) = serve();
        let http = crate::http::tests::opts();
        let mut src = crate::source::open_location(&crate::input::Location::Url(url), &http).unwrap();
        assert_eq!(src.info().sample_rate, RATE);
        assert_eq!(src.info().total_frames, Some(u64::from(RATE * SECS)));
        assert_eq!(first_left(src.as_mut()), 0);
        // Tekerés 1,5 s-ra: új kérés `start=1500`-zal, onnan folytatódik.
        assert_eq!(src.seek(u64::from(RATE) * 3 / 2).unwrap(), u64::from(RATE) * 3 / 2);
        assert_eq!(first_left(src.as_mut()), (RATE * 3 / 2) as i32);
        let mut frames = 0;
        while let Some(Chunk::Pcm(s)) = src.next_chunk().unwrap() {
            frames += s.len() / 2;
        }
        assert!(frames > 0 && frames < (RATE / 2) as usize);
        assert_eq!(*starts.lock().unwrap(), vec![0, 1500]);
        // A végén túl: nincs több hang, nincs új kérés.
        assert_eq!(src.seek(u64::from(RATE * SECS)).unwrap(), u64::from(RATE * SECS));
        assert!(src.next_chunk().unwrap().is_none());
        assert_eq!(starts.lock().unwrap().len(), 2);
    }

    #[test]
    fn start_parameter() {
        assert_eq!(with_start("http://v/api/tracks/1/stream?format=opus256", 1500), "http://v/api/tracks/1/stream?format=opus256&start=1500");
        assert_eq!(with_start("http://v/s?start=10&format=flac", 0), "http://v/s?format=flac&start=0");
        assert_eq!(with_start("http://v/s", 7), "http://v/s?start=7");
    }
}
