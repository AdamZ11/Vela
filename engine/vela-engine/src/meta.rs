//! Címkék és borító a helyi fájlokból: cím, előadó, album, sorszám, év és a borítókép
//! (beágyazott, vagy ha nincs, a mappában lévő `cover.jpg`, `folder.jpg` stb.). FLAC,
//! ALAC/M4A, WAV, AIFF, DSF és DFF fájlokból is.
//!
//! A szerver is ezzel olvassa a zenetárat ([`read_embedded`]: a mappa képét ott a kiadás
//! mappájában keresi, nem fájlonként).

use std::path::Path;

use lofty::picture::PictureType;
use lofty::prelude::*;
use lofty::tag::Tag;

use crate::{Error, Result};

/// Egy fájl címkéi. Ami nincs a fájlban, az `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    /// Kiadó.
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    /// MusicBrainz kiadásazonosító (Release ID), ha a fájl címkézője beírta.
    pub musicbrainz_release_id: Option<String>,
    /// A kiadás típusa, ahogy a címkéző (pl. MusicBrainz Picard) beírta: `album`, `ep`, `single`,
    /// esetleg másodlagos típussal (`album; live`). Vorbis `RELEASETYPE`, ID3v2 `TXXX:MusicBrainz
    /// Album Type`, MP4 `----:com.apple.iTunes:MusicBrainz Album Type`, APE `MUSICBRAINZ_ALBUMTYPE`.
    pub release_type: Option<String>,
    /// Szókimondó tartalom (EXPLICIT): iTunes-jelölés (MP4 `rtng`, ID3v2 `TXXX:ITUNESADVISORY`,
    /// Vorbis `ITUNESADVISORY` vagy `EXPLICIT`) 1-es vagy 4-es értékkel.
    pub explicit: bool,
    pub cover: Option<Cover>,
}

/// Beágyazott borítókép, ahogy a fájlban van (JPEG vagy PNG).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    /// MIME típus, pl. `image/jpeg`; üres, ha a fájl nem adja meg.
    pub mime: String,
    pub data: Vec<u8>,
}

/// A borítóként keresett képfájlok a szám mappájában, fontossági sorrendben (kis- és
/// nagybetű nem számít).
const FOLDER_COVERS: &[&str] = &["cover", "folder", "front", "albumart", "album"];
const IMAGE_EXTENSIONS: &[(&str, &str)] = &[("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("png", "image/png")];

/// A fájl címkéi. Ha nincs beágyazott borító, a fájl mappájában keres ([`folder_cover`]).
pub fn read_tags(path: &Path) -> Result<Tags> {
    let mut tags = read_embedded(path)?;
    if tags.cover.is_none() {
        tags.cover = path.parent().and_then(folder_cover);
    }
    Ok(tags)
}

/// Csak a fájlba írt címkék és borító. Ha több címkeformátum is van benne (pl. ID3v2 és
/// Vorbis), mezőnként az elsődlegesből olvas, és csak a hiányzót veszi a többiből.
pub fn read_embedded(path: &Path) -> Result<Tags> {
    let file = lofty::read_from_path(path).map_err(|e| Error::Malformed(format!("{}: {e}", path.display())))?;
    let mut tags: Vec<&Tag> = Vec::new();
    if let Some(t) = file.primary_tag() {
        tags.push(t);
    }
    tags.extend(file.tags().iter().filter(|t| Some(t.tag_type()) != file.primary_tag().map(Tag::tag_type)));

    let text = |get: &dyn Fn(&Tag) -> Option<String>| tags.iter().find_map(|t| get(t).map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()));
    let number = |get: &dyn Fn(&Tag) -> Option<u32>| tags.iter().find_map(|t| get(t).filter(|n| *n > 0));

    Ok(Tags {
        title: text(&|t| t.title().map(|s| s.into_owned())),
        artist: text(&|t| t.artist().map(|s| s.into_owned())),
        album: text(&|t| t.album().map(|s| s.into_owned())),
        album_artist: text(&|t| t.get_string(ItemKey::AlbumArtist).map(str::to_owned)),
        track: number(&|t| t.track()),
        disc: number(&|t| t.disk()),
        year: number(&|t| t.date().map(|d| u32::from(d.year))),
        genre: text(&|t| t.genre().map(|s| s.into_owned())),
        // ID3v2-ben a kiadó a TPUB keretben van, ezt a lofty „Publisher”-ként olvassa.
        label: text(&|t| t.get_string(ItemKey::Label).or_else(|| t.get_string(ItemKey::Publisher)).map(str::to_owned)),
        catalog_number: text(&|t| t.get_string(ItemKey::CatalogNumber).map(str::to_owned)),
        musicbrainz_release_id: text(&|t| t.get_string(ItemKey::MusicBrainzReleaseId).map(str::to_owned)),
        // Picard Vorbisban külön értékekként írja (`album`, `live`): mind kell, „; ”-vel összefűzve.
        release_type: text(&|t| {
            let all: Vec<&str> = t.get_strings(ItemKey::MusicBrainzReleaseType).map(str::trim).filter(|s| !s.is_empty()).collect();
            (!all.is_empty()).then(|| all.join("; "))
        }),
        explicit: tags.iter().find_map(|t| t.get_string(ItemKey::ParentalAdvisory).and_then(advisory)).or_else(|| {
            let vc = flac_comments(path)?;
            ["ITUNESADVISORY", "EXPLICIT"].iter().find_map(|k| vc.get(k).and_then(advisory))
        }) == Some(true),
        cover: cover(&tags),
    })
}

/// Egy FLAC fájl Vorbis-megjegyzései, a lofty általános címkéje által nem ismert kulcsokkal
/// együtt. `None`, ha a fájl nem FLAC, vagy nincs benne ilyen.
pub fn flac_comments(path: &Path) -> Option<lofty::ogg::tag::VorbisComments> {
    use lofty::config::ParseOptions;
    let mut file = std::fs::File::open(path).ok()?;
    let mut magic = [0u8; 4];
    std::io::Read::read_exact(&mut file, &mut magic).ok()?;
    if &magic != b"fLaC" {
        return None;
    }
    std::io::Seek::rewind(&mut file).ok()?;
    let flac = lofty::flac::FlacFile::read_from(&mut file, ParseOptions::new().read_properties(false)).ok()?;
    flac.vorbis_comments().cloned()
}

/// Az EXPLICIT-jelölés értéke: `Some(true)` szókimondó, `Some(false)` tiszta vagy nincs jelölve.
fn advisory(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "4" | "explicit" | "true" | "yes" | "igen" => Some(true),
        "0" | "2" | "clean" | "false" | "no" | "nem" | "" => Some(false),
        _ => None,
    }
}

