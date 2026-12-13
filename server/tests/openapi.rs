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

/// Minden `$ref` létező sémára mutasson (különben a kliensgenerátorok nem tudják feldolgozni).
#[test]
fn every_schema_reference_resolves() {
    let doc: serde_json::Value = serde_json::from_str(&vela_server::api::openapi_json()).unwrap();
    let schemas = doc["components"]["schemas"].as_object().unwrap();
    let text = doc.to_string();
    let missing: Vec<&str> = text
        .split("\"#/components/schemas/")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .filter(|name| !schemas.contains_key(*name))
        .collect();
    assert!(missing.is_empty(), "hiányzó sémák: {missing:?}");
}

/// Minden végpontnak saját azonosítója legyen (a kliensgenerátorok ebből neveznek el).
#[test]
fn operation_ids_are_unique() {
    let doc: serde_json::Value = serde_json::from_str(&vela_server::api::openapi_json()).unwrap();
    let mut seen = std::collections::HashMap::new();
    for (path, ops) in doc["paths"].as_object().unwrap() {
        for (method, op) in ops.as_object().unwrap() {
            let id = op["operationId"].as_str().unwrap_or_default().to_owned();
            if let Some(other) = seen.insert(id.clone(), format!("{method} {path}")) {
                panic!("a(z) „{id}” azonosító kétszer szerepel: {other} és {method} {path}");
            }
        }
    }
}
