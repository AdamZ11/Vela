//! `vela-engine` – parancssori tesztelő a hangmotorhoz.
//!
//! ```text
//! vela-engine devices                       kimeneti eszközök (WASAPI és ASIO)
//! vela-engine caps [--device BTR17]         kizárólagos módban támogatott formátumok
//! vela-engine caps --device "asio:FiiO ASIO Driver"   egy ASIO-meghajtó képességei (néma)
//! vela-engine probe <fájl>                  a fájl formátuma
//! vela-engine tags <fájlok vagy mappák…>    címkék és borító
//! vela-engine verify <fájl>                 teljes dekódolás + MD5 ellenőrzés
//! vela-engine play <fájlok vagy mappák…> [--device BTR17] [--hold 30]
//! vela-engine play <…> --device "asio:FiiO ASIO Driver" [--dop]
//! ```
//!
//! Lejátszás közben soronként beírható parancsok (Enter): `p` szünet/folytatás, `n` következő,
//! `b` előző, `+10` / `-10` tekerés, `s 1:23` ugrás, `j 3` a 3. számra, `l` a sor, `x` leállítás,
//! `w 2` várakozás 2 mp-ig (szkriptekhez), `q` kilépés.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use vela_engine::player::{Event, HoldPolicy, PlayState, Player, PlayerConfig};
use vela_engine::verify;

#[derive(Parser)]
#[command(name = "vela-engine", version, about = "Vela hangmotor – parancssori tesztelő")]
struct Cli {
    /// Részletes napló
    #[arg(short, long, global = true)]
    verbose: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Aktív kimeneti eszközök
    Devices,
    /// Kizárólagos módban elfogadott PCM formátumok egy eszközön; ASIO-meghajtónál
    /// (`asio:<név>`) a meghajtó képességei, lejátszás nélkül
    Caps {
        /// Eszköz neve (részlet) vagy azonosítója; alapértelmezett, ha nincs megadva
        #[arg(short, long)]
        device: Option<String>,
        #[arg(short, long, default_value_t = 2)]
        channels: usize,
    },
    /// A fájl formátumának kiírása
    Probe { file: PathBuf },
    /// Címkék és beágyazott borító (fájlok vagy mappák)
    Tags {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Fájlok vagy mappák dekódolása és ellenőrzése (FLAC: beágyazott MD5)
    Verify {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Lejátszás kizárólagos módban; parancsok a bemeneten (lásd a súgó elején)
    Play {
        /// Fájlok és/vagy mappák (a mappák tartalma név szerint rendezve)
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Eszköz neve (részlet) vagy azonosítója; `asio:<név>`: ASIO-meghajtó
        #[arg(short, long)]
        device: Option<String>,
        /// ASIO-n a DSD is DoP-pal menjen (alapból natívan, ha a meghajtó tudja)
        #[arg(long)]
        dop: bool,
        /// Szünetben ennyi másodpercig tartja a DAC-ot (0: azonnal elengedi, -1: mindig tartja)
        #[arg(long, default_value_t = 30, allow_negative_numbers = true)]
        hold: i64,
        /// Ennyiedik számmal kezd (1-től)
        #[arg(long, default_value_t = 1)]
        start: usize,
        /// Kilép, amikor a sor végére ért
        #[arg(long)]
        exit_at_end: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(if cli.verbose {
        "debug,lofty=error"
    } else {
        "warn,lofty=error"
    }))
    .format_timestamp_millis()
    .init();

    match cli.cmd {
        Cmd::Devices => devices(),
        Cmd::Caps { device, channels } => caps(device.as_deref(), channels),
        Cmd::Probe { file } => probe(&file),
        Cmd::Tags { paths } => tags_cmd(&paths),
        Cmd::Verify { paths } => verify_cmd(&paths),
        Cmd::Play { paths, device, dop, hold, start, exit_at_end } => {
            let hold = match hold {
                h if h < 0 => HoldPolicy::Forever,
                0 => HoldPolicy::ReleaseImmediately,
                h => HoldPolicy::For(Duration::from_secs(h as u64)),
            };
            play(&paths, device, !dop, hold, start.saturating_sub(1), exit_at_end)
        }
    }
}

fn tags_cmd(paths: &[PathBuf]) -> Result<()> {
    for path in collect(paths)? {
        match vela_engine::meta::read_tags(&path) {
            Ok(t) => {
                let s = |v: &Option<String>| v.clone().unwrap_or_else(|| "–".into());
                let n = |v: Option<u32>| v.map_or_else(|| "–".into(), |n| n.to_string());
                let cover = t.cover.as_ref().map_or_else(
                    || "nincs".into(),
                    |c| format!("{} · {} kB", if c.mime.is_empty() { "?" } else { &c.mime }, c.data.len() / 1024),
                );
                println!(
                    "{}\n  {} – {} · {} ({}) · {}. szám, {}. lemez · borító: {cover}",
                    name(&path),
                    s(&t.artist),
                    s(&t.title),
                    s(&t.album),
                    n(t.year),
                    n(t.track),
                    n(t.disc)
                );
            }
            Err(e) => println!("{}\n  ! {e}", name(&path)),
        }
    }
    Ok(())
}

/// A megadott fájlok (akkor is, ha nem ismert a kiterjesztésük: így látszik, mit utasít el a
/// motor) és a mappákban lévő hangfájlok.
fn collect(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            out.extend(vela_engine::source::collect_audio_files(std::slice::from_ref(p))?);
        } else {
            out.push(p.clone());
        }
    }
    Ok(out)
}

