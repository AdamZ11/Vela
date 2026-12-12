//! A webes adminban állítható szerverbeállítások (`server_settings` tábla).
//!
//! Egyetlen JSON-értékként tároljuk: az új mezők a régi adatbázisban az alapértéküket kapják.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;

const KEY: &str = "altalanos";

/// A szerver beállításai.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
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
    /// A zeneelemzés szüneteltetve (az admin „Szüneteltetés” gombja).
    pub analysis_paused: bool,
    /// A zeneelemzés csak éjszaka fusson (01:00 és 06:00 között).
    pub analysis_night_only: bool,
    /// A zeneelemzés lejátszás közben is fusson. Alapból szünetel, amíg valaki zenét hallgat
    /// (az utolsó hangfájl-kérés után 10 percig), hogy a szerver ne lassuljon.
    pub analysis_during_playback: bool,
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
