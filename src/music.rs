//! Acceso a la app Música mediante JavaScript for Automation (osascript).

use crate::singles::Tags;
use crate::util::{self, err, R};
use serde_json::{json, Value};
use std::process::Command;

pub struct LibTrack {
    pub pid: String,
    pub title: String,
    pub artist: String,
    pub dur: f64, // segundos
    /// Reproducciones según Música (las del iPod llegan al sincronizar con Finder).
    pub played: u32,
    /// Última reproducción y fecha de alta en la biblioteca (unix; 0 = nunca / desconocida).
    pub played_at: i64,
    pub added: i64,
}

fn jxa(script: &str, args: &[&str]) -> R<String> {
    let o = Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", script])
        .args(args)
        .output()
        .map_err(err)?;
    if !o.status.success() {
        return Err(format!("Música: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn jxa_json(script: &str, arg: &Value) -> R<Value> {
    let out = jxa(script, &[&arg.to_string()])?;
    serde_json::from_str(&out).map_err(|e| format!("Música devolvió algo raro: {e}"))
}

pub fn is_running() -> bool {
    Command::new("/usr/bin/pgrep").args(["-xq", "Music"]).status().map(|s| s.success()).unwrap_or(false)
}

/// Abre Música oculta y sin pasar al frente.
pub fn launch_hidden() {
    let _ = Command::new("/usr/bin/open").args(["-gja", "Music"]).status();
}

pub fn quit() {
    let _ = jxa("Application('Music').quit()", &[]);
}

pub fn library() -> R<Vec<LibTrack>> {
    let s = r#"function run(){const M=Application('Music');const t=M.libraryPlaylists[0].fileTracks;
if(t.length===0)return '[]';const i=t.persistentID(),n=t.name(),a=t.artist(),d=t.duration();
const pc=t.playedCount(),pd=t.playedDate(),da=t.dateAdded();const s=x=>x?Math.floor(x.getTime()/1000):0;
return JSON.stringify(i.map((x,k)=>[x,n[k],a[k],d[k],pc[k],s(pd[k]),s(da[k])]));}"#;
    let v: Value = serde_json::from_str(&jxa(s, &[])?).map_err(err)?;
    Ok(v.as_array()
        .map(|a| {
            a.iter()
                .map(|r| LibTrack {
                    pid: r[0].as_str().unwrap_or("").into(),
                    title: r[1].as_str().unwrap_or("").into(),
                    artist: r[2].as_str().unwrap_or("").into(),
                    dur: r[3].as_f64().unwrap_or(0.0),
                    played: r[4].as_u64().unwrap_or(0) as u32,
                    played_at: r[5].as_i64().unwrap_or(0),
                    added: r[6].as_i64().unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Playlists normales del usuario: (persistent ID, nombre).
pub fn playlists() -> R<Vec<(String, String)>> {
    let s = r#"function run(){const p=Application('Music').userPlaylists.whose({smart:false});
if(p.length===0)return '[]';const i=p.persistentID(),n=p.name();return JSON.stringify(i.map((x,k)=>[x,n[k]]));}"#;
    let v: Value = serde_json::from_str(&jxa(s, &[])?).map_err(err)?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .map(|r| (r[0].as_str().unwrap_or("").into(), r[1].as_str().unwrap_or("").into()))
        .collect())
}

/// JXA: mete la playlist `p` en la carpeta `fn` de Música (la crea si falta). La playlist
/// conserva su persistent ID al moverla. Si algo falla, la playlist se queda donde está:
/// ordenar en carpetas nunca debe parar la sincronización.
const IN_FOLDER: &str = r#"function inFolder(M,p,fn){if(!fn)return;try{
let f=M.playlists.whose({name:fn})().filter(x=>x.class()==='folderPlaylist');
f=f.length?f[0]:M.make({new:'folderPlaylist',withProperties:{name:fn}});let cur=null;
try{cur=p.parent.persistentID();}catch(e){}if(cur!==f.persistentID())M.move(p,{to:f});
}catch(e){}}
"#;

/// Rellena la playlist `pid` (o la crea con `name` si no existe) dentro de la carpeta
/// `folder` (vacío: donde esté). Devuelve su persistent ID.
pub fn fill_playlist(pid: &str, name: &str, ids: &[String], folder: &str) -> R<String> {
    let s = r#"function run(argv){const a=JSON.parse(argv[0]);const M=Application('Music');let p=null;
if(a.pid){const f=M.userPlaylists.whose({persistentID:a.pid});if(f.length>0)p=f[0];}
if(p===null){p=M.make({new:'userPlaylist',withProperties:{name:a.name}});}
else{if(p.name()!==a.name)p.name=a.name;while(p.tracks.length>0){M.delete(p.tracks[0]);}}
const lib=M.libraryPlaylists[0];
for(const id of a.ids){const f=lib.tracks.whose({persistentID:id});if(f.length>0)M.duplicate(f[0],{to:p});}
inFolder(M,p,a.folder);return JSON.stringify(p.persistentID());}"#;
    let v = jxa_json(&format!("{IN_FOLDER}{s}"), &json!({"pid": pid, "name": name, "ids": ids, "folder": folder}))?;
    v.as_str().map(String::from).ok_or_else(|| "Música no devolvió la playlist".into())
}

/// Mete en la carpeta `folder` las playlists indicadas que aún no estén en ella.
/// Devuelve cuántas movió.
pub fn move_to_folder(pids: &[String], folder: &str) -> R<usize> {
    if pids.is_empty() {
        return Ok(0);
    }
    let s = r#"function run(argv){const a=JSON.parse(argv[0]);const M=Application('Music');let n=0;
for(const id of a.pids){const f=M.userPlaylists.whose({persistentID:id});if(f.length===0)continue;
const p=f[0];let before=null;try{before=p.parent.persistentID();}catch(e){}
inFolder(M,p,a.folder);let after=null;try{after=p.parent.persistentID();}catch(e){}if(before!==after)n++;}
return JSON.stringify(n);}"#;
    let v = jxa_json(&format!("{IN_FOLDER}{s}"), &json!({"pids": pids, "folder": folder}))?;
    Ok(v.as_u64().unwrap_or(0) as usize)
}

/// Borra la playlist (solo la lista; las canciones siguen en la biblioteca).
pub fn delete_playlist(pid: &str) -> R<()> {
    let s = r#"function run(argv){const M=Application('Music');
const f=M.userPlaylists.whose({persistentID:argv[0]});if(f.length>0)M.delete(f[0]);return '1';}"#;
    jxa(s, &[pid]).map(|_| ())
}

/// Pistas actuales de una playlist por nombre: (pid, ubicación). Con `create`, la crea si no
/// existe y la mete en la carpeta `folder`; sin él (simulación, consultas), una playlist que
/// no existe se ve vacía y nada se mueve.
pub fn playlist_tracks_by_name(name: &str, create: bool, folder: &str) -> R<Vec<(String, Option<String>)>> {
    let s = r#"function run(argv){const M=Application('Music');const name=argv[0];
const f=M.userPlaylists.whose({name:name})().filter(x=>!x.smart());
if(f.length===0&&argv[1]!=='1')return '[]';
const p=f.length>0?f[0]:M.make({new:'userPlaylist',withProperties:{name:name}});
if(argv[1]==='1')inFolder(M,p,argv[2]);const t=p.fileTracks;if(t.length===0)return '[]';const i=t.persistentID(),l=t.location();
return JSON.stringify(i.map((x,k)=>[x,l[k]?l[k].toString():null]));}"#;
    let src = format!("{IN_FOLDER}{s}");
    let v: Value = serde_json::from_str(&jxa(&src, &[name, if create { "1" } else { "0" }, folder])?).map_err(err)?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .map(|r| (r[0].as_str().unwrap_or("").into(), r[1].as_str().map(String::from)))
        .collect())
}