/// A fájlba írt dalszöveg (Vorbis `LYRICS`, ID3v2 `USLT`, MP4 `©lyr`, APE `Lyrics`), ahogy van:
/// lehet sima szöveg vagy LRC (időbélyeges sorok). `None`, ha nincs vagy a fájl nem olvasható.
pub fn read_lyrics(path: &Path) -> Option<String> {
    let file = lofty::read_from_path(path).ok()?;
    let primary = file.primary_tag().into_iter();
    let others = file.tags().iter().filter(|t| Some(t.tag_type()) != file.primary_tag().map(Tag::tag_type));
    // Az ID3v2 USLT keretét a lofty `UnsyncLyrics`-ként adja (attól még lehet benne LRC).
    primary.chain(others).find_map(|t| {
        [ItemKey::Lyrics, ItemKey::UnsyncLyrics].into_iter().find_map(|k| t.get_string(k).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned))
    })
}

/// Borítókép a mappában (`cover.jpg`, `folder.jpg`, `front.png` …).
pub fn folder_cover(dir: &Path) -> Option<Cover> {
    folder_cover_file(dir).map(|(_, cover)| cover)
}

/// Mint a [`folder_cover`], a kép elérési útjával együtt.
pub fn folder_cover_file(dir: &Path) -> Option<(std::path::PathBuf, Cover)> {
    let mut found: Vec<(usize, std::path::PathBuf, &str)> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter_map(|p| {
            let stem = p.file_stem()?.to_str()?.to_ascii_lowercase();
            let ext = p.extension()?.to_str()?.to_ascii_lowercase();
            let rank = FOLDER_COVERS.iter().position(|n| *n == stem)?;
            let mime = IMAGE_EXTENSIONS.iter().find(|(e, _)| *e == ext)?.1;
            Some((rank, p, mime))
        })
        .collect();
    found.sort();
    let (_, path, mime) = found.into_iter().next()?;
    let data = std::fs::read(&path).ok()?;
    (!data.is_empty()).then(|| (path, Cover { mime: mime.into(), data }))
}

/// Az előlap, ha van; különben az első kép.
fn cover(tags: &[&Tag]) -> Option<Cover> {
    let pictures = || tags.iter().flat_map(|t| t.pictures());
    let pic = pictures()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| pictures().next())?;
    if pic.data().is_empty() {
        return None;
    }
    Some(Cover { mime: pic.mime_type().map(|m| m.as_str().to_owned()).unwrap_or_default(), data: pic.data().to_vec() })
}

#[cfg(test)]
mod tests {
    use lofty::config::WriteOptions;
    use lofty::picture::{MimeType, Picture};
    use lofty::tag::TagType;

