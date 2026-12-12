//! Mantiene Música al día: playlists de Spotify marcadas y la playlist de Singles.

use crate::config::{self, Config};
use crate::{covers, lyrics, matcher, music, scrobble, singles, spotify, util};
use crate::util::{err, R};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
    thread,
    time::{Duration, SystemTime},
};

const AUDIO: &[&str] = &["mp3", "m4a", "aac", "wav", "aif", "aiff", "m4b"];

fn inode(p: &Path) -> Option<(u64, u64)> {
    fs::metadata(p).ok().map(|m| (m.dev(), m.ino()))
}

fn has_work(c: &Config) -> bool {
    singles::has_grouped() || c.singles_enabled || c.top_enabled || c.lyrics_enabled || c.redisc_enabled || c.recent_enabled || c.unplayed_enabled || c.spotify.iter().any(|e| e.enabled || e.removed || !e.music_pid.is_empty())
}

/// Ejecuta la sincronización. `log` recibe el detalle línea a línea.
pub fn run(dry: bool, log: &mut dyn FnMut(String)) -> R<String> {
    if !dry {
        if let Err(e) = refresh_catalog(log) {
            log(format!("No se pudo leer tu lista de Spotify: {e}"));
        }
        covers::sync_all();
    }
    let cfg = config::load();
    if !has_work(&cfg) {
        return Ok("nada que actualizar".into());
    }
    let res = with_library(|lib| {
        let mut parts = vec![];
        // Al desactivar la agrupación (o Singles entero), cada canción recupera su álbum.
        if !(cfg.singles_enabled && cfg.singles_group) {
            if let Err(e) = singles::restore(dry, log) {
                log(format!("Singles (álbum): {e}"));
                parts.push("Singles: no se pudo desagrupar".into());
            }
        }
        if cfg.singles_enabled {
            // Sin carpeta de Singles no se para todo lo demás: se avisa y se sigue.
            if Path::new(&cfg.singles_dir).is_dir() {
                parts.push(singles_list(&cfg, lib, dry, log)?);
                if cfg.singles_group {
                    // Si Música no deja cambiar las etiquetas, lo demás sigue.
                    if let Err(e) = singles::group(&cfg, dry, log) {
                        log(format!("Singles (álbum): {e}"));
                        parts.push("Singles: no se pudo agrupar".into());
                    }
                }
            } else {
                let dir = cfg.singles_dir.replace(&*util::home().to_string_lossy(), "~");
                log(format!("Singles: no existe {dir} (créala o desactiva Singles)"));
                parts.push("Singles: falta la carpeta".into());
            }
        }
        if cfg.spotify.iter().any(|e| e.enabled || e.removed || !e.music_pid.is_empty()) {
            parts.push(spotify_lists(&cfg, lib, dry, log)?);
        }
        if cfg.top_enabled {
            // Un fallo de Spotify no debe impedir el resto.
            parts.push(top(&cfg, lib, dry, log).unwrap_or_else(|e| {
                log(format!("En bucle: {e}"));
                "En bucle: error".into()
            }));
        } else {
            drop_auto("top.json", dry, log)?;
        }
        match extra_lists(&cfg, lib, dry, log) {
            Ok(Some(x)) => parts.push(x),
            Ok(None) => {}
            Err(e) => {
                log(format!("Playlists automáticas: {e}"));
                parts.push("automáticas: error".into());
            }
        }
        if !dry {
            if let Err(e) = organize_folders(log) {
                log(format!("Carpetas de Música: {e}"));
            }
        }
        if cfg.lyrics_enabled && !dry {
            util::progress("Buscando letras…");
            let targets = managed_tracks(&cfg);
            parts.push(lyrics::run(Some(&targets), 60, log).unwrap_or_else(|e| {
                log(format!("Letras: {e}"));
                "Letras: error".into()
            }));
        }
        Ok(parts.join(" · "))
    });
    let summary = match &res {
        Ok(s) => s.clone(),
        Err(e) => format!("error: {e}"),
    };
    if !dry {
        covers::sync_all(); // las de playlists pegadas a mano llegan al leerlas
        let _ = config::update(|c| {
            c.last_sync = util::now();
            c.last_result = summary.clone();
        });
    }
    res
}

