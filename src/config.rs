//! Configuración persistente: qué playlists de Spotify se exportan y los Singles.

use crate::util::{self, R};
use serde_json::{json, Value};

#[derive(Clone, Debug, Default)]
pub struct SpEntry {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub removed: bool,
    /// Persistent ID de la playlist que ipodkit creó en Música (vacío si no hay).
    pub music_pid: String,
    /// Canciones de Música con las que se rellenó por última vez.
    pub last_ids: Vec<String>,
    pub total: usize,
    pub matched: usize,
    pub truncated: bool,
    pub error: String,
    /// Vino de tu cuenta de Spotify (no pegada a mano).
    pub from_account: bool,
    /// URL de la portada en Spotify (la copia local está en covers/).
    pub image: String,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub singles_enabled: bool,
    pub singles_playlist: String,
    /// Poner los singles en un único álbum (cambia sus etiquetas).
    pub singles_group: bool,
    /// Preguntar al catálogo de iTunes cuántas pistas tienen los álbumes que no lo dicen.
    pub singles_catalog: bool,
    pub spotify: Vec<SpEntry>,
    /// «En bucle»: lo que más escuchas últimamente (Spotify + iPod).
    pub top_enabled: bool,
    pub top_playlist: String,
    /// Días de escuchas del iPod que cuentan.
    pub top_days: usize,
    pub top_size: usize,
    pub lyrics_enabled: bool,
    /// Canciones de 4–5 estrellas en el iPod → «Me encanta» en Last.fm (y «Me gusta» en Spotify).
    pub love_enabled: bool,
    pub love_spotify: bool,
    /// Más playlists automáticas.
    pub redisc_enabled: bool,
    pub recent_enabled: bool,
    pub unplayed_enabled: bool,
    pub last_sync: i64,
    pub last_result: String,
    pub lastfm_user: String,
    /// Última vez que se leyó el iPod (o se vació la cola) y su resumen.
    pub last_scrobble: i64,
    pub last_scrobble_result: String,
    /// Último envío que de verdad mandó escuchas a Last.fm.
    pub last_sent_at: i64,
    pub last_sent_count: usize,
    /// Problema del último intento (vacío si fue bien).
    pub scrobble_error: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            singles_enabled: true,
            singles_playlist: "Singles".into(),
            singles_group: false,
            singles_catalog: true,
            spotify: vec![],
            top_enabled: true,
            top_playlist: "En bucle".into(),
            top_days: 30,
            top_size: 30,
            lyrics_enabled: true,
            love_enabled: true,
            love_spotify: false,
            redisc_enabled: true,
            recent_enabled: true,
            unplayed_enabled: true,
            last_sync: 0,
            last_result: String::new(),
            lastfm_user: String::new(),
            last_scrobble: 0,
            last_scrobble_result: String::new(),
            last_sent_at: 0,
            last_sent_count: 0,
            scrobble_error: String::new(),
        }
    }
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

pub fn load() -> Config {
    let Some(v) = util::read_json("config.json") else { return Config::default() };
    let d = Config::default();
    Config {
        singles_enabled: v["singles_enabled"].as_bool().unwrap_or(d.singles_enabled),
        singles_playlist: v["singles_playlist"].as_str().map(String::from).unwrap_or(d.singles_playlist),
        singles_group: v["singles_group"].as_bool().unwrap_or(d.singles_group),
        singles_catalog: v["singles_catalog"].as_bool().unwrap_or(d.singles_catalog),
        spotify: v["spotify"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| SpEntry {
                id: s(&e["id"]),
                name: s(&e["name"]),
                enabled: e["enabled"].as_bool().unwrap_or(true),
                removed: e["removed"].as_bool().unwrap_or(false),
                music_pid: s(&e["music_pid"]),
                last_ids: e["last_ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect(),
                total: e["total"].as_u64().unwrap_or(0) as usize,
                matched: e["matched"].as_u64().unwrap_or(0) as usize,
                truncated: e["truncated"].as_bool().unwrap_or(false),
                error: s(&e["error"]),
                from_account: e["from_account"].as_bool().unwrap_or(false),
                image: s(&e["image"]),
            })
            .collect(),
        top_enabled: v["top_enabled"].as_bool().unwrap_or(d.top_enabled),
        top_playlist: v["top_playlist"].as_str().map(String::from).unwrap_or(d.top_playlist),
        top_days: v["top_days"].as_u64().map(|n| n as usize).unwrap_or(d.top_days),
        top_size: v["top_size"].as_u64().map(|n| n as usize).unwrap_or(d.top_size),
        lyrics_enabled: v["lyrics_enabled"].as_bool().unwrap_or(d.lyrics_enabled),
        love_enabled: v["love_enabled"].as_bool().unwrap_or(d.love_enabled),
        love_spotify: v["love_spotify"].as_bool().unwrap_or(d.love_spotify),
        redisc_enabled: v["redisc_enabled"].as_bool().unwrap_or(d.redisc_enabled),
        recent_enabled: v["recent_enabled"].as_bool().unwrap_or(d.recent_enabled),
        unplayed_enabled: v["unplayed_enabled"].as_bool().unwrap_or(d.unplayed_enabled),
        last_sync: v["last_sync"].as_i64().unwrap_or(0),
        last_result: s(&v["last_result"]),
        lastfm_user: s(&v["lastfm_user"]),
        last_scrobble: v["last_scrobble"].as_i64().unwrap_or(0),
        last_scrobble_result: s(&v["last_scrobble_result"]),
        last_sent_at: v["last_sent_at"].as_i64().unwrap_or(0),
        last_sent_count: v["last_sent_count"].as_u64().unwrap_or(0) as usize,
        scrobble_error: s(&v["scrobble_error"]),
    }
}

pub fn save(c: &Config) -> R<()> {
    let sp: Vec<Value> = c
        .spotify
        .iter()
        .map(|e| {
            json!({
                "id": e.id, "name": e.name, "enabled": e.enabled, "removed": e.removed,
                "music_pid": e.music_pid, "last_ids": e.last_ids, "total": e.total,
                "matched": e.matched, "truncated": e.truncated, "error": e.error,
                "from_account": e.from_account, "image": e.image,
            })
        })
        .collect();
    util::write_json(
        "config.json",
        &json!({
            "singles_enabled": c.singles_enabled,             "singles_playlist": c.singles_playlist, "singles_group": c.singles_group, "singles_catalog": c.singles_catalog, "spotify": sp,
            "top_enabled": c.top_enabled, "top_playlist": c.top_playlist,
            "top_days": c.top_days, "top_size": c.top_size, "lyrics_enabled": c.lyrics_enabled,
            "love_enabled": c.love_enabled, "love_spotify": c.love_spotify,
            "redisc_enabled": c.redisc_enabled, "recent_enabled": c.recent_enabled,
            "unplayed_enabled": c.unplayed_enabled,
            "last_sync": c.last_sync, "last_result": c.last_result,
            "lastfm_user": c.lastfm_user, "last_scrobble": c.last_scrobble,
            "last_scrobble_result": c.last_scrobble_result,
            "last_sent_at": c.last_sent_at, "last_sent_count": c.last_sent_count,
            "scrobble_error": c.scrobble_error,
        }),
    )
}

/// Cambia la configuración releyéndola justo antes (la ventana y el agente comparten el fichero).
pub fn update(f: impl FnOnce(&mut Config)) -> R<Config> {
    let mut c = load();
    f(&mut c);
    save(&c)?;
    Ok(c)
}
