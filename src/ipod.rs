//! Lectura (solo lectura) de la base de datos y del registro de escuchas del iPod.
//! Nunca se escribe nada en el iPod: se copian los ficheros y se trabaja con la copia.

use crate::singles;
use crate::util::{self, err, R};
use flate2::read::ZlibDecoder;
use md5::{Digest, Md5};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAC_EPOCH: i64 = 2_082_844_800; // segundos entre 1904-01-01 y 1970-01-01

pub struct Snap {
    pub dir: PathBuf,
    pub db_name: &'static str,
    pub generation: String,
}

pub struct Play {
    pub dbid: u64,
    pub count: u32,
    pub last_played: i64, // unix, UTC
    pub title: String,
    pub artist: String,
    pub album: String,
    pub dur_ms: u64,
}

/// Discos locales HFS/FAT montados en /Volumes, de la tabla de montajes en caché
/// (sin tocar unidades de red: un SMB caído podría bloquear minutos).
fn candidate_volumes() -> Vec<PathBuf> {
    const MNT_NOWAIT: libc::c_int = 2;
    const MNT_LOCAL: u32 = 0x0000_1000;
    let mut buf: *mut libc::statfs = std::ptr::null_mut();
    let n = unsafe { libc::getmntinfo(&mut buf, MNT_NOWAIT) };
    if n <= 0 || buf.is_null() {
        return vec![];
    }
    let mounts = unsafe { std::slice::from_raw_parts(buf, n as usize) };
    let cstr = |a: &[libc::c_char]| unsafe { std::ffi::CStr::from_ptr(a.as_ptr()) }.to_string_lossy().into_owned();
    mounts
        .iter()
        .filter(|m| m.f_flags & MNT_LOCAL != 0 && matches!(cstr(&m.f_fstypename).as_str(), "hfs" | "msdos"))
        .map(|m| PathBuf::from(cstr(&m.f_mntonname)))
        .filter(|p| p.starts_with("/Volumes"))
        .collect()
}

fn has_db(vol: &Path) -> bool {
    let it = vol.join("iPod_Control/iTunes");
    it.join("iTunesCDB").is_file() || it.join("iTunesDB").is_file()
}

/// Volumen del iPod montado y legible.
pub fn find() -> Option<PathBuf> {
    candidate_volumes().into_iter().find(|v| has_db(v))
}

/// Estado del iPod tal como lo ve el usuario.
pub enum State {
    /// Montado y legible.
    Ready(PathBuf),
    /// Enchufado y montado, pero macOS no deja leerlo (permiso de volúmenes extraíbles).
    Blocked(PathBuf),
    /// Enchufado por USB pero sin volumen (montándose o expulsado).
    Unmounted,
    Absent,
}

pub fn state() -> State {
    let vols = candidate_volumes();
    if let Some(v) = vols.iter().find(|v| has_db(v)) {
        return State::Ready(v.clone());
    }
    if !usb::ipod_present() {
        return State::Absent;
    }
    // Un volumen que no deja ni mirar dentro con el iPod enchufado: es el iPod sin permiso.
    let denied = vols.into_iter().find(|v| {
        matches!(fs::read_dir(v), Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(libc::EPERM))
    });
    match denied {
        Some(v) => State::Blocked(v),
        None => State::Unmounted,
    }
}

