//! A webes admin felület kiszolgálása (`VELA_WEB_DIR`, a lefordított `admin-web/dist`).
//!
//! Ugyanarról a címről jön, mint az API: így a `SameSite=Strict` süti és az eredet-ellenőrzés
//! külön beállítás nélkül működik. Ami nem `/api/…` és nem létező fájl, arra az `index.html`
//! a válasz (a felület maga kezeli az útvonalakat, pl. `/felhasznalok`).

use std::path::PathBuf;

use axum::extract::Request;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use super::error::ApiError;

/// A felület biztonsági fejlécei. A stílus-attribútumok miatt kell a `'unsafe-inline'` a
/// stílusokhoz; szkript csak a saját fájlokból jöhet, és más oldal nem keretezheti be.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
                   font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

#[derive(Debug)]
pub struct WebUi {
    dir: PathBuf,
}

impl WebUi {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub async fn serve(&self, req: Request) -> Response {
        if !matches!(*req.method(), Method::GET | Method::HEAD) {
            return ApiError::new(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed", "Ezen a címen ez a HTTP-metódus nem használható.").into_response();
        }
        let path = req.uri().path().to_owned();
        let file = match self.file_for(&path) {
            Some(f) => f,
            // Hiányzó lefordított fájl (pl. régi verzióra hivatkozó lap): 404, nem az index.
            None if path.starts_with("/assets/") => return ApiError::not_found("fájl").into_response(),
            None => self.dir.join("index.html"),
        };
        let immutable = path.starts_with("/assets/");
        let mut res = ServeFile::new(&file).oneshot(req).await.unwrap_or_else(|never| match never {}).into_response();
        if res.status() == StatusCode::NOT_FOUND {
            return ApiError::new(StatusCode::NOT_FOUND, "web_missing", "A webes felület fájljai hiányoznak (VELA_WEB_DIR).").into_response();
        }
        let h = res.headers_mut();
        // A lefordított fájlok neve a tartalmuk hash-ét tartalmazza: örökre gyorsítótárazhatók.
        let cache = if immutable { "public, max-age=31536000, immutable" } else { "no-cache" };
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
        h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
        h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
        h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
        h.insert(header::REFERRER_POLICY, HeaderValue::from_static("same-origin"));
        res
    }

    /// A kérés útvonalához tartozó létező fájl a mappán belül (`..` és rejtett fájlok nélkül).
    fn file_for(&self, path: &str) -> Option<PathBuf> {
        let rel = path.trim_start_matches('/');
        if rel.is_empty() {
            return None;
        }
        let mut file = self.dir.clone();
        for part in rel.split('/') {
            if part.is_empty() || part.starts_with('.') || part.contains('\\') || part.contains(':') {
                return None;
            }
            file.push(part);
        }
        file.is_file().then_some(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_files_inside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("assets")).unwrap();
        std::fs::write(dir.path().join("assets/app-1a2b.js"), "x").unwrap();
        std::fs::write(dir.path().join(".env"), "titok").unwrap();
        let web = WebUi::new(dir.path().to_path_buf());
        assert!(web.file_for("/assets/app-1a2b.js").is_some());
        for path in ["/", "/felhasznalok", "/.env", "/assets/../.env", "/assets/./app-1a2b.js", "/assets//app-1a2b.js", "/assets", "/c:/windows/win.ini"] {
            assert!(web.file_for(path).is_none(), "{path}");
        }
    }
}
