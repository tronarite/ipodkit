//! Lectura de playlists de Spotify.
//! - Sin cuenta de desarrollador: página pública de inserción (solo playlists públicas).
//! - Con Web API (opcional, requiere Premium desde 2026): también privadas y «--all».

use crate::util::{self, err, R};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::TcpListener,
};

pub struct SpTrack {
    pub title: String,
    pub artists: Vec<String>,
    pub dur_ms: u64,
}

pub struct SpList {
    pub name: String,
    pub tracks: Vec<SpTrack>,
    pub via_embed: bool,
    pub image: String,
}

/// De una lista de imágenes [{url,width}] elige la más pequeña que siga siendo nítida.
fn pick_image(imgs: &Value) -> String {
    let mut v: Vec<(u64, &str)> = imgs
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| Some((i["width"].as_u64().unwrap_or(0), i["url"].as_str()?)))
        .collect();
    v.sort();
    v.iter()
        .find(|(w, _)| *w >= 120)
        .or(v.last())
        .map(|(_, u)| u.to_string())
        .unwrap_or_default()
}

pub fn parse_id(s: &str) -> Option<String> {
    let s = s.trim();
    if let Some(r) = s.strip_prefix("spotify:playlist:") {
        return Some(r.into());
    }
    if let Some(i) = s.find("/playlist/") {
        let id: String = s[i + 10..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if !id.is_empty() {
            return Some(id);
        }
    }
    (s.len() == 22 && s.chars().all(|c| c.is_ascii_alphanumeric())).then(|| s.to_string())
}

// ---------- Vía pública (embed) ----------
pub fn embed(id: &str) -> R<SpList> {
    let html = util::body(
        util::agent()
            .get(&format!("https://open.spotify.com/embed/playlist/{id}"))
            .call(),
    )?;
    let tag = r#"<script id="__NEXT_DATA__" type="application/json">"#;
    let i = html.find(tag).ok_or("Spotify no devolvió la playlist (¿es privada?)")? + tag.len();
    let j = html[i..].find("</script>").ok_or("respuesta de Spotify inesperada")? + i;
    let v: Value = serde_json::from_str(&html[i..j]).map_err(err)?;
    let e = &v["props"]["pageProps"]["state"]["data"]["entity"];
    let name = e["name"].as_str().or(e["title"].as_str()).unwrap_or(id).to_string();
    let tracks = e["trackList"]
        .as_array()
        .ok_or("la playlist no es pública o no tiene canciones")?
        .iter()
        .map(|t| SpTrack {
            title: t["title"].as_str().unwrap_or("").into(),
            artists: t["subtitle"].as_str().unwrap_or("").split(", ").map(String::from).collect(),
            dur_ms: t["duration"].as_u64().unwrap_or(0),
        })
        .collect();
    let image = pick_image(&e["coverArt"]["sources"]);
    Ok(SpList { name, tracks, via_embed: true, image })
}

// ---------- Web API (opcional) ----------
const REDIRECT: &str = "http://127.0.0.1:8888/callback";
const SCOPES: &str = "playlist-read-private playlist-read-collaborative user-top-read user-read-recently-played user-library-modify";

fn b64url(b: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut o = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..c.len() + 1 {
            o.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    o
}

fn token_req(form: &[(&str, &str)]) -> R<Value> {
    let txt = util::body(util::agent().post("https://accounts.spotify.com/api/token").send_form(form))?;
    serde_json::from_str(&txt).map_err(err)
}

pub fn logged_in() -> bool {
    util::kc_get("spotify_refresh").is_some()
}

/// Client ID guardado de la conexión anterior (para reconectar sin volver a pedirlo).
pub fn saved_client_id() -> Option<String> {
    util::kc_get("spotify_client_id")
}

/// La conexión permite guardar canciones en «Me gusta».
pub fn can_like() -> bool {
    logged_in() && util::kc_get("spotify_scope").is_some_and(|s| s.contains("user-library-modify"))
}

/// La conexión permite leer lo que escuchas (necesario para «En bucle»).
pub fn can_read_listening() -> bool {
    logged_in() && util::kc_get("spotify_scope").is_some_and(|s| s.contains("user-top-read"))
}

pub fn login(client_id: &str) -> R<()> {
    let verifier = b64url(&util::random(48));
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    let state = b64url(&util::random(12));
    let url = format!(
        "https://accounts.spotify.com/authorize?client_id={}&response_type=code&redirect_uri={}\
         &code_challenge_method=S256&code_challenge={challenge}&state={state}&scope={}",
        util::pct(client_id),
        util::pct(REDIRECT),
        util::pct(SCOPES)
    );
    let listener = TcpListener::bind("127.0.0.1:8888").map_err(|e| format!("puerto 8888 ocupado: {e}"))?;
    util::open(&url);
    println!("Se ha abierto Spotify en el navegador: acepta el acceso. Esperando…");
    let code = loop {
        let (mut s, _) = listener.accept().map_err(err)?;
        let mut buf = [0u8; 8192];
        let n = s.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]).to_string();
        let path = req.lines().next().unwrap_or("").split(' ').nth(1).unwrap_or("").to_string();
        if !path.starts_with("/callback") {
            let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
            continue;
        }
        let q: HashMap<String, String> = path
            .split_once('?')
            .map(|x| x.1)
            .unwrap_or("")
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .map(|(k, v)| (k.to_string(), util::pct_decode(v)))
            .collect();
        let msg = "<meta charset=utf-8><h2>Listo, ya puedes volver a la terminal.</h2>";
        let _ = s.write_all(
            format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{msg}", msg.len())
                .as_bytes(),
        );
        if let Some(e) = q.get("error") {
            return Err(format!("Spotify rechazó el acceso: {e}"));
        }
        if q.get("state") != Some(&state) {
            return Err("respuesta de Spotify con estado incorrecto".into());
        }
        break q.get("code").cloned().ok_or("Spotify no devolvió código")?;
    };
    let v = token_req(&[
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", REDIRECT),
        ("client_id", client_id),
        ("code_verifier", &verifier),
    ])?;
    let rt = v["refresh_token"].as_str().ok_or("Spotify no devolvió refresh_token")?;
    util::kc_set("spotify_client_id", client_id)?;
    util::kc_set("spotify_refresh", rt)?;
    util::kc_set("spotify_scope", v["scope"].as_str().unwrap_or(""))?;
    println!("Spotify conectado.");
    Ok(())
}