/// Presencia del iPod en el bus USB (IOKit, sin lanzar procesos ni tocar el disco).
mod usb {
    use std::ffi::{c_void, CString};
    type CFTypeRef = *const c_void;
    const UTF8: u32 = 0x0800_0100;
    const SINT32: isize = 3;
    const APPLE: i32 = 0x05ac;

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOServiceMatching(name: *const libc::c_char) -> *mut c_void;
        fn IOServiceGetMatchingServices(port: u32, matching: *mut c_void, it: *mut u32) -> i32;
        fn IOIteratorNext(it: u32) -> u32;
        fn IOObjectRelease(o: u32) -> i32;
        fn IORegistryEntryCreateCFProperty(e: u32, key: CFTypeRef, alloc: CFTypeRef, opts: u32) -> CFTypeRef;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(alloc: CFTypeRef, s: *const libc::c_char, enc: u32) -> CFTypeRef;
        fn CFStringGetCString(s: CFTypeRef, buf: *mut libc::c_char, len: isize, enc: u32) -> u8;
        fn CFNumberGetValue(n: CFTypeRef, ty: isize, out: *mut c_void) -> u8;
        fn CFGetTypeID(t: CFTypeRef) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFRelease(t: CFTypeRef);
    }

    struct Key(CFTypeRef);
    impl Key {
        fn new(s: &str) -> Key {
            let c = CString::new(s).unwrap();
            Key(unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8) })
        }
    }
    impl Drop for Key {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) }
            }
        }
    }

    unsafe fn int_prop(e: u32, k: &Key) -> Option<i32> {
        let v = IORegistryEntryCreateCFProperty(e, k.0, std::ptr::null(), 0);
        if v.is_null() {
            return None;
        }
        let mut n: i32 = 0;
        let ok = CFGetTypeID(v) == CFNumberGetTypeID() && CFNumberGetValue(v, SINT32, &mut n as *mut i32 as *mut c_void) != 0;
        CFRelease(v);
        ok.then_some(n)
    }

    unsafe fn str_prop(e: u32, k: &Key) -> Option<String> {
        let v = IORegistryEntryCreateCFProperty(e, k.0, std::ptr::null(), 0);
        if v.is_null() {
            return None;
        }
        let mut buf = [0 as libc::c_char; 128];
        let ok = CFGetTypeID(v) == CFStringGetTypeID() && CFStringGetCString(v, buf.as_mut_ptr(), 128, UTF8) != 0;
        CFRelease(v);
        ok.then(|| std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
    }

    pub fn ipod_present() -> bool {
        let (vendor, product, name) = (Key::new("idVendor"), Key::new("idProduct"), Key::new("USB Product Name"));
        let class = CString::new("IOUSBHostDevice").unwrap();
        unsafe {
            let mut it = 0u32;
            if IOServiceGetMatchingServices(0, IOServiceMatching(class.as_ptr()), &mut it) != 0 {
                return false;
            }
            let mut found = false;
            loop {
                let e = IOIteratorNext(it);
                if e == 0 {
                    break;
                }
                if !found && int_prop(e, &vendor) == Some(APPLE) {
                    let pid = int_prop(e, &product).unwrap_or(0);
                    let nm = str_prop(e, &name).unwrap_or_default();
                    // iPods clásicos/nano/shuffle: 0x1200–0x128F (0x129x en adelante son iPhone/iPad).
                    found = nm.starts_with("iPod") || (0x1200..0x1290).contains(&pid);
                }
                IOObjectRelease(e);
            }
            IOObjectRelease(it);
            found
        }
    }
}

/// Copia lo necesario del iPod a ~/Library/Application Support/ipodkit/snapshot.
/// Se copia primero «Play Counts» porque Finder lo vacía al sincronizar.
pub fn snapshot(vol: &Path) -> R<Snap> {
    let it = vol.join("iPod_Control/iTunes");
    let dir = util::data_dir().join("snapshot");
    fs::create_dir_all(&dir).map_err(err)?;

    for f in ["Play Counts", "iTunesCDB", "iTunesDB", "Library.itdb"] {
        let _ = fs::remove_file(dir.join(f));
    }
    let pc = it.join("Play Counts");
    if pc.is_file() {
        fs::copy(&pc, dir.join("Play Counts")).map_err(err)?;
    }
    let db_name = if it.join("iTunesCDB").is_file() { "iTunesCDB" } else { "iTunesDB" };
    fs::copy(it.join(db_name), dir.join(db_name)).map_err(err)?;
    let itlp = it.join("iTunes Library.itlp");
    for f in ["Library.itdb", "Dynamic.itdb", "Dynamic.itdb-wal", "Dynamic.itdb-shm"] {
        let _ = fs::remove_file(dir.join(f));
        if itlp.join(f).is_file() {
            fs::copy(itlp.join(f), dir.join(f)).map_err(err)?;
        }
    }
    let bytes = fs::read(dir.join(db_name)).map_err(err)?;
    let generation = crate::util::hex(&Md5::digest(&bytes));
    Ok(Snap { dir, db_name, generation })
}

