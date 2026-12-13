//! A Docker-frissítő segédtároló: `vela-server frissito`.
//!
//! A szerver (a webes admin „Frissítés” gombjára) ide küldi: `POST /frissites`
//! `{"kep": "ghcr.io/adamz11/vela-server", "cimke": "X.Y.Z"}`, `Authorization: Bearer <token>`.
//! A segédtároló a Docker-foglalaton (`/var/run/docker.sock`) át:
//!
//! 1. letölti a képet (`kep:cimke`; ha a szerver a `latest` címkéjű képből fut, azt is átírja rá,
//!    hogy egy későbbi `docker compose up -d` ne a régit indítsa);
//! 2. a szerver tárolójával azonos beállításokkal (környezet, kötetek, portok, hálózatok,
//!    címkék) létrehoz egy újat az új képből;
//! 3. leállítja a régit, átnevezi `<név>-regi`-re, az újat a régi nevére, és elindítja;
//! 4. megvárja, hogy az új szerver az új verzióval válaszoljon a `/api/health`-en;
//! 5. siker esetén törli a régit; hiba esetén visszaállítja (a régi indul újra).
//!
//! `GET /allapot`: az utolsó munka állása. Mindkét végponthoz a `VELA_UPDATER_TOKEN` kell.
//!
//! A Docker-foglalat a gépen rendszergazdai (root) jogot ad: lásd `deploy/README.md`.
//!
//! Környezeti változók: `VELA_UPDATER_TOKEN` (kötelező), `VELA_UPDATER_LISTEN` (alapból
//! `0.0.0.0:8090`), `VELA_SERVER_CONTAINER` (a szerver tárolójának neve; alapból a compose
//! `server` szolgáltatása a segédtárolóval azonos projektben), `VELA_COMPOSE_PROJECT` (ha a
//! saját tárolójából nem derül ki), `DOCKER_SOCKET` (alapból `/var/run/docker.sock`).

/// A `vela-server frissito` parancs.
pub async fn run() -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        imp::run().await
    }
    #[cfg(not(unix))]
    {
        anyhow::bail!("a frissítő segédtároló csak Linuxon, Dockerben fut (a Docker-foglalaton át cseréli a szerver tárolóját)")
    }
}

