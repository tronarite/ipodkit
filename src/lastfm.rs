use crate::scrobble::Scr;
use crate::util::{self, R};
use md5::{Digest, Md5};
use serde_json::Value;
use std::{thread, time::Duration};

const API: &str = "https://ws.audioscrobbler.com/2.0/";

const NO_KEYS: &str = "faltan tu API key y tu secreto de Last.fm: créalos en \
                       https://www.last.fm/api/account/create y ejecuta «ipodkit lastfm-setup <API_KEY> <SECRET>»";

fn keys() -> R<(String, String)> {
    let k = util::kc_get("lastfm_api_key").ok_or(NO_KEYS)?;
    let s = util::kc_get("lastfm_secret").ok_or(NO_KEYS)?;
    Ok((k, s))
}

pub fn has_keys() -> bool {
    util::kc_get("lastfm_api_key").is_some() && util::kc_get("lastfm_secret").is_some()
}

/// Guarda en el Llavero la API key y el secreto de tu cuenta de API de Last.fm.
pub fn setup(key: &str, secret: &str) -> R<()> {
    let ok = |s: &str| s.len() == 32 && s.chars().all(|c| c.is_ascii_hexdigit());
    if !ok(key) || !ok(secret) {
        return Err("la API key y el secreto de Last.fm son 32 caracteres hexadecimales cada uno".into());
    }
    util::kc_set("lastfm_api_key", key)?;
    util::kc_set("lastfm_secret", secret)?;
    println!("Claves de Last.fm guardadas en el Llavero. Ahora: ipodkit lastfm-login");
    Ok(())
}

fn call(mut p: Vec<(String, String)>) -> R<Value> {
    let (key, secret) = keys()?;
    p.push(("api_key".into(), key));
    p.sort();
    let mut s = String::new();
    for (k, v) in &p {
        s.push_str(k);
        s.push_str(v);
    }
    s.push_str(&secret);
    p.push(("api_sig".into(), format!("{:x}", Md5::digest(s.as_bytes()))));
    p.push(("format".into(), "json".into()));
    let form: Vec<(&str, &str)> = p.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let txt = util::body_any(util::agent().post(API).send_form(&form))?;
    let v: Value = serde_json::from_str(&txt).map_err(|_| format!("respuesta rara de Last.fm: {txt}"))?;
    if let Some(code) = v["error"].as_i64() {
        return Err(format!("Last.fm error {code}: {}", v["message"].as_str().unwrap_or("")));
    }
    Ok(v)
}

fn kv(k: &str, v: &str) -> (String, String) {
    (k.to_string(), v.to_string())
}

pub fn login() -> R<()> {
    let v = call(vec![kv("method", "auth.getToken")])?;
    let token = v["token"].as_str().ok_or("Last.fm no devolvió token")?.to_string();
    let (key, _) = keys()?;
    util::open(&format!("https://www.last.fm/api/auth/?api_key={key}&token={token}"));
    println!("Se ha abierto Last.fm en el navegador: pulsa «Permitir acceso». Esperando…");
    for _ in 0..100 {
        thread::sleep(Duration::from_secs(3));
        match call(vec![kv("method", "auth.getSession"), kv("token", &token)]) {
            Ok(v) => {
                let sk = v["session"]["key"].as_str().ok_or("sesión sin clave")?;
                util::kc_set("lastfm_session", sk)?;
                let name = v["session"]["name"].as_str().unwrap_or("?").to_string();
                let _ = crate::config::update(|c| c.lastfm_user = name.clone());
                println!("Sesión iniciada como «{name}».");
                return Ok(());
            }
            Err(e) if e.contains("error 14") || e.contains("error 17") => continue,
            Err(e) => return Err(e),
        }
    }
    Err("se agotó el tiempo esperando la autorización".into())
}

/// Envía hasta 50 scrobbles. Devuelve, por cada uno, `None` si se aceptó
/// o `Some(motivo)` si Last.fm lo ignoró.
pub fn scrobble(sk: &str, items: &[Scr]) -> R<Vec<Option<String>>> {
    let mut p = vec![kv("method", "track.scrobble"), kv("sk", sk)];
    for (i, s) in items.iter().enumerate() {
        p.push((format!("artist[{i}]"), s.artist.clone()));
        p.push((format!("track[{i}]"), s.track.clone()));
        p.push((format!("timestamp[{i}]"), s.ts.to_string()));
        if !s.album.is_empty() {
            p.push((format!("album[{i}]"), s.album.clone()));
        }
        if s.dur > 0 {
            p.push((format!("duration[{i}]"), s.dur.to_string()));
        }
    }
    let v = call(p)?;
    // Con un solo scrobble Last.fm devuelve un objeto en vez de una lista.
    let list: Vec<&Value> = match &v["scrobbles"]["scrobble"] {
        Value::Array(a) => a.iter().collect(),
        o @ Value::Object(_) => vec![o],
        _ => vec![],
    };
    Ok((0..items.len())
        .map(|i| {
            let m = list.get(i).map(|s| &s["ignoredMessage"])?;
            let code = m["code"].as_str().map(String::from).or_else(|| m["code"].as_u64().map(|c| c.to_string()))?;
            (code != "0").then(|| ignored_reason(&code, m["#text"].as_str().unwrap_or("")))
        })
        .collect())
}

fn ignored_reason(code: &str, text: &str) -> String {
    match code {
        "1" => "artista ignorado por Last.fm".into(),
        "2" => "canción ignorada por Last.fm".into(),
        "3" => "fecha demasiado antigua".into(),
        "4" => "fecha en el futuro".into(),
        "5" => "límite diario de Last.fm".into(),
        _ if !text.is_empty() => text.to_string(),
        _ => format!("ignorada por Last.fm (código {code})"),
    }
}


/// Marca (o desmarca) una canción como «Me encanta».
pub fn love(sk: &str, artist: &str, track: &str, on: bool) -> R<()> {
    call(vec![
        kv("method", if on { "track.love" } else { "track.unlove" }),
        kv("sk", sk),
        kv("artist", artist),
        kv("track", track),
    ])
    .map(|_| ())
}