fn tag(b: &[u8], o: usize) -> &[u8] {
    b.get(o..o + 4).unwrap_or(b"")
}
fn u32le(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).unwrap_or(0)
}
fn u64le(b: &[u8], o: usize) -> u64 {
    b.get(o..o + 8).map(|s| u64::from_le_bytes(s.try_into().unwrap())).unwrap_or(0)
}

/// Orden de las canciones (mhit) en la iTunesDB: es el mismo orden que usa «Play Counts».
fn track_ids(buf: &[u8]) -> R<Vec<u64>> {
    let mut pos = if tag(buf, 0) == b"mhbd" { u32le(buf, 4) as usize } else { 0 };
    while pos + 16 <= buf.len() {
        if tag(buf, pos) != b"mhsd" {
            return Err(format!("formato de iTunesDB inesperado (offset {pos})"));
        }
        let (hl, tl, ty) = (u32le(buf, pos + 4) as usize, u32le(buf, pos + 8) as usize, u32le(buf, pos + 12));
        if ty == 1 {
            let mut q = pos + hl;
            if tag(buf, q) != b"mhlt" {
                return Err("iTunesDB sin lista de canciones".into());
            }
            let n = u32le(buf, q + 8) as usize;
            q += u32le(buf, q + 4) as usize;
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                if tag(buf, q) != b"mhit" || q + 0x78 > buf.len() {
                    return Err("entrada de canción corrupta".into());
                }
                v.push(u64le(buf, q + 0x70));
                let len = u32le(buf, q + 8) as usize;
                if len == 0 {
                    return Err("entrada de canción vacía".into());
                }
                q += len;
            }
            return Ok(v);
        }
        if tl == 0 {
            break;
        }
        pos += tl;
    }
    Err("no se encontró la lista de canciones".into())
}

fn load_db(s: &Snap) -> R<Vec<u8>> {
    let raw = fs::read(s.dir.join(s.db_name)).map_err(err)?;
    if s.db_name == "iTunesCDB" {
        let hl = u32le(&raw, 4) as usize;
        let mut out = Vec::new();
        ZlibDecoder::new(raw.get(hl..).unwrap_or(&[]))
            .read_to_end(&mut out)
            .map_err(|e| format!("no se pudo descomprimir iTunesCDB: {e}"))?;
        Ok(out)
    } else {
        Ok(raw)
    }
}

struct Meta {
    title: String,
    artist: String,
    album: String,
    dur_ms: u64,
}

