use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::PathBuf,
    process::Command,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub type R<T> = Result<T, String>;

/// Bytes en hexadecimal (minúsculas), p. ej. para un resumen MD5.
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
}

/// Modo demostración (`IPODKIT_DEMO=1`): la ventana usa los datos de ejemplo de
/// `IPODKIT_DATA` y no lanza ninguna actualización. Sirve para hacer capturas sin datos reales.
pub fn demo() -> bool {
    std::env::var_os("IPODKIT_DEMO").is_some()
}

pub fn data_dir() -> PathBuf {
    let p = std::env::var_os("IPODKIT_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join("Library/Application Support/ipodkit"));
    let _ = fs::create_dir_all(&p);
    p
}

pub fn read_json(name: &str) -> Option<Value> {
    serde_json::from_slice(&fs::read(data_dir().join(name)).ok()?).ok()
}

pub fn write_json(name: &str, v: &Value) -> R<()> {
    let p = data_dir().join(name);
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(v).map_err(err)?).map_err(err)?;
    fs::rename(&tmp, &p).map_err(err)
}

// ---------- Llavero de macOS ----------
const KC_SERVICE: &str = "ipodkit";

pub fn kc_get(acct: &str) -> Option<String> {
    if demo() {
        // En demostración todo aparece conectado y con todos los permisos.
        return Some(match acct {
            "spotify_scope" => "playlist-read-private user-top-read user-read-recently-played user-library-modify",
            _ => "demo",
        }
        .into());
    }
    let o = Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", KC_SERVICE, "-a", acct, "-w"])
        .output()
        .ok()?;
    if !o.status.success() {
        return None;
    }
    let s = String::from_utf8(o.stdout).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

pub fn kc_set(acct: &str, val: &str) -> R<()> {
    if demo() {
        return Ok(());
    }
    // El secreto va por la entrada estándar de `security -i`, no como argumento
    // (los argumentos los puede ver cualquier proceso con `ps`).
    use std::io::Write;
    if val.contains(['"', '\\', '\n']) {
        return Err(format!("«{acct}» tiene caracteres no admitidos"));
    }
    let mut child = Command::new("/usr/bin/security")
        .arg("-i")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .map_err(err)?;
    let cmd = format!("add-generic-password -U -s {KC_SERVICE} -a \"{acct}\" -w \"{val}\"\n");
    child.stdin.take().ok_or("sin stdin")?.write_all(cmd.as_bytes()).map_err(err)?;
    let ok = child.wait().map_err(err)?.success() && kc_get(acct).as_deref() == Some(val);
    if ok { Ok(()) } else { Err(format!("no se pudo guardar «{acct}» en el Llavero")) }
}

// ---------- HTTP ----------
pub fn agent() -> ureq::Agent {
    let tls = native_tls::TlsConnector::new().expect("TLS");
    ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("ipodkit/", env!("CARGO_PKG_VERSION"), " (+https://github.com/tronarite/ipodkit)"))
        .build()
}

pub fn body(r: Result<ureq::Response, ureq::Error>) -> R<String> {
    match r {
        Ok(resp) => resp.into_string().map_err(err),
        Err(ureq::Error::Status(c, resp)) => {
            Err(format!("HTTP {c}: {}", resp.into_string().unwrap_or_default()))
        }
        Err(e) => Err(e.to_string()),
    }
}

/// Devuelve el cuerpo aunque el estado HTTP sea de error (Last.fm manda JSON con el error).
pub fn body_any(r: Result<ureq::Response, ureq::Error>) -> R<String> {
    match r {
        Ok(resp) | Err(ureq::Error::Status(_, resp)) => resp.into_string().map_err(err),
        Err(e) => Err(e.to_string()),
    }
}

pub fn pct(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

pub fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------- Sistema ----------
pub fn open(url: &str) {
    let _ = Command::new("/usr/bin/open").arg(url).status();
}

/// Notificación del sistema con el icono de iPodKit. Solo la puede enviar el ejecutable de
/// dentro de iPodKit.app (macOS la asocia al paquete); si no, se usa osascript (sin icono).
pub fn notify(msg: &str) {
    let in_bundle = std::env::current_exe()
        .ok()
        .and_then(|p| fs::canonicalize(p).ok())
        .is_some_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"));
    if in_bundle {
        if notify_native(msg) == Some(true) {
            return;
        }
        // Sin permiso de UserNotifications (firma «ad-hoc»): osascript, que sí se ve,
        // aunque con el icono del Editor de Scripts.
    }
    let _ = Command::new("/usr/bin/osascript")
        .args([
            "-e", "on run argv",
            "-e", "display notification (item 1 of argv) with title \"iPodKit\"",
            "-e", "end run",
            msg,
        ])
        .status();
}

/// Pide permiso para notificar. Lo llama la ventana al abrirse: solo una app abierta de
/// forma normal (no el agente) hace que macOS muestre el aviso de permiso.
pub fn ask_notification_permission() {
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::NSError;
    use objc2_user_notifications::{UNAuthorizationOptions, UNUserNotificationCenter};
    let center = UNUserNotificationCenter::currentNotificationCenter();
    let done = RcBlock::new(|granted: Bool, e: *mut NSError| {
        let why = unsafe { e.as_ref() }.map(|e| e.localizedDescription().to_string()).unwrap_or_default();
        eprintln!("{} permiso de notificaciones: {} {why}", fmt_local(now()), if granted.as_bool() { "concedido" } else { "denegado" });
    });
    center.requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &done,
    );
}

