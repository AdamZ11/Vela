//! USB Audio Class (UAC1 és UAC2) leírók értelmezése: milyen formátumokat és mintavételeket
//! fogad a DAC, melyik végponton, és honnan jön az órajele.
//!
//! A bemenet az Android `UsbDeviceConnection.getRawDescriptors()` eredménye: az eszközleíró,
//! utána az aktív konfiguráció összes leírója egymás után.

use std::collections::HashMap;
use std::fmt;

/// Az USB Audio Class változata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Uac {
    V1,
    V2,
}

/// Az izokron végpont szinkronizálása.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sync {
    None,
    /// A DAC saját órája diktál; visszajelző (feedback) végponton mondja meg, mennyit kér.
    Async,
    /// A DAC alkalmazkodik az érkező adathoz.
    Adaptive,
    Synchronous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Endpoint {
    pub address: u8,
    /// A csomag legnagyobb mérete bájtban (nagy sebességnél a tranzakciók szorzatával).
    pub max_packet: usize,
    /// `bInterval`: nagy sebességnél 2^(n-1) mikrokeret a periódus.
    pub interval: u8,
    pub sync: Sync,
}

/// A DAC mintavételei egy formátumban.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rates {
    /// UAC1: felsorolt értékek.
    Discrete(Vec<u32>),
    /// UAC1: folytonos tartomány.
    Continuous(u32, u32),
    /// UAC2: az órajelforrástól kell lekérdezni (GET RANGE).
    FromClock,
}

/// Egy lejátszó (OUT) formátum: egy AudioStreaming interfész egy alternatív beállítása.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AltSetting {
    pub interface: u8,
    pub alt: u8,
    pub channels: u8,
    /// Bájt mintánként a csomagban (2, 3 vagy 4).
    pub subslot_bytes: u8,
    /// Érvényes bitek mintánként.
    pub bit_resolution: u8,
    pub rates: Rates,
    pub endpoint: Endpoint,
    /// A visszajelző (IN) végpont aszinkron módhoz.
    pub feedback: Option<Endpoint>,
    /// UAC2: az órajelforrás azonosítója (ezen állítható a mintavétel).
    pub clock: Option<u8>,
    /// UAC1: a végponton állítható-e a mintavétel.
    pub uac1_rate_control: bool,
}

impl AltSetting {
    /// Egy keret (minden csatorna egy mintája) bájtban.
    pub fn frame_bytes(&self) -> usize {
        usize::from(self.channels) * usize::from(self.subslot_bytes)
    }
}

/// A DAC hardveres hangereje (Feature Unit): ezen a vezérlőn állítható, bit-perfect marad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeControl {
    pub unit: u8,
    /// A csatornák, amelyeken állítani kell: `[0]` a fő hangerő, különben 1, 2, …
    pub channels: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub uac: Uac,
    pub vendor: u16,
    pub product: u16,
    /// Az AudioControl interfész száma (az órajel-kérések ide mennek).
    pub control_interface: u8,
    /// Az összes AudioStreaming interfész (ezeket kell lefoglalni).
    pub streaming_interfaces: Vec<u8>,
    pub alts: Vec<AltSetting>,
    /// A hardveres hangerő, ha a DAC felkínálja.
    pub volume: Option<VolumeControl>,
    /// Az első kimeneti terminál típusa (0x0302 fejhallgató, 0x0603 vonalkimenet, …).
    pub output_terminal: Option<u16>,
    /// A DAC natív (nyers) DSD-formátumot is hirdet (UAC2 RAW_DATA); a Vela DoP-ot küld.
    pub native_dsd: bool,
}

impl fmt::Display for AudioDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04x}:{:04x} UAC{}", self.vendor, self.product, if self.uac == Uac::V2 { 2 } else { 1 })?;
        for a in &self.alts {
            write!(f, " | if{}/{}: {} cs, {}/{} bit, {:?}, ep {:#04x} {:?}", a.interface, a.alt, a.channels, a.subslot_bytes * 8, a.bit_resolution, a.rates, a.endpoint.address, a.endpoint.sync)?;
        }
        Ok(())
    }
}

