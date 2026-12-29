//! Intégration à Windows : icône près de l'horloge, fenêtre, instance unique.
//! D'après `app.rs` d'OpenLinkHubWindows (CodeCat04, GPL-3.0).
//!
//! La fenêtre héberge WebView2, qui parle à `serveur::handle` dans le même processus.
//! Les instances se coordonnent par des objets Windows nommés (un mutex, deux
//! événements) : l'appli n'écoute sur aucun port.

use crate::{icon, serveur};
use cinnasync_core::appareil::Genre;
use cinnasync_core::commandes::{Commande, Etat};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Theme, Window, WindowBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, OpenMutexW, SetEvent, WaitForMultipleObjects, WaitForSingleObject, EVENT_MODIFY_STATE,
    INFINITE, SYNCHRONIZATION_SYNCHRONIZE,
};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

const URL: &str = "http://cinnasync.localhost/";

const INSTANCE_MUTEX: &str = "Local\\CinnaSync.Instance";
const SHOW_EVENT: &str = "Local\\CinnaSync.Show";
const STOP_EVENT: &str = "Local\\CinnaSync.Stop";

/// Coupe les fonctions d'Edge qui contacteraient Microsoft en arrière-plan.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
     --disable-background-networking --disable-component-update --disable-domain-reliability --no-pings";

#[derive(Debug)]
enum UserEvent {
    Menu(MenuEvent),
    Tray(TrayIconEvent),
    Show,
    /// Les réglages ont changé : remettre les coches du menu à jour.
    Etat,
    Quit,
}

static SHUTDOWN: AtomicBool = AtomicBool::new(false);
static PROXY: OnceLock<Mutex<EventLoopProxy<UserEvent>>> = OnceLock::new();

/// Ask the app to quit (tray menu, dashboard, Ctrl+C, `--stop`).
pub fn request_shutdown() {
    SHUTDOWN.store(true, Ordering::SeqCst);
    envoyer(UserEvent::Quit);
}

/// Prévient l'icône que les réglages ont changé.
pub fn etat_change() {
    envoyer(UserEvent::Etat);
}

fn envoyer(e: UserEvent) {
    if let Some(p) = PROXY.get() {
        let _ = p.lock().unwrap().send_event(e);
    }
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

// ---------------------------------------------------------------- single instance

/// Held for the life of the primary instance.
pub struct Instance {
    _mutex: HANDLE,
    show: HANDLE,
    stop: HANDLE,
}

unsafe impl Send for Instance {}

impl Instance {
    /// Become the primary instance, or `None` if CinnaSync is already running.
    pub fn acquire() -> Option<Instance> {
        unsafe {
            let mutex = CreateMutexW(std::ptr::null(), 1, wide(INSTANCE_MUTEX).as_ptr());
            if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
                if !mutex.is_null() {
                    CloseHandle(mutex);
                }
                return None;
            }
            let show = CreateEventW(std::ptr::null(), 0, 0, wide(SHOW_EVENT).as_ptr());
            let stop = CreateEventW(std::ptr::null(), 0, 0, wide(STOP_EVENT).as_ptr());
            Some(Instance { _mutex: mutex, show, stop })
        }
    }
}

fn signal(event: &str) -> bool {
    unsafe {
        let h = OpenEventW(EVENT_MODIFY_STATE, 0, wide(event).as_ptr());
        if h.is_null() {
            return false;
        }
        SetEvent(h);
        CloseHandle(h);
        true
    }
}

/// Un CinnaSync tourne-t-il déjà ?
pub fn deja_lance() -> bool {
    unsafe {
        let m = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide(INSTANCE_MUTEX).as_ptr());
        if m.is_null() {
            return false;
        }
        CloseHandle(m);
        true
    }
}

/// Bring the running instance's dashboard to the front.
pub fn show_running_instance() {
    signal(SHOW_EVENT);
}

/// Ask a running instance to quit and wait (up to 15 s) until it has exited, so its files
/// can be replaced and the devices are back in hardware mode. Used by the installer.
pub fn stop_running_instance() {
    if !signal(STOP_EVENT) {
        return; // not running
    }
    unsafe {
        let m = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide(INSTANCE_MUTEX).as_ptr());
        if !m.is_null() {
            // Returns WAIT_ABANDONED once the owning process exits.
            WaitForSingleObject(m, 15_000);
            CloseHandle(m);
        }
    }
    // The mutex is released as the process tears down; give it a moment to unlock the exe.
    std::thread::sleep(Duration::from_millis(500));
}

