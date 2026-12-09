use crate::{ipod, lastfm, util};
use crate::util::R;
use serde_json::{json, Value};
use std::path::Path;

const MAX_AGE: i64 = 14 * 86_400; // Last.fm rechaza scrobbles de más de 14 días

#[derive(Clone)]
pub struct Scr {
    pub artist: String,
    pub track: String,
    pub album: String,
    pub ts: i64,
    pub dur: u64,
}

fn to_json(s: &Scr) -> Value {
    json!({"artist": s.artist, "track": s.track, "album": s.album, "ts": s.ts, "dur": s.dur})
}

fn from_json(v: &Value) -> Option<Scr> {
    Some(Scr {
        artist: v["artist"].as_str()?.into(),
        track: v["track"].as_str()?.into(),
        album: v["album"].as_str().unwrap_or("").into(),
        ts: v["ts"].as_i64()?,
        dur: v["dur"].as_u64().unwrap_or(0),
    })
}

pub fn load_queue() -> Vec<Scr> {
    util::read_json("pending.json")
        .and_then(|v| v.as_array().map(|a| a.iter().filter_map(from_json).collect()))
        .unwrap_or_default()
}

fn save_queue(q: &[Scr]) -> R<()> {
    util::write_json("pending.json", &Value::Array(q.iter().map(to_json).collect()))
}

#[derive(Default)]
pub struct Report {
    pub new: usize,
    pub sent: usize,
    pub ignored: usize,
    pub pending: usize,
    pub too_old: usize,
    /// Escuchas de canciones de menos de 30 s (Last.fm no las admite).
    pub too_short: usize,
    /// Escuchas rescatadas por la hora de última escucha tras una sincronización de Finder.
    pub recovered: usize,
    pub note: Option<String>,
}

/// Lee el iPod, calcula las escuchas nuevas, las encola y las envía.
/// El «ledger» recuerda qué escuchas ya se enviaron, porque «Play Counts»
/// no se vacía hasta que sincronizas con Finder.
pub fn run(vol: &Path, dry: bool) -> R<Report> {
    let snap = ipod::snapshot(vol)?;
    let plays = ipod::plays(&snap)?;
    let mut led = util::read_json("ledger.json").unwrap_or(json!({}));
    // Cuándo se leyó el iPod la vez anterior (sobrevive a las sincronizaciones).
    let last_read = led["last_read"].as_i64().unwrap_or(0);
    let had_gen = led["generation"].is_string();
    // Base de datos distinta = Finder sincronizó desde la última lectura. Finder vuelca los
    // contadores en Música y los pone a cero, pero conserva la hora de la última escucha
    // (que el iPod solo cambia al terminar una canción, nunca al saltarla).
    let synced = had_gen && led["generation"].as_str() != Some(snap.generation.as_str());
    if led["generation"].as_str() != Some(snap.generation.as_str()) {
        led = json!({"generation": snap.generation, "tracks": {}});
    }
    // Hora de la última escucha vista por canción; sobrevive a los cambios de base de datos
    // y evita reenviar algo si el ledger se reinicia.
    let mut sent = util::read_json("sent.json").unwrap_or(json!({}));
    let now = util::now();
    let mut rep = Report::default();
    let mut new = Vec::new();
    let mut skipped: Vec<(Scr, &str, String)> = Vec::new();

    for p in &plays {
        let key = p.dbid.to_string();
        let last_sent = sent[key.as_str()].as_i64().unwrap_or(0);
        let prev = led["tracks"].get(&key).cloned();
        let mut n = match prev {
            None => p.count,
            Some(v) => {
                let (pc, plp) = (v[0].as_u64().unwrap_or(0) as u32, v[1].as_i64().unwrap_or(0));
                if p.last_played == plp { 0 } else if p.count > pc { p.count - pc } else { p.count }
            }
        };
        // Finder se adelantó y se llevó el contador: si la última escucha es posterior a la
        // lectura anterior, hubo al menos una (solo se puede recuperar la última).
        let mut recovered = false;
        if n == 0 && synced && last_read > 0 && p.last_played > last_read && p.last_played > last_sent {
            n = 1;
            recovered = true;
        }
        led["tracks"][key.as_str()] = json!([p.count, p.last_played]);
        if !dry {
            sent[key.as_str()] = json!(p.last_played.max(last_sent));
        }
        let dur = (p.dur_ms / 1000) as i64;
        if n == 0 {
            continue;
        }
        let item = |ts: i64| Scr {
            artist: p.artist.clone(),
            track: p.title.clone(),
            album: p.album.clone(),
            ts: ts.min(now),
            dur: dur as u64,
        };
        if dur < 30 {
            rep.too_short += n as usize;
            skipped.push((item(p.last_played), "corta", format!("dura {dur} s; Last.fm solo admite más de 30 s")));
            continue;
        }
        if recovered {
            rep.recovered += 1;
        }
        // Solo se conoce la hora de la última escucha: las anteriores se colocan hacia atrás.
        for k in 0..n.min(20) as i64 {
            let ts = p.last_played - k * dur;
            if ts <= last_sent {
                break;
            }
            if ts < now - MAX_AGE || ts > now + 600 {
                rep.too_old += 1;
                let why = if ts > now { "fecha en el futuro (¿reloj del iPod mal?)" } else { "de hace más de 14 días" };
                skipped.push((item(ts), "antigua", why.into()));
                continue;
            }
            new.push(item(ts));
        }
    }
    new.sort_by_key(|s| s.ts);
    rep.new = new.len();

    if dry {
        for s in &new {
            println!("  {}  {} — {}", util::fmt_local(s.ts), s.artist, s.track);
        }
        for (s, _, why) in &skipped {
            println!("  (no) {}  {} — {}: {why}", util::fmt_local(s.ts), s.artist, s.track);
        }
        rep.pending = load_queue().len();
        return Ok(rep);
    }

    let mut q = load_queue();
    q.extend(new);
    save_queue(&q)?; // primero la cola, luego el ledger: nunca se pierde una escucha
    led["last_read"] = json!(now);
    util::write_json("ledger.json", &led)?;
    add_history(skipped);
    util::write_json("sent.json", &sent)?;
    flush_into(&mut q, &mut rep);
    save_queue(&q)?;
    rep.pending = q.len();
    Ok(rep)
}