fn name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn location_name(l: &vela_engine::Location) -> String {
    match l {
        vela_engine::Location::File(p) => name(p),
        vela_engine::Location::Url(u) => u.clone(),
    }
}

fn probe(file: &Path) -> Result<()> {
    let src = vela_engine::open(file).with_context(|| format!("{}", file.display()))?;
    let info = src.info();
    println!("{}", info.label());
    println!("  kodek:       {}", info.codec);
    println!("  mintavétel:  {} Hz", info.sample_rate);
    println!("  csatorna:    {}", info.channels);
    if let Some(d) = info.duration_secs() {
        println!("  hossz:       {}", fmt_time(d));
    }
    Ok(())
}

fn verify_cmd(paths: &[PathBuf]) -> Result<()> {
    let files = collect(paths)?;
    let single = files.len() == 1;
    let (mut ok, mut no_md5, mut bad, mut err) = (0, 0, 0, 0);
    for file in &files {
        let started = std::time::Instant::now();
        let report = match verify::verify_file(file) {
            Ok(r) => r,
            Err(e) => {
                err += 1;
                println!("HIBA      {}: {e}", file.display());
                continue;
            }
        };
        if single {
            println!("keretek:  {}", report.frames);
            match report.frames_ok() {
                Some(true) => println!("hossz:    egyezik a fejléccel"),
                Some(false) => println!("hossz:    ELTÉR (fejléc: {:?})", report.expected_frames),
                None => println!("hossz:    a fejléc nem adja meg"),
            }
            println!("MD5:      {}", verify::hex(&report.md5));
        }
        match report.md5_ok() {
            Some(true) => {
                ok += 1;
                if single {
                    println!("eredmény: BIT-PONTOS (egyezik a beágyazott MD5-tel)");
                }
            }
            Some(false) => {
                bad += 1;
                println!(
                    "ELTÉR     {} (keretek: {} / fejléc: {:?}; beágyazott MD5: {})",
                    file.display(),
                    report.frames,
                    report.expected_frames,
                    verify::hex(&report.expected_md5.unwrap_or_default())
                );
            }
            None => {
                no_md5 += 1;
                if single {
                    println!("eredmény: nincs beágyazott MD5, a dekódolás hibátlanul lefutott");
                }
            }
        }
        if single {
            println!("idő:      {:.2} s", started.elapsed().as_secs_f64());
        }
    }
    if !single {
        println!("bit-pontos: {ok} · MD5 nélkül, hibátlan: {no_md5} · MD5 eltér: {bad} · hiba: {err} · összesen: {}", files.len());
    }
    if bad > 0 || err > 0 {
        std::process::exit(2);
    }
    Ok(())
}

fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn parse_time(s: &str) -> Option<f64> {
    match s.split_once(':') {
        Some((m, sec)) => Some(m.trim().parse::<f64>().ok()? * 60.0 + sec.trim().parse::<f64>().ok()?),
        None => s.trim().parse().ok(),
    }
}