const DT_DEVICE: u8 = 1;
const DT_CONFIG: u8 = 2;
const DT_INTERFACE: u8 = 4;
const DT_ENDPOINT: u8 = 5;
const DT_CS_INTERFACE: u8 = 0x24;
const DT_CS_ENDPOINT: u8 = 0x25;
const CLASS_AUDIO: u8 = 1;
const SUBCLASS_CONTROL: u8 = 1;
const SUBCLASS_STREAMING: u8 = 2;
const PROTOCOL_UAC2: u8 = 0x20;

/// A félkész alternatív beállítás, amíg a leírói sorra kerülnek.
#[derive(Default)]
struct Partial {
    interface: u8,
    alt: u8,
    pcm: bool,
    terminal: u8,
    channels: u8,
    subslot: u8,
    bits: u8,
    rates: Option<Rates>,
    endpoints: Vec<(Endpoint, bool, u8)>, // (végpont, feedback-e, bSynchAddress)
    rate_control: bool,
}

/// A leírók értelmezése. `None`, ha nincs benne hangkimenet.
pub fn parse(raw: &[u8]) -> Option<AudioDevice> {
    let mut vendor = 0;
    let mut product = 0;
    let mut uac = Uac::V1;
    let mut control_interface = None;
    let mut streaming = Vec::new();
    // Az AudioControl entitásai: bemeneti terminál → órajel, választó → bemenetek.
    let mut terminal_clock: HashMap<u8, u8> = HashMap::new();
    let mut clock_sources: Vec<u8> = Vec::new();
    let mut selectors: HashMap<u8, Vec<u8>> = HashMap::new();
    let mut multipliers: HashMap<u8, u8> = HashMap::new();
    // Feature Unit-ok: (azonosító, forrás, írható hangerő csatornánként), és az USB-ről
    // érkező (streaming) bemeneti terminálok.
    let mut features: Vec<(u8, u8, Vec<bool>)> = Vec::new();
    let mut streaming_terminals: Vec<u8> = Vec::new();
    let mut output_terminal = None;
    let mut native_dsd = false;
    let mut configs = 0;

    let mut partials: Vec<Partial> = Vec::new();
    // A most olvasott interfész: (osztály, alosztály, protokoll)
    let mut current: Option<(u8, u8, u8)> = None;
    // A most olvasott interfész egy lejátszó (alt > 0) beállítás-e: csak ilyenkor tartoznak a
    // formátum- és végpontleírók a `partials` utolsó eleméhez.
    let mut in_alt = false;

    let mut i = 0;
    while i + 2 <= raw.len() {
        let len = usize::from(raw[i]);
        if len < 2 || i + len > raw.len() {
            break;
        }
        let d = &raw[i..i + len];
        match d[1] {
            DT_DEVICE if len >= 12 => {
                vendor = u16::from_le_bytes([d[8], d[9]]);
                product = u16::from_le_bytes([d[10], d[11]]);
            }
            // Az Android a konfigurációt néha kétszer adja: csak az elsőt olvassa.
            DT_CONFIG => {
                configs += 1;
                if configs > 1 {
                    break;
                }
            }
            DT_INTERFACE if len >= 9 => {
                let (num, alt, class, sub, proto) = (d[2], d[3], d[5], d[6], d[7]);
                current = Some((class, sub, proto));
                in_alt = false;
                if class == CLASS_AUDIO && sub == SUBCLASS_CONTROL {
                    control_interface.get_or_insert(num);
                    if proto == PROTOCOL_UAC2 {
                        uac = Uac::V2;
                    }
                }
                if class == CLASS_AUDIO && sub == SUBCLASS_STREAMING {
                    if !streaming.contains(&num) {
                        streaming.push(num);
                    }
                    if alt > 0 {
                        partials.push(Partial { interface: num, alt, ..Default::default() });
                        in_alt = true;
                    }
                }
            }
            DT_CS_INTERFACE if len >= 3 => match current {
                Some((CLASS_AUDIO, SUBCLASS_CONTROL, _)) => match (uac, d[2]) {
                    // UAC2 bemeneti terminál: bCSourceID a 7. bájt.
                    (Uac::V2, 0x02) if len >= 8 => {
                        terminal_clock.insert(d[3], d[7]);
                        if u16::from_le_bytes([d[4], d[5]]) == 0x0101 {
                            streaming_terminals.push(d[3]);
                        }
                    }
                    (Uac::V1, 0x02) if len >= 6 => {
                        if u16::from_le_bytes([d[4], d[5]]) == 0x0101 {
                            streaming_terminals.push(d[3]);
                        }
                    }
                    // Kimeneti terminál (UAC1 és UAC2): wTerminalType a 4–5. bájt.
                    (_, 0x03) if len >= 6 => {
                        let t = u16::from_le_bytes([d[4], d[5]]);
                        if t != 0x0101 {
                            output_terminal.get_or_insert(t);
                        }
                    }
                    // Feature Unit. UAC2: 4 bájt csatornánként, a hangerő a 2–3. bit (11: írható).
                    (Uac::V2, 0x06) if len >= 10 => {
                        let n = (len - 6) / 4;
                        let vol = (0..n)
                            .map(|c| {
                                let o = 5 + 4 * c;
                                let m = u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
                                (m >> 2) & 0x03 == 0x03
                            })
                            .collect();
                        features.push((d[3], d[4], vol));
                    }
                    // UAC1: bControlSize bájt csatornánként, a hangerő az 1. bit.
                    (Uac::V1, 0x06) if len >= 8 && d[5] > 0 => {
                        let size = usize::from(d[5]);
                        let n = (len - 7) / size;
                        let vol = (0..n).map(|c| d[6 + size * c] & 0x02 != 0).collect();
                        features.push((d[3], d[4], vol));
                    }
                    (Uac::V2, 0x0A) if len >= 4 => clock_sources.push(d[3]),
                    (Uac::V2, 0x0B) if len >= 5 => {
                        let n = usize::from(d[4]);
                        if len >= 5 + n {
                            selectors.insert(d[3], d[5..5 + n].to_vec());
                        }
                    }
                    (Uac::V2, 0x0C) if len >= 5 => {
                        multipliers.insert(d[3], d[4]);
                    }
                    _ => {}
                },
                Some((CLASS_AUDIO, SUBCLASS_STREAMING, _)) if in_alt => {
                    let p = partials.last_mut().expect("in_alt mellett van félkész beállítás");
                    match (uac, d[2]) {
                        // AS_GENERAL
                        (Uac::V1, 0x01) if len >= 7 => {
                            p.terminal = d[3];
                            p.pcm = u16::from_le_bytes([d[5], d[6]]) == 0x0001;
                        }
                        (Uac::V2, 0x01) if len >= 11 => {
                            p.terminal = d[3];
                            let formats = u32::from_le_bytes([d[6], d[7], d[8], d[9]]);
                            p.pcm = d[5] == 1 && formats & 1 != 0;
                            if d[5] == 1 && formats & 0x8000_0000 != 0 {
                                native_dsd = true;
                            }
                            p.channels = d[10];
                        }
                        // FORMAT_TYPE I
                        (Uac::V1, 0x02) if len >= 8 && d[3] == 1 => {
                            p.channels = d[4];
                            p.subslot = d[5];
                            p.bits = d[6];
                            let n = usize::from(d[7]);
                            let freq = |k: usize| u32::from_le_bytes([d[8 + 3 * k], d[9 + 3 * k], d[10 + 3 * k], 0]);
                            p.rates = if n == 0 && len >= 14 {
                                Some(Rates::Continuous(freq(0), freq(1)))
                            } else if len >= 8 + 3 * n {
                                Some(Rates::Discrete((0..n).map(freq).collect()))
                            } else {
                                None
                            };
                        }
                        (Uac::V2, 0x02) if len >= 6 && d[3] == 1 => {
                            p.subslot = d[4];
                            p.bits = d[5];
                            p.rates = Some(Rates::FromClock);
                        }
                        _ => {}
                    }
                }
                _ => {}
            },
            DT_ENDPOINT if len >= 7 => {
                if let (Some((CLASS_AUDIO, SUBCLASS_STREAMING, _)), true, Some(p)) = (current, in_alt, partials.last_mut()) {
                    let attrs = d[3];
                    if attrs & 0x03 == 0x01 {
                        let raw_mps = u16::from_le_bytes([d[4], d[5]]);
                        // Nagy sebességnél a 11–12. bit a mikrokeretenkénti plusz tranzakciók száma.
                        let max_packet = usize::from(raw_mps & 0x7FF) * (1 + usize::from((raw_mps >> 11) & 0x3));
                        let sync = match (attrs >> 2) & 0x03 {
                            1 => Sync::Async,
                            2 => Sync::Adaptive,
                            3 => Sync::Synchronous,
                            _ => Sync::None,
                        };
                        let usage = (attrs >> 4) & 0x03;
                        let ep = Endpoint { address: d[2], max_packet, interval: d[6], sync };
                        let synch_address = if len >= 9 { d[8] } else { 0 };
                        p.endpoints.push((ep, usage == 1, synch_address));
                    }
                }
            }
            DT_CS_ENDPOINT if len >= 4 => {
                if let (Some((CLASS_AUDIO, SUBCLASS_STREAMING, _)), true, Some(p)) = (current, in_alt, partials.last_mut()) {
                    // UAC1: bmAttributes 0. bit: mintavétel állítható a végponton.
                    if uac == Uac::V1 && d[2] == 0x01 {
                        p.rate_control = d[3] & 0x01 != 0;
                    }
                }
            }
            _ => {}
        }
        i += len;
    }

    let control_interface = control_interface?;
    // Egy terminál órajele: választón át az első bemenete, szorzón át a forrása.
    let resolve_clock = |terminal: u8| -> Option<u8> {
        let mut id = *terminal_clock.get(&terminal)?;
        for _ in 0..8 {
            if clock_sources.contains(&id) {
                return Some(id);
            }
            id = if let Some(inputs) = selectors.get(&id) {
                *inputs.first()?
            } else {
                *multipliers.get(&id)?
            };
        }
        None
    };

    let alts: Vec<AltSetting> = partials
        .into_iter()
        .filter_map(|p| {
            if !p.pcm || p.channels == 0 || !(2..=4).contains(&p.subslot) {
                return None;
            }
            // Az adatvégpont: kimenő (OUT), nem visszajelző.
            let (data, _, synch) = *p.endpoints.iter().find(|(e, fb, _)| e.address & 0x80 == 0 && !fb)?;
            let feedback = p
                .endpoints
                .iter()
                .find(|(e, fb, _)| e.address & 0x80 != 0 && (*fb || (synch != 0 && e.address == synch)))
                .map(|(e, _, _)| *e);
            Some(AltSetting {
                interface: p.interface,
                alt: p.alt,
                channels: p.channels,
                subslot_bytes: p.subslot,
                bit_resolution: p.bits,
                rates: p.rates?,
                endpoint: data,
                feedback,
                clock: if uac == Uac::V2 { resolve_clock(p.terminal).or_else(|| clock_sources.first().copied()) } else { None },
                uac1_rate_control: p.rate_control,
            })
        })
        .collect();
    if alts.is_empty() {
        return None;
    }
    // Az a Feature Unit, amelyik közvetlenül az USB-ről érkező jelet kapja (ha nincs ilyen, az
    // első, amelyiken állítható a hangerő).
    let volume = features
        .iter()
        .filter(|(_, _, v)| v.iter().any(|&b| b))
        .max_by_key(|(_, src, _)| streaming_terminals.contains(src))
        .map(|(unit, _, v)| VolumeControl {
            unit: *unit,
            channels: if v[0] {
                vec![0]
            } else {
                (1..v.len()).filter(|&c| v[c]).map(|c| c as u8).collect()
            },
        });
    Some(AudioDevice {
        uac,
        vendor,
        product,
        control_interface,
        streaming_interfaces: streaming,
        alts,
        volume,
        output_terminal,
        native_dsd,
    })
}