// ---------------------------------------------------------------- fenêtre et icône

fn theme(clair: bool) -> Theme {
    if clair { Theme::Light } else { Theme::Dark }
}

struct Fenetre {
    webview: WebView,
    window: Window,
}

fn ouvrir(target: &EventLoopWindowTarget<UserEvent>, context: &mut WebContext, clair: bool) -> Option<Fenetre> {
    let (rgba, size) = icon::rgba(32);
    let window = WindowBuilder::new()
        .with_title("CinnaSync")
        .with_inner_size(LogicalSize::new(1180.0, 820.0))
        .with_theme(Some(theme(clair)))
        .with_min_inner_size(LogicalSize::new(720.0, 560.0))
        .with_window_icon(tao::window::Icon::from_rgba(rgba, size, size).ok())
        .build(target)
        .map_err(|e| log::error!("Impossible d'ouvrir la fenêtre : {e}"))
        .ok()?;
    let webview = WebViewBuilder::new_with_web_context(context)
        .with_custom_protocol("cinnasync".into(), |_id, request| serveur::handle(request))
        .with_url(URL)
        .with_navigation_handler(|url| url.starts_with(URL))
        .with_new_window_req_handler(|_url, _features| NewWindowResponse::Deny)
        .with_devtools(cfg!(debug_assertions))
        .with_background_color(if clair { (247, 244, 254, 255) } else { (18, 13, 29, 255) })
        .with_additional_browser_args(if cfg!(debug_assertions) { format!("{BROWSER_ARGS} {}", std::env::var("CINNASYNC_NAVIGATEUR").unwrap_or_default()) } else { BROWSER_ARGS.into() })
        .with_default_context_menus(cfg!(debug_assertions))
        .build(&window)
        .map_err(|e| log::error!("Impossible de démarrer WebView2 ({e}). Le composant Microsoft Edge WebView2 est-il installé ?"))
        .ok()?;
    Some(Fenetre { webview, window })
}

struct Icone {
    tray: Option<TrayIcon>,
    menu: Menu,
    ouvrir: MenuItem,
    ambiances: Vec<(String, CheckMenuItem)>,
    eteindre: CheckMenuItem,
    batterie: MenuItem,
    quitter: MenuItem,
}

impl Icone {
    fn nouvelle(etat: &Etat) -> Icone {
        let ouvrir = MenuItem::new("Ouvrir CinnaSync", true, None);
        let eteindre = CheckMenuItem::new("Tout éteindre", true, false, None);
        let batterie = MenuItem::new("", false, None);
        let quitter = MenuItem::new("Quitter", true, None);
        let menu = Menu::new();
        let _ = menu.append_items(&[&ouvrir, &PredefinedMenuItem::separator()]);
        let _ = menu.append_items(&[&PredefinedMenuItem::separator(), &eteindre, &batterie, &PredefinedMenuItem::separator(), &quitter]);
        let (rgba, size) = icon::rgba(32);
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_menu_on_left_click(false)
            .with_icon(tray_icon::Icon::from_rgba(rgba, size, size).expect("valid icon"))
            .build()
            .map_err(|e| log::warn!("Icône près de l'horloge indisponible : {e}"))
            .ok();
        let mut i = Icone { tray, menu, ouvrir, ambiances: Vec::new(), eteindre, batterie, quitter };
        i.synchroniser(etat);
        i
    }

    /// Le menu montre toujours l'état réel.
    fn synchroniser(&mut self, etat: &Etat) {
        // Un preset créé, renommé ou supprimé : la liste se refait, juste après « Ouvrir » et son trait.
        if !self.ambiances.iter().map(|(id, a)| (id.clone(), a.text())).eq(etat.ambiances.iter().map(|a| (a.id.clone(), a.nom.replace('&', "&&")))) {
            for (_, a) in self.ambiances.drain(..) {
                let _ = self.menu.remove(&a);
            }
            for (i, a) in etat.ambiances.iter().enumerate() {
                // « & » seul soulignerait la lettre suivante.
                let choix = CheckMenuItem::new(a.nom.replace('&', "&&"), true, false, None);
                let _ = self.menu.insert(&choix, 2 + i);
                self.ambiances.push((a.id.clone(), choix));
            }
        }
        for (id, a) in &self.ambiances {
            a.set_checked(*id == etat.reglages.ambiance);
        }
        self.eteindre.set_checked(!etat.reglages.allumees);
        let batterie = match etat.appareils.iter().find(|a| a.genre == Genre::Souris).and_then(|a| a.batterie) {
            Some(b) => format!("Batterie de la souris : {b} %"),
            None => "Batterie de la souris : pas encore lue".into(),
        };
        self.batterie.set_text(&batterie);
        if let Some(t) = &self.tray {
            let _ = t.set_tooltip(Some(format!("CinnaSync{}\n{batterie}", if etat.demo { " (démo)" } else { "" })));
        }
    }