/// Abre Música (oculta) si hace falta, lee la biblioteca y ejecuta `f`; luego la deja como estaba.
pub fn with_library<T>(f: impl FnOnce(&[music::LibTrack]) -> R<T>) -> R<T> {
    let launched = !music::is_running();
    if launched {
        music::launch_hidden();
    }
    let res = (|| {
        // Música puede tardar unos segundos en responder si acaba de abrirse.
        let mut lib = Err(String::new());
        for _ in 0..10 {
            lib = music::library();
            if lib.is_ok() {
                break;
            }
            thread::sleep(Duration::from_secs(2));
        }
        f(&lib?)
    })();
    if launched {
        music::quit();
    }
    res
}

/// Canciones de las playlists que gestiona ipodkit (las que acaban en el iPod).
pub fn managed_tracks(cfg: &Config) -> HashSet<String> {
    let mut s: HashSet<String> = cfg.spotify.iter().filter(|e| e.enabled).flat_map(|e| e.last_ids.iter().cloned()).collect();
    if cfg.singles_enabled {
        if let Ok(pl) = music::playlist_tracks_by_name(&cfg.singles_playlist, false, "") {
            s.extend(pl.into_iter().map(|x| x.0));
        }
    }
    for (file, on) in [
        ("top.json", cfg.top_enabled),
        (AUTO[0].0, cfg.redisc_enabled),
        (AUTO[1].0, cfg.recent_enabled),
        (AUTO[2].0, cfg.unplayed_enabled),
    ] {
        if on {
            s.extend(auto_ids(file));
        }
    }
    s
}

fn auto_ids(file: &str) -> Vec<String> {
    util::read_json(file)
        .and_then(|v| v["ids"].as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|x| x.as_str().map(String::from))
        .collect()
}

/// Cuántas canciones tiene ahora una playlist automática (para la ventana).
pub fn auto_count(file: &str) -> usize {
    auto_ids(file).len()
}

/// Coloca cada playlist en su carpeta de Música: las de Spotify en «Spotify» y las que
/// genera iPodKit en «iPodKit». Así también se ordenan las que ya existían antes.
fn organize_folders(log: &mut dyn FnMut(String)) -> R<()> {
    let cfg = config::load(); // releída: spotify_lists acaba de guardar los pid nuevos
    let spotify: Vec<String> = cfg
        .spotify
        .iter()
        .filter(|e| e.enabled && !e.music_pid.is_empty())
        .map(|e| e.music_pid.clone())
        .collect();
    let ours: Vec<String> = std::iter::once("top.json")
        .chain(AUTO.iter().map(|a| a.0))
        .filter_map(|f| util::read_json(f)?["pid"].as_str().map(String::from))
        .filter(|p| !p.is_empty())
        .collect();
    let n = music::move_to_folder(&spotify, FOLDER_SPOTIFY)? + music::move_to_folder(&ours, FOLDER_IPODKIT)?;
    if n > 0 {
        log(format!(
            "  → {} a sus carpetas de Música («{FOLDER_IPODKIT}» y «{FOLDER_SPOTIFY}»)",
            util::plural(n, "playlist movida", "playlists movidas")
        ));
    }
    Ok(())
}

