//! Ventana nativa (AppKit). Se cierra del todo al cerrar la ventana: nada queda residente.
//! Las tareas lentas (Música, Spotify, iPod, Last.fm) se hacen en un proceso hijo
//! (`ipodkit run`, `lastfm-login`, `spotify-login`), así la ventana nunca se bloquea.
#![allow(unused_unsafe)]

use crate::{config, covers, ipod, love, scrobble, spotify, sync, util};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSApplication, NSBox, NSBoxType, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType,
    NSBezierPath, NSButton, NSColor, NSControlSize, NSFont, NSFontWeightSemibold, NSImage, NSImageScaling,
    NSImageView, NSLineBreakMode,
    NSLayoutAttribute, NSLayoutConstraintOrientation, NSMenu, NSMenuItem, NSResponder, NSScrollView,
    NSStackView, NSStackViewDistribution, NSStackViewGravity, NSSwitch, NSTextAlignment, NSTextField, NSUserInterfaceLayoutOrientation, NSView, NSWindow,
    NSWindowStyleMask, NSWindowTitleVisibility, NSWorkspace, NSWorkspaceDidMountNotification,
    NSWorkspaceDidUnmountNotification,
};
use objc2_foundation::{
    NSEdgeInsets, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSTimer,
};
use std::cell::{Cell, OnceCell, RefCell};
use std::process::{Child, Command, Stdio};

const MARGIN: f64 = 24.0;

fn ns(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

// Vista con el origen arriba, para que la lista empiece en lo alto del área desplazable.
define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IPKFlippedView"]
    struct FlippedView;

    impl FlippedView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

// Tarjeta redondeada; se dibuja con colores del sistema, así respeta el modo claro/oscuro.
define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IPKCardView"]
    struct CardView;

    impl CardView {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let b = self.bounds();
            let r = NSRect::new(
                NSPoint::new(b.origin.x + 0.5, b.origin.y + 0.5),
                NSSize::new(b.size.width - 1.0, b.size.height - 1.0),
            );
            let p = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, 12.0, 12.0);
            NSColor::controlBackgroundColor().setFill();
            p.fill();
            NSColor::separatorColor().setStroke();
            p.setLineWidth(1.0);
            p.stroke();
        }
    }
);