/// UAC2 GET RANGE válasza (mintavétel): `wNumSubRanges`, majd (min, max, lépés) hármasok.
pub fn parse_ranges(data: &[u8]) -> Vec<(u32, u32, u32)> {
    if data.len() < 2 {
        return Vec::new();
    }
    let n = usize::from(u16::from_le_bytes([data[0], data[1]]));
    (0..n)
        .filter_map(|k| {
            let o = 2 + 12 * k;
            let w = |j: usize| data.get(o + j..o + j + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            Some((w(0)?, w(4)?, w(8)?))
        })
        .collect()
}

/// Szerepel-e a mintavétel a tartományokban.
pub fn in_ranges(ranges: &[(u32, u32, u32)], rate: u32) -> bool {
    ranges
        .iter()
        .any(|&(lo, hi, res)| rate >= lo && rate <= hi && (res == 0 || lo == hi || (rate - lo).is_multiple_of(res)))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn device(vid: u16, pid: u16) -> Vec<u8> {
        let mut d = vec![18, DT_DEVICE, 0x00, 0x02, 0xEF, 0x02, 0x01, 64];
        d.extend(vid.to_le_bytes());
        d.extend(pid.to_le_bytes());
        d.extend([0x00, 0x01, 1, 2, 3, 1]);
        d
    }

    fn iface(num: u8, alt: u8, eps: u8, sub: u8, proto: u8) -> Vec<u8> {
        vec![9, DT_INTERFACE, num, alt, eps, CLASS_AUDIO, sub, proto, 0]
    }

    /// Egy tipikus UAC2-es USB DAC (mint a FiiO-k): óraválasztó, két formátum (16 és 32 bit),
    /// aszinkron végpont visszajelzővel.
    pub(crate) fn uac2_dac() -> Vec<u8> {
        let mut r = device(0x2972, 0x0047);
        r.extend([9, 2, 0, 0, 3, 1, 0, 0x80, 50]); // konfiguráció
        r.extend(iface(0, 0, 0, SUBCLASS_CONTROL, PROTOCOL_UAC2));
        r.extend([9, DT_CS_INTERFACE, 0x01, 0x00, 0x02, 0x08, 0x40, 0x00, 0x00]); // header
        r.extend([8, DT_CS_INTERFACE, 0x0A, 0x29, 0x03, 0x07, 0x00, 0x00]); // óra 0x29
        r.extend([8, DT_CS_INTERFACE, 0x0B, 0x28, 0x01, 0x29, 0x03, 0x00]); // választó 0x28 ← 0x29
        // bemeneti terminál 0x02 (USB streaming), órája a választó
        r.extend([17, DT_CS_INTERFACE, 0x02, 0x02, 0x01, 0x01, 0x00, 0x28, 0x02, 0x03, 0, 0, 0, 0, 0, 0, 0]);
        // Feature Unit 0x0A a terminál után: fő hangerő nincs, a két csatornán írható (0x0C).
        r.extend([18, DT_CS_INTERFACE, 0x06, 0x0A, 0x02, 0, 0, 0, 0, 0x0C, 0, 0, 0, 0x0C, 0, 0, 0, 0]);
        // Kimeneti terminál: fejhallgató (0x0302).
        r.extend([12, DT_CS_INTERFACE, 0x03, 0x03, 0x02, 0x03, 0x00, 0x0A, 0x29, 0, 0, 0]);
        r.extend(iface(1, 0, 0, SUBCLASS_STREAMING, PROTOCOL_UAC2));
        for (alt, subslot, bits) in [(1u8, 2u8, 16u8), (2, 4, 32)] {
            r.extend(iface(1, alt, 2, SUBCLASS_STREAMING, PROTOCOL_UAC2));
            r.extend([16, DT_CS_INTERFACE, 0x01, 0x02, 0x00, 0x01, 0x01, 0, 0, 0, 0x02, 0x03, 0, 0, 0, 0]);
            r.extend([6, DT_CS_INTERFACE, 0x02, 0x01, subslot, bits]);
            // OUT 0x01 izokron aszinkron, 2×… bájt, bInterval 1
            r.extend([7, DT_ENDPOINT, 0x01, 0x05, 0x00, 0x04, 0x01]);
            r.extend([8, DT_CS_ENDPOINT, 0x01, 0, 0, 0, 0, 0]);
            // IN 0x81 visszajelző
            r.extend([7, DT_ENDPOINT, 0x81, 0x11, 0x04, 0x00, 0x04]);
        }
        r
    }

    #[test]
    fn parses_uac2_dac() {
        let d = parse(&uac2_dac()).expect("hangeszköz");
        assert_eq!(d.uac, Uac::V2);
        assert_eq!((d.vendor, d.product), (0x2972, 0x0047));
        assert_eq!(d.control_interface, 0);
        assert_eq!(d.streaming_interfaces, vec![1]);
        assert_eq!(d.alts.len(), 2);
        let a = &d.alts[1];
        assert_eq!((a.interface, a.alt, a.channels, a.subslot_bytes, a.bit_resolution), (1, 2, 2, 4, 32));
        assert_eq!(a.rates, Rates::FromClock);
        assert_eq!(a.clock, Some(0x29), "a választón át az órajelforrás");
        assert_eq!(a.endpoint, Endpoint { address: 0x01, max_packet: 1024, interval: 1, sync: Sync::Async });
        assert_eq!(a.feedback.map(|f| f.address), Some(0x81));
        assert_eq!(a.frame_bytes(), 8);
        assert_eq!(d.volume, Some(VolumeControl { unit: 0x0A, channels: vec![1, 2] }));
        assert_eq!(d.output_terminal, Some(0x0302));
        assert!(!d.native_dsd);
        // Ha az Android a konfigurációt kétszer adja, a formátumok nem duplázódnak.
        let mut twice = uac2_dac();
        twice.extend_from_slice(&uac2_dac()[18..]);
        assert_eq!(parse(&twice).unwrap().alts.len(), 2);
    }

    #[test]
    fn parses_uac1_dac_with_discrete_rates() {
        let mut r = device(0x08bb, 0x2902);
        r.extend([9, 2, 0, 0, 2, 1, 0, 0x80, 50]);
        r.extend(iface(0, 0, 0, SUBCLASS_CONTROL, 0));
        r.extend(iface(1, 0, 0, SUBCLASS_STREAMING, 0));
        r.extend(iface(1, 1, 1, SUBCLASS_STREAMING, 0));
        r.extend([7, DT_CS_INTERFACE, 0x01, 0x01, 0x01, 0x01, 0x00]); // PCM
        r.extend([14, DT_CS_INTERFACE, 0x02, 0x01, 0x02, 0x02, 0x10, 0x02, 0x44, 0xAC, 0x00, 0x80, 0xBB, 0x00]);
        r.extend([9, DT_ENDPOINT, 0x02, 0x09, 0xC0, 0x00, 0x01, 0x00, 0x00]); // adaptív
        r.extend([7, DT_CS_ENDPOINT, 0x01, 0x01, 0x00, 0x00, 0x00]);
        // nem PCM formátum: kimarad
        r.extend(iface(1, 2, 1, SUBCLASS_STREAMING, 0));
        r.extend([7, DT_CS_INTERFACE, 0x01, 0x01, 0x01, 0x02, 0x10]);
        r.extend([11, DT_CS_INTERFACE, 0x02, 0x01, 0x02, 0x02, 0x10, 0x01, 0x44, 0xAC, 0x00]);
        r.extend([9, DT_ENDPOINT, 0x02, 0x09, 0xC0, 0x00, 0x01, 0x00, 0x00]);
        let d = parse(&r).expect("hangeszköz");
        assert_eq!(d.uac, Uac::V1);
        assert_eq!(d.alts.len(), 1);
        let a = &d.alts[0];
        assert_eq!(a.rates, Rates::Discrete(vec![44_100, 48_000]));
        assert_eq!((a.subslot_bytes, a.bit_resolution), (2, 16));
        assert_eq!(a.endpoint.sync, Sync::Adaptive);
        assert!(a.feedback.is_none());
        assert!(a.uac1_rate_control);
        assert_eq!(a.clock, None);
        assert_eq!(d.volume, None);
    }

    #[test]
    fn rejects_devices_without_audio_output() {
        let mut r = device(1, 2);
        r.extend([9, 2, 0, 0, 1, 1, 0, 0x80, 50]);
        r.extend([9, DT_INTERFACE, 0, 0, 1, 3, 0, 0, 0]); // HID
        assert!(parse(&r).is_none());
        assert!(parse(&[]).is_none());
        assert!(parse(&[0, 0, 0]).is_none(), "hibás hossz: nem akad el");
    }

    #[test]
    fn reads_clock_ranges() {
        let mut data = vec![2, 0];
        for (lo, hi, res) in [(44_100u32, 44_100u32, 0u32), (48_000, 768_000, 48_000)] {
            data.extend(lo.to_le_bytes());
            data.extend(hi.to_le_bytes());
            data.extend(res.to_le_bytes());
        }
        let r = parse_ranges(&data);
        assert_eq!(r, vec![(44_100, 44_100, 0), (48_000, 768_000, 48_000)]);
        assert!(in_ranges(&r, 44_100));
        assert!(in_ranges(&r, 96_000));
        assert!(in_ranges(&r, 768_000));
        assert!(!in_ranges(&r, 88_200), "a 48k-s sorban nincs 88,2");
        assert!(parse_ranges(&[5]).is_empty());
    }
}