/// Rellena la playlist automática cuyo estado está en `file` (la crea si no existe).
/// Devuelve si cambió algo.
fn fill_auto(file: &str, name: &str, ids: &[String], dry: bool, log: &mut dyn FnMut(String)) -> R<bool> {
    let state = util::read_json(file).unwrap_or(json!({}));
    let old_pid = state["pid"].as_str().unwrap_or("").to_string();
    let exists = !old_pid.is_empty() && music::playlists()?.iter().any(|(p, _)| *p == old_pid);
    if dry || ids.is_empty() || (exists && ids == auto_ids(file).as_slice() && state["name"].as_str() == Some(name)) {
        return Ok(false);
    }
    let pid = music::fill_playlist(if exists { &old_pid } else { "" }, name, ids, FOLDER_IPODKIT)?;
    util::write_json(file, &json!({"pid": pid, "ids": ids, "name": name}))?;
    log(format!("  → «{name}» actualizada en Música ({})", util::plural(ids.len(), "canción", "canciones")));
    Ok(true)
}

/// Si se desactiva una playlist automática, se borra de Música (las canciones se quedan).
fn drop_auto(file: &str, dry: bool, log: &mut dyn FnMut(String)) -> R<()> {
    let Some(state) = util::read_json(file) else { return Ok(()) };
    if let Some(pid) = state["pid"].as_str().filter(|p| !p.is_empty()) {
        log(format!("Quitando «{}» de Música (las canciones se quedan)", state["name"].as_str().unwrap_or("")));
        if !dry {
            music::delete_playlist(pid)?;
        }
    }
    if !dry {
        let _ = fs::remove_file(util::data_dir().join(file));
    }
    Ok(())
}

// ---------- Redescubre, Recién añadidas, Sin escuchar ----------
/// (fichero de estado, nombre en Música, tamaño)
/// Carpetas de Música donde van las playlists, para no mezclar las de Spotify con las
/// que genera iPodKit.
pub const FOLDER_IPODKIT: &str = "iPodKit";
pub const FOLDER_SPOTIFY: &str = "Spotify";

pub const AUTO: [(&str, &str, usize); 3] = [
    ("auto_redisc.json", "Redescubre", 30),
    ("auto_recent.json", "Recién añadidas", 50),
    ("auto_unplayed.json", "Sin escuchar", 50),
];

fn extra_lists(cfg: &Config, lib: &[music::LibTrack], dry: bool, log: &mut dyn FnMut(String)) -> R<Option<String>> {
    let now = util::now();
    // Lo escuchado en el iPod hace poco aún no consta en Música hasta sincronizar con Finder.
    let recent_plays: Vec<spotify::SpTrack> = scrobble::plays_since(now - 90 * 86_400)
        .into_iter()
        .map(|p| spotify::SpTrack { title: p.track, artists: vec![p.artist], dur_ms: p.dur * 1000 })
        .collect();
    let heard: HashSet<String> = matcher::match_each(lib, &recent_plays).into_iter().flatten().collect();
    let in_top: HashSet<String> = auto_ids("top.json").into_iter().collect();
    let mut changed = Vec::new();
    for (i, (file, name, size)) in AUTO.iter().enumerate() {
        let on = [cfg.redisc_enabled, cfg.recent_enabled, cfg.unplayed_enabled][i];
        if !on {
            drop_auto(file, dry, log)?;
            continue;
        }
        let mut pick: Vec<&music::LibTrack> = match i {
            // Lo que ponías bastante y llevas tiempo sin poner (al menos un mes; las de hace
            // más tiempo van antes a igualdad de escuchas).
            0 => {
                let mut v: Vec<_> = lib
                    .iter()
                    .filter(|t| t.played >= 2 && t.played_at > 0 && t.played_at < now - 30 * 86_400)
                    .filter(|t| !heard.contains(&t.pid) && !in_top.contains(&t.pid))
                    .collect();
                v.sort_by(|a, b| b.played.cmp(&a.played).then(a.played_at.cmp(&b.played_at)));
                v
            }
            // Lo último que ha entrado en la biblioteca (Singles incluidos).
            1 => {
                let mut v: Vec<_> = lib.iter().filter(|t| t.added > 0).collect();
                v.sort_by(|a, b| b.added.cmp(&a.added));
                v
            }
            // Lo que nunca has puesto (ni en el Mac ni, que sepamos, en el iPod); lo más nuevo primero.
            _ => {
                let mut v: Vec<_> = lib.iter().filter(|t| t.played == 0 && !heard.contains(&t.pid)).collect();
                v.sort_by(|a, b| b.added.cmp(&a.added));
                v
            }
        };
        pick.truncate(*size);
        let ids: Vec<String> = pick.iter().map(|t| t.pid.clone()).collect();
        log(format!("«{name}»: {}", util::plural(ids.len(), "canción", "canciones")));
        if fill_auto(file, name, &ids, dry, log)? {
            changed.push(*name);
        }
    }
    Ok(Some(if changed.is_empty() { "automáticas al día".into() } else { format!("actualizadas: {}", changed.join(", ")) }))
}

