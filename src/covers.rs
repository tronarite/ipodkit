//! Portadas de las playlists de Spotify, guardadas en pequeño (96 px) en covers/.
//! El nombre lleva un hash de la URL: si Spotify cambia la portada, se descarga la nueva.

use crate::config;
use crate::util::{self, err, R};
use md5::{Digest, Md5};
use std::{fs, io::Read, path::PathBuf, process::Command};

fn dir() -> PathBuf {
    util::data_dir().join("covers")
}

/// Fichero local de la portada (exista o no todavía).
pub fn path(id: &str, url: &str) -> PathBuf {
    let h = format!("{:x}", Md5::digest(url.as_bytes()));
    dir().join(format!("{id}_{}.jpg", &h[..10]))
}

fn download(id: &str, url: &str) -> R<()> {
    let out = path(id, url);
    fs::create_dir_all(dir()).map_err(err)?;
    let resp = util::agent().get(url).call().map_err(err)?;
    let mut buf = Vec::new();
    resp.into_reader().take(4 << 20).read_to_end(&mut buf).map_err(err)?;
    let tmp = out.with_extension("tmp");
    fs::write(&tmp, &buf).map_err(err)?;
    // Reducir y recomprimir: unos pocos KB por portada.
    let ok = Command::new("/usr/bin/sips")
        .args(["-Z", "96", "-s", "format", "jpeg", "-s", "formatOptions", "80"])
        .arg(&tmp)
        .arg("--out")
        .arg(&out)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let _ = fs::remove_file(&tmp);
    if !ok {
        return Err("no se pudo convertir la portada".into());
    }
    // Borrar portadas antiguas de esta playlist.
    let keep = out.file_name().unwrap().to_owned();
    for e in fs::read_dir(dir()).map_err(err)?.flatten() {
        let n = e.file_name();
        if n != keep && n.to_string_lossy().starts_with(&format!("{id}_")) {
            let _ = fs::remove_file(e.path());
        }
    }
    Ok(())
}

/// Descarga las portadas que falten. Los fallos no son graves: se reintenta la próxima vez.
pub fn sync_all() {
    let c = config::load();
    for e in c.spotify.iter().filter(|e| !e.removed && !e.image.is_empty()) {
        if !path(&e.id, &e.image).is_file() {
            let _ = download(&e.id, &e.image);
        }
    }
}
