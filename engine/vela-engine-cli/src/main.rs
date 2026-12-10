//! `vela-engine` – parancssori tesztelő a hangmotorhoz.
//!
//! ```text
//! vela-engine devices                       kimeneti eszközök
//! vela-engine caps [--device BTR17]         kizárólagos módban támogatott formátumok
//! vela-engine probe <fájl>                  a fájl formátuma
//! vela-engine verify <fájl>                 teljes dekódolás + MD5 ellenőrzés
//! vela-engine play <fájl> [--device BTR17] [--seconds 10]
//! ```

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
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
    /// Kizárólagos módban elfogadott PCM formátumok egy eszközön
    Caps {
        /// Eszköz neve (részlet) vagy azonosítója; alapértelmezett, ha nincs megadva
        #[arg(short, long)]
        device: Option<String>,
        #[arg(short, long, default_value_t = 2)]
        channels: usize,
    },
    /// A fájl formátumának kiírása
    Probe { file: PathBuf },
    /// A teljes fájl dekódolása és ellenőrzése (FLAC: beágyazott MD5)
    Verify { file: PathBuf },
    /// Lejátszás kizárólagos módban (Ctrl+C: leállítás)
    Play {
        file: PathBuf,
        #[arg(short, long)]
        device: Option<String>,
        /// Legfeljebb ennyi másodperc
        #[arg(short, long)]
        seconds: Option<f64>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(if cli.verbose {
        "debug"
    } else {
        "info"
    }))
    .format_timestamp(None)
    .init();

    match cli.cmd {
        Cmd::Devices => devices(),
        Cmd::Caps { device, channels } => caps(device.as_deref(), channels),
        Cmd::Probe { file } => probe(&file),
        Cmd::Verify { file } => verify_cmd(&file),
        Cmd::Play { file, device, seconds } => play(&file, device, seconds),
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

fn verify_cmd(file: &Path) -> Result<()> {
    let started = std::time::Instant::now();
    let report = verify::verify_file(file).with_context(|| format!("{}", file.display()))?;
    println!("keretek:  {}", report.frames);
    match report.frames_ok() {
        Some(true) => println!("hossz:    egyezik a fejléccel"),
        Some(false) => println!("hossz:    ELTÉR (fejléc: {:?})", report.expected_frames),
        None => println!("hossz:    a fejléc nem adja meg"),
    }
    println!("MD5:      {}", verify::hex(&report.md5));
    match report.md5_ok() {
        Some(true) => println!("eredmény: BIT-PONTOS (egyezik a beágyazott MD5-tel)"),
        Some(false) => {
            println!(
                "eredmény: HIBÁS – beágyazott MD5: {}",
                verify::hex(&report.expected_md5.unwrap_or_default())
            );
            std::process::exit(2);
        }
        None => println!("eredmény: nincs beágyazott MD5, a dekódolás hibátlanul lefutott"),
    }
    println!("idő:      {:.2} s", started.elapsed().as_secs_f64());
    Ok(())
}

fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

#[cfg(windows)]
fn devices() -> Result<()> {
    for d in vela_engine::output::wasapi::list_devices()? {
        println!("{} {}", if d.is_default { "*" } else { " " }, d.name);
        println!("    {}", d.id);
    }
    Ok(())
}

#[cfg(windows)]
fn caps(device: Option<&str>, channels: usize) -> Result<()> {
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
    Ok(())
}

#[cfg(windows)]
fn play(file: &Path, device: Option<String>, seconds: Option<f64>) -> Result<()> {
    use std::io::Write;
    use vela_engine::output::wasapi::{PlayOptions, play_exclusive};

    let mut src = vela_engine::open(file).with_context(|| format!("{}", file.display()))?;
    let total = src.info().duration_secs();
    println!("{}", src.info().label());

    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = stop.clone();
        ctrlc::set_handler(move || stop.store(true, Ordering::Relaxed)).context("Ctrl+C kezelő")?;
    }
    let opts = PlayOptions { device, max_secs: seconds };
    let report = play_exclusive(src.as_mut(), &opts, &stop, |p| {
        let total = total.map(fmt_time).unwrap_or_else(|| "?".into());
        print!("\r  {} / {}   ", fmt_time(p.played_secs), total);
        let _ = std::io::stdout().flush();
    })?;
    println!();
    println!("eszköz:   {}", report.device.name);
    println!("kimenet:  {} Hz · {} · {:?}", report.rate, report.format.label(), report.transport);
    println!("jelút:    {}", report.verdict.chip_text());
    println!("keretek:  {}{}", report.frames, if report.stopped { " (megszakítva)" } else { "" });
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
fn play(_: &Path, _: Option<String>, _: Option<f64>) -> Result<()> {
    devices()
}
