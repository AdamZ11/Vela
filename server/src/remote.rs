//! Vela Connect: egy felhasználó appjai látják és vezérlik egymást (távvezérlés).
//!
//! Minden app egy WebSocketen kapcsolódik (`/api/connect`, lásd `api::connect`). A lejátszó
//! app elküldi a sorát (`queue`) és az állapotát (`state`); a szerver megjegyzi, és továbbítja
//! a felhasználó többi eszközének. A vezérlők parancsokat küldenek (`command`). Az átadás
//! (`transfer`) a lejátszó sorát, pozícióját és keverési módját viszi át egy másik eszközre.
//! A zene mindig azon az eszközön szól, amelyik játssza, közvetlenül a szerverről: a vezérlő
//! csak távirányító.
//!
//! Az állapot a memóriában van (a szerver újraindításakor az appok újra elküldik).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;

use crate::api::library::{Track, track_details};

/// Legfeljebb ennyi szám lehet egy továbbított sorban vagy parancsban.
pub const MAX_QUEUE: usize = 1000;

/// Az app fajtája.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Windows,
    Android,
}

impl Platform {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Android => "android",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "windows" => Some(Self::Windows),
            "android" => Some(Self::Android),
            _ => None,
        }
    }
}

fn default_length() -> f32 {
    8.0
}

/// Egy eszköz lejátszási állapota, ahogy a lejátszó app jelenti.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    /// Melyik sorhoz tartozik (a `queue` üzenet `revision` mezője).
    pub revision: u64,
    /// A szóló szám helye a sorban.
    pub index: Option<u32>,
    /// A pozíció a jelentés pillanatában (a listákban a szerver előre számolja, ha szól).
    pub position_ms: u64,
    pub playing: bool,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default)]
    pub automix: bool,
    /// Az Automix átmenetének hossza másodpercben.
    #[serde(default = "default_length")]
    pub automix_length: f32,
    /// A szóló szám formátuma és a jelút röviden, ahogy a lejátszó mutatja.
    #[serde(default)]
    pub format: Option<String>,
}

/// A lejátszó app sorának egy eleme: a szerver száma, vagy egy helyi fájl neve.
#[derive(Debug, Clone, Deserialize)]
pub struct QueueEntry {
    pub id: Option<i64>,
    pub name: Option<String>,
}

/// A továbbított sor egy eleme: a szerver számánál a szám adatai, helyi fájlnál a neve.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub track: Option<Track>,
    pub name: Option<String>,
}

/// Parancs egy lejátszó eszköznek. A `move` helyei a „Következik” listán belül értendők (0: a
/// szóló szám utáni első), a `remove` helye a sorban.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "action", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Command {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    Jump { index: u32 },
    // Külön is átnevezve: az OpenAPI-leírás nem ismeri a `rename_all_fields`-et.
    Seek {
        #[serde(rename = "positionMs")]
        position_ms: u64,
    },
    /// Új sor ezekből a számokból, a `start`-adiktól.
    Load { tracks: Vec<i64>, start: u32 },
    /// A sor végére.
    Append { tracks: Vec<i64> },
    /// A szóló szám után.
    PlayNext { tracks: Vec<i64> },
    Move { from: u32, to: u32 },
    Remove { index: u32 },
    /// A „Következik” ürítése (a szóló szám szól tovább).
    Clear,
    Shuffle { on: bool },
    /// Automix be/ki; a `length` az átmenet hossza másodpercben (2–16).
    Automix { on: bool, length: Option<f32> },
}

impl Command {
    /// A parancs számai (a szerver a továbbításkor a szám adataival együtt küldi).
    pub fn track_ids(&self) -> &[i64] {
        match self {
            Self::Load { tracks, .. } | Self::Append { tracks } | Self::PlayNext { tracks } => tracks,
            _ => &[],
        }
    }
}

/// Az app üzenetei a szervernek.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Incoming {
    /// Kapcsolódás után: milyen eszköz és milyen kimenetre szól (pl. „Topping G5 · USB”).
    Hello { platform: Platform, output: Option<String> },
    /// A lejátszó új sora.
    Queue { revision: u64, items: Vec<QueueEntry> },
    /// A lejátszó állapota: változáskor, és lejátszás közben néhány másodpercenként.
    State(PlayerState),
    Command { target: i64, command: Command },
    /// Átadás: a `from` (alapból a most szóló eszköz) sora a `to` eszközön folytatódik.
    Transfer { from: Option<i64>, to: i64 },
}