#[cfg(windows)]
fn devices() -> Result<()> {
    for d in vela_engine::output::wasapi::list_devices()? {
        println!("{} {}", if d.is_default { "*" } else { " " }, d.name);
        println!("    {}", d.id);
    }
    if !vela_engine::output::asio::AVAILABLE {
        println!("\n(ASIO: ez a build ASIO SDK nélkül készült)");
        return Ok(());
    }
    let asio = vela_engine::output::asio::list_devices()?;
    if asio.is_empty() {
        println!("\n(nincs telepített ASIO-meghajtó)");
    }
    for d in asio {
        println!("  {} (ASIO)", d.name);
        println!("    {}", d.id);
    }
    Ok(())
}

#[cfg(windows)]
fn caps(device: Option<&str>, channels: usize) -> Result<()> {
    if let Some(d) = device.filter(|d| vela_engine::output::is_asio_device(d)) {
        return asio_caps(d);
    }
    let (info, list) = vela_engine::output::wasapi::probe_capabilities(device, channels)?;
    println!("{} – kizárólagos mód, {} csatorna:", info.name, channels);
    if list.is_empty() {
        println!("  nincs elfogadott formátum (a kizárólagos mód tiltva lehet)");
    }
    let mut rates: Vec<u32> = list.iter().map(|(r, _)| *r).collect();
    rates.dedup();
    for rate in rates {
        let fmts: Vec<String> = list.iter().filter(|(r, _)| *r == rate).map(|(_, f)| f.label()).collect();
        println!("  {:>9} Hz: {}", rate, fmts.join(", "));
    }
    let profile = vela_engine::output::wasapi::device_profile(device)?;
    println!("  fajta: {:?}{}", profile.kind, if profile.is_dac() { " · felismert DAC" } else { "" });
    match vela_engine::output::wasapi::hardware_volume(device)? {
        Some(v) => println!("  hardveres hangerő: {:.0}%", v * 100.0),
        None => println!("  hardveres hangerő: nincs (a DAC gombjával)"),
    }
    Ok(())
}

/// Egy ASIO-meghajtó képességei. Betölti és elindítja a meghajtót, de nem indít lejátszást.
#[cfg(windows)]
fn asio_caps(device: &str) -> Result<()> {
    let driver = device.strip_prefix(vela_engine::output::asio::DEVICE_PREFIX).unwrap_or(device);
    let caps = vela_engine::output::asio::probe(driver)?;
    let rates = |r: &[u32]| r.iter().map(|r| format!("{} Hz", r)).collect::<Vec<_>>().join(", ");
    println!("{} – ASIO, {} kimeneti csatorna", caps.driver, caps.channels);
    match caps.pcm_type {
        Some(t) => println!("  PCM: {t} · {}", rates(&caps.pcm_rates)),
        None => println!("  PCM: nem támogatott mintatípus (lebegőpontos vagy nagy-endian)"),
    }
    match caps.dsd_type {
        Some(t) => println!("  natív DSD: {t} · {}", rates(&caps.dsd_rates)),
        None => println!("  natív DSD: nincs (a DSD DoP-pal megy)"),
    }
    Ok(())
}