fn access_token() -> R<String> {
    let cid = util::kc_get("spotify_client_id").ok_or("Spotify no conectado")?;
    let rt = util::kc_get("spotify_refresh").ok_or("Spotify no conectado")?;
    let v = token_req(&[("grant_type", "refresh_token"), ("refresh_token", &rt), ("client_id", &cid)])?;
    if let Some(n) = v["refresh_token"].as_str() {
        util::kc_set("spotify_refresh", n)?;
    }
    v["access_token"].as_str().map(String::from).ok_or_else(|| "sin access_token".into())
}

fn api_get(tok: &str, url: &str) -> R<Value> {
    let txt = util::body(util::agent().get(url).set("Authorization", &format!("Bearer {tok}")).call())?;
    serde_json::from_str(&txt).map_err(err)
}

/// Álbumes que se parecen a lo buscado, con la misma forma que los resultados de iTunes (así
/// los compara `catalog`). Los singles y EP cortos llevan «- Single», como en Apple.
pub fn albums(album: &str, artist: &str) -> R<Value> {
    let q = util::pct(format!("{artist} {album}").trim());
    let v = api_get(&access_token()?, &format!("https://api.spotify.com/v1/search?type=album&limit=10&q={q}"))?;
    let results: Vec<Value> = v["albums"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            let suffix = if a["album_type"].as_str() == Some("single") { " - Single" } else { "" };
            let by: Vec<&str> = a["artists"].as_array().into_iter().flatten().filter_map(|x| x["name"].as_str()).collect();
            json!({
                "collectionName": format!("{}{suffix}", a["name"].as_str().unwrap_or("")),
                "artistName": by.join(", "),
                "trackCount": a["total_tracks"],
            })
        })
        .collect();
    Ok(json!({ "results": results }))
}

/// (id, nombre, nº de canciones, portada) de tus playlists.
pub fn my_playlists() -> R<Vec<(String, String, u64, String)>> {
    let tok = access_token()?;
    let mut url = "https://api.spotify.com/v1/me/playlists?limit=50".to_string();
    let mut out = Vec::new();
    loop {
        let v = api_get(&tok, &url)?;
        for p in v["items"].as_array().into_iter().flatten() {
            let total = p["items"]["total"].as_u64().or(p["tracks"]["total"].as_u64()).unwrap_or(0);
            out.push((
                p["id"].as_str().unwrap_or("").into(),
                p["name"].as_str().unwrap_or("").into(),
                total,
                pick_image(&p["images"]),
            ));
        }
        match v["next"].as_str() {
            Some(n) => url = n.into(),
            None => break,
        }
    }
    Ok(out)
}