/// Egy eszköz a Connect listában. Az azonosítója az app munkamenetéé.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: i64,
    pub name: String,
    pub platform: Option<Platform>,
    /// A kimenet, amire szól (az app jelenti).
    pub output: Option<String>,
    pub online: bool,
    pub last_seen_at: DateTime<Utc>,
    /// A lejátszás állapota, ha az eszköz csatlakozva van és van sora.
    pub state: Option<PlayerState>,
    /// A szóló szám (a szerver számainál).
    pub track: Option<Track>,
}

/// A szerver üzenetei az appnak.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Outgoing {
    /// Kapcsolódás után: az app saját azonosítója és a felhasználó eszközei.
    Welcome { device: i64, devices: Vec<Device>, active: Option<i64> },
    /// Változott az eszközök listája vagy a most szóló eszköz.
    Devices { devices: Vec<Device>, active: Option<i64> },
    State { device: i64, state: PlayerState },
    Queue { device: i64, revision: u64, items: Vec<QueueItem> },
    /// Parancs ennek az eszköznek; a `tracks` a parancs számai (`load`, `append`, `playNext`).
    Command { from: i64, command: Command, tracks: Vec<Track> },
    /// Átvétel: ezt a sort kell folytatni ettől a ponttól.
    Takeover {
        from: i64,
        tracks: Vec<Track>,
        index: u32,
        position_ms: u64,
        playing: bool,
        shuffle: bool,
        automix: bool,
        automix_length: f32,
    },
    /// Átadás után: a lejátszás a `to` eszközön folytatódik, itt meg kell állni.
    Released { to: i64 },
    Error { code: &'static str, message: String },
}

/// Az üzenet a kapcsolat író feladatának.
#[derive(Debug, Clone)]
pub enum Signal {
    Text(Arc<str>),
}

pub fn encode(msg: &Outgoing) -> Signal {
    Signal::Text(serde_json::to_string(msg).expect("az üzenet JSON-ná alakítható").into())
}

/// Hiba, amit a szerver a küldőnek visszaír.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectError {
    pub code: &'static str,
    pub message: String,
}

impl ConnectError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }

    pub fn outgoing(&self) -> Outgoing {
        Outgoing::Error { code: self.code, message: self.message.clone() }
    }
}

struct Conn {
    id: u64,
    tx: mpsc::UnboundedSender<Signal>,
    cancel: CancellationToken,
    platform: Option<Platform>,
    output: Option<String>,
    queue: Option<(u64, Vec<QueueItem>)>,
    state: Option<(PlayerState, Instant)>,
}

impl Conn {
    fn send(&self, msg: &Signal) {
        let _ = self.tx.send(msg.clone());
    }

    /// Az állapot most, a pozíciót a jelentés óta eltelt idővel előre számolva.
    fn state_now(&self) -> Option<PlayerState> {
        let (state, at) = self.state.as_ref()?;
        let mut s = state.clone();
        if s.playing {
            s.position_ms = s.position_ms.saturating_add(u64::try_from(at.elapsed().as_millis()).unwrap_or(u64::MAX));
            if let Some(len) = self.current().and_then(|t| t.duration_ms).and_then(|l| u64::try_from(l).ok()).filter(|l| *l > 0) {
                s.position_ms = s.position_ms.min(len);
            }
        }
        Some(s)
    }

    /// A szóló szám, ha az állapot a jelenlegi sorhoz tartozik.
    fn current(&self) -> Option<&Track> {
        let (state, _) = self.state.as_ref()?;
        let (revision, items) = self.queue.as_ref()?;
        if *revision != state.revision {
            return None;
        }
        items.get(usize::try_from(state.index?).ok()?)?.track.as_ref()
    }
}

#[derive(Default)]
struct UserDevices {
    online: HashMap<i64, Conn>,
    /// A legutóbb lejátszást kezdő (vagy átvevő) eszköz.
    active: Option<i64>,
}