pub fn flush() -> R<Report> {
    let mut q = load_queue();
    let mut rep = Report::default();
    flush_into(&mut q, &mut rep);
    save_queue(&q)?;
    rep.pending = q.len();
    Ok(rep)
}

fn flush_into(q: &mut Vec<Scr>, rep: &mut Report) {
    let cutoff = util::now() - MAX_AGE + 300;
    let before = q.len();
    q.retain(|s| s.ts >= cutoff);
    rep.too_old += before - q.len();
    if q.is_empty() {
        return;
    }
    let Some(sk) = util::kc_get("lastfm_session") else {
        rep.note = Some("falta conectar Last.fm: ejecuta «ipodkit lastfm-login»".into());
        return;
    };
    while !q.is_empty() {
        let n = q.len().min(50);
        util::progress(&format!("Enviando {} a Last.fm…", util::plural(q.len(), "escucha", "escuchas")));
        match lastfm::scrobble(&sk, &q[..n]) {
            Ok(res) => {
                let mut hist = Vec::new();
                for (s, r) in q.drain(..n).zip(res) {
                    match r {
                        None => {
                            rep.sent += 1;
                            log_play(&s);
                            hist.push((s, "enviada", String::new()));
                        }
                        Some(why) => {
                            rep.ignored += 1;
                            hist.push((s, "ignorada", why));
                        }
                    }
                }
                add_history(hist);
            }
            Err(e) => {
                rep.note = Some(friendly(&e));
                return;
            }
        }
    }
}

/// Errores de red o de Last.fm en palabras normales (las escuchas quedan en cola).
fn friendly(e: &str) -> String {
    let l = e.to_lowercase();
    if l.contains("dns") || l.contains("connect") || l.contains("timed out") || l.contains("network") {
        "sin conexión con Last.fm; se reintentará al volver a conectar el iPod o al pulsar «Actualizar ahora»".into()
    } else if l.contains("error 9") {
        "la sesión de Last.fm ha caducado: vuelve a conectar Last.fm".into()
    } else if l.contains("error 29") {
        "Last.fm pide ir más despacio; se reintentará luego".into()
    } else if l.contains("error 11") || l.contains("error 16") {
        "Last.fm no está disponible ahora; se reintentará luego".into()
    } else {
        format!("no se pudo enviar ({e}); se reintentará")
    }
}

