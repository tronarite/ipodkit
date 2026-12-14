//! Singles: las canciones que están sin su álbum en Música. «Agrupar» las deja bajo un único álbum
//! en Música (y por tanto en el iPod). Las etiquetas originales se guardan en `singles_tags.json`
//! para poder devolverlas y para que Last.fm y las letras sigan usando el álbum de verdad.

use crate::util::{self, R};
use crate::{config::Config, matcher, music};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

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

pub fn save(all: &[Original]) -> R<()> {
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

/// Si una canción agrupada se ha vuelto a importar (otro persistent ID, con el álbum común ya
/// escrito en el fichero), recupera sus etiquetas originales.
pub fn adopt(all: &mut [Original], tracks: &[music::TrackTags]) {
    let present: HashSet<&str> = tracks.iter().map(|t| t.pid.as_str()).collect();
    for t in tracks {
        if all.iter().any(|o| o.pid == t.pid) {
            continue;
        }
        let lost = all.iter_mut().find(|o| {
            o.grouped
                && o.group == t.tags.album
                && o.title == t.title
                && o.artist == t.artist
                && !present.contains(o.pid.as_str())
        });
        if let Some(o) = lost {
            o.pid = t.pid.clone();
        }
    }
}

/// Lo que hay en la biblioteca de un álbum.
#[derive(Default)]
struct Album {
    titles: HashSet<String>,
    /// Por disco, el número de pista o el total más alto: cuántas pistas tiene, como poco.
    discs: HashMap<u64, u64>,
    /// A alguna canción le falta el número de pista.
    unnumbered: bool,
    /// Alguna etiqueta o el catálogo dicen cuántas pistas tiene.
    total: u64,
    /// Cómo se llama y de quién es, para preguntar al catálogo (vacío: de varios).
    name: String,
    artist: Option<String>,
}

impl Album {
    fn size(&self) -> u64 {
        self.discs.values().sum::<u64>().max(self.total)
    }

    /// Está el disco (y no unas canciones sueltas suyas): con dos canciones tiene que estar entero;
    /// con tres o más basta con más de la mitad. Si faltan números no se puede saber, y entonces
    /// hacen falta tres.
    fn whole(&self) -> bool {
        let (have, size) = (self.titles.len() as u64, self.size());
        let complete = if self.total > 0 { size <= 2 } else { !self.unnumbered && size <= 2 && self.discs.len() == 1 };
        have >= 3 && have * 2 > size || have == 2 && complete
    }
}

/// El álbum para contar: sin distinguir acentos, signos ni «(Remastered…)». Vacío si la canción
/// no tiene álbum, si es un lanzamiento «- Single» o si está en el común sin saber de cuál venía.
pub fn album_key(album: &str, common: &str) -> String {
    let mut s = album.trim().to_lowercase();
    if s == common.to_lowercase() || s.ends_with(" - single") {
        return String::new();
    }
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let (Some(a), true) = (s.rfind(open), s.ends_with(close)) {
            if s[a..].contains("remaster") {
                s.truncate(a);
            }
        }
    }
    // Un título hecho solo de signos se queda como está.
    Some(matcher::squash(&s)).filter(|k| !k.is_empty()).unwrap_or(s)
}

/// El artista principal: el del álbum o, si no lo dice, el primero de la canción.
fn main_artist(album_artist: &str, artist: &str) -> String {
    let a = if album_artist.is_empty() { artist } else { album_artist };
    matcher::norm_title(a.split([',', '&', ';']).next().unwrap_or(a))
}

