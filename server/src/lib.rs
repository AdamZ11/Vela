//! # Vela-szerver
//!
//! - [`config`] – beállítások környezeti változókból
//! - [`scan`] – a zenetár szkennelése: mappák bejárása, címkék, borítók, albumverziók
//! - [`covers`] – borítóképek és bélyegképek
//! - [`api`] – a HTTP API (axum) és az OpenAPI leírása
//! - [`text`] – normalizálás (ékezetfüggetlen keresés) és formátumfeliratok

pub mod api;
pub mod config;
pub mod covers;
pub mod scan;
pub mod text;

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Kapcsolódás az adatbázishoz (induláskor a konténere még készülhet: 60 mp-ig próbálkozik),
/// és a séma frissítése.
pub async fn connect(url: &str) -> anyhow::Result<PgPool> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let pool = loop {
        match PgPoolOptions::new().max_connections(16).connect(url).await {
            Ok(pool) => break pool,
            Err(e) if Instant::now() < deadline => {
                tracing::warn!("az adatbázis még nem érhető el ({e}); újra 2 mp múlva");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(e) => return Err(e).context("nem sikerült kapcsolódni az adatbázishoz"),
        }
    };
    MIGRATOR.run(&pool).await.context("az adatbázis-séma frissítése nem sikerült")?;
    Ok(pool)
}

/// Az alkalmazás összerakása: állapot és útvonalak.
pub fn app(pool: PgPool, covers: Arc<covers::CoverStore>, admin_token: String, scan_threads: usize) -> (axum::Router, Arc<scan::Scanner>) {
    let scanner = scan::Scanner::new(pool.clone(), covers.clone(), scan_threads);
    let state = api::AppState { pool, scanner: scanner.clone(), covers, admin_token: admin_token.into(), started: Instant::now() };
    (api::router(state), scanner)
}
