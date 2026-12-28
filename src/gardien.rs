//! Un tout petit deuxième CinnaSync qui attend la fin du premier. S'il a été tué ou s'il a
//! planté, le gardien rend la main à la souris, au clavier et au casque à sa place, puis s'en va.
//! Après une fermeture normale, il ne fait rien, sauf si un appareil n'avait pas répondu.

use crate::{app, config, logging};
use cinnasync_core::{natif, securite, touches};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::time::Duration;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, WaitForSingleObject, CREATE_NO_WINDOW, INFINITE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};

pub const OPTION: &str = "--gardien";
const SANS_ECHEC: &str = "--sans-echec";
const ESSAIS: u32 = 10;

/// La liste de ce que CinnaSync a pris en main.
pub fn note() -> PathBuf {
    config::path("en-main.txt")
}

/// `sans_echec` : l'appli démarre dans ce mode, elle n'aura rien pris en main.
pub fn lancer(sans_echec: bool) {
    let r = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg(OPTION).arg(std::process::id().to_string()).args(sans_echec.then_some(SANS_ECHEC)).creation_flags(CREATE_NO_WINDOW).spawn());
    if let Err(e) = r {
        log::warn!("Gardien impossible à lancer : {e}");
    }
}

/// Un vrai plantage, pas une « Fin de tâche » (1) ni l'arrêt de Windows (4001_0004).
fn plantage(code: u32) -> bool {
    code == 101 || (0xc000_0000..0xd000_0000).contains(&code)
}

pub fn veiller(pid: Option<&str>) {
    let Some(pid) = pid.and_then(|p| p.parse().ok()) else { return };
    let code = unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return;
        }
        WaitForSingleObject(h, INFINITE);
        let mut code = 0;
        GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        code
    };
    // Mode sans échec du début à la fin : rien n'est envoyé, pas même par ici.
    if std::env::args().any(|a| a == SANS_ECHEC) && config::charger().sans_echec {
        return;
    }
    if code != 0 {
        logging::init(false, "gardien");
        log::warn!("CinnaSync s'est arrêté d'un coup (code {code:x})");
        touches::debloquer();
        if plantage(code) && !app::deja_lance() {
            let mut r = config::charger();
            r.souris.pilotee = false;
            config::enregistrer(&r);
            log::warn!("Après un plantage, la souris attend un clic sur « Connecter ma souris »");
        }
    }
    // Une souris endormie ne répond qu'une fois réveillée : plusieurs essais.
    for _ in 0..ESSAIS {
        // Un nouveau CinnaSync ou iCUE s'en occupe.
        if app::deja_lance() || natif::icue_ouvert() || securite::lire(&note()).is_empty() {
            break;
        }
        for ligne in securite::rendre_ce_qui_reste(&note()) {
            log::info!("{ligne}");
        }
        std::thread::sleep(Duration::from_secs(3));
    }
    log::logger().flush();
}

#[cfg(test)]
mod tests {
    #[test]
    fn un_plantage_n_est_pas_une_fin_de_tache() {
        assert!([101, 0xc000_0005, 0xc000_0409].into_iter().all(super::plantage));
        assert!(![0, 1, 2, 0x4001_0004, u32::MAX].into_iter().any(super::plantage));
    }
}
