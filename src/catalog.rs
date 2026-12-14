//! Cuántas pistas tiene un álbum, según Spotify (si está conectado) o iTunes. Solo se
//! pregunta por los álbumes cuyas etiquetas no lo dicen; la respuesta se guarda en
//! `album_totals.json`.

use crate::util::{self, R};
use crate::{matcher, singles, spotify};
use serde_json::{json, Value};
use std::{thread, time::Duration};

const FILE: &str = "album_totals.json";
/// Consultas por ejecución: una biblioteca grande se completa en varias.
const CAP: usize = 40;
const RETRY_AFTER: i64 = 30 * 86_400; // los que no están se vuelven a buscar al mes

/// El total del catálogo para este álbum. `artist` vacío: recopilatorio, vale cualquiera.
/// `at_least`: el número de pista más alto que hay, para descartar ediciones más cortas.
fn pick(results: &Value, album: &str, artist: &str, at_least: u64) -> Option<u64> {
    if artist.is_empty() {
        return None;
    }
    let wanted = singles::album_key(album, "");
    let artist = matcher::squash(&artist.to_lowercase());
    let matches: Vec<(bool, u64)> = results["results"]
        .as_array()?
        .iter()
        .filter_map(|r| {
            let full = r["collectionName"].as_str()?.to_lowercase();
            let single = full.ends_with(" - single");
            let name = full.strip_suffix(" - single").or_else(|| full.strip_suffix(" - ep")).unwrap_or(&full);
            let by = matcher::squash(&r["artistName"].as_str().unwrap_or("").to_lowercase());
            let same = !wanted.is_empty() && singles::album_key(name, "") == wanted && by.contains(&artist);
            let n = r["trackCount"].as_u64()?;
            (same && n >= at_least.max(1)).then_some((single, n))
        })
        .collect();
    // Un «- Single» solo cuenta si no hay disco con ese nombre (Apple llama así a lanzamientos de
    // hasta tres canciones). Entre varias ediciones, la más corta en la que caben las que hay.
    matches.into_iter().min().map(|x| x.1)
}

/// La tienda del país del Mac (el catálogo cambia de una a otra), «US» si no se sabe.
fn country() -> String {
    let locale = std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLocale"]).output();
    locale
        .ok()
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            let region = s.trim().split_once('_')?.1.get(..2)?.to_string();
            region.chars().all(|c| c.is_ascii_uppercase()).then_some(region)
        })
        .unwrap_or_else(|| "US".into())
}

fn search(album: &str, artist: &str, country: &str) -> R<Value> {
    let term = util::pct(format!("{artist} {album}").trim());
    let url = format!("https://itunes.apple.com/search?entity=album&limit=25&country={country}&term={term}");
    // Apple admite unas 20 búsquedas por minuto.
    thread::sleep(Duration::from_secs(3));
    let text = util::body(util::agent().get(&url).call())?;
    serde_json::from_str(&text).map_err(util::err)
}

/// Busca en Spotify; si no está conectado, falla o no lo tiene, en iTunes: primero en la tienda
/// del país y después en la de EE. UU.
fn lookup(album: &str, artist: &str, at_least: u64, country: &str) -> R<Option<u64>> {
    if spotify::logged_in() {
        // Si Spotify falla queda iTunes, así que el error no corta nada.
        let found = spotify::albums(album, artist).ok().and_then(|v| pick(&v, album, artist, at_least));
        if found.is_some() {
            return Ok(found);
        }
    }
    let found = pick(&search(album, artist, country)?, album, artist, at_least);
    if found.is_some() || country == "US" {
        return Ok(found);
    }
    Ok(pick(&search(album, artist, "US")?, album, artist, at_least))
}

/// Consultas al catálogo durante una ejecución.
pub struct Catalog {
    cache: Value,
    country: String,
    /// Tras un fallo de red no se insiste hasta la próxima vez.
    offline: bool,
    asked: usize,
    /// Álbumes que se quedaron para la próxima vez.
    pub pending: usize,
}

impl Catalog {
    pub fn load() -> Catalog {
        Catalog { cache: util::read_json(FILE).unwrap_or_else(|| json!({})), country: country(), offline: false, asked: 0, pending: 0 }
    }

    /// `None`: no se sabe (no está en el catálogo, o no hay conexión).
    pub fn total(&mut self, album: &str, artist: &str, at_least: u64, log: &mut dyn FnMut(String)) -> Option<u64> {
        let key = format!("{}|{}", singles::album_key(album, ""), matcher::squash(&artist.to_lowercase()));
        let old = &self.cache[&key];
        let found = old["total"].as_u64();
        let recent = old["at"].as_i64().is_some_and(|t| util::now() - t < RETRY_AFTER);
        if found.is_some_and(|n| n >= at_least) || (found.is_none() && recent) || self.offline {
            return found;
        }
        if self.asked >= CAP {
            self.pending += 1;
            return found;
        }
        self.asked += 1;
        util::progress(&format!("Buscando cuántas pistas tiene «{album}»…"));
        match lookup(album, artist, at_least, &self.country) {
            Ok(total) => {
                self.cache[&key] = json!({"total": total, "at": util::now()});
                let _ = util::write_json(FILE, &self.cache);
                total
            }
            Err(e) => {
                log(format!("Singles: no se pudo consultar el catálogo ({e})"));
                self.offline = true;
                found
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elige_la_edicion_que_toca() {
        let r = |name: &str, by: &str, n: u64| json!({"collectionName": name, "artistName": by, "trackCount": n});
        let v = json!({"results": [
            r("Disco (Deluxe)", "Grupo", 18),
            r("Disco", "Otros", 3),
            r("Disco", "Grupo", 14),
            r("Disco - EP", "Grupo", 5),
            r("Disco - Single", "Grupo", 2),
            r("Corto - Single", "Grupo", 3),
        ]});
        assert_eq!(pick(&v, "Disco", "Grupo", 1), Some(5));
        assert_eq!(pick(&v, "Disco", "Grupo", 9), Some(14));
        assert_eq!(pick(&v, "Corto", "Grupo", 3), Some(3));
        assert_eq!(pick(&v, "Otro disco", "Grupo", 1), None);
    }
}
