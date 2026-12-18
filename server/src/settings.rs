//! A webes adminban állítható szerverbeállítások (`server_settings` tábla).
//!
//! Egyetlen JSON-értékként tároljuk: az új mezők a régi adatbázisban az alapértéküket kapják.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;

const KEY: &str = "altalanos";

/// A szerver beállításai.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Dalszövegek az LRCLIB-ről (lrclib.net), ha a számhoz nincs `.lrc` fájl vagy beágyazott
    /// szöveg. Ilyenkor a szerver elküldi a szám címét, előadóját, albumát és hosszát.
    /// Alapból ki van kapcsolva.
    pub online_lyrics: bool,
    /// Album- és számadatok a MusicBrainzről, borítók a Cover Art Archive-ból: az adminban az
    /// „Online egyeztetés” gombra a szerver elküldi az album címét, előadóját és a számok számát.
    /// Alapból ki van kapcsolva.
    pub online_metadata: bool,
    /// Előadói adatok az internetről: ország, alakulás éve, műfajok a MusicBrainzről, rövid
    /// leírás és kép a Wikipédiából. Előadónként egyszer; a szerver elküldi az előadó nevét és
    /// egy-két albumának címét. Alapból ki van kapcsolva.
    pub online_artist_info: bool,
    /// A zeneelemzés szüneteltetve (az admin „Szüneteltetés” gombja).
    pub analysis_paused: bool,
    /// A zeneelemzés csak éjszaka fusson (01:00 és 06:00 között).
    pub analysis_night_only: bool,
    /// A zeneelemzés lejátszás közben is fusson. Alapból szünetel, amíg valaki zenét hallgat
    /// (az utolsó hangfájl-kérés után 10 percig), hogy a szerver ne lassuljon.
    pub analysis_during_playback: bool,
    /// Ajánló: a felfedezés mértéke, 0 (ismerős kedvencek) … 100 (ritkán hallott számok).
    /// Alapból 40.
    #[schema(maximum = 100)]
    pub recommend_discovery: u8,
    /// Ajánló: a hasonlóság szigorúsága, 0 (laza, több meglepetés) … 100 (szigorú, a
    /// leghasonlóbbak). Alapból 60.
    #[schema(maximum = 100)]
    pub recommend_strictness: u8,
    /// Ajánló: ugyanaz az előadó újra, 0 (gyakran) … 100 (ritkán: hat számon belül nem jön
    /// újra). Alapból 70.
    #[schema(maximum = 100)]
    pub recommend_artist_spacing: u8,
    /// Automix: a bejövő szám tempója az átmenet alatt legfeljebb 6%-kal a kimenőéhez igazodik
    /// (hangmagasság-tartó nyújtással), így az ütemek együtt maradnak. Alapból bekapcsolva.
    pub automix_tempo_match: bool,
    /// Automix: hosszú átmenet csak harmonikusan illeszkedő hangnemeknél (Camelot-kerék);
    /// ütköző hangnemnél rövid átúsztatás. Alapból bekapcsolva.
    pub automix_key_match: bool,
    /// Automix: egy album egymást követő számai között nincs átmenet, az album eredeti,
    /// hézagmentes átmeneteivel szól. Alapból bekapcsolva.
    pub automix_skip_albums: bool,
    /// Vela Connect: a felhasználó appjai látják és vezérlik egymást, és átadhatják egymásnak a
    /// lejátszást. Alapból bekapcsolva.
    pub connect_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            online_lyrics: false,
            online_metadata: false,
            online_artist_info: false,
            analysis_paused: false,
            analysis_night_only: false,
            analysis_during_playback: false,
            recommend_discovery: 40,
            recommend_strictness: 60,
            recommend_artist_spacing: 70,
            automix_tempo_match: true,
            automix_key_match: true,
            automix_skip_albums: true,
            connect_enabled: true,
        }
    }
}

pub async fn load(pool: &PgPool) -> sqlx::Result<Settings> {
    let value = sqlx::query_scalar!("SELECT value FROM server_settings WHERE key = $1", KEY).fetch_optional(pool).await?;
    Ok(value.and_then(|v| serde_json::from_value::<Settings>(v).ok()).unwrap_or_default())
}

pub async fn save(pool: &PgPool, settings: &Settings) -> sqlx::Result<()> {
    let value = serde_json::to_value(settings).expect("a beállítások JSON-ná alakíthatók");
    sqlx::query!(
        "INSERT INTO server_settings (key, value) VALUES ($1, $2)
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now()",
        KEY,
        value
    )
    .execute(pool)
    .await?;
    Ok(())
}