// ---------- En bucle ----------
/// Lo que más escuchas últimamente, cruzando Spotify (más escuchadas en ~4 semanas y últimas
/// 50 escuchas) con lo que has escuchado en el iPod, y quedándose con lo que tienes en Música.
pub fn top(cfg: &Config, lib: &[music::LibTrack], dry: bool, log: &mut dyn FnMut(String)) -> R<String> {
    let mut score: HashMap<String, f64> = HashMap::new();
    let mut add = |tracks: &[spotify::SpTrack], pts: &dyn Fn(usize) -> f64| {
        for (i, m) in matcher::match_each(lib, tracks).into_iter().enumerate() {
            if let Some(id) = m {
                *score.entry(id).or_default() += pts(i);
            }
        }
    };
    let mut sources = Vec::new();
    match spotify::listening() {
        Ok((top, recent)) => {
            let n = top.len();
            add(&top, &|i| 2.0 * (n - i) as f64); // el nº 1 vale 100
            add(&recent, &|_| 6.0);
            sources.push(format!("Spotify: {} más escuchadas, {} recientes", top.len(), recent.len()));
        }
        Err(e) => log(format!("«{}»: sin datos de Spotify ({e})", cfg.top_playlist)),
    }
    let ipod: Vec<spotify::SpTrack> = scrobble::plays_since(util::now() - cfg.top_days as i64 * 86_400)
        .into_iter()
        .map(|p| spotify::SpTrack { title: p.track, artists: vec![p.artist], dur_ms: p.dur * 1000 })
        .collect();
    add(&ipod, &|_| 6.0);
    sources.push(format!("iPod: {} escuchas", ipod.len()));
    let mut ranked: Vec<(String, f64)> = score.into_iter().collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let found: Vec<String> = ranked.into_iter().take(cfg.top_size).map(|x| x.0).collect();
    log(format!("«{}»: {} canciones ({})", cfg.top_playlist, found.len(), sources.join(" · ")));

    let changed = fill_auto("top.json", &cfg.top_playlist, &found, dry, log)?;
    if !changed {
        return Ok(format!("En bucle al día ({})", found.len()));
    }
    Ok(format!("En bucle: {}", found.len()))
}