    use super::*;
    use crate::output::feeder::tests::{temp_file, wav};

    #[test]
    fn reads_text_numbers_and_front_cover() {
        let path = temp_file("tags.wav", &wav(44_100, 16, &[0i32; 64]));
        let mut tag = Tag::new(TagType::Id3v2);
        tag.set_title("Fekete tenger".into());
        tag.set_artist("Lidia Mare".into());
        tag.set_album("Mélység".into());
        tag.insert_text(ItemKey::AlbumArtist, "Lidia Mare".into());
        tag.set_track(3);
        tag.set_disk(1);
        tag.insert_text(ItemKey::RecordingDate, "2021-05-04".into());
        tag.set_genre("Ambient".into());
        tag.insert_text(ItemKey::Label, "Tengerpart Records".into());
        tag.insert_text(ItemKey::CatalogNumber, "TPR-021".into());
        tag.insert_text(ItemKey::MusicBrainzReleaseType, "ep".into());
        tag.insert_text(ItemKey::ParentalAdvisory, "1".into());
        tag.push_picture(
            Picture::unchecked(vec![1, 2, 3]).pic_type(PictureType::Other).mime_type(MimeType::Png).build(),
        );
        tag.push_picture(
            Picture::unchecked(vec![0xFF, 0xD8, 0xFF]).pic_type(PictureType::CoverFront).mime_type(MimeType::Jpeg).build(),
        );
        tag.save_to_path(&path, WriteOptions::default()).unwrap();

        let t = read_tags(&path).unwrap();
        assert_eq!(t.title.as_deref(), Some("Fekete tenger"));
        assert_eq!(t.artist.as_deref(), Some("Lidia Mare"));
        assert_eq!(t.album.as_deref(), Some("Mélység"));
        assert_eq!(t.release_type.as_deref(), Some("ep"));
        assert!(t.explicit);
        assert_eq!(t.album_artist.as_deref(), Some("Lidia Mare"));
        assert_eq!((t.track, t.disc, t.year), (Some(3), Some(1), Some(2021)));
        assert_eq!(t.genre.as_deref(), Some("Ambient"));
        assert_eq!(t.label.as_deref(), Some("Tengerpart Records"));
        assert_eq!(t.catalog_number.as_deref(), Some("TPR-021"));
        let c = t.cover.unwrap();
        assert_eq!(c.mime, "image/jpeg");
        assert_eq!(c.data, [0xFF, 0xD8, 0xFF], "az előlap, nem az első kép");
    }

    #[test]
    fn reads_embedded_lyrics() {
        use lofty::TextEncoding;
        use lofty::id3::v2::{Frame, Id3v2Tag, UnsynchronizedTextFrame};
        let path = temp_file("lyrics.wav", &wav(44_100, 16, &[0i32; 64]));
        assert_eq!(read_lyrics(&path), None);
        // ID3v2 USLT keret (a lofty általános címkéje nem írja ki, mert nyelv kell hozzá).
        let mut tag = Id3v2Tag::new();
        tag.insert(Frame::UnsynchronizedText(UnsynchronizedTextFrame::new(
            TextEncoding::UTF8,
            *b"hun",
            String::new(),
            String::from("[00:01.00]Lassan süllyed a város\n"),
        )));
        lofty::tag::TagExt::save_to_path(&tag, &path, WriteOptions::default()).unwrap();
        assert_eq!(read_lyrics(&path).as_deref(), Some("[00:01.00]Lassan süllyed a város"));
    }

    #[test]
    fn untagged_file_has_empty_tags() {
        let path = temp_file("notags.wav", &wav(44_100, 16, &[0i32; 64]));
        assert_eq!(read_tags(&path).unwrap(), Tags::default());
    }

    #[test]
    fn folder_image_is_the_fallback_cover() {
        let dir = std::env::temp_dir().join(format!("vela-meta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let track = dir.join("01.wav");
        std::fs::write(&track, wav(44_100, 16, &[0i32; 64])).unwrap();
        std::fs::write(dir.join("backdrop.jpg"), [9]).unwrap();
        std::fs::write(dir.join("Folder.JPG"), [2]).unwrap();
        assert_eq!(read_tags(&track).unwrap().cover, Some(Cover { mime: "image/jpeg".into(), data: vec![2] }));
        assert_eq!(read_embedded(&track).unwrap().cover, None, "a mappa képét csak a read_tags nézi");
        std::fs::write(dir.join("cover.png"), [1]).unwrap();
        assert_eq!(read_tags(&track).unwrap().cover, Some(Cover { mime: "image/png".into(), data: vec![1] }), "a cover előbb jön");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