#[derive(Default)]
pub struct Ivars {
    window: OnceCell<Retained<NSWindow>>,
    list: OnceCell<Retained<NSStackView>>,
    field: OnceCell<Retained<NSTextField>>,
    status: OnceCell<Retained<NSTextField>>,
    button: OnceCell<Retained<NSButton>>,
    lfm_dot: OnceCell<Retained<NSTextField>>,
    lfm_text: OnceCell<Retained<NSTextField>>,
    ipod_dot: OnceCell<Retained<NSTextField>>,
    ipod_text: OnceCell<Retained<NSTextField>>,
    last_text: OnceCell<Retained<NSTextField>>,
    lastfm_button: OnceCell<Retained<NSButton>>,
    spotify_dot: OnceCell<Retained<NSTextField>>,
    spotify_text: OnceCell<Retained<NSTextField>>,
    spotify_button: OnceCell<Retained<NSButton>>,
    /// Subtítulo de «En bucle» (cuántas canciones, o qué falta).
    top_sub: OnceCell<Retained<NSTextField>>,
    /// Subtítulos de Redescubre, Recién añadidas y Sin escuchar.
    auto_subs: OnceCell<Vec<Retained<NSTextField>>>,
    love_sub: OnceCell<Retained<NSTextField>>,
    ids: RefCell<Vec<String>>,
    child: RefCell<Option<Child>>,
    /// Lanzar `run` cuando termine el proceso hijo actual (tras conectar una cuenta).
    run_after: Cell<bool>,
    timer: OnceCell<Retained<NSTimer>>,
    /// Otra actualización (el agente) tiene el candado: refrescar cuando lo suelte.
    waiting: Cell<bool>,
    /// Estado de la carpeta de portadas cuando se dibujó la lista.
    covers_seen: Cell<i64>,
    /// Modificación de config.json ya reflejada en la ventana.
    config_seen: Cell<i64>,
    /// Estado del iPod mostrado (ver `ipod_key`); 255 = aún sin mirar.
    ipod_seen: Cell<u8>,
    warn_text: OnceCell<Retained<NSTextField>>,
    ticks: Cell<u32>,
    /// Lista «Últimas escuchas».
    recent: OnceCell<Retained<NSStackView>>,
    profile_button: OnceCell<Retained<NSButton>>,
    /// Último paso de progreso mostrado.
    progress_seen: RefCell<String>,
    /// Cuándo empezó el paso mostrado (para avisar si se queda parado).
    progress_since: Cell<i64>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IPKController"]
    #[ivars = Ivars]
    pub struct Controller;

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish(&self, _n: &NSNotification) {
            if !util::demo() {
                util::ask_notification_permission();
            }
            self.build();
            self.start_run();
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    impl Controller {
        #[unsafe(method(toggle:))]
        fn toggle(&self, sender: &AnyObject) {
            let (tag, on) = tag_state(sender);
            let Some(id) = self.ivars().ids.borrow().get(tag).cloned() else { return };
            let _ = config::update(|c| {
                if let Some(e) = c.spotify.iter_mut().find(|e| e.id == id) {
                    e.enabled = on;
                }
            });
            self.set_status("Cambios guardados. Pulsa «Actualizar ahora» para aplicarlos en Música.");
        }

        #[unsafe(method(remove:))]
        fn remove(&self, sender: &AnyObject) {
            let (tag, _) = tag_state(sender);
            let Some(id) = self.ivars().ids.borrow().get(tag).cloned() else { return };
            let _ = config::update(|c| {
                if let Some(e) = c.spotify.iter_mut().find(|e| e.id == id) {
                    e.removed = true;
                    e.enabled = false;
                }
                c.spotify.retain(|e| !(e.removed && e.music_pid.is_empty()));
            });
            self.rebuild_list();
            self.set_status("Quitada de la lista.");
        }

        /// Interruptores de «Playlists automáticas» y «Me encanta» (la etiqueta dice cuál).
        #[unsafe(method(toggleFlag:))]
        fn toggle_flag(&self, sender: &AnyObject) {
            let (tag, on) = tag_state(sender);
            let _ = config::update(|c| match tag {
                0 => c.top_enabled = on,
                1 => c.redisc_enabled = on,
                2 => c.recent_enabled = on,
                3 => c.unplayed_enabled = on,
                4 => c.singles_enabled = on,
                5 => c.lyrics_enabled = on,
                6 => c.love_enabled = on,
                7 => c.love_spotify = on,
                _ => c.singles_group = on,
            });
            self.refresh_info();
            let msg = match (tag, on) {
                (7, true) if !spotify::can_like() => "Reconecta Spotify (en Conexiones) para poder guardar en «Me gusta».",
                (6 | 7, true) => "Se aplicará la próxima vez que conectes el iPod.",
                (0..=4, false) => "Esa playlist se quitará de Música en la próxima actualización (las canciones se quedan).",
                (8, _) => "Se aplicará en la próxima actualización (⌘R) y llegará al iPod al sincronizar con Finder.",
                (_, true) => "Se aplicará en la próxima actualización (⌘R).",
                _ => "",
            };
            if !msg.is_empty() {
                self.set_status(msg);
            }
        }

        #[unsafe(method(add:))]
        fn add(&self, _sender: &AnyObject) {
            let field = self.ivars().field.get().unwrap();
            let text = field.stringValue().to_string();
            // Se pueden pegar varios enlaces a la vez (separados por espacios, comas o líneas).
            let ids: Vec<String> = text
                .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
                .filter_map(spotify::parse_id)
                .collect();
            if ids.is_empty() {
                self.set_status("No veo ningún enlace de playlist de Spotify (open.spotify.com/playlist/…).");
                return;
            }
            let _ = config::update(|c| {
                for id in &ids {
                    match c.spotify.iter_mut().find(|e| &e.id == id) {
                        Some(e) => {
                            e.enabled = true;
                            e.removed = false;
                        }
                        None => c.spotify.push(config::SpEntry { id: id.clone(), enabled: true, ..Default::default() }),
                    }
                }
            });
            field.setStringValue(&ns(""));
            self.rebuild_list();
            self.start_run();
        }

        #[unsafe(method(refresh:))]
        fn refresh(&self, _sender: &AnyObject) {
            self.start_run();
        }

        #[unsafe(method(openProfile:))]
        fn open_profile(&self, _sender: &AnyObject) {
            let u = config::load().lastfm_user;
            util::open(&if u.is_empty() { "https://www.last.fm".into() } else { format!("https://www.last.fm/user/{}", util::pct(&u)) });
        }

        #[unsafe(method(connectLastfm:))]
        fn connect_lastfm(&self, _sender: &AnyObject) {
            if !crate::lastfm::has_keys() {
                let Some((k, sec)) = self.ask_lastfm_keys() else { return };
                if let Err(e) = crate::lastfm::setup(&k, &sec) {
                    self.set_status(&format!("Last.fm: {e}"));
                    return;
                }
            }
            self.start_child(&["lastfm-login"], "Se ha abierto Last.fm en el navegador: pulsa «Permitir acceso».", true);
        }

        #[unsafe(method(connectSpotify:))]
        fn connect_spotify(&self, _sender: &AnyObject) {
            // Si ya se conectó antes, reconectar sin volver a pedir el Client ID.
            if spotify::saved_client_id().is_some() {
                self.start_child(&["spotify-login"], "Acepta el acceso en la página de Spotify que se ha abierto…", true);
            } else if let Some(id) = self.ask_client_id() {
                self.start_child(&["spotify-login", &id], "Acepta el acceso en la página de Spotify que se ha abierto…", true);
            }
        }

        /// macOS avisa al montar o expulsar un disco: mirar el iPod al momento.
        #[unsafe(method(volumesChanged:))]
        fn volumes_changed(&self, _n: &NSNotification) {
            self.refresh_ipod(true, false);
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _t: &AnyObject) {
            let iv = self.ivars();
            if iv.waiting.get() && util::lock().is_some() {
                iv.waiting.set(false);
                self.refresh_all();
            }
            // El iPod puede enchufarse sin montarse (o expulsarse sin desenchufarlo):
            // eso no genera aviso de montaje, así que se mira cada 2 s (IOKit, muy barato).
            let n = iv.ticks.get().wrapping_add(1);
            iv.ticks.set(n);
            // Modo demostración con IPODKIT_SNAPSHOT=ruta.png: guarda la ventana y sale.
            if util::demo() && n == 4 {
                if let Some(path) = std::env::var_os("IPODKIT_SNAPSHOT") {
                    self.snapshot(&path.to_string_lossy());
                    NSApplication::sharedApplication(self.mtm()).terminate(None);
                }
            }
            if n % 4 == 0 {
                self.refresh_ipod(true, false);
            }
            // La configuración cambia cuando el agente o el proceso hijo envían escuchas
            // o actualizan playlists: reflejarlo sin esperar a que terminen.
            let cs = config_stamp();
            if cs != iv.config_seen.get() {
                iv.config_seen.set(cs);
                self.refresh_info();
                if iv.child.borrow().is_some() || iv.waiting.get() {
                    self.rebuild_list();
                }
            }
            // Las portadas llegan mientras se actualiza: mostrarlas sin esperar al final.
            if covers_stamp() != iv.covers_seen.get() {
                self.rebuild_list();
            }
            // Paso en curso («Leyendo las escuchas del iPod…», «Enviando 3 escuchas…»).
            if iv.child.borrow().is_some() || iv.waiting.get() {
                if let Some(p) = util::read_progress() {
                    if *iv.progress_seen.borrow() != p {
                        self.set_status(&p);
                        iv.progress_seen.replace(p);
                        iv.progress_since.set(util::now());
                    } else if p.contains("iPod") && util::now() - iv.progress_since.get() == 6 {
                        // Leer el iPod tarda menos de un segundo: si se para, casi siempre es
                        // macOS esperando a que respondas el aviso de permiso.
                        self.set_status(&format!(
                            "{p} Si macOS pregunta si iPodKit puede acceder a un volumen extraíble, pulsa «Permitir»."
                        ));
                    }
                }
            }
            let finished = match self.ivars().child.borrow_mut().as_mut() {
                Some(ch) => match ch.try_wait() {
                    Ok(None) => None,
                    Ok(Some(st)) => Some(st.success()),
                    Err(_) => Some(false),
                },
                None => None,
            };
            let Some(ok) = finished else { return };
            self.ivars().child.replace(None);
            self.ivars().progress_seen.replace(String::new());
            self.ivars().button.get().unwrap().setEnabled(true);
            if ok && self.ivars().run_after.replace(false) {
                self.start_run();
                return;
            }
            self.ivars().run_after.set(false);
            self.refresh_all();
            if !ok {
                self.set_status(&format!("No se completó: {}", last_log_line()));
            }
        }
    }
);

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn tag_state(sender: &AnyObject) -> (usize, bool) {
    let tag: isize = unsafe { msg_send![sender, tag] };
    let state: isize = unsafe { msg_send![sender, state] };
    (tag.max(0) as usize, state == 1)
}

fn last_log_line() -> String {
    std::fs::read_to_string(util::data_dir().join("ui-run.log"))
        .ok()
        .and_then(|s| s.lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.trim().to_string()))
        .unwrap_or_else(|| "error desconocido".into())
}

// ---------- piezas de interfaz ----------
fn text(s: &str, size: f64, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&ns(s), mtm);
    l.setFont(Some(&NSFont::systemFontOfSize(size)));
    l
}

fn secondary(s: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let l = text(s, 12.0, mtm);
    l.setTextColor(Some(&NSColor::secondaryLabelColor()));
    l
}

/// Texto secundario de varias líneas que se ajusta al ancho disponible.
fn note(s: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let l = NSTextField::wrappingLabelWithString(&ns(s), mtm);
    l.setTextColor(Some(&NSColor::secondaryLabelColor()));
    l.setFont(Some(&NSFont::systemFontOfSize(12.0)));
    l
}

fn semibold(s: &str, size: f64, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&ns(s), mtm);
    l.setFont(Some(&NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightSemibold })));
    l
}

