//! Közös segédek az integrációs tesztekhez: ideiglenes adatbázis, generált hangfájlok,
//! HTTP-hívások.
//!
//! Az adatbázisos tesztekhez kell egy PostgreSQL (pl. `deploy/compose.dev.yaml`), és a
//! `VELA_TEST_DATABASE_URL` vagy `DATABASE_URL` változó. Ha egyik sincs, a tesztek
//! kihagyódnak (és ezt kiírják).

#![allow(dead_code)]

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::BodyExt;
use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::{Tag, TagType};
use serde_json::Value;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use vela_server::auth::{self, Role, SessionKind, Setup};
use vela_server::covers::CoverStore;
use vela_server::scan::Scanner;

/// A `TestApp::new` által létrehozott admin.
pub const ADMIN: &str = "admin";
pub const ADMIN_PASSWORD: &str = "admin-jelszo-123";

pub struct TestDb {
    admin_url: String,
    name: String,
    pub pool: PgPool,
}

impl TestDb {
    /// Új, üres adatbázis a sémával; `None`, ha nincs megadva Postgres.
    pub async fn new() -> Option<Self> {
        let Some(url) = std::env::var("VELA_TEST_DATABASE_URL").ok().or_else(|| std::env::var("DATABASE_URL").ok()) else {
            eprintln!("KIHAGYVA: nincs VELA_TEST_DATABASE_URL / DATABASE_URL (lásd server/README.md)");
            return None;
        };
        let admin = PgPoolOptions::new().max_connections(1).connect(&url).await.expect("a teszt-Postgres nem érhető el");
        let mut bytes = [0u8; 6];
        rand_bytes(&mut bytes);
        let name = format!("vela_test_{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>());
        sqlx::query(&format!("CREATE DATABASE {name}")).execute(&admin).await.expect("CREATE DATABASE");
        admin.close().await;
        let pool = PgPoolOptions::new().max_connections(8).connect(&with_db(&url, &name)).await.expect("teszt-adatbázis");
        vela_server::MIGRATOR.run(&pool).await.expect("migrációk");
        Some(Self { admin_url: url, name, pool })
    }

    pub async fn drop(self) {
        self.pool.close().await;
        let admin = PgPoolOptions::new().max_connections(1).connect(&self.admin_url).await.expect("admin");
        sqlx::query(&format!("DROP DATABASE IF EXISTS {} WITH (FORCE)", self.name)).execute(&admin).await.expect("DROP DATABASE");
    }
}

fn rand_bytes(buf: &mut [u8]) {
    rand::fill(buf);
}

/// Az adatbázis nevének cseréje a kapcsolódási címben.
fn with_db(url: &str, db: &str) -> String {
    let (base, query) = url.split_once('?').map_or((url, None), |(b, q)| (b, Some(q)));
    let base = match base.rfind('/') {
        Some(i) if base[..i].contains("://") && i > base.find("://").unwrap() + 2 => &base[..i],
        _ => base,
    };
    match query {
        Some(q) => format!("{base}/{db}?{q}"),
        None => format!("{base}/{db}"),
    }
}

pub struct TestApp {
    pub db: TestDb,
    pub app: Router,
    pub scanner: Arc<Scanner>,
    pub covers_dir: tempfile::TempDir,
    /// Az admin munkamenet-tokenje (a `call` ezzel hív).
    pub token: String,
}

impl TestApp {
    /// Alkalmazás egy admin felhasználóval (`ADMIN`) és annak egy munkamenetével.
    pub async fn new() -> Option<Self> {
        Self::with_options(vela_server::Options::default()).await
    }

    /// Alkalmazás felhasználó nélkül; `code`: az első admin beállítókódja.
    pub async fn with_setup(code: Option<&str>) -> Option<Self> {
        let setup = code.map(|c| Setup { code: c.to_owned(), file: None });
        Self::build(vela_server::Options { setup, ..Default::default() }).await
    }

    /// Alkalmazás egy admin felhasználóval, a megadott beállításokkal.
    pub async fn with_options(opts: vela_server::Options) -> Option<Self> {
        let mut t = Self::build(opts).await?;
        let id = auth::create_user(&t.db.pool, ADMIN, ADMIN_PASSWORD, Role::Admin, false).await.unwrap();
        t.token = auth::create_session(&t.db.pool, id, SessionKind::App, "teszt", None, None).await.unwrap().1;
        Some(t)
    }

    async fn build(opts: vela_server::Options) -> Option<Self> {
        let db = TestDb::new().await?;
        let covers_dir = tempfile::tempdir().unwrap();
        let covers = Arc::new(CoverStore::new(covers_dir.path().join("covers")).unwrap());
        let (app, scanner) = vela_server::app(db.pool.clone(), covers, opts);
        Some(Self { db, app, scanner, covers_dir, token: String::new() })
    }

    pub async fn call(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call_as(&self.token, method, uri, body).await
    }

    /// Hívás a megadott tokennel (üres tokennel fejléc nélkül).
    pub async fn call_as(&self, token: &str, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let auth = format!("Bearer {token}");
        let headers: &[(&str, &str)] = if token.is_empty() { &[] } else { &[("authorization", &auth)] };
        let (status, _, json) = self.json(method, uri, body, headers).await;
        (status, json)
    }

