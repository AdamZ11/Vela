//! Automix: az átmenetek kiszámítása két egymást követő szám között, az elemzés alapján.
//!
//! A lejátszást az appok motorja végzi; a szerver csak megmondja, hol kezdődjön és meddig
//! tartson egy átmenet:
//!
//! - **kezdete** a kimenő szám outrójában, egy 8 ütemes (ha nincs, 4 ütemes, 1 ütemes)
//!   frázishatáron, ütemre igazítva, hogy az átmenet a szám vége előtt befejeződjön;
//! - a bejövő szám az **első ütemétől** indul (az elején lévő csend kimarad);
//! - **hossza** a kért másodperc, egész ütemekre kerekítve;
//! - **tempóillesztés**, ha a két tempó (felezve vagy duplázva is) legfeljebb 6%-ra van;
//! - ütköző **hangnemnél** (ha az admin kérte) rövid, 3 mp-es átúsztatás;
//! - egy **album** egymást követő számai között nincs átmenet (ha az admin kérte), és ott sem,
//!   ahol a két szám nem mehet ugyanazon a kimeneten (DSD, eltérő mintavétel): ilyenkor a
//!   bit-perfect, hézagmentes váltás marad.

use serde::Serialize;
use sqlx::PgPool;
use utoipa::ToSchema;

use crate::recommend::camelot_compat;

/// Az átmenet hossza (mp): az alapérték és a megengedett tartomány.
pub const DEFAULT_LENGTH: f64 = 8.0;
pub const MIN_LENGTH: f64 = 2.0;
pub const MAX_LENGTH: f64 = 16.0;
/// Ütköző hangnemnél ilyen rövid az átúsztatás.
const CLASH_LENGTH: f64 = 3.0;
/// A tempóillesztés legfeljebb ennyivel (arány) gyorsít vagy lassít.
const MAX_BEND: f64 = 0.06;
/// A bejövő szám első üteme legfeljebb ennyi mp-nél lehet, különben az elejéről indul.
const MAX_LEAD_IN: f64 = 10.0;

/// Ami egy számról az átmenethez kell.
#[derive(Debug, Clone, Default)]
pub struct TrackFacts {
    pub id: i64,
    pub version_id: i64,
    pub disc_no: Option<i32>,
    pub track_no: Option<i32>,
    /// Hossz másodpercben.
    pub duration: Option<f64>,
    pub sample_rate: i32,
    pub channels: i32,
    pub dsd: bool,
    pub bpm: Option<f64>,
    /// Az ütemek ideje (mp).
    pub beats: Vec<f64>,
    pub camelot: Option<String>,
    pub outro_start: Option<f64>,
}

/// Az átmenet beállításai.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub length: f64,
    pub tempo_match: bool,
    pub key_match: bool,
    pub skip_albums: bool,
}

/// Milyen váltás jön két szám között.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Automix-átmenet.
    Mix,
    /// Rövid átúsztatás (ütköző hangnemek).
    Short,
    /// Nincs átmenet: egy album egymást követő számai (az album eredeti átmenetei szólnak).
    Album,
    /// Nincs átmenet: a két szám nem mehet ugyanazon a kimeneten (DSD, eltérő mintavétel vagy
    /// csatornaszám), a váltás bit-perfect és hézagmentes marad.
    Format,
    /// Nincs átmenet: ismeretlen hossz, vagy olyan rövid számok, hogy az átmenet 1 mp-nél rövidebb lenne.
    None,
}

/// Az átmenet két szám között.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    pub from: i64,
    pub to: i64,
    pub kind: Kind,
    /// Az átmenet kezdete a kimenő számban (mp; csak keverésnél).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_at: Option<f64>,
    /// Ahonnan a bejövő szám indul (mp).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_at: Option<f64>,
    /// Az átmenet hossza (mp).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    /// A két szám tempója (BPM) és hangneme (Camelot), ha elemezve van.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_bpm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_bpm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_key: Option<String>,
    /// Tempóillesztésnél a bejövő szám tempója a kimenőéhez mérve (felezve vagy duplázva, ha
    /// úgy közelebb van): a motor a kettő között vezeti át a tempót.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_bpm: Option<f64>,
}