/// Las canciones que van sueltas: las que no están con su álbum. Las ya agrupadas cuentan en su
/// álbum original, así vuelven a él cuando llega el resto. `name` es el álbum común. `catalog`
/// dice cuántas pistas tiene un álbum (nombre, artista, pista más alta) si las etiquetas no.
pub fn classify(
    all: &[Original],
    tracks: &[music::TrackTags],
    name: &str,
    catalog: &mut dyn FnMut(&str, &str, u64) -> Option<u64>,
) -> HashSet<String> {
    let found: Vec<(&music::TrackTags, &Tags, String, String)> = tracks
        .iter()
        .map(|t| {
            let original = all.iter().find(|o| o.pid == t.pid && o.group == t.tags.album);
            let tags = original.map_or(&t.tags, |o| &o.tags);
            (t, tags, album_key(&tags.album, name), main_artist(&tags.album_artist, &t.artist))
        })
        .collect();
    // Dos artistas con canciones distintas en la misma pista: son dos discos que se llaman igual.
    // Si no chocan, es un recopilatorio y se cuenta entero.
    let mut slots = HashMap::new();
    let mut shared_name = HashSet::new();
    for (t, tags, album, artist) in found.iter().filter(|x| x.1.track > 0) {
        let song = (artist, matcher::squash(&t.title.to_lowercase()));
        let first = slots.entry((album, tags.disc.max(1), tags.track)).or_insert_with(|| song.clone());
        if first.0 != song.0 && first.1 != song.1 {
            shared_name.insert(album.clone());
        }
    }
    let key = |album: &String, artist: &String| {
        (album.clone(), if shared_name.contains(album) { artist.clone() } else { String::new() })
    };
    let mut albums: HashMap<(String, String), Album> = HashMap::new();
    for (t, tags, album, artist) in &found {
        let a = albums.entry(key(album, artist)).or_default();
        // El título entero: un remix es otra canción; la misma en dos formatos, no.
        a.titles.insert(matcher::squash(&t.title.to_lowercase()));
        let size = a.discs.entry(tags.disc.max(1)).or_default();
        *size = (*size).max(tags.track);
        a.total = a.total.max(t.total);
        a.unnumbered |= tags.track == 0;
        a.name = tags.album.trim().to_string();
        // Si las canciones son de varios artistas, es un recopilatorio.
        let by = if tags.album_artist.is_empty() { &t.artist } else { &tags.album_artist };
        let by = by.split([',', '&', ';']).next().unwrap_or(by).trim().to_string();
        a.artist = match a.artist.take() {
            Some(old) if matcher::norm_title(&old) != *artist => Some(String::new()),
            old => old.or(Some(by)),
        };
    }
    // Solo se pregunta si el total puede cambiar algo: el disco parece entero, o son dos canciones
    // sin números. Un total nunca convierte en disco lo que los números ya dan por incompleto. De
    // los recopilatorios no se pregunta: un «Grandes éxitos» sería de cualquiera.
    let mut ask: Vec<&mut Album> = albums
        .iter_mut()
        .filter(|(k, a)| !k.0.is_empty() && a.total == 0 && a.artist.as_deref().is_some_and(|x| !x.is_empty()))
        .filter(|(_, a)| a.whole() || (a.titles.len() == 2 && a.unnumbered))
        .map(|x| x.1)
        .collect();
    // Primero las que sin respuesta irían a Singles, para no agruparlas y desagruparlas luego.
    ask.sort_by(|a, b| (a.whole(), &a.name).cmp(&(b.whole(), &b.name)));
    for a in ask {
        let highest = a.size();
        a.total = catalog(&a.name, a.artist.as_deref().unwrap_or(""), highest).unwrap_or(0);
    }
    found
        .iter()
        .filter(|(_, _, album, artist)| album.is_empty() || !albums[&key(album, artist)].whole())
        .map(|x| x.0.pid.clone())
        .collect()
}