#[cfg(windows)]
fn play(
    paths: &[PathBuf],
    device: Option<String>,
    native_dsd: bool,
    hold: HoldPolicy,
    start: usize,
    exit_at_end: bool,
) -> Result<()> {
    let queue = collect(paths)?;
    anyhow::ensure!(!queue.is_empty(), "nincs lejátszható fájl");
    let backend = vela_engine::output::backend_for(device, native_dsd);
    let (player, events) = Player::new(backend, PlayerConfig { hold, ..Default::default() });
    let total = queue.len();
    println!("{total} szám a sorban. Parancsok: p szünet · n/b következő/előző · +10/-10 · s 1:23 · j 3 · l · x · q");

    // Események kiírása.
    let ended = Arc::new(AtomicBool::new(false));
    let printer = {
        let ended = ended.clone();
        std::thread::spawn(move || {
            let mut duration = None;
            for ev in events {
                match ev {
                    Event::TrackStarted { track, output, verdict } => {
                        duration = track.duration_secs();
                        println!(
                            "\n▶ {}/{total}  {}  ·  {}\n  kimenet: {}  ·  jelút: {}",
                            track.index + 1,
                            location_name(&track.location),
                            track.info.label(),
                            output,
                            verdict.chip_text()
                        );
                    }
                    Event::Seeked { secs, .. } => println!("\n  [ugrás: {}]", fmt_time(secs)),
                    Event::Position { secs, .. } => {
                        let d = duration.map(fmt_time).unwrap_or_else(|| "?".into());
                        print!("\r  {} / {}   ", fmt_time(secs), d);
                        let _ = std::io::stdout().flush();
                    }
                    Event::State(s) => {
                        let text = match s {
                            PlayState::Playing => "lejátszás",
                            PlayState::Paused => "szünet",
                            PlayState::Stopped => "leállítva",
                            PlayState::Ended => "a sor végére ért",
                        };
                        println!("\n  [{text}]");
                        if s == PlayState::Ended {
                            ended.store(true, Ordering::Release);
                        } else if s == PlayState::Playing {
                            ended.store(false, Ordering::Release);
                        }
                    }
                    Event::DeviceOpened { device, format } => println!("\n  [megnyitva: {} · {}]", device.name, format),
                    Event::DeviceReleased => println!("\n  [eszköz elengedve]"),
                    Event::TrackError { location, message, .. } => println!("\n  ! {}: {message}", location_name(&location)),
                    Event::OutputError(m) => println!("\n  ! kimenet: {m}"),
                    Event::Transition { secs, .. } => println!("\n  [Automix-átmenet: {secs:.1} mp]"),
                    Event::PathChanged { verdict, .. } => println!("\n  [jelút: {}]", verdict.chip_text()),
                }
            }
        })
    };

    // Bemenet külön szálon, hogy Ctrl+C-re és a sor végére is reagálhassunk.
    let (line_tx, line_rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if line_tx.send(line).is_err() {
                break;
            }
        }
    });
    let quit = Arc::new(AtomicBool::new(false));
    {
        let quit = quit.clone();
        ctrlc::set_handler(move || quit.store(true, Ordering::Release)).context("Ctrl+C kezelő")?;
    }

    player.load(queue.clone(), start);
    let mut stdin_open = true;
    while !quit.load(Ordering::Acquire) {
        if exit_at_end && ended.load(Ordering::Acquire) {
            break;
        }
        let line = if stdin_open {
            match line_rx.recv_timeout(Duration::from_millis(100)) {
                Ok(l) => l,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    stdin_open = false;
                    continue;
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        let line = line.trim();
        let (cmd, arg) = line.split_once(' ').map_or((line, ""), |(c, a)| (c, a.trim()));
        match cmd {
            "" | "p" => player.toggle_pause(),
            "n" => player.next(),
            "b" => player.previous(),
            "x" => player.stop(),
            "q" => break,
            "s" => match parse_time(arg) {
                Some(t) => player.seek(t),
                None => println!("  ? s 1:23 vagy s 83"),
            },
            "j" => match arg.parse::<usize>() {
                Ok(i) if (1..=total).contains(&i) => player.jump(i - 1),
                _ => println!("  ? j 1…{total}"),
            },
            "w" => std::thread::sleep(Duration::from_secs_f64(parse_time(arg).unwrap_or(1.0))),
            "l" => {
                let cur = player.status().index;
                for (i, p) in queue.iter().enumerate() {
                    println!("  {} {:>3}. {}", if Some(i) == cur { "▶" } else { " " }, i + 1, name(p));
                }
            }
            c if c.starts_with('+') || c.starts_with('-') => match c.parse::<f64>() {
                Ok(d) => player.seek_relative(d),
                Err(_) => println!("  ? +10 vagy -10"),
            },
            other => println!("  ? ismeretlen parancs: {other}"),
        }
    }
    drop(player);
    let _ = printer.join();
    println!();
    Ok(())
}

#[cfg(not(windows))]
fn devices() -> Result<()> {
    anyhow::bail!("a kimenet ezen a platformon még nincs megírva")
}
#[cfg(not(windows))]
fn caps(_: Option<&str>, _: usize) -> Result<()> {
    devices()
}
#[cfg(not(windows))]
fn play(_: &[PathBuf], _: Option<String>, _: bool, _: HoldPolicy, _: usize, _: bool) -> Result<()> {
    devices()
}