/// Egy kapcsolat azonosítói: kié és melyik munkamenet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peer {
    pub user: i64,
    pub session: i64,
    pub conn: u64,
}

/// Egy csatlakozott eszköz pillanatképe az admin listájához.
pub struct OnlineDevice {
    pub user: i64,
    pub session: i64,
    pub platform: Option<Platform>,
    pub output: Option<String>,
    pub state: Option<PlayerState>,
    pub track: Option<Track>,
}

/// A Connect kapcsolatai felhasználónként.
#[derive(Default)]
pub struct Hub {
    users: Mutex<HashMap<i64, UserDevices>>,
    next: AtomicU64,
}

impl Hub {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<i64, UserDevices>> {
        self.users.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Új kapcsolat; ugyanannak a munkamenetnek egy korábbi kapcsolata bezárul.
    pub fn join(&self, user: i64, session: i64, tx: mpsc::UnboundedSender<Signal>) -> (Peer, CancellationToken) {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let cancel = CancellationToken::new();
        let conn = Conn { id, tx, cancel: cancel.clone(), platform: None, output: None, queue: None, state: None };
        if let Some(old) = self.lock().entry(user).or_default().online.insert(session, conn) {
            old.cancel.cancel();
        }
        (Peer { user, session, conn: id }, cancel)
    }

    /// A kapcsolat bezárult.
    pub fn leave(&self, peer: Peer) {
        let mut users = self.lock();
        let Some(u) = users.get_mut(&peer.user) else { return };
        if u.online.get(&peer.session).is_some_and(|c| c.id == peer.conn) {
            u.online.remove(&peer.session);
            if u.active == Some(peer.session) {
                u.active = None;
            }
        }
        if u.online.is_empty() {
            users.remove(&peer.user);
        }
    }

    /// Bezárja a munkamenet kapcsolatát (kijelentkezés, visszavont munkamenet).
    pub fn kick(&self, session: i64) {
        for u in self.lock().values() {
            if let Some(c) = u.online.get(&session) {
                c.cancel.cancel();
            }
        }
    }

    /// A felhasználó minden kapcsolatát bezárja, a megadott munkamenetén kívül (jelszócsere,
    /// letiltás, törlés: a munkamenetei megszűntek).
    pub fn kick_user(&self, user: i64, except: Option<i64>) {
        if let Some(u) = self.lock().get(&user) {
            for (session, c) in &u.online {
                if Some(*session) != except {
                    c.cancel.cancel();
                }
            }
        }
    }

    /// Minden kapcsolatot bezár (a Connect kikapcsolásakor).
    pub fn close_all(&self) {
        for u in self.lock().values() {
            for c in u.online.values() {
                c.cancel.cancel();
            }
        }
    }

    pub fn hello(&self, peer: Peer, platform: Platform, output: Option<String>) {
        self.with_conn(peer, |c| {
            c.platform = Some(platform);
            c.output = output;
        });
    }

    fn with_conn(&self, peer: Peer, f: impl FnOnce(&mut Conn)) {
        if let Some(c) = self.lock().get_mut(&peer.user).and_then(|u| u.online.get_mut(&peer.session)).filter(|c| c.id == peer.conn) {
            f(c);
        }
    }

    /// Új sor: megjegyzi és továbbítja a felhasználó többi eszközének.
    pub fn set_queue(&self, peer: Peer, revision: u64, items: Vec<QueueItem>) {
        let msg = encode(&Outgoing::Queue { device: peer.session, revision, items: items.clone() });
        let mut users = self.lock();
        let Some(u) = users.get_mut(&peer.user) else { return };
        let Some(c) = u.online.get_mut(&peer.session).filter(|c| c.id == peer.conn) else { return };
        c.queue = Some((revision, items));
        for (id, other) in &u.online {
            if *id != peer.session {
                other.send(&msg);
            }
        }
    }