    /// Hívás tetszőleges fejlécekkel, JSON-válasszal.
    pub async fn json(&self, method: Method, uri: &str, body: Option<Value>, headers: &[(&str, &str)]) -> (StatusCode, HeaderMap, Value) {
        let (status, headers, bytes) = self.raw(method, uri, body, headers).await;
        let json = if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap_or(Value::Null) };
        (status, headers, json)
    }

    pub async fn get(&self, uri: &str) -> Value {
        let (status, json) = self.call(Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::OK, "GET {uri}: {json}");
        json
    }

    pub async fn raw(&self, method: Method, uri: &str, body: Option<Value>, headers: &[(&str, &str)]) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut req = Request::builder().method(method).uri(uri);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let req = match body {
            Some(b) => req.header("content-type", "application/json").body(Body::from(b.to_string())).unwrap(),
            None => req.body(Body::empty()).unwrap(),
        };
        let res = tower::ServiceExt::oneshot(self.app.clone(), req).await.unwrap();
        let (parts, body) = res.into_parts();
        (parts.status, parts.headers, body.collect().await.unwrap().to_bytes().to_vec())
    }

    /// Nyers törzsű kérés (pl. képfeltöltés) az admin tokenjével, JSON-válasszal.
    pub async fn upload(&self, uri: &str, body: Vec<u8>, content_type: &str) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header("authorization", format!("Bearer {}", self.token))
            .header("content-type", content_type)
            .body(Body::from(body))
            .unwrap();
        let res = tower::ServiceExt::oneshot(self.app.clone(), req).await.unwrap();
        let (parts, body) = res.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        (parts.status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// Megvárja, hogy a futó szkennelés véget érjen, és visszaadja az eredményét.
    pub async fn wait_scan(&self) -> Value {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let status = self.get("/api/scan").await;
            if status["running"].is_null() {
                return status["last"].clone();
            }
            assert!(Instant::now() < deadline, "a szkennelés nem ért véget");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    pub async fn scan(&self) -> Value {
        let (status, json) = self.call(Method::POST, "/api/scan", None).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{json}");
        self.wait_scan().await
    }

    /// Új felhasználó egy app-munkamenettel: az azonosítója és a tokenje.
    pub async fn user(&self, username: &str, role: Role) -> (i64, String) {
        let id = auth::create_user(&self.db.pool, username, &format!("{username}-jelszava-1"), role, false).await.unwrap();
        let token = auth::create_session(&self.db.pool, id, SessionKind::App, "teszt", None, None).await.unwrap().1;
        (id, token)
    }

    pub async fn drop(self) {
        self.db.drop().await;
    }
}

/// Csendes WAV fájl.
pub fn wav(rate: u32, bits: u16, frames: usize) -> Vec<u8> {
    let channels = 2u16;
    let block = channels * bits / 8;
    let data_len = u32::try_from(frames).unwrap() * u32::from(block);
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&channels.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
    v.extend_from_slice(&block.to_le_bytes());
    v.extend_from_slice(&bits.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    v.resize(v.len() + data_len as usize, 0);
    v
}

/// Egyszínű PNG.
pub fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([30, 80, 140]));
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

#[derive(Default)]
pub struct T<'a> {
    pub album: Option<&'a str>,
    pub album_artist: Option<&'a str>,
    pub artist: Option<&'a str>,
    pub title: Option<&'a str>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<&'a str>,
    pub cover: Option<Vec<u8>>,
}

/// WAV fájl a megadott címkékkel (ID3v2).
pub fn write_track(path: &Path, rate: u32, bits: u16, seconds: f64, t: T<'_>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, wav(rate, bits, (f64::from(rate) * seconds) as usize)).unwrap();
    let mut tag = Tag::new(TagType::Id3v2);
    if let Some(v) = t.album {
        tag.set_album(v.into());
    }
    if let Some(v) = t.album_artist {
        tag.insert_text(ItemKey::AlbumArtist, v.into());
    }
    if let Some(v) = t.artist {
        tag.set_artist(v.into());
    }
    if let Some(v) = t.title {
        tag.set_title(v.into());
    }
    if let Some(v) = t.track {
        tag.set_track(v);
    }
    if let Some(v) = t.disc {
        tag.set_disk(v);
    }
    if let Some(v) = t.year {
        tag.insert_text(ItemKey::RecordingDate, v.into());
    }
    if let Some(c) = t.cover {
        tag.push_picture(Picture::unchecked(c).pic_type(PictureType::CoverFront).mime_type(MimeType::Png).build());
    }
    if !tag.is_empty() {
        tag.save_to_path(path, WriteOptions::default()).unwrap();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn db_name_is_replaced() {
        assert_eq!(super::with_db("postgres://vela:vela@localhost:5432/vela", "x"), "postgres://vela:vela@localhost:5432/x");
        assert_eq!(super::with_db("postgres://u@h/db?sslmode=disable", "x"), "postgres://u@h/x?sslmode=disable");
        assert_eq!(super::with_db("postgres://u@h:5432", "x"), "postgres://u@h:5432/x");
    }
}