fn stack(vertical: bool, spacing: f64, mtm: MainThreadMarker) -> Retained<NSStackView> {
    let s = NSStackView::new(mtm);
    s.setOrientation(if vertical {
        NSUserInterfaceLayoutOrientation::Vertical
    } else {
        NSUserInterfaceLayoutOrientation::Horizontal
    });
    s.setSpacing(spacing);
    s.setAlignment(if vertical { NSLayoutAttribute::Leading } else { NSLayoutAttribute::CenterY });
    s
}

fn symbol(name: &str, size: f64, mtm: MainThreadMarker) -> Option<Retained<NSImageView>> {
    let img = NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(name), None)?;
    let v = NSImageView::imageViewWithImage(&img, mtm);
    v.setContentTintColor(Some(&NSColor::controlAccentColor()));
    v.widthAnchor().constraintEqualToConstant(size).setActive(true);
    v.heightAnchor().constraintEqualToConstant(size).setActive(true);
    Some(v)
}

/// Mismo ancho que `other` menos `inset`.
fn match_width(v: &NSView, other: &NSView, inset: f64) {
    v.widthAnchor().constraintEqualToAnchor_constant(&other.widthAnchor(), -inset).setActive(true);
}

/// Punto de estado (verde = bien, naranja = atención, gris = inactivo).
fn dot(mtm: MainThreadMarker) -> Retained<NSTextField> {
    let d = text("●", 11.0, mtm);
    d.setTextColor(Some(&NSColor::tertiaryLabelColor()));
    d
}

fn set_dot(d: &NSTextField, color: Retained<NSColor>) {
    d.setTextColor(Some(&color));
}

/// Portada de la playlist (esquinas redondeadas); un símbolo si aún no se ha descargado.
fn cover(e: &config::SpEntry, mtm: MainThreadMarker) -> Retained<NSImageView> {
    const SIZE: f64 = 36.0;
    let p = covers::path(&e.id, &e.image);
    let img = if !e.image.is_empty() && p.is_file() {
        unsafe { NSImage::initWithContentsOfFile(NSImage::alloc(), &ns(&p.to_string_lossy())) }
    } else {
        None
    };
    let iv = match img {
        Some(i) => {
            let iv = NSImageView::imageViewWithImage(&i, mtm);
            iv.setImageScaling(NSImageScaling::ScaleAxesIndependently);
            iv
        }
        None => {
            let sym = NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns("music.note.list"), None)
                .unwrap_or_else(NSImage::new);
            let iv = NSImageView::imageViewWithImage(&sym, mtm);
            iv.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
            iv
        }
    };
    iv.setWantsLayer(true);
    unsafe {
        let layer: Option<Retained<AnyObject>> = msg_send![&*iv, layer];
        if let Some(l) = layer {
            let _: () = msg_send![&*l, setCornerRadius: 6.0f64];
            let _: () = msg_send![&*l, setMasksToBounds: true];
        }
    }
    iv.widthAnchor().constraintEqualToConstant(SIZE).setActive(true);
    iv.heightAnchor().constraintEqualToConstant(SIZE).setActive(true);
    iv
}