impl Transition {
    fn without(from: &TrackFacts, to: &TrackFacts, kind: Kind) -> Self {
        Self {
            from: from.id,
            to: to.id,
            kind,
            out_at: None,
            in_at: None,
            length: None,
            from_bpm: from.bpm,
            to_bpm: to.bpm,
            from_key: from.camelot.clone(),
            to_key: to.camelot.clone(),
            sync_bpm: None,
        }
    }
}

/// Ugyanannak az albumnak a következő száma-e `b` (az `a` után).
fn follows_in_album(a: &TrackFacts, b: &TrackFacts) -> bool {
    if a.version_id != b.version_id {
        return false;
    }
    match (a.track_no, b.track_no) {
        (Some(ta), Some(tb)) => {
            let (da, db) = (a.disc_no.unwrap_or(1), b.disc_no.unwrap_or(1));
            (da == db && tb == ta + 1) || (db == da + 1 && tb == 1)
        }
        // Sorszám nélkül nem dönthető el: az albumon belüli sorrendet nem bontjuk meg.
        _ => true,
    }
}

/// A `b` tempója felezve vagy duplázva, ha úgy közelebb van az `a`-hoz.
fn aligned_bpm(a: f64, b: f64) -> f64 {
    [b / 2.0, b, b * 2.0].into_iter().min_by(|x, y| (x / a - 1.0).abs().total_cmp(&(y / a - 1.0).abs())).unwrap_or(b)
}

/// A `beats` közül az `every`-edik (az elsőtől számolva), a `[lo, hi]` tartományban, a
/// `want`-hoz legközelebbi.
fn grid_point(beats: &[f64], every: usize, lo: f64, hi: f64, want: f64) -> Option<f64> {
    beats.iter().step_by(every).copied().filter(|b| *b >= lo && *b <= hi).min_by(|x, y| (x - want).abs().total_cmp(&(y - want).abs()))
}