fn load_meta(s: &Snap) -> R<HashMap<u64, Meta>> {
    use rusqlite::{Connection, OpenFlags};
    let p = s.dir.join("Library.itdb");
    if !p.is_file() {
        return Err("este iPod no tiene Library.itdb (modelo no soportado)".into());
    }
    let c = Connection::open_with_flags(&p, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
    let originals = singles::originals();
    let mut st = c
        .prepare("SELECT pid, title, artist, album, album_artist, total_time_ms FROM item")
        .map_err(err)?;
    let rows = st
        .query_map([], |r| {
            let artist: Option<String> = r.get(2)?;
            let album_artist: Option<String> = r.get(4)?;
            let title = r.get::<_, Option<String>>(1)?.unwrap_or_default();
            let mut album = r.get::<_, Option<String>>(3)?.unwrap_or_default();
            let mut aa = album_artist.unwrap_or_default();
            let artist = artist.filter(|a| !a.is_empty()).unwrap_or_else(|| aa.clone());
            // Singles agrupados: a Last.fm va su álbum de verdad, y el artista se calcula con él.
            if let Some(o) = singles::original_of(&originals, &title, &artist, &album) {
                album = o.album.clone();
                aa = o.album_artist.clone();
            }
            Ok((
                r.get::<_, i64>(0)? as u64,
                Meta {
                    title,
                    artist: main_artist(&artist, &aa),
                    album,
                    dur_ms: r.get::<_, Option<f64>>(5)?.unwrap_or(0.0) as u64,
                },
            ))
        })
        .map_err(err)?;
    let mut m = HashMap::new();
    for r in rows {
        let (k, v) = r.map_err(err)?;
        m.insert(k, v);
    }
    Ok(m)
}

/// «Daft Punk/Julian Casablancas/The Voidz» -> «Daft Punk», pero respeta grupos con barra
/// («Man/Woman/Chainsaw», «AC/DC») usando el artista del álbum cuando lo hay.
fn main_artist(a: &str, album_artist: &str) -> String {
    let aa = album_artist.trim();
    if !aa.is_empty() && a.starts_with(aa) {
        return aa.to_string();
    }
    if a.contains('/') {
        let parts: Vec<&str> = a.split('/').map(str::trim).collect();
        if parts.iter().all(|p| p.chars().count() > 2) {
            return parts[0].to_string();
        }
    }
    a.to_string()
}

/// El iPod guarda la hora de «última reproducción» en hora local, contada desde 1904.
fn mac_local_to_utc(mac: u32) -> i64 {
    let local = mac as i64 - MAC_EPOCH;
    local - util::gmtoff(local)
}

const COCOA_EPOCH: i64 = 978_307_200; // segundos entre 1970-01-01 y 2001-01-01

/// Escuchas según el fichero clásico «Play Counts» (orden = orden de los mhit).
fn classic_counts(s: &Snap) -> R<HashMap<u64, (u32, i64)>> {
    let mut out = HashMap::new();
    let pcp = s.dir.join("Play Counts");
    if !pcp.is_file() {
        return Ok(out);
    }
    let pc = fs::read(&pcp).map_err(err)?;
    if tag(&pc, 0) != b"mhdp" {
        return Err("«Play Counts» con formato desconocido".into());
    }
    let (hl, el, n) = (u32le(&pc, 4) as usize, u32le(&pc, 8) as usize, u32le(&pc, 12) as usize);
    let ids = track_ids(&load_db(s)?)?;
    if ids.len() != n {
        return Err(format!(
            "el registro de escuchas ({n}) no cuadra con la base de datos ({}); sincroniza el iPod",
            ids.len()
        ));
    }
    for (k, dbid) in ids.into_iter().enumerate() {
        let o = hl + k * el;
        let (count, lp) = (u32le(&pc, o), u32le(&pc, o + 4));
        if count > 0 || lp > 0 {
            out.insert(dbid, (count, if lp > 0 { mac_local_to_utc(lp) } else { 0 }));
        }
    }
    Ok(out)
}

/// Escuchas según la base de datos propia del firmware (nano 5G y posteriores):
/// `item_stats.play_count_recent` = escuchas desde la última sincronización,
/// `date_played` = fin de la última escucha (segundos desde 2001, UTC).
fn dynamic_counts(s: &Snap) -> R<HashMap<u64, (u32, i64)>> {
    use rusqlite::{Connection, OpenFlags};
    let mut out = HashMap::new();
    let p = s.dir.join("Dynamic.itdb");
    if !p.is_file() {
        return Ok(out);
    }
    let c = Connection::open_with_flags(&p, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
    let mut st = c
        .prepare(
            "SELECT item_pid, COALESCE(play_count_recent,0), COALESCE(play_count_user,0), \
             COALESCE(play_count_user_original,0), COALESCE(date_played,0) FROM item_stats",
        )
        .map_err(err)?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?)))
        .map_err(err)?;
    for r in rows.flatten() {
        let (pid, recent, user, orig, dp) = r;
        let count = recent.max(user - orig).max(0) as u32;
        let lp = if dp > 0 { dp + COCOA_EPOCH } else { 0 };
        if count > 0 || lp > 0 {
            out.insert(pid as u64, (count, lp));
        }
    }
    Ok(out)
}

