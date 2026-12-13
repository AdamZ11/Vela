//! A teljes út: mappa felvétele → szkennelés → böngészés, keresés, stream, borító,
//! összevonás, újraszkennelés, törlés. Valódi adatbázissal, generált hangfájlokkal.

mod common;

use std::path::Path;

use axum::http::{Method, StatusCode};
use common::{T, TestApp, png, write_track};
use serde_json::{Value, json};

/// A teszt zenetára:
/// - Yello – Baby kétszer: CD-minőségben (beágyazott borítóval) és 24/96-ban → duplikátum
/// - AC/DC – Back in Black két lemezmappában, a borító a mappában
/// - címke nélküli fájl, és egy sérült fájl
fn library(root: &Path) {
    let baby = |title, track| T { album: Some("Baby"), artist: Some("Yello"), title: Some(title), track: Some(track), year: Some("1991"), ..T::default() };
    write_track(&root.join("Yello - Baby/01.wav"), 44_100, 16, 1.0, T { cover: Some(png(600, 600)), ..baby("Homage To The Mountain", 1) });
    write_track(&root.join("Yello - Baby/02.wav"), 44_100, 16, 2.0, baby("On Track", 2));
    write_track(&root.join("Yello - Baby (24-96)/01.wav"), 96_000, 24, 1.0, baby("Homage To The Mountain", 1));
    write_track(&root.join("Yello - Baby (24-96)/02.wav"), 96_000, 24, 2.0, baby("On Track", 2));

    let bib = |title, disc| T {
        album: Some("Back in Black"),
        album_artist: Some("AC/DC"),
        artist: Some("AC/DC"),
        title: Some(title),
        track: Some(1),
        disc: Some(disc),
        year: Some("1980"),
        ..T::default()
    };
    write_track(&root.join("ACDC - Back in Black/CD2/01.wav"), 44_100, 16, 1.0, bib("Shoot to Thrill", 2));
    write_track(&root.join("ACDC - Back in Black/CD1/01.wav"), 44_100, 16, 1.0, bib("Hells Bells", 1));
    std::fs::write(root.join("ACDC - Back in Black/folder.png"), png(300, 300)).unwrap();

    write_track(&root.join("Ismeretlen/01 - Valami.wav"), 44_100, 16, 1.0, T::default());
    std::fs::create_dir_all(root.join("Sérült")).unwrap();
    std::fs::write(root.join("Sérült/rossz.flac"), b"ez nem flac").unwrap();
}

fn titles(page: &Value) -> Vec<String> {
    let mut t: Vec<String> = page["items"].as_array().unwrap().iter().map(|a| format!("{} – {}", a["artist"]["name"].as_str().unwrap(), a["title"].as_str().unwrap())).collect();
    t.sort();
    t
}

fn find<'a>(page: &'a Value, title: &str) -> &'a Value {
    page["items"].as_array().unwrap().iter().find(|a| a["title"] == title).unwrap_or_else(|| panic!("nincs: {title}"))
}

