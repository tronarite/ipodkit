mod config;
mod covers;
mod ipod;
mod lastfm;
mod love;
mod lyrics;
mod matcher;
mod music;
mod scrobble;
mod singles;
mod spotify;
mod sync;
mod ui;
mod util;

use std::{fs, process::Command};
use util::{err, R};

const LABEL: &str = "com.ipodkit.agent";
const BUNDLE_ID: &str = "com.ipodkit.app";

const HELP: &str = "ipodkit — scrobbler de iPod y playlists de Spotify

  ipodkit ui                     abre la ventana (también al abrir iPodKit.app)
  ipodkit status                 estado: iPod, Last.fm, Spotify, cola pendiente
  ipodkit run                    todo: scrobble + playlists + Singles
  ipodkit sync [--dry-run]       solo playlists marcadas y Singles
  ipodkit add <url>… | --all     añade playlists de Spotify a la lista (marcadas)
  ipodkit import <url>… | --all  igual que add y además actualiza Música
  ipodkit playlists              tus playlists de Spotify (con Web API)
  ipodkit remove <url|id>        las quita de la lista (y de Música al sincronizar)
  ipodkit list                   playlists de Spotify configuradas
  ipodkit top [--dry-run]        solo «En bucle»: lo que más escuchas (Spotify + iPod)
  ipodkit lyrics [--all]         añade letras (playlists del iPod; --all: toda la biblioteca)
  ipodkit love                   valoraciones de 4–5 ★ del iPod → «Me encanta» en Last.fm
  ipodkit scrobble [--dry-run]   envía a Last.fm lo escuchado en el iPod
  ipodkit lastfm-setup <KEY> <SECRET>  tu API key de Last.fm (una vez; last.fm/api/account/create)
  ipodkit lastfm-login           conecta tu cuenta de Last.fm (una vez)
  ipodkit spotify-login <CLIENT_ID>   opcional: Web API (privadas; pide Premium)
  ipodkit notify-test [texto]    envía una notificación de prueba
  ipodkit install | uninstall    agente: todo automático al conectar el iPod (y cada 6 h)
";

