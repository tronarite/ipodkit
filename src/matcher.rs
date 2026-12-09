//! Empareja canciones de Spotify con canciones de la biblioteca de Música.

use crate::music::LibTrack;
use crate::spotify::SpTrack;
use std::collections::HashMap;

fn fold(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        _ => c,
    }
}

fn squash(s: &str) -> String {
    s.chars().map(fold).filter(|c| c.is_alphanumeric()).collect()
}

/// Título normalizado: sin paréntesis/corchetes, sin «- Remastered…», sin «feat.», sin acentos.
pub fn norm_title(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut out = String::new();
    let mut depth = 0u32;
    for c in lower.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    if let Some(i) = out.find(" - ") {
        out.truncate(i);
    }
    for pat in [" feat. ", " feat ", " ft. ", " featuring "] {
        if let Some(i) = out.find(pat) {
            out.truncate(i);
        }
    }
    let r = squash(&out);
    if r.is_empty() { squash(&lower) } else { r }
}

fn artist_parts(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c| matches!(c, ',' | '/' | '&' | ';' | '+'))
        .map(squash)
        .filter(|x| !x.is_empty())
        .collect()
}

fn artist_ok(sp: &[String], lib: &str) -> bool {
    let parts = artist_parts(lib);
    let full = squash(&lib.to_lowercase());
    sp.iter().any(|a| {
        let a = squash(&a.to_lowercase());
        !a.is_empty() && (parts.contains(&a) || (a.chars().count() >= 4 && full.contains(&a)))
    })
}

/// Devuelve (ids de Música encontrados en orden, descripciones de lo que falta).
pub fn match_all(lib: &[LibTrack], tracks: &[SpTrack]) -> (Vec<String>, Vec<String>) {
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for (t, m) in tracks.iter().zip(match_each(lib, tracks)) {
        match m {
            Some(id) => found.push(id),
            None => missing.push(format!("{} — {}", t.artists.join(", "), t.title)),
        }
    }
    (found, missing)
}

/// Para cada canción, el id de Música con el que se corresponde (si lo hay).
pub fn match_each(lib: &[LibTrack], tracks: &[SpTrack]) -> Vec<Option<String>> {
    let mut idx: HashMap<String, Vec<&LibTrack>> = HashMap::new();
    for t in lib {
        idx.entry(norm_title(&t.title)).or_default().push(t);
    }
    let mut out = Vec::with_capacity(tracks.len());
    for t in tracks {
        let sp_dur = t.dur_ms as f64 / 1000.0;
        let best = idx.get(&norm_title(&t.title)).and_then(|cands| {
            let diff = |c: &&LibTrack| ((c.dur - sp_dur).abs() * 1000.0) as i64;
            cands
                .iter()
                .copied()
                .filter(|c| artist_ok(&t.artists, &c.artist))
                .min_by_key(diff)
                // Sin coincidencia de artista: solo si la duración casi coincide.
                .or_else(|| cands.iter().copied().filter(|c| diff(c) <= 2000).min_by_key(diff))
        });
        out.push(best.map(|c| c.pid.clone()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lt(pid: &str, t: &str, a: &str, d: f64) -> LibTrack {
        LibTrack { pid: pid.into(), title: t.into(), artist: a.into(), dur: d, location: None, played: 0, played_at: 0, added: 0 }
    }
    fn sp(t: &str, a: &[&str], ms: u64) -> SpTrack {
        SpTrack { title: t.into(), artists: a.iter().map(|s| s.to_string()).collect(), dur_ms: ms }
    }
    #[test]
    fn empareja_variantes() {
        let lib = vec![
            lt("A", "Faros (2013 Demo) [feat. Ana Ríos+Los Atlánticos]", "Luna Verde/Ana Ríos/Los Atlánticos", 239.3),
            lt("B", "¡Cuánta calma!", "Calma Chicha", 149.4),
            lt("C", "Neón", "Electrocasa", 174.0),
            lt("D", "Marea baja", "Los Atlánticos", 232.7),
            lt("E", "Uno & Otro", "Cometa/Azul/Trío", 200.0),
            lt("F", "Neón", "Otro Grupo", 90.0),
        ];
        let q = vec![
            sp("Faros - 2013 Demo", &["Luna Verde", "Ana Ríos", "Los Atlánticos"], 239_000),
            sp("Cuanta Calma", &["Calma Chicha"], 149_000),
            sp("Neón", &["Electrocasa"], 174_100),
            sp("Marea baja - Remastered 2021", &["Los Atlánticos"], 231_900),
            sp("Uno & Otro", &["Cometa/Azul/Trío"], 201_000),
            sp("Neón", &["Nadie"], 300_000),
            sp("Canción que no tengo", &["Alguien"], 180_000),
        ];
        let (f, m) = match_all(&lib, &q);
        assert_eq!(f, vec!["A", "B", "C", "D", "E"]);
        assert_eq!(m.len(), 2);
    }
}
