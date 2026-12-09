//! Valoraciones del iPod → «Me encanta» en Last.fm y, si se quiere, «Me gusta» en Spotify.
//! Solo se envía lo nuevo (`loved.json`). Si bajas una canción a 1–3 estrellas, se le quita
//! el «Me encanta» de Last.fm que puso iPodKit; las de Spotify no se tocan.

use crate::config::Config;
use crate::matcher::norm_title;
use crate::util::{self, R};
use crate::{ipod, lastfm, spotify};
use serde_json::{json, Value};
use std::path::Path;

const LOVE_FROM: u32 = 80; // 4 estrellas

fn key(artist: &str, title: &str) -> String {
    format!("{}\t{}", norm_title(artist), norm_title(title))
}

/// Devuelve un resumen si hubo cambios.
pub fn run(cfg: &Config, vol: &Path) -> R<Option<String>> {
    if !cfg.love_enabled {
        return Ok(None);
    }
    let Some(sk) = util::kc_get("lastfm_session") else { return Ok(None) };
    let snap = ipod::snapshot(vol)?;
    let rated = ipod::ratings(&snap)?;
    let mut st = util::read_json("loved.json").unwrap_or(json!({"lastfm": {}, "spotify": {}}));
    let (mut loved, mut unloved, mut liked) = (0, 0, 0);
    let mut note = None;
    for r in &rated {
        let k = key(&r.artist, &r.title);
        let on_lfm = st["lastfm"].get(&k).is_some();
        if r.rating >= LOVE_FROM {
            if !on_lfm {
                lastfm::love(&sk, &r.artist, &r.title, true)?;
                st["lastfm"][k.as_str()] = json!(util::now());
                loved += 1;
                println!("  ♥ {} — {}", r.artist, r.title);
            }
            if cfg.love_spotify && st["spotify"].get(&k).is_none() && note.is_none() {
                match spotify::like(&r.title, &r.artist, r.dur_ms) {
                    Ok(found) => {
                        // Si no está en Spotify se apunta igual, para no buscarla cada vez.
                        st["spotify"][k.as_str()] = json!(if found { util::now() } else { 0 });
                        liked += found as usize;
                    }
                    Err(e) => note = Some(format!("Spotify: {e}")),
                }
            }
        } else if on_lfm {
            lastfm::love(&sk, &r.artist, &r.title, false)?;
            if let Some(o) = st["lastfm"].as_object_mut() {
                o.remove(&k);
            }
            unloved += 1;
        }
    }
    util::write_json("loved.json", &st)?;
    if let Some(n) = note {
        println!("  aviso: {n}");
    }
    let mut parts: Vec<String> = Vec::new();
    if loved > 0 {
        parts.push(format!("{} a «Me encanta»", util::plural(loved, "canción", "canciones")));
    }
    if liked > 0 {
        parts.push(format!("{liked} a «Me gusta» en Spotify"));
    }
    if unloved > 0 {
        parts.push(format!("{unloved} quitadas de «Me encanta»"));
    }
    Ok((!parts.is_empty()).then(|| parts.join(", ")))
}

/// Cuántas canciones tiene marcadas iPodKit (para la ventana).
pub fn count() -> usize {
    util::read_json("loved.json")
        .and_then(|v: Value| v["lastfm"].as_object().map(|o| o.len()))
        .unwrap_or(0)
}