/// Qué canciones sueltas hay que cambiar, actualizando las originales guardadas.
fn plan(all: &mut Vec<Original>, tracks: &[&music::TrackTags], name: &str) -> Vec<(String, Tags)> {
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

/// Pone en el álbum común las canciones `singles`. Devuelve cuántas cambió.
pub fn group(
    cfg: &Config,
    tracks: &[music::TrackTags],
    singles: &HashSet<String>,
    dry: bool,
    log: &mut dyn FnMut(String),
) -> R<usize> {
    let tracks: Vec<&music::TrackTags> =
        tracks.iter().filter(|t| !t.location.is_empty() && singles.contains(&t.pid)).collect();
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

/// Devuelve sus etiquetas a las canciones agrupadas: a todas (al desactivar la opción) o solo
/// a las de `only` (las que ya vuelven a estar con su álbum).
pub fn restore(only: Option<&HashSet<String>>, dry: bool, log: &mut dyn FnMut(String)) -> R<usize> {
    let mut all = originals();
    let wanted = |o: &Original| o.grouped && only.is_none_or(|p| p.contains(&o.pid));
    if !all.iter().any(wanted) {
        return Ok(0);
    }
    let tracks = music::track_tags()?;
    // Si has cambiado el álbum a mano después, se respeta lo tuyo.
    let changes: Vec<(String, Tags)> = all
        .iter()
        .filter(|o| wanted(o))
        .filter(|o| tracks.iter().any(|t| t.pid == o.pid && t.tags.album == o.group && !t.location.is_empty()))
        .map(|o| (o.pid.clone(), o.tags.clone()))
        .collect();
    if changes.is_empty() && only.is_some() {
        return Ok(0);
    }
    log(format!("  Singles: devolviendo su álbum a {}", util::plural(changes.len(), "canción", "canciones")));
    if !dry {
        music::set_tags(&changes)?;
        all.iter_mut().filter(|o| only.is_none_or(|p| p.contains(&o.pid))).for_each(|o| o.grouped = false);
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
            total: 0,
        }
    }

    #[test]
    fn agrupa_sin_perder_las_originales() {
        let mut all = vec![];
        let t = track("Su disco", "Grupo/Con/Barras");
        assert_eq!(plan(&mut all, &[&t], "Singles").len(), 1);
        // Ya agrupada: no hay nada que hacer.
        let mut done = track("Singles", "Singles");
        done.tags = Tags::grouped("Singles");
        assert!(plan(&mut all, &[&done], "Singles").is_empty());
        // Retocada a medias: se reagrupa, pero la original sigue siendo la de antes.
        assert_eq!(plan(&mut all, &[&track("Singles", "Otro")], "Singles").len(), 1);
        assert_eq!(all[0].tags, t.tags);
        assert_eq!(original_of(&all, "Canción", "Grupo/Con/Barras", "Singles"), Some(&t.tags));
        assert_eq!(original_of(&all, "Canción", "Grupo/Con/Barras", "Su disco"), None);
    }

    fn song(pid: &str, title: &str, album: &str, number: u64) -> music::TrackTags {
        let mut t = music::TrackTags { pid: pid.into(), title: title.into(), ..track(album, "") };
        t.tags.track = number;
        t
    }

    fn singles(all: &[Original], tracks: &[music::TrackTags]) -> Vec<String> {
        let mut v: Vec<String> = classify(all, tracks, "Singles", &mut |_, _, _| None).into_iter().collect();
        v.sort();
        v
    }

    #[test]
    fn distingue_un_disco_de_canciones_sueltas() {
        // Un disco corto entero.
        assert!(singles(&[], &[song("1", "Una", "EP", 1), song("2", "Dos", "EP", 2)]).is_empty());
        // La primera y la tercera de un disco de tres: sueltas.
        assert_eq!(singles(&[], &[song("1", "Una", "Trío", 1), song("2", "Tres", "Trío", 3)]), ["1", "2"]);
        // Tres canciones repartidas por un recopilatorio.
        let t = [song("1", "Una", "Éxitos", 1), song("2", "Dos", "Éxitos", 9), song("3", "Tres", "Éxitos", 0)];
        assert_eq!(singles(&[], &t), ["1", "2", "3"]);
        // Dos formatos de la misma canción cuentan como una; sin álbum, también es suelta.
        let t = [song("1", "Una", "Disco", 1), song("2", "Una", "Disco", 1), song("3", "Otra", "", 0)];
        assert_eq!(singles(&[], &t), ["1", "2", "3"]);
        // El total de pistas, si está, manda sobre los números.
        let mut t = vec![song("1", "Una", "Largo", 1), song("2", "Dos", "Largo", 2)];
        t[0].total = 12;
        assert_eq!(singles(&[], &t), ["1", "2"]);
        // Sin números no se sabe: con dos, sueltas; con tres, disco.
        let mut t = vec![song("1", "Una", "Raro", 0), song("2", "Dos", "Raro", 0)];
        assert_eq!(singles(&[], &t), ["1", "2"]);
        t.push(song("3", "Tres", "Raro", 0));
        assert!(singles(&[], &t).is_empty());
    }

    #[test]
    fn casos_que_podrian_confundir() {
        let disc = |mut t: music::TrackTags, d: u64| {
            t.tags.disc = d;
            t
        };
        // La primera de cada disco de un álbum doble no es un disco entero.
        let t = [disc(song("1", "Una", "Doble", 1), 1), disc(song("2", "Dos", "Doble", 1), 2)];
        assert_eq!(singles(&[], &t), ["1", "2"]);
        // Dos artistas con un «Grandes éxitos»: se cuentan por separado.
        let by = |pid: &str, title: &str, n: u64, artist: &str| {
            music::TrackTags { artist: artist.into(), ..song(pid, title, "Grandes éxitos", n) }
        };
        let t = [by("1", "Una", 1, "A"), by("2", "Dos", 2, "A"), by("3", "Tres", 1, "B")];
        assert_eq!(singles(&[], &t), ["3"]);
        // El mismo álbum con y sin acento o «Remastered» es uno solo.
        let t = [song("1", "Una", "Canción (Remastered 2016)", 1), song("2", "Dos", "Cancion", 2)];
        assert!(singles(&[], &t).is_empty());
        // Un remix es otra canción.
        let t = [song("1", "Una", "EP", 1), song("2", "Una (Remix)", "EP", 2)];
        assert!(singles(&[], &t).is_empty());
        // Un «- Single» lo es aunque traiga dos pistas.
        let t = [song("1", "Una", "Una - Single", 1), song("2", "Otra", "Una - Single", 2)];
        assert_eq!(singles(&[], &t), ["1", "2"]);
    }

    #[test]
    fn el_catalogo_desempata() {
        let ask = |tracks: &[music::TrackTags], total: u64| {
            classify(&[], tracks, "Singles", &mut |_, _, _| Some(total)).len()
        };
        // Las tres primeras de un disco de doce parecen un EP hasta saber el total.
        let t = [song("1", "Una", "Largo", 1), song("2", "Dos", "Largo", 2), song("3", "Tres", "Largo", 3)];
        assert_eq!(ask(&t, 12), 3);
        assert_eq!(ask(&t, 3), 0);
        // Sin números, el total dice si las dos son el disco entero.
        assert_eq!(ask(&[song("1", "Una", "Dúo", 0), song("2", "Dos", "Dúo", 0)], 2), 0);
    }

    #[test]
    fn solo_pregunta_cuando_cambia_algo() {
        let calls = |tracks: &[music::TrackTags]| {
            let mut n = 0;
            classify(&[], tracks, "Singles", &mut |_, _, _| {
                n += 1;
                None
            });
            n
        };
        // Sueltas seguro, con o sin total: la primera y la novena de un disco.
        assert_eq!(calls(&[song("1", "Una", "Éxitos", 1), song("2", "Dos", "Éxitos", 9)]), 0);
        // Parece entero: el total podría desmentirlo.
        assert_eq!(calls(&[song("1", "Una", "EP", 1), song("2", "Dos", "EP", 2)]), 1);
        // Un recopilatorio no se consulta.
        let mut t = [song("1", "Una", "Varios", 1), song("2", "Dos", "Varios", 2)];
        t[1].artist = "Otro".into();
        assert_eq!(calls(&t), 0);
    }

    #[test]
    fn vuelve_a_su_album_cuando_llega_el_resto() {
        let mut all = vec![];
        let first = song("1", "Una", "Disco", 5);
        plan(&mut all, &[&first], "Singles");
        let grouped = song("1", "Una", "Singles", 0);
        let mut t = vec![grouped, song("2", "Dos", "Disco", 2)];
        assert_eq!(singles(&all, &t), ["1", "2"]);
        t.push(song("3", "Tres", "Disco", 1));
        assert!(singles(&all, &t).is_empty());
        // Reimportada con otro ID: se reconoce y recupera su álbum original.
        let again = song("9", "Una", "Singles", 0);
        adopt(&mut all, std::slice::from_ref(&again));
        assert_eq!(all[0].pid, "9");
    }
}