// ---------- Singles ----------
fn singles_list(cfg: &Config, lib: &[music::LibTrack], dry: bool, log: &mut dyn FnMut(String)) -> R<String> {
    let dir = Path::new(&cfg.singles_dir);
    let dir_ino = inode(dir).ok_or_else(|| format!("no encuentro la carpeta {}", dir.display()))?;
    let now = SystemTime::now();
    let mut files = Vec::new();
    for e in fs::read_dir(dir).map_err(err)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        // Ignora ocultos y ficheros a medio copiar por herramientas de sincronización.
        if name.starts_with('.') || name.contains(".syncthing.") || name.contains("~syncthing~") {
            continue;
        }
        let p = e.path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() || !AUDIO.contains(&ext.as_str()) {
            continue;
        }
        let fresh = m.modified().ok().and_then(|t| now.duration_since(t).ok()).is_some_and(|d| d.as_secs() < 60);
        if fresh {
            continue;
        }
        files.push((p.to_string_lossy().into_owned(), (m.dev(), m.ino())));
    }

    let lib_by_ino: HashMap<(u64, u64), &music::LibTrack> = lib
        .iter()
        .filter_map(|t| Some((inode(Path::new(t.location.as_ref()?))?, t)))
        .collect();
    let pl = music::playlist_tracks_by_name(&cfg.singles_playlist, !dry, FOLDER_IPODKIT)?;
    let pl_pids: HashSet<&str> = pl.iter().map(|x| x.0.as_str()).collect();

    // Recordamos qué pistas de la playlist venían de la carpeta, porque Música deja de
    // dar su ubicación cuando se borra el fichero.
    let mut known: Value = util::read_json("singles_known.json").unwrap_or(json!({}));
    for (pid, loc) in &pl {
        if let Some(loc) = loc {
            let lp = Path::new(loc);
            if lp.parent().and_then(inode) == Some(dir_ino) {
                known[pid.as_str()] = json!(loc);
            }
        }
    }

    let (mut add, mut dup) = (Vec::new(), Vec::new());
    for (path, ino) in &files {
        match lib_by_ino.get(ino) {
            None => {
                log(format!("  Singles + {}", Path::new(path).file_name().unwrap_or_default().to_string_lossy()));
                add.push(path.clone());
            }
            Some(t) if !pl_pids.contains(t.pid.as_str()) => {
                log(format!("  Singles + {} — {}", t.artist, t.title));
                dup.push(t.pid.clone());
            }
            _ => {}
        }
    }
    let mut remove = Vec::new();
    for (pid, _) in &pl {
        if let Some(path) = known[pid.as_str()].as_str() {
            if !Path::new(path).exists() {
                log(format!("  Singles − {}", Path::new(path).file_name().unwrap_or_default().to_string_lossy()));
                remove.push(pid.clone());
            }
        }
    }

    if !dry {
        if !(add.is_empty() && dup.is_empty() && remove.is_empty()) {
            music::apply_playlist_changes(&cfg.singles_playlist, &add, &dup, &remove)?;
        }
        if let Some(o) = known.as_object_mut() {
            for pid in &remove {
                o.remove(pid);
            }
        }
        util::write_json("singles_known.json", &known)?;
    }
    let n = add.len() + dup.len();
    Ok(match (n, remove.len()) {
        (0, 0) => format!("Singles al día ({})", files.len()),
        (a, 0) => format!("Singles +{a}"),
        (0, r) => format!("Singles −{r}"),
        (a, r) => format!("Singles +{a} −{r}"),
    })
}

// ---------- Spotify ----------
/// Con la cuenta conectada, trae todas tus playlists a la lista (nuevas sin marcar).
fn refresh_catalog(log: &mut dyn FnMut(String)) -> R<()> {
    if !spotify::logged_in() {
        return Ok(());
    }
    let mine = spotify::my_playlists()?;
    let ids: HashSet<&str> = mine.iter().map(|p| p.0.as_str()).collect();
    config::update(|c| {
        for (id, name, total, image) in &mine {
            match c.spotify.iter_mut().find(|e| &e.id == id) {
                Some(e) => {
                    e.from_account = true;
                    if !image.is_empty() {
                        e.image = image.clone();
                    }
                    if !name.is_empty() {
                        e.name = name.clone();
                    }
                    if !e.enabled {
                        e.total = *total as usize;
                    }
                }
                None => c.spotify.push(config::SpEntry {
                    id: id.clone(),
                    name: name.clone(),
                    total: *total as usize,
                    image: image.clone(),
                    enabled: false,
                    from_account: true,
                    ..Default::default()
                }),
            }
        }
        // Las que ya no están en tu cuenta salen de la lista si no tienen nada en Música.
        c.spotify.retain(|e| !e.from_account || ids.contains(e.id.as_str()) || e.enabled || !e.music_pid.is_empty());
    })?;
    log(format!("Spotify: {} playlists en tu cuenta", mine.len()));
    Ok(())
}