/// Momento de la última escritura de config.json (ns).
fn config_stamp() -> i64 {
    std::fs::metadata(util::data_dir().join("config.json"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

/// Última modificación de la carpeta de portadas (para refrescar la lista cuando llegan).
fn covers_stamp() -> i64 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(util::data_dir().join("covers")).map(|m| m.mtime()).unwrap_or(0)
}

/// Tarjeta con cabecera (símbolo + título); devuelve la tarjeta y su pila interior.
fn card(sym: &str, title: &str, mtm: MainThreadMarker) -> (Retained<CardView>, Retained<NSStackView>) {
    let c: Retained<CardView> = unsafe { msg_send![CardView::alloc(mtm), init] };
    c.setTranslatesAutoresizingMaskIntoConstraints(false);
    let inner = stack(true, 10.0, mtm);
    inner.setEdgeInsets(NSEdgeInsets { top: 14.0, left: 16.0, bottom: 16.0, right: 16.0 });
    inner.setTranslatesAutoresizingMaskIntoConstraints(false);
    c.addSubview(&inner);
    inner.topAnchor().constraintEqualToAnchor(&c.topAnchor()).setActive(true);
    inner.bottomAnchor().constraintEqualToAnchor(&c.bottomAnchor()).setActive(true);
    inner.leadingAnchor().constraintEqualToAnchor(&c.leadingAnchor()).setActive(true);
    inner.trailingAnchor().constraintEqualToAnchor(&c.trailingAnchor()).setActive(true);
    let head = stack(false, 8.0, mtm);
    if let Some(s) = symbol(sym, 18.0, mtm) {
        head.addArrangedSubview(&s);
    }
    head.addArrangedSubview(&semibold(title, 14.0, mtm));
    inner.addArrangedSubview(&head);
    (c, inner)
}

impl Controller {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        unsafe { msg_send![super(this), init] }
    }

    fn target(&self) -> &AnyObject {
        self.as_ref()
    }

    fn button(&self, title: &str, action: Sel) -> Retained<NSButton> {
        let mtm = self.mtm();
        unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(self.target()), Some(action), mtm) }
    }

    fn checkbox(&self, title: &str, action: Sel, tag: usize, on: bool) -> Retained<NSButton> {
        let mtm = self.mtm();
        let b = unsafe { NSButton::checkboxWithTitle_target_action(&ns(title), Some(self.target()), Some(action), mtm) };
        b.setTag(tag as isize);
        b.setState(if on { 1 } else { 0 });
        b
    }

    /// Fila de «Playlists automáticas»: icono, título, subtítulo y un interruptor.
    fn auto_row(&self, sym: &str, title: &str, sub: &NSTextField, tag: usize, on: bool, tip: &str) -> Retained<NSStackView> {
        let mtm = self.mtm();
        let row = stack(false, 12.0, mtm);
        row.setEdgeInsets(NSEdgeInsets { top: 4.0, left: 0.0, bottom: 4.0, right: 0.0 });
        if let Some(icon) = symbol(sym, 20.0, mtm) {
            row.addArrangedSubview(&icon);
        }
        let texts = stack(true, 2.0, mtm);
        texts.addArrangedSubview(&semibold(title, 13.0, mtm));
        sub.setFont(Some(&NSFont::systemFontOfSize(11.0)));
        sub.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        sub.setContentCompressionResistancePriority_forOrientation(250.0, NSLayoutConstraintOrientation::Horizontal);
        texts.addArrangedSubview(sub);
        texts.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
        texts.setContentCompressionResistancePriority_forOrientation(250.0, NSLayoutConstraintOrientation::Horizontal);
        row.addArrangedSubview(&texts);
        let sw = NSSwitch::new(mtm);
        sw.setControlSize(NSControlSize::Small);
        sw.setState(if on { 1 } else { 0 });
        sw.setTag(tag as isize);
        unsafe {
            sw.setTarget(Some(self.target()));
            sw.setAction(Some(sel!(toggleFlag:)));
        }
        row.setToolTip(Some(&ns(tip)));
        row.addView_inGravity(&sw, NSStackViewGravity::Trailing);
        row
    }

    fn build(&self) {
        let mtm = self.mtm();
        let app = NSApplication::sharedApplication(mtm);
        build_menu(&app, mtm);

        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(960.0, 720.0));
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable
            | NSWindowStyleMask::FullSizeContentView;
        let win = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect,
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { win.setReleasedWhenClosed(false) };
        win.setTitle(&ns("iPodKit"));
        win.setTitlebarAppearsTransparent(true);
        win.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        win.setContentMinSize(NSSize::new(880.0, 640.0));

        let root = stack(true, 16.0, mtm);
        // «Fill»: el alto que sobra va a las columnas (y de ahí a la lista de Spotify).
        root.setDistribution(NSStackViewDistribution::Fill);
        root.setEdgeInsets(NSEdgeInsets { top: 36.0, left: MARGIN, bottom: 16.0, right: MARGIN });
        let full = |v: &NSView| match_width(v, &root, 2.0 * MARGIN);
        let cfg = config::load();

        // ---- Cabecera: icono y título a la izquierda; estado y botón principal a la derecha ----
        let header = stack(false, 14.0, mtm);
        if let Some(icon) = app.applicationIconImage() {
            let iv = NSImageView::imageViewWithImage(&icon, mtm);
            iv.widthAnchor().constraintEqualToConstant(52.0).setActive(true);
            iv.heightAnchor().constraintEqualToConstant(52.0).setActive(true);
            header.addArrangedSubview(&iv);
        }
        let titles = stack(true, 2.0, mtm);
        let t = NSTextField::labelWithString(&ns("iPodKit"), mtm);
        t.setFont(Some(&NSFont::boldSystemFontOfSize(22.0)));
        titles.addArrangedSubview(&t);
        titles.addArrangedSubview(&secondary("Tus escuchas a Last.fm y tus playlists al iPod nano", mtm));
        header.addArrangedSubview(&titles);
        let status = note("", mtm);
        status.setAlignment(NSTextAlignment::Right);
        status.setMaximumNumberOfLines(2);
        status.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
        status.setContentCompressionResistancePriority_forOrientation(250.0, NSLayoutConstraintOrientation::Horizontal);
        header.addArrangedSubview(&status);
        let refresh = self.button("Actualizar ahora", sel!(refresh:));
        refresh.setControlSize(NSControlSize::Large);
        refresh.setKeyEquivalent(&ns("\r"));
        header.addArrangedSubview(&refresh);
        root.addArrangedSubview(&header);
        full(&header);

        // ---- Dos columnas ----
        let cols = stack(false, 16.0, mtm);
        cols.setAlignment(NSLayoutAttribute::Top);
        cols.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Vertical);
        let left = stack(true, 16.0, mtm);
        left.widthAnchor().constraintEqualToConstant(330.0).setActive(true);
        let right = stack(true, 16.0, mtm);
        right.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
        right.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Vertical);
        cols.addArrangedSubview(&left);
        cols.addArrangedSubview(&right);
        right.heightAnchor().constraintEqualToAnchor(&cols.heightAnchor()).setActive(true);

        // Izquierda · Conexiones
        let (c1, in1) = card("link", "Conexiones", mtm);
        let status_row = |label: &str| {
            let row = stack(false, 8.0, mtm);
            let d = dot(mtm);
            let name = semibold(label, 13.0, mtm);
            name.widthAnchor().constraintEqualToConstant(58.0).setActive(true);
            let detail = text("", 12.0, mtm);
            detail.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            detail.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
            detail.setContentCompressionResistancePriority_forOrientation(250.0, NSLayoutConstraintOrientation::Horizontal);
            row.addArrangedSubview(&d);
            row.addArrangedSubview(&name);
            row.addArrangedSubview(&detail);
            (row, d, detail)
        };
        let small = |b: &NSButton| b.setControlSize(NSControlSize::Small);
        let (r2, ipod_dot, ipod_text) = status_row("iPod");
        in1.addArrangedSubview(&r2);
        match_width(&r2, &in1, 32.0);
        let (r1, lfm_dot, lfm_text) = status_row("Last.fm");
        let lfm_btn = self.button("Conectar", sel!(connectLastfm:));
        small(&lfm_btn);
        r1.addArrangedSubview(&lfm_btn);
        let prof = self.button("Ver perfil", sel!(openProfile:));
        small(&prof);
        r1.addArrangedSubview(&prof);
        in1.addArrangedSubview(&r1);
        match_width(&r1, &in1, 32.0);
        let (r3, sp_dot, sp_text) = status_row("Spotify");
        let sp_btn = self.button("Conectar…", sel!(connectSpotify:));
        small(&sp_btn);
        r3.addArrangedSubview(&sp_btn);
        in1.addArrangedSubview(&r3);
        match_width(&r3, &in1, 32.0);
        let sep = NSBox::new(mtm);
        sep.setBoxType(NSBoxType::Separator);
        in1.addArrangedSubview(&sep);
        match_width(&sep, &in1, 32.0);
        let love_sub = secondary("", mtm);
        let r_love = self.auto_row(
            "heart.fill",
            "Me encanta",
            &love_sub,
            6,
            cfg.love_enabled,
            "Las canciones que valores con 4 o 5 estrellas en el iPod se marcan como «Me encanta» en \
             Last.fm al conectarlo. Si las bajas a 1–3 estrellas, se desmarcan.",
        );
        in1.addArrangedSubview(&r_love);
        match_width(&r_love, &in1, 32.0);
        let like_box = self.checkbox("También «Me gusta» en Spotify", sel!(toggleFlag:), 7, cfg.love_spotify);
        like_box.setControlSize(NSControlSize::Small);
        like_box.setFont(Some(&NSFont::systemFontOfSize(11.0)));
        let like_row = stack(false, 0.0, mtm);
        like_row.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 32.0, bottom: 0.0, right: 0.0 });
        like_row.addArrangedSubview(&like_box);
        in1.addArrangedSubview(&like_row);
        let warn = note("", mtm);
        warn.setTextColor(Some(&NSColor::systemOrangeColor()));
        in1.addArrangedSubview(&warn);
        match_width(&warn, &in1, 32.0);
        c1.setContentHuggingPriority_forOrientation(750.0, NSLayoutConstraintOrientation::Vertical);
        left.addArrangedSubview(&c1);
        match_width(&c1, &left, 0.0);

        // Izquierda · Últimas escuchas
        let (c4, in4) = card("waveform", "Últimas escuchas", mtm);
        let last = note("", mtm);
        last.setFont(Some(&NSFont::systemFontOfSize(11.0)));
        in4.addArrangedSubview(&last);
        match_width(&last, &in4, 32.0);
        let recent = stack(true, 5.0, mtm);
        in4.addArrangedSubview(&recent);
        match_width(&recent, &in4, 32.0);
        c4.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Vertical);
        left.addArrangedSubview(&c4);
        match_width(&c4, &left, 0.0);
        left.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Vertical);
        left.heightAnchor().constraintEqualToAnchor(&cols.heightAnchor()).setActive(true);
        // El resto de «Últimas escuchas» queda abajo, no repartido entre las filas.
        let filler = NSView::new(mtm);
        filler.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Vertical);
        in4.addArrangedSubview(&filler);

        // Derecha · Playlists automáticas
        let (c3, in3) = card("sparkles", "Playlists automáticas", mtm);
        let top_sub = secondary("", mtm);
        let subs: Vec<Retained<NSTextField>> = (0..3).map(|_| secondary("", mtm)).collect();
        let dir = cfg.singles_dir.replace(&util::home().to_string_lossy().to_string(), "~");
        let singles_sub = secondary(&dir, mtm);
        let lyr_sub = secondary("Las añade si faltan", mtm);
        let cells = [
            self.auto_row("repeat", "En bucle", &top_sub, 0, cfg.top_enabled,
                "Lo que más escuchas últimamente: tus más escuchadas en Spotify (unas 4 semanas), tus \
                 últimas escuchas allí y lo que pones en el iPod. Se rehace en cada actualización."),
            self.auto_row("arrow.counterclockwise", "Redescubre", &subs[0], 1, cfg.redisc_enabled,
                "Canciones que ponías bastante y llevas al menos un mes sin poner; primero las más escuchadas."),
            self.auto_row("sparkle", "Recién añadidas", &subs[1], 2, cfg.recent_enabled,
                "Lo último que ha entrado en tu biblioteca de Música (Singles incluidos)."),
            self.auto_row("circle.dashed", "Sin escuchar", &subs[2], 3, cfg.unplayed_enabled,
                "Lo que tienes y nunca has puesto, empezando por lo más nuevo."),
            self.auto_row("folder", &cfg.singles_playlist, &singles_sub, 4, cfg.singles_enabled,
                &format!("Todo lo que haya en {dir}. Lo que borres de la carpeta sale de la playlist.")),
            self.auto_row("quote.bubble", "Letras", &lyr_sub, 5, cfg.lyrics_enabled,
                "Busca en LRCLIB la letra de las canciones de estas playlists que no la tengan. \
                 Nunca pisa una letra existente. Llegan al iPod al sincronizar con Finder."),
        ];
        let grid = stack(true, 6.0, mtm);
        for pair in cells.chunks(2) {
            let line = stack(false, 24.0, mtm);
            line.setDistribution(NSStackViewDistribution::FillEqually);
            for c in pair {
                line.addArrangedSubview(c);
            }
            grid.addArrangedSubview(&line);
            match_width(&line, &grid, 0.0);
        }
        in3.setContentHuggingPriority_forOrientation(750.0, NSLayoutConstraintOrientation::Vertical);
        c3.setContentHuggingPriority_forOrientation(750.0, NSLayoutConstraintOrientation::Vertical);
        in3.addArrangedSubview(&grid);
        match_width(&grid, &in3, 32.0);
        let group_box = self.checkbox("Agrupar los Singles en un solo álbum", sel!(toggleFlag:), 8, cfg.singles_group);
        group_box.setControlSize(NSControlSize::Small);
        group_box.setFont(Some(&NSFont::systemFontOfSize(11.0)));
        group_box.setToolTip(Some(&ns(
            "Pone las canciones de la carpeta en un único álbum, para que no salgan como álbumes de una canción. \
             Cambia sus etiquetas; al desmarcarlo se recuperan.",
        )));
        in3.addArrangedSubview(&group_box);
        right.addArrangedSubview(&c3);
        match_width(&c3, &right, 0.0);

        // Derecha · Playlists de Spotify (ocupa el alto que quede)
        let (c2, in2) = card("music.note.list", "Playlists de Spotify", mtm);
        let intro = note(
            "Marca las que quieras en el iPod: se crean en Música con las canciones que ya tienes. \
             Al desmarcar, la playlist sale de Música y las canciones se quedan.",
            mtm,
        );
        intro.setFont(Some(&NSFont::systemFontOfSize(11.0)));
        in2.addArrangedSubview(&intro);
        match_width(&intro, &in2, 32.0);

        let scroll = NSScrollView::new(mtm);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setDrawsBackground(false);
        let doc: Retained<FlippedView> = unsafe { msg_send![FlippedView::alloc(mtm), init] };
        doc.setTranslatesAutoresizingMaskIntoConstraints(false);
        let list = stack(true, 2.0, mtm);
        list.setTranslatesAutoresizingMaskIntoConstraints(false);
        doc.addSubview(&list);
        scroll.setDocumentView(Some(&doc));
        let clip = scroll.contentView();
        doc.topAnchor().constraintEqualToAnchor(&clip.topAnchor()).setActive(true);
        doc.leadingAnchor().constraintEqualToAnchor(&clip.leadingAnchor()).setActive(true);
        doc.widthAnchor().constraintEqualToAnchor(&clip.widthAnchor()).setActive(true);
        list.topAnchor().constraintEqualToAnchor(&doc.topAnchor()).setActive(true);
        list.leadingAnchor().constraintEqualToAnchor(&doc.leadingAnchor()).setActive(true);
        list.trailingAnchor().constraintEqualToAnchor(&doc.trailingAnchor()).setActive(true);
        list.bottomAnchor().constraintEqualToAnchor(&doc.bottomAnchor()).setActive(true);
        in2.addArrangedSubview(&scroll);
        match_width(&scroll, &in2, 32.0);
        scroll.heightAnchor().constraintGreaterThanOrEqualToConstant(140.0).setActive(true);
        scroll.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Vertical);
        in2.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Vertical);
        c2.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Vertical);

        let row = stack(false, 8.0, mtm);
        let field = NSTextField::new(mtm);
        field.setPlaceholderString(Some(&ns("Pega enlaces de playlists públicas (puedes pegar varios)")));
        unsafe {
            field.setTarget(Some(self.target()));
            field.setAction(Some(sel!(add:)));
        }
        field.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
        row.addArrangedSubview(&field);
        row.addArrangedSubview(&self.button("Añadir", sel!(add:)));
        in2.addArrangedSubview(&row);
        match_width(&row, &in2, 32.0);
        right.addArrangedSubview(&c2);
        match_width(&c2, &right, 0.0);

        root.addArrangedSubview(&cols);
        full(&cols);

        let foot = note(
            "Todo ocurre solo al conectar el iPod: primero se envían tus escuchas a Last.fm y luego se \
             actualizan las playlists y las letras. Después sincroniza el iPod desde Finder.",
            mtm,
        );
        foot.setFont(Some(&NSFont::systemFontOfSize(11.0)));
        foot.setTextColor(Some(&NSColor::tertiaryLabelColor()));
        root.addArrangedSubview(&foot);
        full(&foot);

        win.setContentView(Some(&root));
        win.center();
        win.makeKeyAndOrderFront(None);
        app.activate();

        let iv = self.ivars();
        let _ = iv.list.set(list);
        let _ = iv.field.set(field);
        let _ = iv.status.set(status);
        let _ = iv.button.set(refresh);
        let _ = iv.lfm_dot.set(lfm_dot);
        let _ = iv.lfm_text.set(lfm_text);
        let _ = iv.ipod_dot.set(ipod_dot);
        let _ = iv.ipod_text.set(ipod_text);
        let _ = iv.last_text.set(last);
        let _ = iv.warn_text.set(warn);
        let _ = iv.recent.set(recent);
        let _ = iv.profile_button.set(prof);
        let _ = iv.spotify_dot.set(sp_dot);
        let _ = iv.spotify_text.set(sp_text);
        let _ = iv.spotify_button.set(sp_btn);
        let _ = iv.top_sub.set(top_sub);
        let _ = iv.auto_subs.set(subs);
        let _ = iv.love_sub.set(love_sub);
        iv.ipod_seen.set(255);
        iv.config_seen.set(config_stamp());
        unsafe {
            let nc = NSWorkspace::sharedWorkspace().notificationCenter();
            for name in [NSWorkspaceDidMountNotification, NSWorkspaceDidUnmountNotification] {
                nc.addObserver_selector_name_object(self.target(), sel!(volumesChanged:), Some(name), None);
            }
        }
        let _ = iv.lastfm_button.set(lfm_btn);
        let _ = iv.window.set(win);
        self.refresh_all();

        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                0.5,
                self.target(),
                sel!(tick:),
                None,
                true,
            )
        };
        let _ = iv.timer.set(timer);
    }

    /// Dibuja la ventana entera (con su barra de título) a la resolución de la pantalla y la
    /// guarda en PNG. Solo para las capturas de la documentación.
    fn snapshot(&self, path: &str) {
        use objc2_app_kit::NSBitmapImageFileType;
        use objc2_foundation::NSDictionary;
        let win = self.ivars().window.get().unwrap();
        let Some(content) = win.contentView() else { return };
        let view = unsafe { content.superview() }.unwrap_or(content);
        view.layoutSubtreeIfNeeded();
        let rect = view.bounds();
        let Some(rep) = view.bitmapImageRepForCachingDisplayInRect(rect) else { return };
        view.cacheDisplayInRect_toBitmapImageRep(rect, &rep);
        let props = NSDictionary::new();
        if let Some(data) = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) } {
            let _ = data.writeToFile_atomically(&ns(path), true);
        }
    }

    fn refresh_all(&self) {
        self.refresh_info();
        self.rebuild_list();
        self.show_last_result();
    }

    fn refresh_info(&self) {
        let iv = self.ivars();
        let c = config::load();
        let session = util::kc_get("lastfm_session").is_some();
        let (lfm_dot, lfm_text) = (iv.lfm_dot.get().unwrap(), iv.lfm_text.get().unwrap());
        if session {
            set_dot(lfm_dot, NSColor::systemGreenColor());
            lfm_text.setStringValue(&ns(&if c.lastfm_user.is_empty() {
                "conectado".to_string()
            } else {
                c.lastfm_user.clone()
            }));
        } else {
            set_dot(lfm_dot, NSColor::systemOrangeColor());
            lfm_text.setStringValue(&ns("sin conectar"));
        }
        iv.lastfm_button.get().unwrap().setHidden(session);
        iv.profile_button.get().unwrap().setHidden(!session);
        self.rebuild_recent();

        // Último envío real, última lectura del iPod y lo que quede en cola.
        let mut lines = Vec::new();
        if c.last_sent_at > 0 {
            lines.push(format!(
                "Último envío a Last.fm: {}, {}",
                util::plural(c.last_sent_count, "escucha", "escuchas"),
                util::fmt_when(c.last_sent_at)
            ));
        }
        if c.last_scrobble > 0 && !c.last_scrobble_result.is_empty() && c.last_scrobble != c.last_sent_at {
            lines.push(format!("Última lectura del iPod {}: {}", util::fmt_when(c.last_scrobble), c.last_scrobble_result));
        }
        let queue = scrobble::load_queue().len();
        if queue > 0 {
            lines.push(format!(
                "{} en cola: se enviarán en cuanto haya conexión con Last.fm.",
                util::plural(queue, "escucha", "escuchas")
            ));
        }
        if lines.is_empty() {
            lines.push("Aún no se ha enviado nada. Conecta el iPod para enviar lo que hayas escuchado.".into());
        }
        iv.last_text.get().unwrap().setStringValue(&ns(&lines.join("\n")));
        let warn = iv.warn_text.get().unwrap();
        let w = if c.scrobble_error.is_empty() { scrobble::stale_warning().unwrap_or_default() } else { c.scrobble_error.clone() };
        warn.setStringValue(&ns(&w));
        warn.setHidden(w.is_empty());
        if session && !c.scrobble_error.is_empty() {
            set_dot(lfm_dot, NSColor::systemOrangeColor());
        }

        self.refresh_ipod(false, true);

        // Spotify: conectado, conectado sin permiso de escuchas, o sin conectar.
        let (sp_dot, sp_text, sp_btn) = (iv.spotify_dot.get().unwrap(), iv.spotify_text.get().unwrap(), iv.spotify_button.get().unwrap());
        let (listen, logged) = (spotify::can_read_listening() && spotify::can_like(), spotify::logged_in());
        if listen {
            set_dot(sp_dot, NSColor::systemGreenColor());
            sp_text.setStringValue(&ns("conectado"));
        } else if logged {
            set_dot(sp_dot, NSColor::systemOrangeColor());
            sp_text.setStringValue(&ns("falta un permiso"));
            sp_text.setToolTip(Some(&ns("Reconecta para que «En bucle» pueda usar lo que escuchas en Spotify.")));
            sp_btn.setTitle(&ns("Reconectar"));
        } else {
            set_dot(sp_dot, NSColor::tertiaryLabelColor());
            sp_text.setStringValue(&ns("sin conectar"));
            sp_btn.setTitle(&ns("Conectar…"));
        }
        sp_btn.setHidden(listen);

        // «En bucle»: cuántas canciones tiene y de dónde salen.
        let n = util::read_json("top.json").and_then(|v| v["ids"].as_array().map(|a| a.len())).unwrap_or(0);
        let top_sub = iv.top_sub.get().unwrap();
        let (msg, warn_color) = if !c.top_enabled {
            ("Lo que más escuchas ahora".to_string(), false)
        } else if !spotify::can_read_listening() {
            ("Solo iPod: reconecta Spotify".to_string(), true)
        } else if n > 0 {
            (format!("{n} · Spotify + iPod"), false)
        } else {
            ("Spotify + iPod · al actualizar".to_string(), false)
        };
        top_sub.setStringValue(&ns(&msg));
        let col = if warn_color { NSColor::systemOrangeColor() } else { NSColor::secondaryLabelColor() };
        top_sub.setTextColor(Some(&col));
        let blurbs = ["lo que ya no pones", "lo último que entró", "lo que nunca has puesto"];
        for (i, sub) in iv.auto_subs.get().unwrap().iter().enumerate() {
            let k = sync::auto_count(sync::AUTO[i].0);
            sub.setStringValue(&ns(&if k > 0 { format!("{k} · {}", blurbs[i]) } else { capitalize(blurbs[i]) }));
        }
        let loved = love::count();
        iv.love_sub.get().unwrap().setStringValue(&ns(&if loved > 0 {
            format!("4–5 ★ → Last.fm · {}", util::plural(loved, "marcada", "marcadas"))
        } else {
            "4–5 ★ en el iPod → Last.fm".to_string()
        }));
    }

    /// Las últimas escuchas: en cola, enviadas o descartadas (y por qué).
    fn rebuild_recent(&self) {
        let mtm = self.mtm();
        let list = self.ivars().recent.get().unwrap();
        for v in list.arrangedSubviews().iter() {
            list.removeArrangedSubview(&v);
            v.removeFromSuperview();
        }
        const SHOW: usize = 8;
        let mut rows: Vec<(String, String, i64, String, String)> = Vec::new(); // estado, título, hora, detalle, ayuda
        let mut queue = scrobble::load_queue();
        queue.sort_by_key(|s| std::cmp::Reverse(s.ts));
        for s in queue.iter().take(SHOW) {
            rows.push(("cola".into(), format!("{} — {}", s.artist, s.track), s.ts, "en cola".into(),
                "Se enviará en cuanto haya conexión con Last.fm.".into()));
        }
        for h in scrobble::history().into_iter().take(SHOW.saturating_sub(rows.len())) {
            let detail = match h.status.as_str() {
                "enviada" => util::fmt_when(h.ts),
                "corta" => "no enviada: menos de 30 s".into(),
                "antigua" => "no enviada: demasiado antigua".into(),
                _ => "ignorada por Last.fm".into(),
            };
            rows.push((h.status, format!("{} — {}", h.artist, h.track), h.ts, detail, h.why));
        }
        if rows.is_empty() {
            list.addArrangedSubview(&secondary("Aquí verás lo que se envía a Last.fm cada vez que conectes el iPod.", mtm));
            return;
        }
        for (st, title, ts, detail, why) in rows {
            let row = stack(false, 6.0, mtm);
            let (sym, color) = match st.as_str() {
                "enviada" => ("checkmark.circle.fill", NSColor::systemGreenColor()),
                "cola" => ("clock", NSColor::secondaryLabelColor()),
                "corta" => ("minus.circle", NSColor::tertiaryLabelColor()),
                _ => ("exclamationmark.circle.fill", NSColor::systemOrangeColor()),
            };
            if let Some(icon) = symbol(sym, 13.0, mtm) {
                icon.setContentTintColor(Some(&color));
                row.addArrangedSubview(&icon);
            }
            let t = text(&title, 12.0, mtm);
            t.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            t.setContentCompressionResistancePriority_forOrientation(250.0, NSLayoutConstraintOrientation::Horizontal);
            t.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
            if st != "enviada" {
                t.setTextColor(Some(&NSColor::secondaryLabelColor()));
            }
            row.addArrangedSubview(&t);
            let d = secondary(&detail, mtm);
            d.setFont(Some(&NSFont::systemFontOfSize(11.0)));
            d.setContentCompressionResistancePriority_forOrientation(750.0, NSLayoutConstraintOrientation::Horizontal);
            row.addArrangedSubview(&d);
            let tip = if why.is_empty() { format!("{title}\n{}", util::fmt_when(ts)) } else { format!("{title}\n{why}") };
            let tip_ns = ns(&tip);
            row.setToolTip(Some(&tip_ns));
            list.addArrangedSubview(&row);
            match_width(&row, list, 0.0);
        }
    }

    /// Mira el iPod y actualiza su fila (si cambió, o siempre con `force`). Si acaba de
    /// quedar listo y `autorun`, lanza la actualización (o espera a la del agente).
    fn refresh_ipod(&self, autorun: bool, force: bool) {
        let iv = self.ivars();
        let st = ipod::state();
        let key = match &st {
            ipod::State::Absent => 0,
            ipod::State::Unmounted => 1,
            ipod::State::Blocked(_) => 2,
            ipod::State::Ready(_) => 3,
        };
        let prev = iv.ipod_seen.replace(key);
        if prev == key && !force {
            return;
        }
        let (color, text) = match &st {
            ipod::State::Ready(v) => (
                NSColor::systemGreenColor(),
                format!("conectado ({})", v.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
            ),
            ipod::State::Blocked(_) => (NSColor::systemOrangeColor(), "conectado, pero macOS no deja leerlo".into()),
            ipod::State::Unmounted => (NSColor::secondaryLabelColor(), "enchufado, sin montar".into()),
            ipod::State::Absent => (NSColor::tertiaryLabelColor(), "no conectado".into()),
        };
        set_dot(iv.ipod_dot.get().unwrap(), color);
        let t = iv.ipod_text.get().unwrap();
        t.setStringValue(&ns(&text));
        let tip = match &st {
            ipod::State::Blocked(_) => "Activa iPodKit en Ajustes del Sistema › Privacidad y seguridad › \
                                        Archivos y carpetas › Volúmenes extraíbles.",
            ipod::State::Unmounted => "Si lo has expulsado, ya puedes desenchufarlo. Si lo acabas de \
                                       conectar, espera a que aparezca en Finder.",
            _ => "",
        };
        let tip_ns = ns(tip);
        t.setToolTip(if tip.is_empty() { None } else { Some(&tip_ns) });
        if let ipod::State::Blocked(_) = st {
            let warn = iv.warn_text.get().unwrap();
            warn.setStringValue(&ns(&format!("No puedo leer el iPod. {tip}")));
            warn.setHidden(false);
        }
        // Recién conectado (o recién dado el permiso) con la ventana abierta.
        if autorun && key == 3 && prev != key && prev != 255 {
            self.start_run();
        }
    }

    fn rebuild_list(&self) {
        let mtm = self.mtm();
        let list = self.ivars().list.get().unwrap();
        self.ivars().covers_seen.set(covers_stamp());
        for v in list.arrangedSubviews().iter() {
            list.removeArrangedSubview(&v);
            v.removeFromSuperview();
        }
        let cfg = config::load();
        let mut entries: Vec<&config::SpEntry> = cfg.spotify.iter().filter(|e| !e.removed).collect();
        entries.sort_by_key(|e| !e.enabled); // marcadas primero
        let mut ids = Vec::new();
        for e in entries {
            let tag = ids.len();
            ids.push(e.id.clone());
            let row = stack(false, 10.0, mtm);
            row.setEdgeInsets(NSEdgeInsets { top: 4.0, left: 2.0, bottom: 4.0, right: 6.0 });
            row.addArrangedSubview(&cover(e, mtm));
            let name = if e.name.is_empty() { format!("Playlist {}", e.id) } else { e.name.clone() };
            row.addArrangedSubview(&self.checkbox(&name, sel!(toggle:), tag, e.enabled));
            let detail = if !e.error.is_empty() {
                format!("⚠︎ {}", e.error)
            } else if e.enabled && e.music_pid.is_empty() && e.matched == 0 {
                "se creará al actualizar".into()
            } else if e.enabled {
                let mut d = format!("{} de {} en tu biblioteca", e.matched, e.total);
                if e.truncated {
                    d += " · solo las 100 primeras";
                }
                d
            } else if e.total > 0 {
                format!("{} canciones", e.total)
            } else {
                String::new()
            };
            let dl = secondary(&detail, mtm);
            dl.setAlignment(NSTextAlignment::Right);
            dl.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
            if !e.error.is_empty() {
                dl.setTextColor(Some(&NSColor::systemOrangeColor()));
            }
            row.addArrangedSubview(&dl);
            if !e.from_account {
                let x = self.button("Quitar", sel!(remove:));
                x.setTag(tag as isize);
                x.setControlSize(NSControlSize::Small);
                row.addArrangedSubview(&x);
            }
            list.addArrangedSubview(&row);
            match_width(&row, list, 0.0);
        }
        if ids.is_empty() {
            let empty = secondary("Aún no hay playlists. Conecta Spotify (a la izquierda) o pega abajo enlaces de playlists.", mtm);
            list.addArrangedSubview(&empty);
        }
        self.ivars().ids.replace(ids);
    }

    fn set_status(&self, s: &str) {
        self.ivars().status.get().unwrap().setStringValue(&ns(s));
    }

    fn show_last_result(&self) {
        let c = config::load();
        if c.last_sync > 0 {
            self.set_status(&format!("Actualizado {}\n{}", util::fmt_when(c.last_sync), c.last_result));
        } else {
            self.set_status("Aún no se ha actualizado nada.");
        }
    }

    /// Pide la API key y el secreto de Last.fm (cada usuario usa los suyos).
    fn ask_lastfm_keys(&self) -> Option<(String, String)> {
        let mtm = self.mtm();
        loop {
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&ns("Conectar Last.fm"));
            alert.setInformativeText(&ns(
                "Solo hace falta una vez:\n\n\
                 1. Pulsa «Abrir Last.fm» y crea una cuenta de API (nombre y descripción cualquiera; \
                 el callback puede quedar vacío).\n\
                 2. Copia aquí la «API key» y el «Shared secret».",
            ));
            unsafe {
                alert.addButtonWithTitle(&ns("Guardar"));
                alert.addButtonWithTitle(&ns("Cancelar"));
                alert.addButtonWithTitle(&ns("Abrir Last.fm"));
            }
            let box_ = stack(true, 8.0, mtm);
            let field = |ph: &str| {
                let f = unsafe {
                    NSTextField::initWithFrame(
                        NSTextField::alloc(mtm),
                        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(320.0, 24.0)),
                    )
                };
                f.setPlaceholderString(Some(&ns(ph)));
                f.widthAnchor().constraintEqualToConstant(320.0).setActive(true);
                f
            };
            let (kf, sf) = (field("API key"), field("Shared secret"));
            box_.addArrangedSubview(&kf);
            box_.addArrangedSubview(&sf);
            box_.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(320.0, 56.0)));
            unsafe { alert.setAccessoryView(Some(&box_)) };
            alert.window().setInitialFirstResponder(Some(&kf));
            match unsafe { alert.runModal() } {
                1000 => {
                    return Some((
                        kf.stringValue().to_string().trim().to_string(),
                        sf.stringValue().to_string().trim().to_string(),
                    ))
                }
                1002 => util::open("https://www.last.fm/api/account/create"),
                _ => return None,
            }
        }
    }

    /// Pide el Client ID de Spotify con un diálogo; abre el panel de desarrollador si hace falta.
    fn ask_client_id(&self) -> Option<String> {
        let mtm = self.mtm();
        loop {
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&ns("Conectar Spotify"));
            alert.setInformativeText(&ns(
                "Solo hace falta una vez (Spotify exige Premium):\n\n\
                 1. Pulsa «Abrir panel» y crea una app (nombre y descripción cualquiera).\n\
                 2. En «Redirect URIs» añade:  http://127.0.0.1:8888/callback\n\
                 3. Marca «Web API», guarda y copia el «Client ID» aquí.",
            ));
            unsafe {
                alert.addButtonWithTitle(&ns("Conectar"));
                alert.addButtonWithTitle(&ns("Cancelar"));
                alert.addButtonWithTitle(&ns("Abrir panel"));
            }
            let field = unsafe {
                NSTextField::initWithFrame(
                    NSTextField::alloc(mtm),
                    NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(320.0, 24.0)),
                )
            };
            field.setPlaceholderString(Some(&ns("Client ID")));
            unsafe { alert.setAccessoryView(Some(&field)) };
            alert.window().setInitialFirstResponder(Some(&field));
            let r = unsafe { alert.runModal() };
            match r {
                1000 => {
                    let id = field.stringValue().to_string().trim().to_string();
                    if id.len() >= 20 && id.chars().all(|c| c.is_ascii_alphanumeric()) {
                        return Some(id);
                    }
                    self.set_status("Ese Client ID no parece válido (32 letras y números).");
                    return None;
                }
                1002 => util::open("https://developer.spotify.com/dashboard"),
                _ => return None,
            }
        }
    }

    fn start_child(&self, args: &[&str], msg: &str, run_after: bool) -> bool {
        if self.ivars().child.borrow().is_some() {
            return false;
        }
        let Ok(exe) = std::env::current_exe() else { return false };
        let mut cmd = Command::new(exe);
        cmd.args(args).stdin(Stdio::null());
        if let Ok(f) = std::fs::File::create(util::data_dir().join("ui-run.log")) {
            if let Ok(f2) = f.try_clone() {
                cmd.stdout(f).stderr(f2);
            }
        }
        match cmd.spawn() {
            Ok(ch) => {
                self.ivars().child.replace(Some(ch));
                self.ivars().run_after.set(run_after);
                self.ivars().button.get().unwrap().setEnabled(false);
                self.set_status(msg);
                true
            }
            Err(e) => {
                self.set_status(&format!("No se pudo iniciar: {e}"));
                false
            }
        }
    }

    fn start_run(&self) {
        if util::demo() {
            return; // modo demostración: nunca se toca Música ni el iPod
        }
        if self.ivars().child.borrow().is_some() {
            return;
        }
        if util::lock().is_none() {
            self.ivars().waiting.set(true);
            self.set_status("Actualizando en segundo plano (iPod recién conectado)…");
            return;
        }
        self.start_child(&["run"], "Actualizando… (Música puede abrirse en segundo plano)", false);
    }
}