/// Todas las canciones con algún dato de escucha. Se combinan las dos fuentes porque,
/// según el momento, el iPod (o Finder) deja los datos en una, en otra o en ambas.
pub fn plays(s: &Snap) -> R<Vec<Play>> {
    let mut all = classic_counts(s).unwrap_or_else(|e| {
        eprintln!("aviso: {e}");
        HashMap::new()
    });
    for (dbid, (c, lp)) in dynamic_counts(s)? {
        let e = all.entry(dbid).or_insert((0, 0));
        e.0 = e.0.max(c);
        e.1 = e.1.max(lp);
    }
    if all.is_empty() {
        return Ok(vec![]);
    }
    let meta = load_meta(s)?;
    let mut out = Vec::new();
    for (dbid, (count, last_played)) in all {
        if last_played == 0 {
            continue;
        }
        let Some(m) = meta.get(&dbid) else { continue };
        out.push(Play {
            dbid,
            count,
            last_played,
            title: m.title.clone(),
            artist: m.artist.clone(),
            album: m.album.clone(),
            dur_ms: m.dur_ms,
        });
    }
    Ok(out)
}

/// Canción valorada en el iPod (0–100: 20 por estrella).
pub struct Rated {
    pub rating: u32,
    pub title: String,
    pub artist: String,
    pub dur_ms: u64,
}

/// Valoraciones del iPod: las del fichero clásico «Play Counts» (hechas en el iPod desde
/// la última sincronización) y las de la base de datos del firmware. Gana la más reciente
/// que haya: si «Play Counts» trae una, es la que se acaba de poner en el iPod.
pub fn ratings(s: &Snap) -> R<Vec<Rated>> {
    use rusqlite::{Connection, OpenFlags};
    let mut all: HashMap<u64, u32> = HashMap::new();
    let p = s.dir.join("Dynamic.itdb");
    if p.is_file() {
        let c = Connection::open_with_flags(&p, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
        let mut st = c
            .prepare("SELECT item_pid, COALESCE(user_rating,0) FROM item_stats WHERE COALESCE(user_rating,0) > 0")
            .map_err(err)?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).map_err(err)?;
        for (pid, r) in rows.flatten() {
            all.insert(pid as u64, r.clamp(0, 100) as u32);
        }
    }
    let pcp = s.dir.join("Play Counts");
    if let Ok(pc) = fs::read(&pcp) {
        if tag(&pc, 0) == b"mhdp" {
            let (hl, el, n) = (u32le(&pc, 4) as usize, u32le(&pc, 8) as usize, u32le(&pc, 12) as usize);
            if el >= 16 {
                if let Ok(ids) = load_db(s).and_then(|b| track_ids(&b)) {
                    if ids.len() == n {
                        for (k, dbid) in ids.into_iter().enumerate() {
                            let r = u32le(&pc, hl + k * el + 12);
                            if r > 0 && r <= 100 {
                                all.insert(dbid, r);
                            }
                        }
                    }
                }
            }
        }
    }
    if all.is_empty() {
        return Ok(vec![]);
    }
    let meta = load_meta(s)?;
    Ok(all
        .into_iter()
        .filter_map(|(dbid, rating)| {
            let m = meta.get(&dbid)?;
            Some(Rated { rating, title: m.title.clone(), artist: m.artist.clone(), dur_ms: m.dur_ms })
        })
        .collect())
}
