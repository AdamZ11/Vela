//! `vela-server` – a Vela zeneszerver.
//!
//! - `vela-server`: a szerver indítása (beállítások: környezeti változók, lásd README)
//! - `vela-server openapi`: az API OpenAPI leírása a kimenetre
//! - `vela-server users`: a felhasználók listája
//! - `vela-server reset-password <felhasználónév>`: új ideiglenes jelszó (elfelejtett jelszóhoz)

use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::Context;
use tracing_subscriber::EnvFilter;
use vela_server::config::Config;
use vela_server::covers::CoverStore;
use vela_server::transcode::Transcoder;
use vela_server::{analysis, api, auth, connect, mdns, scan};

const USAGE: &str = "Használat: vela-server [openapi | users | reset-password <felhasználónév>]";

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_env("VELA_LOG").unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn,lofty=error,symphonia_core=off,symphonia=off")),
        )
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] => run().await,
        ["openapi"] => {
            print!("{}", api::openapi_json());
            Ok(())
        }
        ["users"] => list_users().await,
        ["reset-password", username] => reset_password(username).await,
        _ => {
            eprintln!("Ismeretlen parancs. {USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("{e:#}");
            ExitCode::FAILURE
        }
    }
}

/// `vela-server users`
async fn list_users() -> anyhow::Result<()> {
    let pool = connect(&Config::from_env()?.database_url).await?;
    let users = api::account::load_users(&pool, None).await?;
    if users.is_empty() {
        println!("Még nincs felhasználó (az első admin a beállítókóddal hozható létre).");
    }
    for u in users {
        let role = if u.role == auth::Role::Admin { "admin" } else { "hallgató" };
        let state = if u.disabled { ", letiltva" } else { "" };
        println!("{} ({role}{state})", u.username);
    }
    Ok(())
}

/// `vela-server reset-password <név>`: új ideiglenes jelszó; minden eszköze kilép.
async fn reset_password(username: &str) -> anyhow::Result<()> {
    let pool = connect(&Config::from_env()?.database_url).await?;
    let password = auth::reset_password(&pool, username).await?;
    println!("Új ideiglenes jelszó ({}): {password}", username.trim());
    println!("Az első belépéskor le kell cserélni; a felhasználó minden eszköze kilépett.");
    Ok(())
}

async fn run() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "Vela-szerver indul");
    let pool = connect(&config.database_url).await?;
    api::folders::ensure(&pool, &config.library).await?;
    let covers = Arc::new(CoverStore::new(config.data_dir.join("covers")).context("a borítómappa nem hozható létre")?);
    if std::env::var("VELA_ADMIN_TOKEN").is_ok_and(|v| !v.trim().is_empty()) {
        tracing::warn!("a VELA_ADMIN_TOKEN megszűnt, a szerver figyelmen kívül hagyja: felhasználói fiókkal kell belépni");
    }
    let old_token = config.data_dir.join("admin-token");
    if old_token.exists() && std::fs::remove_file(&old_token).is_ok() {
        tracing::info!("a régi admin-token törölve: {}", old_token.display());
    }
    let setup = auth::prepare_setup(&pool, &config.data_dir).await?;
    match &config.web_dir {
        Some(dir) if dir.join("index.html").is_file() => tracing::info!("webes admin: {}", dir.display()),
        Some(dir) => tracing::warn!("VELA_WEB_DIR: nincs index.html itt: {} (a webes admin nem érhető el)", dir.display()),
        None => tracing::info!("nincs VELA_WEB_DIR: csak az API fut, webes admin nélkül"),
    }
    let transcoder = match &config.ffmpeg {
        None => {
            tracing::info!("VELA_FFMPEG=ki: nincs átkódolás, csak az eredeti fájlok mennek");
            None
        }
        Some(ffmpeg) => match Transcoder::detect(ffmpeg).await {
            Ok(t) => Some(Arc::new(t)),
            Err(e) => {
                tracing::warn!("nincs átkódolás ({e:#}); az eredeti fájlok így is mennek");
                None
            }
        },
    };
    let analyzer_token = analysis::prepare_token(&config.data_dir, config.analyzer_token.clone()).context("az elemző tokenje nem készíthető el")?;
    let opts = vela_server::Options {
        name: config.name.clone(),
        scan_threads: config.scan_threads,
        scan_at: config.scan_at,
        setup,
        web_dir: config.web_dir.clone(),
        transcoder,
        lrclib_url: config.lrclib_url.clone(),
        musicbrainz_url: config.musicbrainz_url.clone(),
        coverart_url: config.coverart_url.clone(),
        analyzer_token: Some(analyzer_token),
    };
    let (app, scanner) = vela_server::app(pool, covers, opts);
    let advert = if config.mdns {
        match mdns::Advert::start(&config.name, config.listen.port()) {
            Ok(a) => Some(a),
            Err(e) => {
                tracing::warn!("a helyi hálózati hirdetés nem indult ({e:#}); az appokban a cím kézzel is megadható");
                None
            }
        }
    } else {
        None
    };

    if config.scan_on_start
        && let Err(e) = scanner.start(None, false).await
    {
        tracing::warn!("az induló szkennelés nem indult: {e}");
    }
    if let Some(at) = config.scan_at {
        tracing::info!("napi szkennelés: {}", at.format("%H:%M"));
        tokio::spawn(scan::run_daily(scanner.clone(), at));
    }

    let listener = tokio::net::TcpListener::bind(config.listen).await.with_context(|| format!("a {} cím foglalt", config.listen))?;
    tracing::info!("figyel: http://{}", config.listen);
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(shutdown(scanner)).await?;
    if let Some(a) = advert {
        a.stop();
    }
    tracing::info!("leállt");
    Ok(())
}

/// Ctrl+C vagy SIGTERM (Docker): a futó szkennelés leáll, a kérések befejeződnek.
async fn shutdown(scanner: Arc<scan::Scanner>) {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {}
        () = term => {}
    }
    tracing::info!("leállítás…");
    scanner.stop();
}