fn track_of(t: &Value) -> Option<SpTrack> {
    if !t.is_object() || t["type"].as_str().is_some_and(|x| x != "track") {
        return None;
    }
    Some(SpTrack {
        title: t["name"].as_str().unwrap_or("").into(),
        artists: t["artists"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().map(String::from)).collect(),
        dur_ms: t["duration_ms"].as_u64().unwrap_or(0),
    })
}

/// Lo que más escuchas últimamente (Spotify: «short_term», unas 4 semanas), de más a menos,
/// y tus últimas 50 escuchas (con repeticiones).
pub fn listening() -> R<(Vec<SpTrack>, Vec<SpTrack>)> {
    if !can_read_listening() {
        return Err("reconecta Spotify para dar permiso a leer tus escuchas".into());
    }
    let tok = access_token()?;
    let top = api_get(&tok, "https://api.spotify.com/v1/me/top/tracks?time_range=short_term&limit=50")?;
    let top = top["items"].as_array().into_iter().flatten().filter_map(track_of).collect();
    let rec = api_get(&tok, "https://api.spotify.com/v1/me/player/recently-played?limit=50")?;
    let rec = rec["items"].as_array().into_iter().flatten().filter_map(|i| track_of(&i["track"])).collect();
    Ok((top, rec))
}

pub fn api_list(id: &str) -> R<SpList> {
    let tok = access_token()?;
    let meta = api_get(&tok, &format!("https://api.spotify.com/v1/playlists/{id}"))?;
    let name = meta["name"].as_str().unwrap_or(id).to_string();
    let mut url = format!("https://api.spotify.com/v1/playlists/{id}/items?limit=50&additional_types=track");
    let mut tracks = Vec::new();
    loop {
        let v = api_get(&tok, &url)?;
        for e in v["items"].as_array().into_iter().flatten() {
            let t = if e["item"].is_object() { &e["item"] } else { &e["track"] };
            if !t.is_object() || t["type"].as_str().is_some_and(|x| x != "track") {
                continue;
            }
            tracks.push(SpTrack {
                title: t["name"].as_str().unwrap_or("").into(),
                artists: t["artists"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|a| a["name"].as_str().map(String::from))
                    .collect(),
                dur_ms: t["duration_ms"].as_u64().unwrap_or(0),
            });
        }
        match v["next"].as_str() {
            Some(n) => url = n.into(),
            None => break,
        }
    }
    Ok(SpList { name, tracks, via_embed: false, image: pick_image(&meta["images"]) })
}

/// Busca la canción en Spotify y la guarda en «Me gusta». `Ok(false)` si no la encuentra.
pub fn like(title: &str, artist: &str, dur_ms: u64) -> R<bool> {
    if !can_like() {
        return Err("reconecta Spotify para dar permiso a guardar en «Me gusta»".into());
    }
    let tok = access_token()?;
    let q = format!("track:{} artist:{}", title, artist);
    let v = api_get(&tok, &format!("https://api.spotify.com/v1/search?type=track&limit=10&q={}", util::pct(&q)))?;
    let items = v["tracks"]["items"].as_array().cloned().unwrap_or_default();
    let want = crate::matcher::norm_title(title);
    let pick = items
        .iter()
        .filter(|t| crate::matcher::norm_title(t["name"].as_str().unwrap_or("")) == want)
        .filter(|t| {
            t["artists"].as_array().into_iter().flatten().any(|a| {
                crate::matcher::norm_title(a["name"].as_str().unwrap_or("")) == crate::matcher::norm_title(artist)
            })
        })
        .min_by_key(|t| (t["duration_ms"].as_i64().unwrap_or(0) - dur_ms as i64).abs());
    let Some(id) = pick.and_then(|t| t["id"].as_str()) else { return Ok(false) };
    util::body(
        util::agent()
            .put(&format!("https://api.spotify.com/v1/me/tracks?ids={id}"))
            .set("Authorization", &format!("Bearer {tok}"))
            .set("Content-Length", "0")
            .call(),
    )?;
    Ok(true)
}
