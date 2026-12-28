//! L'arrêt d'urgence : Ctrl + Alt + Maj + F11, même sans souris et même si la fenêtre ne répond
//! plus. Il relâche tout, rend la main aux appareils, passe en mode sans échec et ferme l'appli.
//!
//! C'est un raccourci de Windows (`RegisterHotKey`), pas un hook : CinnaSync ne voit passer
//! aucune autre touche et ne peut en bloquer aucune.

use crate::{app, config, serveur};
use cinnasync_core::commandes::Commande;
use std::sync::mpsc::channel;
use std::time::Duration;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_F11};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, WM_HOTKEY};

pub fn surveiller() {
    // Son propre fil : il répond même si tout le reste est bloqué.
    serveur::fil("urgence", || unsafe {
        if RegisterHotKey(std::ptr::null_mut(), 1, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_F11 as u32) == 0 {
            log::warn!("Arrêt d'urgence indisponible : un autre programme utilise Ctrl + Alt + Maj + F11");
            return;
        }
        let mut m = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            if m.message == WM_HOTKEY {
                arreter();
            }
        }
    });
}

fn arreter() {
    log::warn!("Arrêt d'urgence demandé au clavier");
    cinnasync_core::touches::tout_relacher(true);
    let (tx, fait) = channel();
    serveur::fil("urgence-main", move || {
        let _ = tx.send(serveur::commander(Commande::SansEchec { actif: true }).is_ok());
    });
    if fait.recv_timeout(Duration::from_secs(7)) != Ok(true) {
        log::error!("CinnaSync ne répond plus : main rendue par l'autre chemin");
        cinnasync_core::pilote::rendre_en_urgence();
        cinnasync_core::natif::rendre_en_urgence();
        let mut r = config::charger();
        r.sans_echec = true;
        r.souris.pilotee = false;
        config::enregistrer(&r);
    }
    app::request_shutdown();
    std::thread::sleep(Duration::from_secs(8));
    log::error!("La fermeture normale n'a pas suffi");
    log::logger().flush();
    // Le gardien finit le travail.
    std::process::exit(2);
}