    /// Új állapot: megjegyzi és továbbítja. Igaz, ha ettől változott a most szóló eszköz.
    pub fn set_state(&self, peer: Peer, state: PlayerState) -> bool {
        let msg = encode(&Outgoing::State { device: peer.session, state: state.clone() });
        let mut users = self.lock();
        let Some(u) = users.get_mut(&peer.user) else { return false };
        let playing = state.playing;
        let Some(c) = u.online.get_mut(&peer.session).filter(|c| c.id == peer.conn) else { return false };
        c.state = Some((state, Instant::now()));
        for (id, other) in &u.online {
            if *id != peer.session {
                other.send(&msg);
            }
        }
        // Az lesz a most szóló, amelyik lejátszást kezd (vagy az első, amelyiknek van sora).
        if (playing || u.active.is_none()) && u.active != Some(peer.session) {
            u.active = Some(peer.session);
            return true;
        }
        false
    }

    /// Az új kapcsolatnak a többi eszköz sora és állapota.
    pub fn catch_up(&self, peer: Peer) {
        let users = self.lock();
        let Some(u) = users.get(&peer.user) else { return };
        let Some(me) = u.online.get(&peer.session) else { return };
        for (id, other) in &u.online {
            if *id == peer.session {
                continue;
            }
            if let Some((revision, items)) = &other.queue {
                me.send(&encode(&Outgoing::Queue { device: *id, revision: *revision, items: items.clone() }));
            }
            if let Some(state) = other.state_now() {
                me.send(&encode(&Outgoing::State { device: *id, state }));
            }
        }
    }

    /// Üzenet a felhasználó egy csatlakozott eszközének. Hamis, ha nincs csatlakozva.
    pub fn send_to(&self, user: i64, session: i64, msg: &Outgoing) -> bool {
        let users = self.lock();
        match users.get(&user).and_then(|u| u.online.get(&session)) {
            Some(c) => {
                c.send(&encode(msg));
                true
            }
            None => false,
        }
    }

    /// Üzenet a felhasználó minden csatlakozott eszközének.
    pub fn broadcast(&self, user: i64, msg: &Outgoing) {
        let signal = encode(msg);
        if let Some(u) = self.lock().get(&user) {
            for c in u.online.values() {
                c.send(&signal);
            }
        }
    }

    /// Melyik felhasználó csatlakozott eszköze ez a munkamenet.
    pub fn owner(&self, session: i64) -> Option<i64> {
        self.lock().iter().find(|(_, u)| u.online.contains_key(&session)).map(|(user, _)| *user)
    }

    /// Átadás: a `from` sora a `to` eszközön folytatódik. Siker esetén az átvevő megkapja a
    /// sort, a forrás a „released” üzenetet, és az átvevő lesz a most szóló eszköz.
    pub fn transfer(&self, user: i64, from: Option<i64>, to: i64) -> Result<(), ConnectError> {
        let mut users = self.lock();
        let u = users.get_mut(&user).ok_or_else(|| ConnectError::new("offline", "Az eszköz nem érhető el."))?;
        let from = from.or(u.active).ok_or_else(|| ConnectError::new("nothing_playing", "Most egyik eszközön sem szól semmi."))?;
        if from == to {
            return Err(ConnectError::new("same_device", "A lejátszás már ezen az eszközön van."));
        }
        let target = u.online.get(&to).ok_or_else(|| ConnectError::new("offline", "Az eszköz nem érhető el."))?;
        let source = u.online.get(&from).ok_or_else(|| ConnectError::new("offline", "A lejátszó eszköz nem érhető el."))?;
        let state = source.state_now().ok_or_else(|| ConnectError::new("nothing_playing", "Ezen az eszközön nem szól semmi."))?;
        let (revision, items) = source.queue.as_ref().ok_or_else(|| ConnectError::new("nothing_playing", "Ezen az eszközön nem szól semmi."))?;
        let current = state.index.and_then(|i| usize::try_from(i).ok()).filter(|_| *revision == state.revision);
        let current = current.filter(|i| *i < items.len()).ok_or_else(|| ConnectError::new("nothing_playing", "Ezen az eszközön nem szól semmi."))?;
        if items[current].track.is_none() {
            return Err(ConnectError::new("local_track", "Helyi fájl szól: csak a szerver számai adhatók át."));
        }
        let index = items[..current].iter().filter(|i| i.track.is_some()).count();
        let tracks: Vec<Track> = items.iter().filter_map(|i| i.track.clone()).collect();
        let takeover = Outgoing::Takeover {
            from,
            tracks,
            index: u32::try_from(index).unwrap_or(0),
            position_ms: state.position_ms,
            playing: state.playing,
            shuffle: state.shuffle,
            automix: state.automix,
            automix_length: state.automix_length,
        };
        target.send(&encode(&takeover));
        source.send(&encode(&Outgoing::Released { to }));
        u.active = Some(to);
        Ok(())
    }