fn menu_item(title: &str, action: Option<Sel>, key: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(title), action, &ns(key)) }
}

/// Menú mínimo: sin él no funcionan Cmd+Q ni Cmd+V en el campo de texto.
fn build_menu(app: &NSApplication, mtm: MainThreadMarker) {
    let bar = NSMenu::new(mtm);
    let app_item = NSMenuItem::new(mtm);
    let app_menu = NSMenu::new(mtm);
    app_menu.addItem(&menu_item("Salir de iPodKit", Some(sel!(terminate:)), "q", mtm));
    app_item.setSubmenu(Some(&app_menu));
    bar.addItem(&app_item);

    let edit_item = NSMenuItem::new(mtm);
    let edit = NSMenu::initWithTitle(NSMenu::alloc(mtm), &ns("Edición"));
    edit.addItem(&menu_item("Cortar", Some(sel!(cut:)), "x", mtm));
    edit.addItem(&menu_item("Copiar", Some(sel!(copy:)), "c", mtm));
    edit.addItem(&menu_item("Pegar", Some(sel!(paste:)), "v", mtm));
    edit.addItem(&menu_item("Seleccionar todo", Some(sel!(selectAll:)), "a", mtm));
    edit_item.setSubmenu(Some(&edit));
    bar.addItem(&edit_item);

    let w_item = NSMenuItem::new(mtm);
    let w = NSMenu::initWithTitle(NSMenu::alloc(mtm), &ns("Ventana"));
    w.addItem(&menu_item("Cerrar", Some(sel!(performClose:)), "w", mtm));
    w.addItem(&menu_item("Actualizar ahora", Some(sel!(refresh:)), "r", mtm));
    w_item.setSubmenu(Some(&w));
    bar.addItem(&w_item);
    app.setMainMenu(Some(&bar));
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("la ventana debe abrirse en el hilo principal");
    let app = NSApplication::sharedApplication(mtm);
    // Para las capturas: IPODKIT_APPEARANCE=dark|light fuerza el aspecto.
    if let Some(a) = std::env::var("IPODKIT_APPEARANCE").ok().filter(|_| util::demo()) {
        use objc2_app_kit::{NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua};
        let name = unsafe { if a == "dark" { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
        app.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    }
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let ctl = Controller::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*ctl)));
    app.run();
}