fn fetch(id: &str) -> R<spotify::SpList> {
    if spotify::logged_in() {
        spotify::api_list(id).or_else(|_| spotify::embed(id))
    } else {
        spotify::embed(id)
    }
}

fn spotify_lists(cfg: &Config, lib: &[music::LibTrack], dry: bool, log: &mut dyn FnMut(String)) -> R<String> {
    let user_pls = music::playlists()?;
    let ours: HashSet<&str> = cfg.spotify.iter().map(|e| e.music_pid.as_str()).filter(|p| !p.is_empty()).collect();
    let (mut updated, mut ok, mut failed) = (0, 0, 0);

    for e in &cfg.spotify {
        if e.removed || !e.enabled {
            if !e.music_pid.is_empty() {
                log(format!("Quitando «{}» de Música (las canciones se quedan)", e.name));
                if !dry {
                    music::delete_playlist(&e.music_pid)?;
                }
            }
            if !dry {
                config::update(|c| {
                    if e.removed {
                        c.spotify.retain(|x| x.id != e.id);
                    } else if let Some(x) = c.spotify.iter_mut().find(|x| x.id == e.id) {
                        x.music_pid.clear();
                        x.last_ids.clear();
                    }
                })?;
            }
            continue;
        }

        let list = match fetch(&e.id) {
            Ok(l) => l,
            Err(er) => {
                failed += 1;
                log(format!("«{}»: no se pudo leer de Spotify: {er}", if e.name.is_empty() { &e.id } else { &e.name }));
                if !dry {
                    config::update(|c| {
                        if let Some(x) = c.spotify.iter_mut().find(|x| x.id == e.id) {
                            x.error = "no se pudo leer (¿es pública?)".into();
                        }
                    })?;
                }
                continue;
            }
        };
        let (found, missing) = matcher::match_all(lib, &list.tracks);
        log(format!("«{}»: {}/{} en tu biblioteca", list.name, found.len(), list.tracks.len()));
        for m in &missing {
            log(format!("   falta: {m}"));
        }

        // No pisar nunca una playlist del usuario que no haya creado ipodkit.
        let clash = user_pls.iter().any(|(p, n)| *n == list.name && !ours.contains(p.as_str()));
        let name = if clash { format!("{} (Spotify)", list.name) } else { list.name.clone() };
        let current = user_pls.iter().find(|(p, _)| !e.music_pid.is_empty() && *p == e.music_pid);
        let needs = match current {
            None => !found.is_empty(),
            Some((_, n)) => found != e.last_ids || *n != name,
        };
        let mut pid = current.map(|c| c.0.clone()).unwrap_or_default();
        if needs && !dry {
            pid = music::fill_playlist(&pid, &name, &found, FOLDER_SPOTIFY)?;
            updated += 1;
            log(format!("  → «{name}» actualizada en Música"));
        }
        ok += 1;
        if !dry {
            config::update(|c| {
                if let Some(x) = c.spotify.iter_mut().find(|x| x.id == e.id) {
                    x.name = list.name.clone();
                    x.music_pid = pid.clone();
                    x.last_ids = found.clone();
                    x.total = list.tracks.len();
                    x.matched = found.len();
                    x.truncated = list.via_embed && list.tracks.len() >= 100;
                    x.error.clear();
                    if !list.image.is_empty() {
                        x.image = list.image.clone();
                    }
                }
            })?;
        }
    }
    let mut s = format!("Spotify: {ok} playlists, {updated} actualizadas");
    if failed > 0 {
        s += &format!(", {failed} con error");
    }
    Ok(s)
}