    /// A felhasználó csatlakozott eszközei és a most szóló eszköz.
    fn snapshot(&self, user: i64) -> (HashMap<i64, OnlineDevice>, Option<i64>) {
        let users = self.lock();
        let Some(u) = users.get(&user) else { return (HashMap::new(), None) };
        let online = u.online.iter().map(|(id, c)| (*id, online_device(user, *id, c))).collect();
        (online, u.active)
    }

    /// Minden csatlakozott eszköz (az admin listájához).
    pub fn all_online(&self) -> Vec<OnlineDevice> {
        let users = self.lock();
        let mut all: Vec<OnlineDevice> =
            users.iter().flat_map(|(user, u)| u.online.iter().map(|(id, c)| online_device(*user, *id, c))).collect();
        all.sort_by_key(|d| (d.user, d.session));
        all
    }

    /// A felhasználó eszközei: az app munkamenetei, a csatlakozottak állapotával.
    pub async fn devices(&self, pool: &PgPool, user: i64) -> sqlx::Result<(Vec<Device>, Option<i64>)> {
        let rows = sqlx::query!(
            "SELECT id, device_name, platform, output, last_seen_at FROM sessions
             WHERE user_id = $1 AND kind = 'app' ORDER BY last_seen_at DESC, id",
            user
        )
        .fetch_all(pool)
        .await?;
        let (mut online, active) = self.snapshot(user);
        let mut devices: Vec<Device> = rows
            .into_iter()
            .map(|r| {
                let live = online.remove(&r.id);
                Device {
                    id: r.id,
                    name: r.device_name,
                    platform: live.as_ref().and_then(|l| l.platform).or_else(|| r.platform.as_deref().and_then(Platform::parse)),
                    // Bemutatkozás után a kapcsolat kimenete számít (a „nincs” is); előtte a mentett.
                    output: match &live {
                        Some(l) if l.platform.is_some() => l.output.clone(),
                        _ => r.output,
                    },
                    online: live.is_some(),
                    last_seen_at: if live.is_some() { Utc::now() } else { r.last_seen_at },
                    state: live.as_ref().and_then(|l| l.state.clone()),
                    track: live.and_then(|l| l.track),
                }
            })
            .collect();
        // A csatlakozottak előre, a többi az utolsó használat szerint.
        devices.sort_by_key(|d| !d.online);
        let active = active.filter(|a| devices.iter().any(|d| d.id == *a && d.online));
        Ok((devices, active))
    }
}

fn online_device(user: i64, session: i64, c: &Conn) -> OnlineDevice {
    OnlineDevice {
        user,
        session,
        platform: c.platform,
        output: c.output.clone(),
        state: c.state_now(),
        track: c.current().cloned(),
    }
}

/// A sor elemei a szerver számainak adataival (az ismeretlen azonosítójú szám helyi fájlként
/// marad, név nélkül).
pub async fn resolve_queue(pool: &PgPool, entries: Vec<QueueEntry>) -> sqlx::Result<Vec<QueueItem>> {
    let ids: Vec<i64> = entries.iter().filter_map(|e| e.id).collect();
    let tracks: HashMap<i64, Track> = track_details(pool, &ids).await?.into_iter().map(|t| (t.id, t)).collect();
    Ok(entries
        .into_iter()
        .map(|e| QueueItem { track: e.id.and_then(|id| tracks.get(&id).cloned()), name: e.name })
        .collect())
}

/// A parancs számai a szerver adataival, a parancs sorrendjében (a nem létezők kimaradnak).
pub async fn resolve_tracks(pool: &PgPool, ids: &[i64]) -> sqlx::Result<Vec<Track>> {
    track_details(pool, ids).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: i64, duration_ms: i64) -> Track {
        Track {
            id,
            title: format!("Szám {id}"),
            artist: Some("Lidia Mare".into()),
            artist_id: None,
            track_no: None,
            disc_no: None,
            year: None,
            duration_ms: Some(duration_ms),
            format: "FLAC 24/96".into(),
            quality: "hires".into(),
            codec: "FLAC".into(),
            sample_rate: 96_000,
            bits: Some(24),
            channels: 2,
            dsd: false,
            file_size: 0,
            file_name: format!("{id:02}.flac"),
            album_id: 1,
            version_id: 1,
            album_title: "Napfordító".into(),
            album_artist: "Lidia Mare".into(),
            cover: None,
            mqa: false,
            mqa_original_rate: None,
            explicit: false,
            bpm: None,
            key_tonic: None,
            key_scale: None,
            camelot: None,
            loudness: None,
        }
    }