/// Állandó idejű összehasonlítás (a token ne legyen kitalálható a válaszidőből).
pub fn same_secret(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Képcímke: betű, szám, `.`, `_`, `-` (legfeljebb 128 karakter).
pub fn valid_tag(tag: &str) -> bool {
    !tag.is_empty() && tag.len() <= 128 && !tag.starts_with(['.', '-']) && tag.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// A kép neve címke és kivonat nélkül: `ghcr.io/adamz11/vela-server:0.1.0` → `ghcr.io/adamz11/vela-server`.
pub fn image_repo(image: &str) -> &str {
    let image = image.split('@').next().unwrap_or(image);
    match image.rfind(':') {
        Some(i) if !image[i..].contains('/') => &image[..i],
        _ => image,
    }
}

/// A kép címkéje (`latest`, ha nincs megadva).
pub fn image_tag(image: &str) -> &str {
    let image = image.split('@').next().unwrap_or(image);
    match image.rfind(':') {
        Some(i) if !image[i..].contains('/') => &image[i + 1..],
        _ => "latest",
    }
}

/// Lekérdezési paraméter kódolása.
pub fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Az új tároló beállításai a régi `inspect`-jéből: a kép cseréje, a régi kép alapértékei
/// (környezet, parancs, címkék) kimaradnak, hogy az új kép sajátjai érvényesüljenek.
pub fn create_body(old: &serde_json::Value, old_image: &serde_json::Value, image: &str, image_id: &str) -> serde_json::Value {
    use serde_json::{Map, Value};
    let mut config = old["Config"].clone();
    let base = &old_image["Config"];
    config["Image"] = Value::String(image.to_owned());
    if let (Some(env), Some(base_env)) = (config["Env"].as_array().cloned(), base["Env"].as_array()) {
        config["Env"] = Value::Array(env.into_iter().filter(|e| !base_env.contains(e)).collect());
    }
    for key in ["Cmd", "Entrypoint"] {
        if !config[key].is_null() && config[key] == base[key] {
            config[key] = Value::Null;
        }
    }
    if let Some(labels) = config["Labels"].as_object_mut() {
        if let Some(base_labels) = base["Labels"].as_object() {
            labels.retain(|k, v| base_labels.get(k) != Some(v));
        }
        if labels.contains_key("com.docker.compose.image") {
            labels.insert("com.docker.compose.image".into(), Value::String(image_id.to_owned()));
        }
    }
    // Az alapértelmezett gépnév a régi tároló azonosítója volt.
    let id = old["Id"].as_str().unwrap_or_default();
    if let Some(host) = config["Hostname"].as_str()
        && !host.is_empty()
        && id.starts_with(host)
    {
        config.as_object_mut().map(|c| c.remove("Hostname"));
    }
    let mut endpoints = Map::new();
    if let Some(networks) = old["NetworkSettings"]["Networks"].as_object() {
        for (name, ep) in networks {
            let aliases: Vec<Value> = ep["Aliases"]
                .as_array()
                .map(|a| a.iter().filter(|v| v.as_str().is_some_and(|s| !id.starts_with(s))).cloned().collect())
                .unwrap_or_default();
            let mut e = Map::new();
            e.insert("Aliases".into(), Value::Array(aliases));
            for key in ["IPAMConfig", "Links", "DriverOpts"] {
                if !ep[key].is_null() {
                    e.insert(key.into(), ep[key].clone());
                }
            }
            endpoints.insert(name.clone(), Value::Object(e));
        }
    }
    let mut body = config;
    body["HostConfig"] = old["HostConfig"].clone();
    body["NetworkingConfig"] = serde_json::json!({ "EndpointsConfig": endpoints });
    body
}

#[cfg(unix)]
mod imp {
    use std::net::SocketAddr;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use anyhow::{Context, anyhow, bail};
    use axum::Json;
    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode, header};
    use axum::response::{IntoResponse, Response};
    use axum::routing::{get, post};
    use chrono::{DateTime, Utc};
    use http_body_util::{BodyExt, Full};
    use hyper::body::Bytes;
    use hyper_util::rt::TokioIo;
    use serde::{Deserialize, Serialize};
    use serde_json::{Value, json};

    use super::{create_body, enc, image_repo, image_tag, same_secret, valid_tag};

    #[derive(Debug, Clone, Serialize)]
    struct Status {
        /// `tetlen` | `fut` | `kesz` | `hiba`
        allapot: &'static str,
        lepes: String,
        uzenet: Option<String>,
        cimke: Option<String>,
        ido: DateTime<Utc>,
    }

    struct Helper {
        token: String,
        docker: Docker,
        container: Option<String>,
        project: Option<String>,
        status: Mutex<Status>,
    }

    impl Helper {
        fn set(&self, allapot: &'static str, lepes: &str, uzenet: Option<String>) {
            let mut st = self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            st.allapot = allapot;
            st.lepes = lepes.to_owned();
            st.uzenet = uzenet;
            st.ido = Utc::now();
        }

        fn step(&self, lepes: &str) {
            tracing::info!("{lepes}");
            self.set("fut", lepes, None);
        }

        fn authorized(&self, headers: &HeaderMap) -> bool {
            let given = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or_default();
            same_secret(given.trim().as_bytes(), self.token.as_bytes())
        }
    }

    pub async fn run() -> anyhow::Result<()> {
        let token = std::env::var("VELA_UPDATER_TOKEN").unwrap_or_default().trim().to_owned();
        if token.is_empty() {
            bail!("hiányzik a VELA_UPDATER_TOKEN (pl. openssl rand -hex 32; a szerver is ugyanezt kapja)");
        }
        if token.len() < 16 {
            tracing::warn!("a VELA_UPDATER_TOKEN rövid; legalább 32 véletlen karakter ajánlott");
        }
        let listen: SocketAddr = std::env::var("VELA_UPDATER_LISTEN")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "0.0.0.0:8090".into())
            .parse()
            .context("VELA_UPDATER_LISTEN: cím:port kell, pl. 0.0.0.0:8090")?;
        let socket = std::env::var("DOCKER_SOCKET").ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| "/var/run/docker.sock".into());
        let docker = Docker { socket: PathBuf::from(socket) };
        let version = docker.json("GET", "/version", None).await.context("a Docker-foglalat nem érhető el (kötetként kell: /var/run/docker.sock, root felhasználóval)")?;
        tracing::info!("Docker {} elérhető", version["Version"].as_str().unwrap_or("?"));
        let env = |k: &str| std::env::var(k).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        let helper = Arc::new(Helper {
            token,
            docker,
            container: env("VELA_SERVER_CONTAINER"),
            project: env("VELA_COMPOSE_PROJECT"),
            status: Mutex::new(Status { allapot: "tetlen", lepes: String::new(), uzenet: None, cimke: None, ido: Utc::now() }),
        });
        let app = axum::Router::new().route("/frissites", post(start)).route("/allapot", get(status)).with_state(helper);
        let listener = tokio::net::TcpListener::bind(listen).await.with_context(|| format!("a {listen} cím foglalt"))?;
        tracing::info!("a frissítő figyel: http://{listen}");
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    () = async { if let Some(t) = term.as_mut() { t.recv().await; } else { std::future::pending::<()>().await } } => {}
                }
            })
            .await?;
        Ok(())
    }

    fn reply(status: StatusCode, uzenet: &str) -> Response {
        (status, Json(json!({ "uzenet": uzenet }))).into_response()
    }

    async fn status(State(h): State<Arc<Helper>>, headers: HeaderMap) -> Response {
        if !h.authorized(&headers) {
            return reply(StatusCode::UNAUTHORIZED, "hibás vagy hiányzó token");
        }
        let st = h.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        Json(st).into_response()
    }

    #[derive(Deserialize)]
    struct Request {
        kep: String,
        cimke: String,
    }

    async fn start(State(h): State<Arc<Helper>>, headers: HeaderMap, body: Option<Json<Request>>) -> Response {
        if !h.authorized(&headers) {
            tracing::warn!("frissítési kérés hibás tokennel");
            return reply(StatusCode::UNAUTHORIZED, "hibás vagy hiányzó token");
        }
        let Some(Json(req)) = body else {
            return reply(StatusCode::BAD_REQUEST, "a törzs JSON legyen: {\"kep\": \"…\", \"cimke\": \"…\"}");
        };
        if !valid_tag(&req.cimke) || req.kep.is_empty() || req.kep.contains(['@', ' ']) || image_repo(&req.kep) != req.kep {
            return reply(StatusCode::BAD_REQUEST, "hibás kép vagy címke");
        }
        {
            let mut st = h.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if st.allapot == "fut" {
                return reply(StatusCode::CONFLICT, "már fut egy frissítés");
            }
            *st = Status { allapot: "fut", lepes: "indul".into(), uzenet: None, cimke: Some(req.cimke.clone()), ido: Utc::now() };
        }
        tracing::info!("frissítés: {}:{}", req.kep, req.cimke);
        let helper = h.clone();
        tokio::spawn(async move {
            match update(&helper, &req.kep, &req.cimke).await {
                Ok(()) => {
                    tracing::info!("a frissítés kész: {}", req.cimke);
                    helper.set("kesz", "kész", Some(format!("A szerver a {} verzióval fut.", req.cimke)));
                }
                Err(e) => {
                    tracing::error!("a frissítés nem sikerült: {e:#}");
                    helper.set("hiba", "hiba", Some(format!("{e:#}")));
                }
            }
        });
        (StatusCode::ACCEPTED, Json(json!({ "uzenet": "a frissítés elindult" }))).into_response()
    }

    /// A szerver tárolója: a megadott név, vagy a compose `server` szolgáltatása a projektben.
    async fn find_server(h: &Helper) -> anyhow::Result<Value> {
        if let Some(name) = &h.container {
            return h.docker.json("GET", &format!("/containers/{}/json", enc(name)), None).await.with_context(|| format!("nincs „{name}” nevű tároló"));
        }
        let project = match &h.project {
            Some(p) => p.clone(),
            None => own_project(h).await.unwrap_or_else(|| "vela".into()),
        };
        let filters = json!({ "label": [format!("com.docker.compose.project={project}"), "com.docker.compose.service=server"] });
        let list = h.docker.json("GET", &format!("/containers/json?all=true&filters={}", enc(&filters.to_string())), None).await?;
        let ids: Vec<&str> = list.as_array().map(|a| a.iter().filter_map(|c| c["Id"].as_str()).collect()).unwrap_or_default();
        match ids.as_slice() {
            [id] => h.docker.json("GET", &format!("/containers/{id}/json"), None).await,
            [] => bail!("nincs „server” szolgáltatás a(z) „{project}” compose-projektben (VELA_SERVER_CONTAINER-rel megadható)"),
            _ => bail!("több „server” tároló van a(z) „{project}” projektben; add meg a VELA_SERVER_CONTAINER-t"),
        }
    }

    /// A saját tároló compose-projektje (a gépnév alapból a tároló azonosítója).
    async fn own_project(h: &Helper) -> Option<String> {
        let host = std::fs::read_to_string("/etc/hostname").ok()?.trim().to_owned();
        let me = h.docker.json("GET", &format!("/containers/{}/json", enc(&host)), None).await.ok()?;
        me["Config"]["Labels"]["com.docker.compose.project"].as_str().map(str::to_owned)
    }

    async fn update(h: &Helper, kep: &str, cimke: &str) -> anyhow::Result<()> {
        let d = &h.docker;
        h.step("a szerver tárolójának keresése");
        let old = find_server(h).await?;
        let old_id = old["Id"].as_str().context("a tárolónak nincs azonosítója")?.to_owned();
        let name = old["Name"].as_str().unwrap_or_default().trim_start_matches('/').to_owned();
        let old_image_ref = old["Config"]["Image"].as_str().unwrap_or_default().to_owned();
        if !image_repo(&old_image_ref).eq_ignore_ascii_case(kep) {
            bail!("a(z) „{name}” tároló nem a(z) {kep} képből fut, hanem: {old_image_ref}");
        }
        let follows_latest = image_tag(&old_image_ref) == "latest";

        h.step(&format!("a kép letöltése: {kep}:{cimke}"));
        d.pull(kep, cimke).await?;
        let new_ref = format!("{kep}:{cimke}");
        let new_image = d.json("GET", &format!("/images/{}/json", new_ref), None).await.context("a letöltött kép nem található")?;
        let new_image_id = new_image["Id"].as_str().unwrap_or_default().to_owned();
        if old["Image"].as_str() == Some(new_image_id.as_str()) {
            bail!("a szerver már a(z) {new_ref} képből fut");
        }
        let image_for_container = if follows_latest {
            // A `latest` is az új képre mutasson: a compose a következő `up -d`-nél is ezt indítsa.
            d.call("POST", &format!("/images/{new_ref}/tag?repo={}&tag=latest", enc(kep)), None).await?;
            old_image_ref.clone()
        } else {
            new_ref.clone()
        };
        let old_image = d.json("GET", &format!("/images/{}/json", old["Image"].as_str().unwrap_or_default()), None).await.unwrap_or(Value::Null);

        h.step("az új tároló létrehozása");
        let temp = format!("{name}-uj");
        let backup = format!("{name}-regi");
        let _ = d.call("DELETE", &format!("/containers/{}?force=true", enc(&temp)), None).await;
        let body = create_body(&old, &old_image, &image_for_container, &new_image_id);
        let created = d.json("POST", &format!("/containers/create?name={}", enc(&temp)), Some(body)).await.context("az új tároló nem hozható létre")?;
        let new_id = created["Id"].as_str().context("az új tárolónak nincs azonosítója")?.to_owned();

        h.step("a régi szerver leállítása");
        if let Err(e) = d.call("POST", &format!("/containers/{old_id}/stop?t=30"), None).await {
            let _ = d.call("DELETE", &format!("/containers/{new_id}?force=true"), None).await;
            return Err(e.context("a régi szerver nem állítható le"));
        }
        let result = async {
            let _ = d.call("DELETE", &format!("/containers/{}?force=true", enc(&backup)), None).await;
            d.call("POST", &format!("/containers/{old_id}/rename?name={}", enc(&backup)), None).await?;
            d.call("POST", &format!("/containers/{new_id}/rename?name={}", enc(&name)), None).await?;
            h.step("az új szerver indítása");
            d.call("POST", &format!("/containers/{new_id}/start"), None).await?;
            h.step("várakozás az új szerverre");
            wait_healthy(d, &new_id, &name, &old, cimke).await
        }
        .await;
        match result {
            Ok(()) => {
                h.step("a régi tároló törlése");
                if let Err(e) = d.call("DELETE", &format!("/containers/{old_id}"), None).await {
                    tracing::warn!("a régi tároló ({backup}) nem törölhető: {e:#}");
                }
                Ok(())
            }
            Err(e) => {
                tracing::error!("hiba: {e:#}; visszaállítás a régi szerverre");
                h.step("visszaállítás a régi szerverre");
                let _ = d.call("POST", &format!("/containers/{new_id}/stop?t=10"), None).await;
                let _ = d.call("DELETE", &format!("/containers/{new_id}?force=true"), None).await;
                let _ = d.call("POST", &format!("/containers/{old_id}/rename?name={}", enc(&name)), None).await;
                match d.call("POST", &format!("/containers/{old_id}/start"), None).await {
                    Ok(_) => Err(e.context("a frissítés nem sikerült, a régi szerver fut újra")),
                    Err(e2) => Err(e.context(format!("a frissítés nem sikerült, és a régi szerver sem indult újra ({e2:#}); docker compose up -d"))),
                }
            }
        }
    }

    /// Fut-e az új tároló, és az új verzióval válaszol-e a `/api/health`-en (legfeljebb 3 percig:
    /// az első induláskor az adatbázis sémája is frissülhet).
    async fn wait_healthy(d: &Docker, id: &str, name: &str, old: &Value, version: &str) -> anyhow::Result<()> {
        let port = old["Config"]["Env"]
            .as_array()
            .and_then(|env| env.iter().filter_map(Value::as_str).find_map(|e| e.strip_prefix("VELA_LISTEN=")))
            .and_then(|l| l.rsplit(':').next())
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(8080);
        let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
        let mut last = String::from("még nem válaszol");
        while tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let info = d.json("GET", &format!("/containers/{id}/json"), None).await?;
            let state = &info["State"];
            if state["Running"] != Value::Bool(true) {
                if state["Status"].as_str() == Some("exited") || state["Restarting"] == Value::Bool(true) {
                    bail!("az új szerver leállt (kilépési kód: {})", state["ExitCode"]);
                }
                continue;
            }
            let mut hosts = vec![name.to_owned()];
            if let Some(nets) = info["NetworkSettings"]["Networks"].as_object() {
                hosts.extend(nets.values().filter_map(|n| n["IPAddress"].as_str()).filter(|ip| !ip.is_empty()).map(str::to_owned));
            }
            for host in hosts {
                match health(&host, port).await {
                    Ok(v) if v == version => return Ok(()),
                    Ok(v) => last = format!("a(z) {v} verzió válaszol"),
                    Err(e) => last = e,
                }
            }
        }
        bail!("az új szerver 3 perc alatt sem válaszolt az új verzióval ({last})")
    }

    async fn health(host: &str, port: u16) -> Result<String, String> {
        let url = format!("http://{host}:{port}/api/health");
        tokio::task::spawn_blocking(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(3))).http_status_as_error(false).build().into();
            let mut res = agent.get(&url).call().map_err(|e| e.to_string())?;
            let text = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
            let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            v["version"].as_str().map(str::to_owned).ok_or_else(|| "nincs verzió a válaszban".to_owned())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// Minimális Docker Engine API-kliens a unix foglalaton át (HTTP/1.1, kérésenként új kapcsolat).
    struct Docker {
        socket: PathBuf,
    }

    impl Docker {
        async fn call(&self, method: &str, path: &str, body: Option<Value>) -> anyhow::Result<Bytes> {
            let stream = tokio::net::UnixStream::connect(&self.socket).await.with_context(|| format!("{}", self.socket.display()))?;
            let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
            tokio::spawn(async move {
                let _ = conn.await;
            });
            let data = body.map(|b| b.to_string()).unwrap_or_default();
            let req = hyper::Request::builder()
                .method(method)
                .uri(path)
                .header(hyper::header::HOST, "docker")
                .header(hyper::header::CONTENT_TYPE, "application/json")
                .body(Full::new(Bytes::from(data)))?;
            let res = sender.send_request(req).await.with_context(|| format!("{method} {path}"))?;
            let status = res.status();
            let bytes = res.into_body().collect().await?.to_bytes();
            if !status.is_success() {
                let msg = serde_json::from_slice::<Value>(&bytes).ok().and_then(|v| v["message"].as_str().map(str::to_owned)).unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned());
                return Err(anyhow!("Docker: {method} {}: HTTP {}: {}", path.split('?').next().unwrap_or(path), status.as_u16(), msg.trim()));
            }
            Ok(bytes)
        }

        async fn json(&self, method: &str, path: &str, body: Option<Value>) -> anyhow::Result<Value> {
            let bytes = self.call(method, path, body).await?;
            if bytes.is_empty() {
                return Ok(Value::Null);
            }
            Ok(serde_json::from_slice(&bytes)?)
        }

        /// A kép letöltése; a válasz soronkénti JSON, a hiba is ebben jön.
        async fn pull(&self, image: &str, tag: &str) -> anyhow::Result<()> {
            let bytes = self.call("POST", &format!("/images/create?fromImage={}&tag={}", enc(image), enc(tag)), None).await?;
            for line in bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
                if let Ok(v) = serde_json::from_slice::<Value>(line)
                    && let Some(err) = v["error"].as_str().or(v["errorDetail"]["message"].as_str())
                {
                    bail!("a kép letöltése nem sikerült ({image}:{tag}): {err}");
                }
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn compares_secrets() {
        assert!(same_secret(b"abc", b"abc"));
        assert!(!same_secret(b"abc", b"abd"));
        assert!(!same_secret(b"abc", b"abcd"));
        assert!(!same_secret(b"", b"x"));
    }

    #[test]
    fn parses_image_names() {
        assert_eq!(image_repo("ghcr.io/adamz11/vela-server:0.1.0"), "ghcr.io/adamz11/vela-server");
        assert_eq!(image_tag("ghcr.io/adamz11/vela-server:0.1.0"), "0.1.0");
        assert_eq!(image_repo("ghcr.io/adamz11/vela-server"), "ghcr.io/adamz11/vela-server");
        assert_eq!(image_tag("ghcr.io/adamz11/vela-server"), "latest");
        assert_eq!(image_repo("localhost:5000/vela-server"), "localhost:5000/vela-server");
        assert_eq!(image_tag("localhost:5000/vela-server:latest"), "latest");
        assert_eq!(image_repo("vela@sha256:abc"), "vela");
        assert!(valid_tag("0.1.1") && valid_tag("latest") && valid_tag("1.0.0-rc.1"));
        assert!(!valid_tag("") && !valid_tag("../x") && !valid_tag("a b") && !valid_tag("-x"));
        assert_eq!(enc("a=b,c/d"), "a%3Db%2Cc%2Fd");
    }

    #[test]
    fn builds_the_new_container_from_the_old() {
        let old = json!({
            "Id": "0123456789abcdef",
            "Image": "sha256:old",
            "Config": {
                "Hostname": "0123456789ab",
                "Image": "ghcr.io/adamz11/vela-server:latest",
                "Env": ["VELA_DATABASE_URL=postgres://x", "PATH=/usr/bin", "VELA_WEB_DIR=/app/web"],
                "Entrypoint": ["vela-server"],
                "Cmd": null,
                "Labels": {
                    "com.docker.compose.project": "vela",
                    "com.docker.compose.service": "server",
                    "com.docker.compose.image": "sha256:old",
                    "org.opencontainers.image.source": "https://github.com/AdamZ11/Vela"
                }
            },
            "HostConfig": { "Binds": ["/srv/zene:/zene:ro"], "PortBindings": { "8080/tcp": [{ "HostPort": "8080" }] } },
            "NetworkSettings": { "Networks": { "vela_default": { "Aliases": ["server", "0123456789ab"], "IPAddress": "172.18.0.3", "NetworkID": "n" } } }
        });
        let image = json!({ "Config": {
            "Env": ["PATH=/usr/bin", "VELA_WEB_DIR=/app/web"],
            "Entrypoint": ["vela-server"],
            "Labels": { "org.opencontainers.image.source": "https://github.com/AdamZ11/Vela" }
        }});
        let body = create_body(&old, &image, "ghcr.io/adamz11/vela-server:latest", "sha256:new");
        assert_eq!(body["Image"], "ghcr.io/adamz11/vela-server:latest");
        assert_eq!(body["Env"], json!(["VELA_DATABASE_URL=postgres://x"]));
        assert!(body["Entrypoint"].is_null());
        assert!(body.get("Hostname").is_none());
        assert_eq!(body["Labels"]["com.docker.compose.image"], "sha256:new");
        assert_eq!(body["Labels"]["com.docker.compose.service"], "server");
        assert!(body["Labels"].get("org.opencontainers.image.source").is_none());
        assert_eq!(body["HostConfig"]["Binds"], json!(["/srv/zene:/zene:ro"]));
        assert_eq!(body["NetworkingConfig"]["EndpointsConfig"]["vela_default"]["Aliases"], json!(["server"]));
        assert!(body["NetworkingConfig"]["EndpointsConfig"]["vela_default"].get("IPAddress").is_none());
    }
}
