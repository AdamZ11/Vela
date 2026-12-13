//! MQA és EXPLICIT: a szkennelés felismeri, az API jelzi, és az MQA-szűrő külön listázza.

mod common;

use std::path::Path;

use common::{T, TestApp, wav, write_track};
use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::tag::{Tag, TagType};

/// Az MQA szinkronszava (36 bit), ahogy a motor keresi.
const SYNC: u64 = 0xB_E049_8C88;

/// 24/48-as WAV, amelyben a jobb csatorna 3. bitjén (L XOR R) kétszer szerepel a szinkronszó.
fn mqa_wav(path: &Path) {
    let frames = 48_000;
    let mut v = wav(48_000, 24, frames);
    for at in [1_000usize, 20_000] {
        for i in 0..36 {
            if (SYNC >> (35 - i)) & 1 == 1 {
                let right = 44 + (at + i) * 6 + 3;
                v[right] |= 1 << 3;
            }
        }
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, v).unwrap();
    let mut tag = Tag::new(TagType::Id3v2);
    tag.set_album("Partvonal".into());
    tag.set_artist("Lidia Mare".into());
    tag.set_title("Apály".into());
    tag.save_to_path(path, WriteOptions::default()).unwrap();
}

#[tokio::test]
async fn mqa_and_explicit_are_recognised_and_listed() {
    let Some(t) = TestApp::new().await else { return };
    let lib = tempfile::tempdir().unwrap();
    let root = lib.path().join("zene");
    mqa_wav(&root.join("Lidia Mare - Partvonal/01.wav"));
    let explicit = root.join("Kovács Trió - Só és szél/01.wav");
    write_track(&explicit, 44_100, 16, 1.0, T { album: Some("Só és szél"), artist: Some("Kovács Trió"), title: Some("Vihar"), ..T::default() });
    let mut tag = lofty::read_from_path(&explicit).unwrap().primary_tag().unwrap().clone();
    tag.insert_text(ItemKey::ParentalAdvisory, "1".into());
    tag.save_to_path(&explicit, WriteOptions::default()).unwrap();
    write_track(&root.join("Kovács Trió - Fekete tenger/01.wav"), 44_100, 16, 1.0, T { album: Some("Fekete tenger"), artist: Some("Kovács Trió"), title: Some("Csend"), ..T::default() });

    let (status, folder) = t.call(axum::http::Method::POST, "/api/folders", Some(serde_json::json!({ "path": root.to_string_lossy() }))).await;
    assert_eq!(status, axum::http::StatusCode::CREATED, "{folder}");
    assert_eq!(t.wait_scan().await["status"], "done");

    let all = t.get("/api/albums?sort=title").await;
    assert_eq!(all["total"], 3);
    let by = |title: &str| all["items"].as_array().unwrap().iter().find(|a| a["title"] == title).unwrap().clone();
    assert_eq!((by("Partvonal")["mqa"].as_bool(), by("Partvonal")["explicit"].as_bool()), (Some(true), Some(false)));
    assert_eq!((by("Só és szél")["mqa"].as_bool(), by("Só és szél")["explicit"].as_bool()), (Some(false), Some(true)));
    assert_eq!((by("Fekete tenger")["mqa"].as_bool(), by("Fekete tenger")["explicit"].as_bool()), (Some(false), Some(false)));

    // Külön lista: csak az MQA-album.
    let mqa = t.get("/api/albums?quality=mqa").await;
    assert_eq!(mqa["total"], 1);
    assert_eq!(mqa["items"][0]["title"], "Partvonal");
    assert_eq!(t.get("/api/tracks?quality=mqa").await["total"], 1);

    // A számok is jelzik.
    let detail = t.get(&format!("/api/albums/{}", by("Só és szél")["id"])).await;
    assert_eq!(detail["tracks"][0]["explicit"], true);
    assert_eq!(detail["versions"][0]["explicit"], true);
    let detail = t.get(&format!("/api/albums/{}", by("Partvonal")["id"])).await;
    assert_eq!((detail["tracks"][0]["mqa"].as_bool(), detail["versions"][0]["mqa"].as_bool()), (Some(true), Some(true)));
    assert!(detail["tracks"][0]["mqaOriginalRate"].is_null());

    t.drop().await;
}