/// Mete en la playlist pistas de la biblioteca y quita de la playlist (no de la biblioteca)
/// las indicadas.
pub fn apply_playlist_changes(name: &str, add: &[String], remove: &[String]) -> R<()> {
    let s = r#"function run(argv){const a=JSON.parse(argv[0]);const M=Application('Music');
const p=M.userPlaylists.whose({name:a.name})().filter(x=>!x.smart())[0];const lib=M.libraryPlaylists[0];
for(const id of a.add){const t=lib.tracks.whose({persistentID:id});if(t.length>0)M.duplicate(t[0],{to:p});}
for(const id of a.remove){const t=p.tracks.whose({persistentID:id});if(t.length>0)M.delete(t[0]);}
return '1';}"#;
    jxa_json(
        s,
        &json!({"name": name, "add": add, "remove": remove}),
    )
    .map(|_| ())
}


pub struct NoLyrics {
    pub pid: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub dur: f64,
}

/// Canciones de la biblioteca (con fichero) que no tienen letra.
pub fn without_lyrics() -> R<Vec<NoLyrics>> {
    let s = r#"function run(){const M=Application('Music');const t=M.libraryPlaylists[0].fileTracks;
if(t.length===0)return '[]';const i=t.persistentID(),n=t.name(),a=t.artist(),b=t.album(),d=t.duration(),l=t.lyrics();
const out=[];for(let k=0;k<i.length;k++){if(!l[k]||l[k].trim()==='')out.push([i[k],n[k],a[k],b[k],d[k]]);}
return JSON.stringify(out);}"#;
    let v: Value = serde_json::from_str(&jxa(s, &[])?).map_err(err)?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .map(|r| NoLyrics {
            pid: r[0].as_str().unwrap_or("").into(),
            title: r[1].as_str().unwrap_or("").into(),
            artist: r[2].as_str().unwrap_or("").into(),
            album: r[3].as_str().unwrap_or("").into(),
            dur: r[4].as_f64().unwrap_or(0.0),
        })
        .collect())
}