    /// Commande qui correspond à un clic dans le menu.
    fn commande(&self, e: &MenuEvent) -> Option<Commande> {
        if e.id == self.eteindre.id() {
            return Some(Commande::Lumieres { allumees: None });
        }
        self.ambiances.iter().find(|(_, a)| e.id == a.id()).map(|(id, _)| Commande::Ambiance { id: id.to_string() })
    }
}

/// Fait tourner l'icône et la fenêtre sur le fil principal. Ne revient jamais.
pub fn run(instance: Instance, montrer: bool) -> ! {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let _ = PROXY.set(Mutex::new(proxy.clone()));
    if SHUTDOWN.load(Ordering::SeqCst) {
        let _ = proxy.send_event(UserEvent::Quit);
    }

    {
        let p = proxy.clone();
        MenuEvent::set_event_handler(Some(move |e| {
            let _ = p.send_event(UserEvent::Menu(e));
        }));
        let p = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |e| {
            let _ = p.send_event(UserEvent::Tray(e));
        }));
    }

    // Other instances (a second launch, or the installer's --stop) signal named events.
    let (show_ev, stop_ev) = (instance.show as usize, instance.stop as usize);
    std::thread::Builder::new()
        .name("instance".into())
        .spawn(move || loop {
            let handles = [show_ev as HANDLE, stop_ev as HANDLE];
            let r = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
            if r == WAIT_OBJECT_0 {
                let _ = proxy.send_event(UserEvent::Show);
            } else if r == WAIT_OBJECT_0 + 1 {
                request_shutdown();
                break;
            } else {
                break;
            }
        })
        .expect("spawn instance thread");

    let mut context = WebContext::new(Some(crate::config::path("webview")));
    let mut icone: Option<Icone> = None;
    let mut fenetre: Option<Fenetre> = None;
    let _instance = instance;

    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                icone = serveur::commander(Commande::Etat).ok().map(|e| Icone::nouvelle(&e));
                if montrer {
                    fenetre = ouvrir(target, &mut context, serveur::clair());
                }
            }
            Event::UserEvent(UserEvent::Show) => match &fenetre {
                Some(f) => {
                    f.window.set_minimized(false);
                    f.window.set_visible(true);
                    f.window.set_focus();
                }
                None => fenetre = ouvrir(target, &mut context, serveur::clair()),
            },
            Event::UserEvent(UserEvent::Menu(e)) => {
                let Some(i) = &icone else { return };
                if e.id == i.ouvrir.id() {
                    envoyer(UserEvent::Show);
                } else if e.id == i.quitter.id() {
                    request_shutdown();
                } else if let Some(c) = i.commande(&e) {
                    if let Err(e) = serveur::commander(c) {
                        log::warn!("{e}");
                    }
                    // Windows a déjà basculé la coche : on remet l'état réel.
                    envoyer(UserEvent::Etat);
                }
            }
            // Le survol précède tout clic droit : le menu s'ouvre à jour.
            Event::UserEvent(UserEvent::Etat) | Event::UserEvent(UserEvent::Tray(TrayIconEvent::Enter { .. })) => {
                if let (Some(i), Ok(e)) = (&mut icone, serveur::commander(Commande::Etat)) {
                    i.synchroniser(&e);
                    if let Some(f) = &fenetre {
                        f.window.set_theme(Some(theme(e.reglages.clair)));
                    }
                }
            }
            Event::UserEvent(UserEvent::Tray(TrayIconEvent::DoubleClick { button: MouseButton::Left, .. })) => envoyer(UserEvent::Show),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                // Détruit WebView2 pour rendre sa mémoire ; l'appli reste près de l'horloge.
                if let Some(f) = fenetre.take() {
                    drop(f.webview);
                    drop(f.window);
                }
            }
            Event::UserEvent(UserEvent::Quit) => {
                fenetre = None;
                icone = None;
                log::info!("CinnaSync se ferme");
                serveur::arreter();
                log::logger().flush();
                *control_flow = ControlFlow::Exit;
            }
            // Windows se ferme sans passer par « Quitter ». Sans effet si c'est déjà fait.
            Event::LoopDestroyed => serveur::arreter(),
            _ => {}
        }
    })
}
