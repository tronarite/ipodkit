//! Letras: las busca en LRCLIB (gratuito, sin clave) y las escribe en las canciones de Música
//! que no tienen. Nunca pisa una letra que ya exista.

use crate::music::{self, NoLyrics};
use crate::singles;
use crate::util::{self, R};
use serde_json::{json, Value};
use std::collections::HashSet;

const API: &str = "https://lrclib.net/api";
const RETRY_AFTER: i64 = 30 * 86_400; // las que no se encontraron se reintentan al mes

fn get(url: &str) -> R<Option<Value>> {
    // LRCLIB limita el ritmo: ir despacio y, si avisa (429), esperar y reintentar.
    for wait in [0u64, 5, 15] {
        std::thread::sleep(std::time::Duration::from_millis(250 + wait * 1000));
        match util::agent().get(url).call() {
            Ok(r) => return serde_json::from_str(&r.into_string().map_err(util::err)?).map(Some).map_err(util::err),
            Err(ureq::Error::Status(404, _)) => return Ok(None),
            Err(ureq::Error::Status(429, _)) => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("LRCLIB pide ir más despacio (429)".into())
}

fn plain(v: &Value) -> Option<String> {
    let t = v["plainLyrics"].as_str()?.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// `Ok(Some(letra))`, `Ok(None)` si no existe (o es instrumental), `Err` si hubo un fallo de red.
fn find(t: &NoLyrics) -> R<Option<String>> {
    let q = format!(
        "artist_name={}&track_name={}&album_name={}&duration={}",
        util::pct(&t.artist),
        util::pct(&t.title),
        util::pct(&t.album),
        t.dur.round() as i64
    );
    if let Some(v) = get(&format!("{API}/get?{q}"))? {
        if v["instrumental"].as_bool() == Some(true) {
            return Ok(None);
        }
        if let Some(l) = plain(&v) {
            return Ok(Some(l));
        }
    }
    // Sin coincidencia exacta: buscar y aceptar solo una duración casi igual.
    let url = format!("{API}/search?artist_name={}&track_name={}", util::pct(&t.artist), util::pct(&t.title));
    if let Some(Value::Array(a)) = get(&url)? {
        for c in &a {
            let d = c["duration"].as_f64().unwrap_or(-100.0);
            if (d - t.dur).abs() <= 3.0 {
                if let Some(l) = plain(c) {
                    return Ok(Some(l));
                }
            }
        }
    }
    Ok(None)
}

/// Busca letras para las canciones sin letra de `only` (o de toda la biblioteca si es `None`).
/// Procesa como mucho `cap` por ejecución. Devuelve (añadidas, sin letra encontrada, pendientes).
pub fn run(only: Option<&HashSet<String>>, cap: usize, log: &mut dyn FnMut(String)) -> R<String> {
    let mut tried: Value = util::read_json("lyrics_tried.json").unwrap_or(json!({}));
    let now = util::now();
    let originals = singles::originals();
    let todo: Vec<NoLyrics> = music::without_lyrics()?
        .into_iter()
        .map(|mut t| {
            // LRCLIB busca por álbum: el de verdad, no el común de los Singles.
            if let Some(o) = originals.iter().find(|o| o.pid == t.pid && o.group == t.album) {
                t.album = o.tags.album.clone();
            }
            t
        })
        .filter(|t| only.is_none_or(|s| s.contains(&t.pid)))
        .filter(|t| tried[t.pid.as_str()].as_i64().is_none_or(|ts| now - ts > RETRY_AFTER))
        .collect();
    let pending = todo.len().saturating_sub(cap);
    let (mut found, mut missing, mut net_errors) = (Vec::new(), 0usize, 0usize);
    for t in todo.iter().take(cap) {
        match find(t) {
            Ok(Some(l)) => {
                log(format!("  letra + {} — {}", t.artist, t.title));
                found.push((t.pid.clone(), l));
            }
            Ok(None) => {
                missing += 1;
                tried[t.pid.as_str()] = json!(now);
            }
            Err(e) => {
                net_errors += 1;
                if net_errors >= 3 {
                    log(format!("  letras: sin conexión con LRCLIB ({e}); lo dejo para la próxima"));
                    break;
                }
            }
        }
    }
    if !found.is_empty() {
        for chunk in found.chunks(25) {
            music::set_lyrics(chunk)?;
        }
    }
    util::write_json("lyrics_tried.json", &tried)?;
    let mut s = format!("Letras +{}", found.len());
    if missing > 0 {
        s += &format!(", {missing} sin letra disponible");
    }
    if pending > 0 {
        s += &format!(", {pending} pendientes");
    }
    Ok(s)
}