#[tokio::test]
async fn scan_browse_merge_rescan() {
    let Some(t) = TestApp::new().await else { return };
    let lib = tempfile::tempdir().unwrap();
    let root = lib.path().join("zene");
    library(&root);

    // Mappa felvétele → rögtön szkennel.
    let (status, folder) = t.call(Method::POST, "/api/folders", Some(json!({ "path": root.to_string_lossy() }))).await;
    assert_eq!(status, StatusCode::CREATED, "{folder}");
    let last = t.wait_scan().await;
    assert_eq!(last["status"], "done", "{last}");
    assert_eq!((last["filesSeen"].as_u64(), last["filesRead"].as_u64(), last["filesFailed"].as_u64()), (Some(8), Some(8), Some(1)));

    let folders = t.get("/api/folders").await;
    assert_eq!(folders[0]["albumCount"], 4);
    assert_eq!(folders[0]["trackCount"], 7);
    assert_eq!(folders[0]["problemCount"], 1);
    assert!(folders[0]["lastScanError"].is_null());

    // Albumok.
    let albums = t.get("/api/albums?sort=title").await;
    assert_eq!(albums["total"], 4);
    assert_eq!(titles(&albums), ["AC/DC – Back in Black", "Ismeretlen előadó – Ismeretlen", "Yello – Baby", "Yello – Baby"]);
    let hires = albums["items"].as_array().unwrap().iter().find(|a| a["quality"] == "hires").unwrap();
    assert_eq!((hires["format"].as_str(), hires["bits"].as_u64(), hires["sampleRate"].as_u64()), (Some("WAV 24/96"), Some(24), Some(96_000)));
    let cd_baby = albums["items"].as_array().unwrap().iter().find(|a| a["title"] == "Baby" && a["quality"] == "cd").unwrap();
    assert_eq!((cd_baby["year"].as_u64(), cd_baby["trackCount"].as_u64(), cd_baby["durationMs"].as_i64()), (Some(1991), Some(2), Some(3000)));
    let cover = cd_baby["cover"].as_str().expect("beágyazott borító").to_owned();
    assert!(hires["cover"].is_null());

    // Két lemez, egy album, a mappa borítójával.
    let bib = find(&albums, "Back in Black");
    let detail = t.get(&format!("/api/albums/{}", bib["id"])).await;
    let tracks: Vec<_> = detail["tracks"].as_array().unwrap().iter().map(|t| (t["discNo"].as_u64().unwrap(), t["title"].as_str().unwrap())).collect();
    assert_eq!(tracks, [(1, "Hells Bells"), (2, "Shoot to Thrill")]);
    let v = &detail["versions"][0];
    assert_eq!((v["coverSource"].as_str(), v["coverFile"].as_str(), v["coverWidth"].as_u64()), (Some("folder"), Some("folder.png"), Some(300)));

    // Címke nélkül: a mappa és a fájl nevéből.
    let unknown = t.get(&format!("/api/albums/{}", find(&albums, "Ismeretlen")["id"])).await;
    assert_eq!((unknown["tracks"][0]["title"].as_str(), unknown["tracks"][0]["trackNo"].as_u64()), (Some("Valami"), Some(1)));

    // Szűrés és keresés (ékezetfüggetlen, részszavas).
    assert_eq!(t.get("/api/albums?quality=hires").await["total"], 1);
    assert_eq!(t.get("/api/albums?q=y%C3%A9ll%20bab").await["total"], 2, "yéll bab → mindkét Baby");
    let found = t.get("/api/search?q=homage%20mount").await;
    assert_eq!(found["tracks"].as_array().unwrap().len(), 2);
    assert_eq!(found["tracks"][0]["albumTitle"], "Baby");
    assert_eq!(t.get("/api/search?q=ac%2Fdc").await["artists"][0]["name"], "AC/DC");
    let artists = t.get("/api/artists").await;
    assert_eq!(artists["total"], 3, "{artists}");

    // Stream, tartománykéréssel.
    let track_id = found["tracks"][0]["id"].as_i64().unwrap();
    let auth = format!("Bearer {}", t.token);
    let (status, headers, body) = t.raw(Method::GET, &format!("/api/tracks/{track_id}/stream"), None, &[("authorization", &auth), ("range", "bytes=0-3")]).await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(headers["content-type"], "audio/wav");
    assert_eq!(body, b"RIFF");

    // Token nélkül csak a borító és az állapot.
    let (status, _, _) = t.raw(Method::GET, "/api/albums", None, &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = t.raw(Method::GET, "/api/albums", None, &[("authorization", "Bearer rossz")]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, headers, body) = t.raw(Method::GET, &format!("/api/covers/{cover}?size=256"), None, &[]).await;
    assert_eq!((status, headers["content-type"].to_str().unwrap()), (StatusCode::OK, "image/jpeg"));
    assert_eq!(image::load_from_memory(&body).unwrap().width(), 256);
    assert!(headers["cache-control"].to_str().unwrap().contains("immutable"));
    let (status, _, _) = t.raw(Method::GET, "/api/health", None, &[]).await;
    assert_eq!(status, StatusCode::OK);

    // Javításra vár.
    let issues = t.get("/api/library/issues").await;
    assert_eq!(issues["duplicates"].as_array().unwrap().len(), 1);
    assert_eq!(issues["duplicates"][0]["albums"].as_array().unwrap().len(), 2);
    assert_eq!(issues["unreadable"]["count"], 1);
    assert!(issues["unreadable"]["items"][0]["path"].as_str().unwrap().ends_with("rossz.flac"));
    assert_eq!(issues["untagged"]["count"], 1);
    assert_eq!(issues["missingCover"]["count"], 2, "a 24/96 Baby és az Ismeretlen");
    let dup = &issues["duplicates"][0]["albums"];
    assert!(dup.as_array().unwrap().iter().all(|a| a["dir"].as_str().unwrap().contains("Baby") && a["totalBytes"].as_i64().unwrap() > 0));
    assert_eq!(dup[0]["versionIds"].as_array().unwrap().len(), 1);
    assert!(dup[0]["title"].is_string(), "az album adatai laposan, a mappa mellett");

    // Áttekintés: minőség szerinti megoszlás.
    let server = t.get("/api/server").await;
    let total: i64 = server["qualities"].as_array().unwrap().iter().map(|q| q["tracks"].as_i64().unwrap()).sum();
    assert_eq!(total, server["library"]["tracks"].as_i64().unwrap(), "{server}");
    assert_eq!(server["name"], "Vela");

    // Összevonás: a CD-s Baby a cél, a 24/96 a verziója lesz; a legjobb verzió jön elöl.
    let (status, merged) =
        t.call(Method::POST, &format!("/api/albums/{}/merge", cd_baby["id"]), Some(json!({ "albumIds": [hires["id"]] }))).await;
    assert_eq!(status, StatusCode::OK, "{merged}");
    assert_eq!(merged["versions"].as_array().unwrap().len(), 2);
    assert_eq!(merged["versions"][0]["quality"], "hires");
    assert_eq!(merged["versionId"], merged["versions"][0]["id"]);
    assert_eq!(merged["album"]["quality"], "hires");
    assert_eq!(merged["album"]["cover"].as_str(), Some(cover.as_str()), "a legjobb verziónak nincs borítója → a másiké");
    assert_eq!(merged["album"]["versionCount"], 2);
    assert_eq!(t.get("/api/albums").await["total"], 3);
    assert!(t.get("/api/library/issues").await["duplicates"].as_array().unwrap().is_empty());

    // Újraszkennelés: semmi nem változott → semmit nem olvas újra, az összevonás megmarad.
    let last = t.scan().await;
    assert_eq!((last["filesSeen"].as_u64(), last["filesRead"].as_u64()), (Some(8), Some(1)), "csak a sérült fájl mappája, aminek nincs verziója");
    assert_eq!(t.get("/api/albums").await["total"], 3);

    // Új szám egy meglévő albumba; egy album törlése.
    write_track(&root.join("Yello - Baby/03.wav"), 44_100, 16, 1.0, T { album: Some("Baby"), artist: Some("Yello"), title: Some("Drive/Driven"), track: Some(3), ..T::default() });
    std::fs::remove_dir_all(root.join("Ismeretlen")).unwrap();
    let last = t.scan().await;
    assert_eq!(last["filesRead"].as_u64(), Some(4), "a Baby (3) és a sérült (1) mappa");
    let albums = t.get("/api/albums").await;
    assert_eq!(albums["total"], 2);
    let baby = t.get(&format!("/api/albums/{}?version={}", cd_baby["id"], merged["versions"][1]["id"])).await;
    assert_eq!(baby["tracks"].as_array().unwrap().len(), 3);
    assert_eq!(baby["album"]["versionCount"], 2, "az összevonás az új szám után is megvan");

    // Leválasztás (az összevonás visszavonása).
    let (status, detached) = t.call(Method::POST, &format!("/api/versions/{}/detach", merged["versions"][0]["id"]), None).await;
    assert_eq!(status, StatusCode::OK, "{detached}");
    assert_eq!(detached["album"]["quality"], "hires");
    assert_eq!(t.get("/api/albums").await["total"], 3);

    // Nem elérhető mappa: semmi nem törlődik, a mappánál hiba látszik.
    std::fs::rename(&root, lib.path().join("elmozdítva")).unwrap();
    let last = t.scan().await;
    assert_eq!(last["status"], "done");
    assert_eq!(t.get("/api/albums").await["total"], 3);
    let folders = t.get("/api/folders").await;
    assert!(folders[0]["lastScanError"].as_str().unwrap().contains("nem érhető el"), "{folders}");

    // A mappa levétele: az albumai kikerülnek.
    let (status, _) = t.call(Method::DELETE, &format!("/api/folders/{}", folder["id"]), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(t.get("/api/albums").await["total"], 0);
    assert_eq!(t.get("/api/artists").await["total"], 0);

    t.drop().await;
}

#[tokio::test]
async fn folder_validation() {
    let Some(t) = TestApp::new().await else { return };
    let lib = tempfile::tempdir().unwrap();
    let root = lib.path().join("zene");
    std::fs::create_dir_all(root.join("Hi-Res")).unwrap();

    let add = |p: &Path| json!({ "path": p.to_string_lossy() });
    let (status, body) = t.call(Method::POST, "/api/folders", Some(json!({ "path": "relativ/ut" }))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_path")));
    let (status, body) = t.call(Method::POST, "/api/folders", Some(add(&root.join("nincs")))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("path_not_found")));

    let (status, _) = t.call(Method::POST, "/api/folders", Some(add(&root))).await;
    assert_eq!(status, StatusCode::CREATED);
    t.wait_scan().await;
    for overlapping in [root.join("Hi-Res"), lib.path().to_path_buf()] {
        let (status, body) = t.call(Method::POST, "/api/folders", Some(add(&overlapping))).await;
        assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::CONFLICT, Some("folder_overlap")), "{}", overlapping.display());
    }

    let (status, body) = t.call(Method::POST, "/api/scan", Some(json!({ "folderId": 999 }))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::NOT_FOUND, Some("not_found")));
    let (status, _) = t.call(Method::GET, "/api/albums/12345", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = t.call(Method::GET, "/api/nincs-ilyen", None).await;
    assert_eq!((status, body["error"]["code"].as_str()), (StatusCode::NOT_FOUND, Some("not_found")));
    t.drop().await;
}