/// Az átmenet `a` és `b` között.
pub fn plan(a: &TrackFacts, b: &TrackFacts, o: &Options) -> Transition {
    if o.skip_albums && follows_in_album(a, b) {
        return Transition::without(a, b, Kind::Album);
    }
    if a.dsd || b.dsd || a.sample_rate != b.sample_rate || a.channels != b.channels {
        return Transition::without(a, b, Kind::Format);
    }
    let (Some(da), Some(db)) = (a.duration, b.duration) else {
        return Transition::without(a, b, Kind::None);
    };
    let clash = o.key_match
        && matches!((&a.camelot, &b.camelot), (Some(ka), Some(kb)) if camelot_compat(ka, kb) == 0.0);
    let kind = if clash { Kind::Short } else { Kind::Mix };
    let mut length = o.length.clamp(MIN_LENGTH, MAX_LENGTH);
    if clash {
        length = length.min(CLASH_LENGTH);
    }

    // Tempóillesztés, és az átmenet hossza egész ütemekre.
    let sync = match (a.bpm, b.bpm) {
        (Some(ta), Some(tb)) if o.tempo_match && !clash && ta > 0.0 && tb > 0.0 => {
            let tb = aligned_bpm(ta, tb);
            ((tb / ta - 1.0).abs() <= MAX_BEND).then_some(tb)
        }
        _ => None,
    };
    if let Some(ta) = a.bpm.filter(|t| *t > 0.0 && !clash) {
        let tempo = sync.map_or(ta, |tb| (ta + tb) / 2.0);
        let beats = ((length * tempo / 60.0 / 4.0).round() * 4.0).max(4.0);
        length = (60.0 * beats / tempo).clamp(MIN_LENGTH, MAX_LENGTH);
    }
    // Legfeljebb a rövidebb szám fele.
    length = length.min(da / 2.0).min(db / 2.0);
    if length < 1.0 {
        return Transition::without(a, b, Kind::None);
    }

    // A bejövő szám az első ütemétől.
    let in_at = b.beats.first().copied().filter(|t| *t >= 0.0 && *t <= MAX_LEAD_IN && *t + length <= db).unwrap_or(0.0);

    // A kimenő szám: az outróban, frázishatáron, úgy, hogy a szám vége előtt befejeződjön.
    let latest = (da - length).max(0.0);
    let want = match a.outro_start {
        Some(outro) if outro <= latest => outro.max(latest - length),
        _ => latest,
    };
    let lo = (want - length / 2.0).max(0.0);
    let out_at = if a.beats.is_empty() {
        want
    } else {
        [32, 16, 4, 1].into_iter().find_map(|every| grid_point(&a.beats, every, lo, latest, want)).unwrap_or(want)
    };

    Transition {
        out_at: Some(round3(out_at)),
        in_at: Some(round3(in_at)),
        length: Some(round3(length)),
        sync_bpm: sync.map(round3),
        ..Transition::without(a, b, kind)
    }
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// A számok adatai az átmenetekhez (a hiányzók kimaradnak).
pub async fn facts(pool: &PgPool, ids: &[i64]) -> sqlx::Result<Vec<TrackFacts>> {
    let rows = sqlx::query!(
        r#"SELECT t.id, t.version_id, t.disc_no, t.track_no, t.duration_ms, t.sample_rate, t.channels, t.dsd,
                  a.bpm AS "bpm?", a.beats AS "beats?", a.camelot AS "camelot?", a.outro_start_ms AS "outro_start_ms?"
           FROM tracks t
           LEFT JOIN track_analysis a ON a.track_id = t.id AND a.signal_at IS NOT NULL AND a.signal_error IS NULL
           WHERE t.id = ANY($1)"#,
        ids
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| TrackFacts {
            id: r.id,
            version_id: r.version_id,
            disc_no: r.disc_no,
            track_no: r.track_no,
            duration: r.duration_ms.map(|ms| ms as f64 / 1000.0),
            sample_rate: r.sample_rate,
            channels: r.channels,
            dsd: r.dsd,
            bpm: r.bpm.map(f64::from),
            beats: r.beats.unwrap_or_default().into_iter().map(f64::from).collect(),
            camelot: r.camelot,
            outro_start: r.outro_start_ms.map(|ms| f64::from(ms) / 1000.0),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: i64, album: i64, no: i32, secs: f64, bpm: Option<f64>, key: Option<&str>) -> TrackFacts {
        let beats = bpm.map(|t| (0..).map(|i| 0.5 + f64::from(i) * 60.0 / t).take_while(|b| *b < secs).collect()).unwrap_or_default();
        TrackFacts {
            id,
            version_id: album,
            track_no: Some(no),
            duration: Some(secs),
            sample_rate: 44_100,
            channels: 2,
            bpm,
            beats,
            camelot: key.map(Into::into),
            ..Default::default()
        }
    }

    const ALL: Options = Options { length: 8.0, tempo_match: true, key_match: true, skip_albums: true };

    #[test]
    fn album_neighbours_and_formats_keep_their_gapless_switch() {
        let a = track(1, 10, 3, 200.0, Some(120.0), Some("8A"));
        let next = track(2, 10, 4, 200.0, Some(120.0), Some("8A"));
        assert_eq!(plan(&a, &next, &ALL).kind, Kind::Album);
        // Ugyanaz az album, de nem a következő szám (keverés): jöhet az átmenet.
        let later = track(3, 10, 7, 200.0, Some(120.0), Some("8A"));
        assert_eq!(plan(&a, &later, &ALL).kind, Kind::Mix);
        assert_eq!(plan(&a, &next, &Options { skip_albums: false, ..ALL }).kind, Kind::Mix);
        // A következő lemez első száma is az album folytatása.
        let (mut d1, mut d2) = (track(4, 11, 12, 200.0, None, None), track(5, 11, 1, 200.0, None, None));
        d1.disc_no = Some(1);
        d2.disc_no = Some(2);
        assert_eq!(plan(&d1, &d2, &ALL).kind, Kind::Album);

        let mut dsd = track(6, 12, 1, 200.0, Some(120.0), Some("8A"));
        dsd.dsd = true;
        assert_eq!(plan(&a, &dsd, &ALL).kind, Kind::Format);
        let mut hires = track(7, 13, 1, 200.0, Some(120.0), Some("8A"));
        hires.sample_rate = 96_000;
        assert_eq!(plan(&a, &hires, &ALL).kind, Kind::Format);
    }

    #[test]
    fn mix_starts_on_a_phrase_and_ends_before_the_track_does() {
        let mut a = track(1, 10, 1, 240.0, Some(120.0), Some("8A"));
        a.outro_start = Some(220.0);
        let b = track(2, 20, 1, 200.0, Some(122.0), Some("9A"));
        let t = plan(&a, &b, &ALL);
        assert_eq!(t.kind, Kind::Mix);
        let (out_at, length) = (t.out_at.unwrap(), t.length.unwrap());
        // 8 mp ≈ 16 ütem a közös 121-es tempón: 4 ütemre kerekítve.
        assert!((length - 60.0 * 16.0 / 121.0).abs() < 0.01, "{length}");
        assert!(out_at + length <= 240.0);
        // Ütemre esik (a rács 0,5 mp-nél kezdődik, 0,5 mp-es ütemekkel).
        let beat = (out_at - 0.5) / 0.5;
        assert!((beat - beat.round()).abs() < 1e-6, "{out_at}");
        assert!(out_at >= 220.0 - length, "az outro környékén: {out_at}");
        assert_eq!(t.in_at, Some(0.5), "a bejövő az első ütemétől");
        assert_eq!(t.sync_bpm, Some(122.0));
    }

    #[test]
    fn tempo_matching_uses_half_or_double_time_and_has_limits() {
        let a = track(1, 10, 1, 200.0, Some(70.0), None);
        let b = track(2, 20, 1, 200.0, Some(142.0), None);
        assert_eq!(plan(&a, &b, &ALL).sync_bpm, Some(71.0));
        let far = track(3, 30, 1, 200.0, Some(100.0), None);
        assert_eq!(plan(&a, &far, &ALL).sync_bpm, None, "több mint 6%: nincs illesztés");
        assert_eq!(plan(&a, &b, &Options { tempo_match: false, ..ALL }).sync_bpm, None);
    }

    #[test]
    fn clashing_keys_get_a_short_fade_and_unknown_data_a_plain_one() {
        let a = track(1, 10, 1, 200.0, Some(120.0), Some("8A"));
        let b = track(2, 20, 1, 200.0, Some(120.0), Some("3B"));
        let t = plan(&a, &b, &ALL);
        assert_eq!((t.kind, t.length, t.sync_bpm), (Kind::Short, Some(3.0), None));
        assert_eq!(plan(&a, &b, &Options { key_match: false, ..ALL }).kind, Kind::Mix);
        // Elemzés nélkül: sima átúsztatás a szám végén, a kért hosszal.
        let (x, y) = (track(3, 30, 1, 180.0, None, None), track(4, 40, 1, 180.0, None, None));
        let t = plan(&x, &y, &Options { length: 6.0, ..ALL });
        assert_eq!((t.kind, t.out_at, t.in_at, t.length), (Kind::Mix, Some(174.0), Some(0.0), Some(6.0)));
        let mut unknown = y.clone();
        unknown.duration = None;
        assert_eq!(plan(&x, &unknown, &ALL).kind, Kind::None);
    }
}
