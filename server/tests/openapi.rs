//! Az `api/openapi.json` a kódból készül; ez a teszt figyel, hogy a repóban lévő ne avuljon el.
//! Frissítés: `VELA_UPDATE_OPENAPI=1 cargo test -p vela-server --test openapi`.

#[test]
fn openapi_json_is_up_to_date() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../api/openapi.json");
    let generated = vela_server::api::openapi_json();
    if std::env::var_os("VELA_UPDATE_OPENAPI").is_some() {
        std::fs::write(&path, &generated).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(
        committed == generated,
        "Az api/openapi.json elavult. Frissítés: VELA_UPDATE_OPENAPI=1 cargo test -p vela-server --test openapi"
    );
}
