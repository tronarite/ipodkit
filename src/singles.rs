//! «Agrupar los Singles»: deja las canciones de la carpeta de Singles bajo un único álbum en
//! Música (y por tanto en el iPod). Las etiquetas originales se guardan en `singles_tags.json`
//! para poder devolverlas y para que Last.fm y las letras sigan usando el álbum de verdad.

use crate::util::{self, R};
use crate::{config::Config, music};
use serde_json::{json, Value};
use std::{os::unix::fs::MetadataExt, path::Path};

const FILE: &str = "singles_tags.json";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub album: String,
    pub album_artist: String,
    pub track: u64,
    pub disc: u64,
}

impl Tags {
    fn grouped(name: &str) -> Tags {
        Tags { album: name.into(), album_artist: name.into(), track: 0, disc: 0 }
    }
}

/// Lo que había antes de agrupar una canción.
#[derive(Clone, Debug)]
pub struct Original {
    pub pid: String,
    pub title: String,
    pub artist: String,
    pub tags: Tags,
    /// Nombre del álbum común que se le puso.
    pub group: String,
    /// Sigue agrupada (falso: ya se le devolvieron sus etiquetas).
    pub grouped: bool,
}

/// Las originales guardadas. Se conservan tras restaurar: el iPod puede seguir con el álbum
/// común hasta la siguiente sincronización con Finder.
pub fn originals() -> Vec<Original> {
    let Some(Value::Object(m)) = util::read_json(FILE) else { return vec![] };
    m.into_iter()
        .map(|(pid, v)| {
            let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
            Original {
                pid,
                title: s("title"),
                artist: s("artist"),
                tags: Tags {
                    album: s("album"),
                    album_artist: s("album_artist"),
                    track: v["track"].as_u64().unwrap_or(0),
                    disc: v["disc"].as_u64().unwrap_or(0),
                },
                group: s("group"),
                grouped: v["grouped"].as_bool().unwrap_or(false),
            }
        })
        .collect()
}

fn save(all: &[Original]) -> R<()> {
    let m = all
        .iter()
        .map(|o| {
            let v = json!({
                "title": o.title, "artist": o.artist, "album": o.tags.album,
                "album_artist": o.tags.album_artist, "track": o.tags.track, "disc": o.tags.disc,
                "group": o.group, "grouped": o.grouped,
            });
            (o.pid.clone(), v)
        })
        .collect();
    util::write_json(FILE, &Value::Object(m))
}

/// Las etiquetas de antes de una canción que todavía aparece en el álbum común.
pub fn original_of<'a>(all: &'a [Original], title: &str, artist: &str, album: &str) -> Option<&'a Tags> {
    all.iter().find(|o| o.group == album && o.title == title && o.artist == artist).map(|o| &o.tags)
}

pub fn has_grouped() -> bool {
    originals().iter().any(|o| o.grouped)
}

/// Qué canciones de la carpeta hay que cambiar, actualizando las originales guardadas.
fn plan(all: &mut Vec<Original>, tracks: &[music::TrackTags], name: &str) -> Vec<(String, Tags)> {
    let target = Tags::grouped(name);
    let mut changes = Vec::new();
    for t in tracks.iter().filter(|t| t.tags != target) {
        let i = all.iter().position(|o| o.pid == t.pid);
        // Si ya la habíamos agrupado, lo que tiene ahora no es su original.
        let ours = i.is_some_and(|i| all[i].grouped && all[i].group == t.tags.album);
        let original = match i {
            Some(i) if ours => all[i].tags.clone(),
            _ => t.tags.clone(),
        };
        let o = Original {
            pid: t.pid.clone(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            tags: original,
            group: name.into(),
            grouped: true,
        };
        match i {
            Some(i) => all[i] = o,
            None => all.push(o),
        }
        changes.push((t.pid.clone(), target.clone()));
    }
    changes
}

/// Pone en el álbum común las canciones de la carpeta de Singles. Devuelve cuántas cambió.
pub fn group(cfg: &Config, dry: bool, log: &mut dyn FnMut(String)) -> R<usize> {
    let dir = std::fs::metadata(&cfg.singles_dir).map_err(util::err)?;
    let in_dir = |loc: &str| {
        Path::new(loc)
            .parent()
            .and_then(|p| std::fs::metadata(p).ok())
            .is_some_and(|m| (m.dev(), m.ino()) == (dir.dev(), dir.ino()))
    };
    let tracks: Vec<music::TrackTags> = music::track_tags()?.into_iter().filter(|t| in_dir(&t.location)).collect();
    let mut all = originals();
    let changes = plan(&mut all, &tracks, &cfg.singles_playlist);
    if changes.is_empty() {
        return Ok(0);
    }
    log(format!(
        "  Singles: {} al álbum «{}»",
        util::plural(changes.len(), "canción", "canciones"),
        cfg.singles_playlist
    ));
    if !dry {
        save(&all)?; // primero la copia: sin ella no se toca nada
        music::set_tags(&changes)?;
    }
    Ok(changes.len())
}

/// Devuelve sus etiquetas a las canciones agrupadas (al desactivar la opción).
pub fn restore(dry: bool, log: &mut dyn FnMut(String)) -> R<usize> {
    let mut all = originals();
    if !all.iter().any(|o| o.grouped) {
        return Ok(0);
    }
    let tracks = music::track_tags()?;
    // Si has cambiado el álbum a mano después, se respeta lo tuyo.
    let changes: Vec<(String, Tags)> = all
        .iter()
        .filter(|o| o.grouped && tracks.iter().any(|t| t.pid == o.pid && t.tags.album == o.group))
        .map(|o| (o.pid.clone(), o.tags.clone()))
        .collect();
    log(format!("  Singles: devolviendo su álbum a {}", util::plural(changes.len(), "canción", "canciones")));
    if !dry {
        music::set_tags(&changes)?;
        all.iter_mut().for_each(|o| o.grouped = false);
        save(&all)?;
    }
    Ok(changes.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(album: &str, album_artist: &str) -> music::TrackTags {
        music::TrackTags {
            pid: "A".into(),
            location: String::new(),
            title: "Canción".into(),
            artist: "Grupo/Con/Barras".into(),
            tags: Tags { album: album.into(), album_artist: album_artist.into(), track: 3, disc: 1 },
        }
    }

    #[test]
    fn agrupa_sin_perder_las_originales() {
        let mut all = vec![];
        let t = track("Su disco", "Grupo/Con/Barras");
        assert_eq!(plan(&mut all, std::slice::from_ref(&t), "Singles").len(), 1);
        // Ya agrupada: no hay nada que hacer.
        let mut done = track("Singles", "Singles");
        done.tags = Tags::grouped("Singles");
        assert!(plan(&mut all, std::slice::from_ref(&done), "Singles").is_empty());
        // Retocada a medias: se reagrupa, pero la original sigue siendo la de antes.
        assert_eq!(plan(&mut all, &[track("Singles", "Otro")], "Singles").len(), 1);
        assert_eq!(all[0].tags, t.tags);
        assert_eq!(original_of(&all, "Canción", "Grupo/Con/Barras", "Singles"), Some(&t.tags));
        assert_eq!(original_of(&all, "Canción", "Grupo/Con/Barras", "Su disco"), None);
    }
}