fn main() {
    let argv0 = std::env::args().next().unwrap_or_default();
    let args: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with("-psn")).collect();
    let cmd = match args.first() {
        Some(c) => c.as_str(),
        None if argv0.contains(".app/Contents/MacOS/") => "ui",
        None => "help",
    };
    let rest = args.get(1..).unwrap_or(&[]);
    let dry = rest.iter().any(|a| a == "--dry-run" || a == "-n");
    let res = match cmd {
        "ui" => {
            ensure_agent();
            ui::run();
            Ok(())
        }
        "auto" => run_all(true),
        "run" => run_all(false),
        "sync" => sync_cmd(dry),
        "add" | "import" => add(rest, cmd == "import"),
        "remove" => remove(rest),
        "list" => list(),
        "love" => love_cmd(),
        "notify-test" => {
            util::notify(rest.first().map(String::as_str).unwrap_or("Las notificaciones de iPodKit funcionan."));
            Ok(())
        }
        "top" => top_cmd(dry),
        "lyrics" => lyrics_cmd(rest.iter().any(|a| a == "--all")),
        "scrobble" => scrobble_cmd(dry),
        "lastfm-login" => lastfm::login(),
        "lastfm-setup" => match (rest.first(), rest.get(1)) {
            (Some(k), Some(s)) => lastfm::setup(k.trim(), s.trim()),
            _ => Err("uso: ipodkit lastfm-setup <API_KEY> <SECRET>  (créalos en https://www.last.fm/api/account/create)".into()),
        },
        "spotify-login" => match rest.first().cloned().or_else(spotify::saved_client_id) {
            Some(id) => spotify::login(&id),
            None => Err("uso: ipodkit spotify-login <CLIENT_ID>".into()),
        },
        "playlists" => list_spotify_account(),
        "install" => install(),
        "uninstall" => uninstall(),
        "status" => status(),
        _ => {
            print!("{HELP}");
            Ok(())
        }
    };
    if let Err(e) = res {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn summary(r: &scrobble::Report) -> String {
    if r.new == 0 && r.sent == 0 && r.pending == 0 && r.too_old == 0 {
        return if r.too_short > 0 {
            format!("nada que enviar ({} de menos de 30 s, que Last.fm no admite)", util::plural(r.too_short, "escucha", "escuchas"))
        } else {
            "nada nuevo en el iPod".into()
        };
    }
    let mut s = format!(
        "{}, {} enviadas a Last.fm",
        util::plural(r.new, "escucha nueva", "escuchas nuevas"),
        r.sent
    );
    if r.ignored > 0 {
        s += &format!(", {} ignoradas por Last.fm", r.ignored);
    }
    if r.pending > 0 {
        s += &format!(", {} en cola", r.pending);
    }
    if r.too_old > 0 {
        s += &format!(", {} descartadas (más de 14 días)", r.too_old);
    }
    if r.too_short > 0 {
        s += &format!(", {} de menos de 30 s (Last.fm no las admite)", r.too_short);
    }
    if r.recovered > 0 {
        s += &format!(
            " ({} tras sincronizar con Finder: solo la última de cada canción)",
            util::plural(r.recovered, "recuperada", "recuperadas")
        );
    }
    s
}

/// `auto`: lo lanza launchd en cada montaje; sin iPod termina en milisegundos.
/// `run`: lo lanza la ventana o el usuario; funciona con o sin iPod.
/// Primero el scrobble (urgente: Finder borra el registro al sincronizar) y luego Música.
fn run_all(from_agent: bool) -> R<()> {
    util::watchdog();
    util::deadline(90);
    let mut vol = ipod::find();
    if from_agent && vol.is_none() {
        // launchd avisa de cualquier montaje. Si el iPod está enchufado pero su volumen aún
        // no se ve, esperar un poco: hay que leerlo antes de que Finder sincronice.
        let mut last = ipod::state();
        for _ in 0..40 {
            if matches!(last, ipod::State::Absent | ipod::State::Ready(_)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
            last = ipod::state();
        }
        match last {
            ipod::State::Ready(v) => vol = Some(v),
            ipod::State::Blocked(v) => {
                println!("{} iPod en {} sin permiso de lectura (Volúmenes extraíbles)", util::fmt_local(util::now()), v.display());
                return Ok(());
            }
            ipod::State::Unmounted => {
                println!("{} iPod enchufado pero sin montar", util::fmt_local(util::now()));
                return Ok(());
            }
            ipod::State::Absent => {
                // El agente también se ejecuta cada 6 h: avisar si hace mucho que no se conecta.
                scrobble::notify_if_stale();
                return Ok(());
            }
        }
    }
    let Some(_lock) = util::lock() else {
        println!("ya hay otra actualización en marcha");
        return Ok(());
    };
    let stamp = util::fmt_local(util::now());
    let mut notes = Vec::new();

    util::progress(if vol.is_some() { "Leyendo las escuchas del iPod…" } else { "Enviando escuchas pendientes…" });
    let rep = match &vol {
        Some(v) => scrobble::run(v, false),
        None => scrobble::flush(),
    };
    // Estado para la ventana: la última comprobación, el último envío real y el problema si lo hay.
    let t = util::now();
    let _ = config::update(|c| match &rep {
        Ok(r) => {
            if vol.is_some() || r.sent > 0 || r.note.is_some() {
                c.last_scrobble = t;
                c.last_scrobble_result = summary(r);
            }
            if r.sent > 0 {
                c.last_sent_at = t;
                c.last_sent_count = r.sent;
            }
            c.scrobble_error = r.note.clone().unwrap_or_default();
        }
        Err(e) => {
            c.last_scrobble = t;
            c.last_scrobble_result = String::new();
            c.scrobble_error = format!("no se pudo leer el iPod: {e}");
        }
    });
    match rep {
        Ok(r) => {
            println!("{stamp} {}", summary(&r));
            if r.sent > 0 {
                notes.push(format!("{} escuchas enviadas a Last.fm", r.sent));
            }
            if let Some(n) = r.note {
                println!("  aviso: {n}");
                notes.push(format!("Last.fm: {n}"));
            }
        }
        Err(e) => {
            println!("{stamp} error del iPod: {e}");
            notes.push(format!("Error al leer el iPod: {e}"));
        }
    }

    util::deadline(900);
    if let Some(v) = &vol {
        util::progress("Pasando tus valoraciones a «Me encanta»…");
        match love::run(&config::load(), v) {
            Ok(Some(s)) => {
                println!("{stamp} {s}");
                notes.push(s);
            }
            Ok(None) => {}
            Err(e) => println!("{stamp} «Me encanta»: {e}"),
        }
    }
    util::progress("Actualizando playlists en Música…");
    let synced = sync::run(false, &mut |l| println!("{l}"));
    util::progress("");
    match synced {
        Ok(s) => {
            println!("{stamp} {s}");
            if s.contains('+') || s.contains('−') || s.contains("actualizadas") && !s.contains(", 0 actualizadas") {
                notes.push(s);
            }
        }
        Err(e) => {
            println!("{stamp} error de Música: {e}");
            notes.push(format!("Música: {e}"));
        }
    }
    if from_agent && !notes.is_empty() {
        util::notify(&notes.join(" · "));
    }
    Ok(())
}

fn sync_cmd(dry: bool) -> R<()> {
    let _lock = util::lock().ok_or("ya hay otra actualización en marcha")?;
    let s = sync::run(dry, &mut |l| println!("{l}"))?;
    println!("{s}");
    if dry {
        println!("(simulación: no se ha cambiado nada en Música; puede que se haya abierto un momento)");
    }
    Ok(())
}

fn love_cmd() -> R<()> {
    let vol = ipod::find().ok_or("no hay ningún iPod conectado")?;
    match love::run(&config::load(), &vol)? {
        Some(s) => println!("{s}"),
        None => println!("Nada nuevo que marcar."),
    }
    Ok(())
}

fn top_cmd(dry: bool) -> R<()> {
    let _lock = util::lock().ok_or("ya hay otra actualización en marcha")?;
    let cfg = config::load();
    let s = sync::with_library(|lib| sync::top(&cfg, lib, dry, &mut |l| println!("{l}")))?;
    println!("{s}");
    Ok(())
}

fn lyrics_cmd(all: bool) -> R<()> {
    let _lock = util::lock().ok_or("ya hay otra actualización en marcha")?;
    let cfg = config::load();
    let s = sync::with_library(|_| {
        let targets = sync::managed_tracks(&cfg);
        lyrics::run(if all { None } else { Some(&targets) }, if all { 500 } else { 200 }, &mut |l| println!("{l}"))
    })?;
    println!("{s}");
    Ok(())
}

fn add(rest: &[String], then_sync: bool) -> R<()> {
    let mut ids = Vec::new();
    if rest.iter().any(|a| a == "--all") {
        if !spotify::logged_in() {
            return Err("--all necesita la Web API: ipodkit spotify-login <CLIENT_ID>".into());
        }
        ids.extend(spotify::my_playlists()?.into_iter().map(|p| p.0));
    }
    for a in rest.iter().filter(|a| !a.starts_with('-')) {
        ids.push(spotify::parse_id(a).ok_or_else(|| format!("no reconozco «{a}» como playlist de Spotify"))?);
    }
    if ids.is_empty() {
        return Err("uso: ipodkit add <url de playlist>…".into());
    }
    config::update(|c| {
        for id in &ids {
            match c.spotify.iter_mut().find(|e| &e.id == id) {
                Some(e) => {
                    e.enabled = true;
                    e.removed = false;
                }
                None => c.spotify.push(config::SpEntry { id: id.clone(), enabled: true, ..Default::default() }),
            }
        }
    })?;
    println!("{} playlist(s) en la lista.", ids.len());
    if then_sync { sync_cmd(rest.iter().any(|a| a == "--dry-run")) } else { Ok(()) }
}

fn remove(rest: &[String]) -> R<()> {
    let id = rest
        .first()
        .and_then(|a| spotify::parse_id(a).or_else(|| Some(a.clone())))
        .ok_or("uso: ipodkit remove <url|id>")?;
    config::update(|c| {
        if let Some(e) = c.spotify.iter_mut().find(|e| e.id == id) {
            e.removed = true;
            e.enabled = false;
        }
        c.spotify.retain(|e| !(e.removed && e.music_pid.is_empty()));
    })?;
    println!("Quitada; su playlist de Música se borrará en la próxima sincronización.");
    Ok(())
}

fn list() -> R<()> {
    let c = config::load();
    for e in &c.spotify {
        println!(
            "[{}] {}  {}  {}/{}{}",
            if e.enabled { "x" } else { " " },
            e.id,
            if e.name.is_empty() { "(pendiente)" } else { &e.name },
            e.matched,
            e.total,
            if e.error.is_empty() { String::new() } else { format!("  ⚠ {}", e.error) }
        );
    }
    let dir = c.singles_dir.replace(&*util::home().to_string_lossy(), "~");
    println!("Singles: {} → «{}» ({})", dir, c.singles_playlist, if c.singles_enabled { "activo" } else { "desactivado" });
    Ok(())
}

fn scrobble_cmd(dry: bool) -> R<()> {
    let _lock = util::lock().ok_or("ya hay otra ejecución en marcha")?;
    let r = match ipod::find() {
        Some(vol) => {
            println!("iPod en {}", vol.display());
            scrobble::run(&vol, dry)?
        }
        None if dry => return Err("no hay ningún iPod conectado".into()),
        None => {
            println!("No hay iPod conectado; envío solo lo que quedó en cola.");
            scrobble::flush()?
        }
    };
    if dry {
        println!("(simulación: no se ha enviado ni guardado nada)");
    }
    println!("{}", summary(&r));
    if let Some(n) = r.note {
        println!("Aviso: {n}");
    }
    Ok(())
}

fn status() -> R<()> {
    match ipod::state() {
        ipod::State::Ready(v) => println!("iPod:     conectado en {}", v.display()),
        ipod::State::Blocked(v) => println!("iPod:     montado en {} pero sin permiso de lectura", v.display()),
        ipod::State::Unmounted => println!("iPod:     enchufado pero sin montar"),
        ipod::State::Absent => println!("iPod:     no conectado"),
    }
    let yn = |b: bool| if b { "sí" } else { "no" };
    println!(
        "Last.fm:  claves {} · sesión {}",
        yn(util::kc_get("lastfm_api_key").is_some()),
        yn(util::kc_get("lastfm_session").is_some())
    );
    println!(
        "Spotify:  Web API {} · permiso de escuchas {}",
        yn(spotify::logged_in()),
        yn(spotify::can_read_listening())
    );
    println!("Cola:     {} escuchas pendientes", scrobble::load_queue().len());
    println!("Agente:   {}", yn(agent_plist().is_file()));
    let c = config::load();
    if c.last_sent_at > 0 {
        println!("Envío:    {} ({})", util::plural(c.last_sent_count, "escucha", "escuchas"), util::fmt_when(c.last_sent_at));
    }
    if !c.scrobble_error.is_empty() {
        println!("Aviso:    {}", c.scrobble_error);
    }
    if let Some(w) = scrobble::stale_warning() {
        println!("Aviso:    {w}");
    }
    if c.last_sync > 0 {
        println!("Música:   {} — {}", util::fmt_local(c.last_sync), c.last_result);
    }
    Ok(())
}

fn list_spotify_account() -> R<()> {
    if !spotify::logged_in() {
        return Err("necesita la Web API: ipodkit spotify-login <CLIENT_ID>".into());
    }
    for (id, name, n, _) in spotify::my_playlists()? {
        println!("{id}  {n:>4}  {name}");
    }
    Ok(())
}

/// Al abrir la app (p. ej. recién copiada desde el DMG), instala o corrige el agente que la
/// lanza al conectar el iPod si falta o apunta a otra copia de la app.
fn ensure_agent() {
    if util::demo() {
        return;
    }
    let Ok(exe) = std::env::current_exe().and_then(fs::canonicalize) else { return };
    if !exe.to_string_lossy().contains(".app/Contents/MacOS/") {
        return;
    }
    let current = fs::read_to_string(agent_plist()).unwrap_or_default();
    if !current.contains(&*xml(&exe.to_string_lossy())) {
        if let Err(e) = install() {
            eprintln!("No se pudo instalar el agente: {e}");
        }
    }
}

fn agent_plist() -> std::path::PathBuf {
    util::home().join(format!("Library/LaunchAgents/{LABEL}.plist"))
}

fn uid() -> String {
    unsafe { libc::getuid() }.to_string()
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn install() -> R<()> {
    // Ruta real (sin enlaces simbólicos): así los permisos de macOS son los de iPodKit.app.
    let exe = fs::canonicalize(std::env::current_exe().map_err(err)?).map_err(err)?;
    let log = util::data_dir().join("agent.log");
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>AssociatedBundleIdentifiers</key><string>{BUNDLE_ID}</string>
  <key>ProgramArguments</key><array><string>{}</string><string>auto</string></array>
  <key>StartOnMount</key><true/>
  <key>StartInterval</key><integer>21600</integer>
  <key>RunAtLoad</key><true/>
  <key>Nice</key><integer>10</integer>
  <key>LowPriorityIO</key><true/>
  <key>StandardOutPath</key><string>{}</string>
  <key>StandardErrorPath</key><string>{}</string>
</dict>
</plist>
"#,
        xml(&exe.to_string_lossy()),
        xml(&log.to_string_lossy()),
        xml(&log.to_string_lossy())
    );
    let p = agent_plist();
    fs::create_dir_all(p.parent().unwrap()).map_err(err)?;
    fs::write(&p, plist).map_err(err)?;
    let _ = Command::new("/bin/launchctl").args(["bootout", &format!("gui/{}/{LABEL}", uid())]).output();
    let ok = Command::new("/bin/launchctl")
        .args(["bootstrap", &format!("gui/{}", uid()), &p.to_string_lossy()])
        .status()
        .map_err(err)?
        .success();
    if !ok {
        return Err("launchctl no pudo cargar el agente".into());
    }
    println!("Agente instalado ({}).\nRegistro: {}", exe.display(), log.display());
    Ok(())
}

fn uninstall() -> R<()> {
    let _ = Command::new("/bin/launchctl").args(["bootout", &format!("gui/{}/{LABEL}", uid())]).output();
    let _ = fs::remove_file(agent_plist());
    println!("Agente desinstalado.");
    Ok(())
}