/// Escribe la letra de cada canción (persistent ID, texto).
pub fn set_lyrics(items: &[(String, String)]) -> R<()> {
    let s = r#"function run(argv){const a=JSON.parse(argv[0]);const lib=Application('Music').libraryPlaylists[0];
for(const [id,txt] of a){const f=lib.tracks.whose({persistentID:id});if(f.length>0){f[0].lyrics=txt;}}return '1';}"#;
    jxa_json(s, &json!(items)).map(|_| ())
}

#[derive(Clone)]
pub struct TrackTags {
    pub pid: String,
    pub location: String,
    pub title: String,
    pub artist: String,
    pub tags: Tags,
    /// Pistas que tiene el disco según sus etiquetas (0: no lo dice).
    pub total: u64,
}

/// Álbum y numeración de las canciones de la biblioteca (ubicación vacía si falta el fichero).
pub fn track_tags() -> R<Vec<TrackTags>> {
    let s = r#"function run(){const t=Application('Music').libraryPlaylists[0].fileTracks;
if(t.length===0)return '[]';const i=t.persistentID(),l=t.location(),n=t.name(),a=t.artist(),b=t.album(),
aa=t.albumArtist(),tn=t.trackNumber(),dn=t.discNumber(),tc=t.trackCount();const out=[];
for(let k=0;k<i.length;k++){out.push([i[k],l[k]?l[k].toString():'',n[k],a[k],b[k],aa[k],tn[k],dn[k],tc[k]]);}
return JSON.stringify(out);}"#;
    let v: Value = serde_json::from_str(&jxa(s, &[])?).map_err(err)?;
    let text = |x: &Value| x.as_str().unwrap_or("").to_string();
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .map(|r| TrackTags {
            pid: text(&r[0]),
            location: text(&r[1]),
            title: text(&r[2]),
            artist: text(&r[3]),
            tags: Tags {
                album: text(&r[4]),
                album_artist: text(&r[5]),
                track: r[6].as_u64().unwrap_or(0),
                disc: r[7].as_u64().unwrap_or(0),
            },
            total: r[8].as_u64().unwrap_or(0),
        })
        .collect())
}

/// Cambia álbum, artista del álbum y números de pista y disco (persistent ID, etiquetas).
/// Música también lo escribe en el fichero.
pub fn set_tags(items: &[(String, Tags)]) -> R<()> {
    let s = r#"function run(argv){const a=JSON.parse(argv[0]);const lib=Application('Music').libraryPlaylists[0];
for(const x of a){const f=lib.tracks.whose({persistentID:x.pid});if(f.length===0)continue;const t=f[0];
t.album=x.album;t.albumArtist=x.albumArtist;t.trackNumber=x.track;t.discNumber=x.disc;}return '1';}"#;
    let v: Vec<Value> = items
        .iter()
        .map(|(pid, t)| json!({"pid": pid, "album": t.album, "albumArtist": t.album_artist, "track": t.track, "disc": t.disc}))
        .collect();
    // Por tandas: la primera vez pueden ser cientos.
    for chunk in v.chunks(50) {
        util::progress("Cambiando álbumes en Música…");
        jxa_json(s, &json!(chunk))?;
    }
    Ok(())
}
