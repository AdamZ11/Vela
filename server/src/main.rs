//! `vela-server` – a Vela zeneszerver.
//!
//! - `vela-server`: a szerver indítása (beállítások: környezeti változók, lásd README)
//! - `vela-server openapi`: az API OpenAPI leírása a kimenetre

use std::process::ExitCode;
use std::sync::Arc;

use anyhow::Context;
use tracing_subscriber::EnvFilter;
use vela_server::config::{self, Config};
use vela_server::covers::CoverStore;
use vela_server::{api, connect, scan};

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_env("VELA_LOG").unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn,lofty=error,symphonia_core=off,symphonia=off")),
        )
        .init();
    match std::env::args().nth(1).as_deref() {
        Some("openapi") => {
            print!("{}", api::openapi_json());
            ExitCode::SUCCESS
        }
        None => match run().await {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                tracing::error!("{e:#}");
                ExitCode::FAILURE
            }
        },
        Some(other) => {
            eprintln!("Ismeretlen parancs: {other}. Használat: vela-server [openapi]");
            ExitCode::from(2)
        }
    }
}

async fn run() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "Vela-szerver indul");
    let pool = connect(&config.database_url).await?;
    api::folders::ensure(&pool, &config.library).await?;
    let covers = Arc::new(CoverStore::new(config.data_dir.join("covers")).context("a borítómappa nem hozható létre")?);
    let token = config::admin_token(&config)?;
    let (app, scanner) = vela_server::app(pool, covers, token, config.scan_threads);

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
    axum::serve(listener, app).with_graceful_shutdown(shutdown(scanner)).await?;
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