    fn state(index: u32, position_ms: u64, playing: bool) -> PlayerState {
        PlayerState { revision: 1, index: Some(index), position_ms, playing, shuffle: false, automix: true, automix_length: 6.0, format: None }
    }

    fn join(hub: &Hub, user: i64, session: i64) -> (Peer, mpsc::UnboundedReceiver<Signal>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (hub.join(user, session, tx).0, rx)
    }

    fn drain(rx: &mut mpsc::UnboundedReceiver<Signal>) -> Vec<serde_json::Value> {
        let mut out = Vec::new();
        while let Ok(Signal::Text(t)) = rx.try_recv() {
            out.push(serde_json::from_str(&t).unwrap());
        }
        out
    }

    #[test]
    fn parses_messages() {
        let m: Incoming = serde_json::from_str(r#"{"type":"state","revision":3,"index":1,"positionMs":1200,"playing":true}"#).unwrap();
        let Incoming::State(s) = m else { panic!("{m:?}") };
        assert_eq!((s.revision, s.index, s.position_ms, s.automix_length), (3, Some(1), 1200, 8.0));
        let m: Incoming = serde_json::from_str(r#"{"type":"command","target":7,"command":{"action":"seek","positionMs":5000}}"#).unwrap();
        assert!(matches!(m, Incoming::Command { target: 7, command: Command::Seek { position_ms: 5000 } }));
        let m: Incoming = serde_json::from_str(r#"{"type":"command","target":7,"command":{"action":"playNext","tracks":[4,5]}}"#).unwrap();
        let Incoming::Command { command, .. } = m else { panic!() };
        assert_eq!(command.track_ids(), &[4, 5]);
        let m: Incoming = serde_json::from_str(r#"{"type":"transfer","to":9}"#).unwrap();
        assert!(matches!(m, Incoming::Transfer { from: None, to: 9 }));
        assert!(serde_json::from_str::<Incoming>(r#"{"type":"hello","platform":"linux"}"#).is_err());
    }

    #[test]
    fn forwards_queue_and_state_to_the_other_devices() {
        let hub = Hub::default();
        let (pc, mut pc_rx) = join(&hub, 1, 10);
        let (phone, mut phone_rx) = join(&hub, 1, 11);
        let (_other, mut other_rx) = join(&hub, 2, 20);
        hub.set_queue(pc, 1, vec![QueueItem { track: Some(track(5, 200_000)), name: None }]);
        assert!(hub.set_state(pc, state(0, 1000, true)), "az első lejátszó lesz a most szóló");
        assert!(!hub.set_state(pc, state(0, 2000, true)));
        let got = drain(&mut phone_rx);
        assert_eq!(got.iter().map(|m| m["type"].as_str().unwrap()).collect::<Vec<_>>(), ["queue", "state", "state"]);
        assert_eq!(got[0]["items"][0]["track"]["id"], 5);
        assert_eq!(got[2]["state"]["positionMs"], 2000);
        assert!(drain(&mut pc_rx).is_empty(), "a küldő nem kapja vissza");
        assert!(drain(&mut other_rx).is_empty(), "más felhasználó nem látja");

        // Az új kapcsolat megkapja a többiek sorát és állapotát.
        hub.leave(phone);
        let (_phone, mut phone_rx) = join(&hub, 1, 11);
        hub.catch_up(_phone);
        let got = drain(&mut phone_rx);
        assert_eq!(got.len(), 2);
        assert!(got[1]["state"]["positionMs"].as_u64().unwrap() >= 2000);
    }

    #[test]
    fn transfer_moves_the_queue_without_local_files() {
        let hub = Hub::default();
        let (pc, mut pc_rx) = join(&hub, 1, 10);
        let (_phone, mut phone_rx) = join(&hub, 1, 11);
        let items = vec![
            QueueItem { track: None, name: Some("demo.wav".into()) },
            QueueItem { track: Some(track(5, 200_000)), name: None },
            QueueItem { track: Some(track(6, 200_000)), name: None },
        ];
        hub.set_queue(pc, 1, items);
        hub.set_state(pc, state(1, 30_000, false));
        drain(&mut phone_rx);

        assert_eq!(hub.transfer(1, None, 10).unwrap_err().code, "same_device");
        assert_eq!(hub.transfer(1, None, 99).unwrap_err().code, "offline");
        assert_eq!(hub.transfer(2, None, 11).unwrap_err().code, "offline");
        hub.transfer(1, None, 11).unwrap();
        let got = drain(&mut phone_rx);
        assert_eq!(got.len(), 1);
        let t = &got[0];
        assert_eq!(t["type"], "takeover");
        assert_eq!((t["from"].as_i64(), t["index"].as_u64(), t["positionMs"].as_u64()), (Some(10), Some(0), Some(30_000)));
        assert_eq!(t["tracks"].as_array().unwrap().len(), 2);
        assert_eq!((t["automix"].as_bool(), t["automixLength"].as_f64()), (Some(true), Some(6.0)));
        assert_eq!(drain(&mut pc_rx)[0]["type"], "released");
        let (_, active) = hub.snapshot(1);
        assert_eq!(active, Some(11));

        // Helyi fájl nem adható át.
        hub.set_state(pc, state(0, 0, true));
        assert_eq!(hub.transfer(1, Some(10), 11).unwrap_err().code, "local_track");
    }

    #[test]
    fn rejoin_replaces_the_old_connection() {
        let hub = Hub::default();
        let (tx, _rx) = mpsc::unbounded_channel();
        let (old, old_cancel) = hub.join(1, 10, tx);
        let (tx, _rx2) = mpsc::unbounded_channel();
        let (new, new_cancel) = hub.join(1, 10, tx);
        assert!(old_cancel.is_cancelled());
        hub.leave(old);
        assert_eq!(hub.owner(10), Some(1), "a régi kapcsolat bezárása nem viszi el az újat");
        hub.kick(10);
        assert!(new_cancel.is_cancelled());
        hub.leave(new);
        assert_eq!(hub.owner(10), None);
    }

    #[test]
    fn kick_user_closes_every_connection_but_the_kept_one() {
        let hub = Hub::default();
        let (tx, _a) = mpsc::unbounded_channel();
        let (_, pc) = hub.join(1, 10, tx);
        let (tx, _b) = mpsc::unbounded_channel();
        let (_, phone) = hub.join(1, 11, tx);
        let (tx, _c) = mpsc::unbounded_channel();
        let (_, other) = hub.join(2, 20, tx);
        hub.kick_user(1, Some(10));
        assert!(!pc.is_cancelled(), "a megtartott munkamenet marad");
        assert!(phone.is_cancelled());
        assert!(!other.is_cancelled(), "más felhasználóé marad");
        hub.kick_user(1, None);
        assert!(pc.is_cancelled());
    }

    #[test]
    fn extrapolates_position_up_to_the_track_length() {
        let hub = Hub::default();
        let (pc, _rx) = join(&hub, 1, 10);
        hub.set_queue(pc, 1, vec![QueueItem { track: Some(track(5, 1_000)), name: None }]);
        hub.set_state(pc, state(0, 5_000, true));
        let all = hub.all_online();
        assert_eq!(all[0].state.as_ref().unwrap().position_ms, 1_000);
        assert_eq!(all[0].track.as_ref().unwrap().id, 5);
    }
}