/// `None` si no se pudo ni preguntar; `Some(enviada)` si macOS respondió.
/// Necesita que la app esté firmada con un certificado (no «ad-hoc»): ver bundle.sh.
fn notify_native(msg: &str) -> Option<bool> {
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest, UNNotificationSound,
        UNUserNotificationCenter,
    };
    use std::sync::mpsc;
    let center = UNUserNotificationCenter::currentNotificationCenter();
    // La primera vez macOS pregunta si iPodKit puede enviar notificaciones.
    let (tx, rx) = mpsc::channel::<bool>();
    let auth = RcBlock::new(move |granted: Bool, e: *mut NSError| {
        if let Some(e) = unsafe { e.as_ref() } {
            eprintln!("{} notificaciones: {}", fmt_local(now()), e.localizedDescription());
        }
        let _ = tx.send(granted.as_bool());
    });
    center.requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &auth,
    );
    let granted = rx.recv_timeout(Duration::from_secs(60)).ok()?;
    if !granted {
        return Some(false);
    }
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str("iPodKit"));
    content.setBody(&NSString::from_str(msg));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    let id = NSString::from_str(&format!("ipodkit-{}-{}", now(), std::process::id()));
    let req = UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None);
    let (tx2, rx2) = mpsc::channel::<bool>();
    let done = RcBlock::new(move |e: *mut NSError| {
        let _ = tx2.send(e.is_null());
    });
    center.addNotificationRequest_withCompletionHandler(&req, Some(&done));
    Some(rx2.recv_timeout(Duration::from_secs(10)).unwrap_or(false))
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn local_tm(t: i64) -> libc::tm {
    unsafe {
        let tt = t as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&tt, &mut tm);
        tm
    }
}

/// Desfase de la zona horaria local respecto a UTC, en segundos, para el instante `t`.
pub fn gmtoff(t: i64) -> i64 {
    local_tm(t).tm_gmtoff as i64
}

pub fn fmt_local(t: i64) -> String {
    let tm = local_tm(t);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min
    )
}

/// «hoy a las 13:10», «ayer a las 18:02», «7 dic a las 9:05».
pub fn fmt_when(t: i64) -> String {
    let tm = local_tm(t);
    let day = |x: &libc::tm| (x.tm_year, x.tm_yday);
    let hm = format!("{}:{:02}", tm.tm_hour, tm.tm_min);
    let n = now();
    if day(&tm) == day(&local_tm(n)) {
        format!("hoy a las {hm}")
    } else if day(&tm) == day(&local_tm(n - 86_400)) {
        format!("ayer a las {hm}")
    } else {
        const M: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
        format!("{} {} a las {hm}", tm.tm_mday, M[tm.tm_mon.clamp(0, 11) as usize])
    }
}

/// Paso en curso de una actualización, para que la ventana lo muestre. Vacío = terminado.
pub fn progress(msg: &str) {
    let p = data_dir().join("progress.txt");
    if msg.is_empty() {
        let _ = fs::remove_file(p);
    } else {
        let _ = fs::write(p, msg);
    }
}

pub fn read_progress() -> Option<String> {
    fs::read_to_string(data_dir().join("progress.txt")).ok().filter(|s| !s.is_empty())
}

/// «1 escucha», «3 escuchas».
pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub fn random(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    let _ = fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b));
    b
}

static DEADLINE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// Vigilante: si se supera el plazo fijado con `deadline`, el proceso termina
/// (un permiso sin responder o un disco colgado no deben bloquear al agente para siempre).
pub fn watchdog() {
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(1));
        let d = DEADLINE.load(std::sync::atomic::Ordering::Relaxed);
        if d > 0 && now() > d {
            eprintln!("{} tiempo agotado; salgo", fmt_local(now()));
            // Dejar dicho en la ventana qué se quedó a medias.
            let step = read_progress().unwrap_or_default();
            let msg = if step.contains("iPod") {
                "No se pudo leer el iPod a tiempo. Si macOS preguntó si iPodKit puede acceder a \
                 un volumen extraíble, pulsa «Permitir» y luego «Actualizar ahora»."
                    .to_string()
            } else if step.contains("Last.fm") {
                "Last.fm no respondió a tiempo; las escuchas siguen en cola.".to_string()
            } else {
                String::new()
            };
            if !msg.is_empty() {
                let _ = crate::config::update(|c| {
                    c.scrobble_error = msg.clone();
                    c.last_scrobble = now();
                });
            }
            progress("");
            std::process::exit(2);
        }
    });
}

pub fn deadline(secs: i64) {
    DEADLINE.store(now() + secs, std::sync::atomic::Ordering::Relaxed);
}

/// Evita que dos ejecuciones simultáneas (varios montajes seguidos) procesen lo mismo.
pub fn lock() -> Option<fs::File> {
    use std::os::fd::AsRawFd;
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data_dir().join("lock"))
        .ok()?;
    let r = unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    (r == 0).then_some(f)
}