// ---------- Historial para la ventana ----------
pub struct Hist {
    pub artist: String,
    pub track: String,
    pub ts: i64,
    /// "enviada", "ignorada", "corta" o "antigua".
    pub status: String,
    pub why: String,
}

const HIST_MAX: usize = 40;

fn add_history(items: Vec<(Scr, &str, String)>) {
    if items.is_empty() {
        return;
    }
    let mut v: Vec<Value> = util::read_json("recent.json").and_then(|v| v.as_array().cloned()).unwrap_or_default();
    for (s, st, why) in items {
        v.push(json!({"artist": s.artist, "track": s.track, "ts": s.ts, "status": st, "why": why}));
    }
    v.sort_by_key(|x| std::cmp::Reverse(x["ts"].as_i64().unwrap_or(0)));
    v.truncate(HIST_MAX);
    let _ = util::write_json("recent.json", &Value::Array(v));
}

/// Historial reciente, lo más nuevo primero.
pub fn history() -> Vec<Hist> {
    util::read_json("recent.json")
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .map(|x| Hist {
            artist: x["artist"].as_str().unwrap_or("").into(),
            track: x["track"].as_str().unwrap_or("").into(),
            ts: x["ts"].as_i64().unwrap_or(0),
            status: x["status"].as_str().unwrap_or("").into(),
            why: x["why"].as_str().unwrap_or("").into(),
        })
        .collect()
}

// ---------- Registro de escuchas del iPod (para «En bucle») ----------
const PLAYS_KEEP: i64 = 90 * 86_400;

fn log_play(s: &Scr) {
    let mut v = plays_raw();
    v.push(to_json(s));
    let cut = util::now() - PLAYS_KEEP;
    v.retain(|x| x["ts"].as_i64().unwrap_or(0) >= cut);
    let _ = util::write_json("plays.json", &Value::Array(v));
}

fn plays_raw() -> Vec<Value> {
    if let Some(v) = util::read_json("plays.json").and_then(|v| v.as_array().cloned()) {
        return v;
    }
    // Primera vez: partir de lo que ya se envió y sigue en el historial de la ventana.
    util::read_json("recent.json")
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter(|x| x["status"] == "enviada")
        .map(|x| json!({"artist": x["artist"], "track": x["track"], "album": "", "ts": x["ts"], "dur": 0}))
        .collect()
}

/// Escuchas del iPod enviadas a Last.fm desde `since`.
pub fn plays_since(since: i64) -> Vec<Scr> {
    plays_raw().iter().filter_map(from_json).filter(|s| s.ts >= since).collect()
}

// ---------- Aviso de los 14 días ----------
/// Días desde la última lectura del iPod (None si nunca se ha leído).
pub fn days_since_read() -> Option<i64> {
    let lr = util::read_json("ledger.json")?["last_read"].as_i64()?;
    (lr > 0).then(|| (util::now() - lr) / 86_400)
}

/// Aviso si llevas 10 días o más sin conectar el iPod (Last.fm no admite escuchas de más de 14).
pub fn stale_warning() -> Option<String> {
    let d = days_since_read()?;
    if d < 10 {
        return None;
    }
    Some(if d < 14 {
        format!(
            "Llevas {d} días sin conectar el iPod. Conéctalo en los próximos {}: Last.fm no admite escuchas de hace más de 14 días.",
            util::plural((14 - d) as usize, "día", "días")
        )
    } else {
        format!("Llevas {d} días sin conectar el iPod: lo que escuchaste hace más de 14 días ya no llegará a Last.fm. Conéctalo cuanto antes para salvar el resto.")
    })
}

/// Notifica el aviso como mucho una vez al día.
pub fn notify_if_stale() {
    let Some(msg) = stale_warning() else { return };
    let last = util::read_json("stale_warned.json").and_then(|v| v["ts"].as_i64()).unwrap_or(0);
    if util::now() - last < 20 * 3600 {
        return;
    }
    util::notify(&msg);
    let _ = util::write_json("stale_warned.json", &json!({"ts": util::now()}));
}
