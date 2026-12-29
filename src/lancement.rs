//! « Lancer CinnaSync avec Windows » (demande de Luc du 29/12/2026) : l'entrée ordinaire des
//! programmes de l'utilisateur, sans droits administrateur. Éteint au départ : seul un clic dans
//! les Réglages l'allume. L'appli s'ouvre alors sans fenêtre, juste l'icône près de l'horloge.
//!
//! D'après `app.rs` d'OpenLinkHubWindows (CodeCat04, GPL-3.0).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ};

const NOM: &str = "CinnaSync";
const LANCES: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Ce que l'utilisateur a éteint dans « Applications de démarrage » ou le Gestionnaire des tâches.
const ETEINTS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const OPTION: &str = "--background";

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Action {
    Etat,
    Changer { actif: bool },
}

#[derive(Debug, Serialize)]
pub struct Vue {
    actif: bool,
}

/// En démo, rien n'est écrit dans Windows : on garde seulement la position de l'interrupteur.
static DEMO: Mutex<Option<bool>> = Mutex::new(None);

/// Les deux clés de Windows. Les essais ont les leurs.
struct Cles<'a> {
    lances: &'a str,
    eteints: &'a str,
}

const WINDOWS: Cles = Cles { lances: LANCES, eteints: ETEINTS };

pub fn demarrer(demo: bool) {
    if demo {
        *DEMO.lock().unwrap() = Some(false);
    } else if let Ok(exe) = std::env::current_exe() {
        WINDOWS.suivre(&exe);
    }
}

pub fn agir(a: Action) -> Result<Vue, String> {
    let mut demo = DEMO.lock().unwrap();
    if let Action::Changer { actif } = a {
        if demo.is_some() {
            *demo = Some(actif);
        } else {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            WINDOWS.changer(actif, &exe).map_err(|e| format!("Windows a refusé (erreur {e})."))?;
            log::info!("Lancé avec Windows : {actif}");
        }
    }
    Ok(Vue { actif: demo.unwrap_or_else(|| WINDOWS.actif()) })
}

impl Cles<'_> {
    fn actif(&self) -> bool {
        // Premier octet impair : éteint par l'utilisateur dans Windows.
        lire(self.lances, RRF_RT_REG_SZ).is_some() && lire(self.eteints, RRF_RT_REG_BINARY).is_none_or(|o| o.first().is_none_or(|o| o & 1 == 0))
    }

    fn changer(&self, actif: bool, exe: &Path) -> Result<(), u32> {
        if actif {
            ecrire(self.lances, &commande(exe))?;
        } else {
            effacer(self.lances)?;
        }
        // Un clic ici passe après ce qui avait été choisi dans Windows.
        effacer(self.eteints)
    }

    /// L'exe a été déplacé : l'entrée le suit. Jamais ajoutée, ni changée si l'autre existe encore.
    fn suivre(&self, exe: &Path) {
        let Some(avant) = lire(self.lances, RRF_RT_REG_SZ).map(|o| texte(&o)) else { return };
        if avant != commande(exe) && programme(&avant).is_none_or(|p| !p.exists()) {
            match ecrire(self.lances, &commande(exe)) {
                Ok(()) => log::info!("Lancé avec Windows : l'appli a changé de place, l'entrée la suit"),
                Err(e) => log::warn!("Lancé avec Windows : entrée pas mise à jour (erreur {e})"),
            }
        }
    }
}

fn commande(exe: &Path) -> String {
    format!("\"{}\" {OPTION}", exe.display())
}

fn programme(commande: &str) -> Option<PathBuf> {
    commande.strip_prefix('"')?.split_once('"').map(|(p, _)| p.into())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn texte(octets: &[u8]) -> String {
    let v: Vec<u16> = octets.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&v)
}

fn lire(cle: &str, genre: u32) -> Option<Vec<u8>> {
    let (cle, nom, mut n) = (wide(cle), wide(NOM), 0u32);
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, cle.as_ptr(), nom.as_ptr(), genre, null_mut(), null_mut(), &mut n) != ERROR_SUCCESS {
            return None;
        }
        let mut v = vec![0u8; n as usize];
        let r = RegGetValueW(HKEY_CURRENT_USER, cle.as_ptr(), nom.as_ptr(), genre, null_mut(), v.as_mut_ptr().cast(), &mut n);
        v.truncate(n as usize);
        (r == ERROR_SUCCESS).then_some(v)
    }
}

fn ecrire(cle: &str, valeur: &str) -> Result<(), u32> {
    let v = wide(valeur);
    match unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(cle).as_ptr(), wide(NOM).as_ptr(), REG_SZ, v.as_ptr().cast(), (v.len() * 2) as u32) } {
        ERROR_SUCCESS => Ok(()),
        e => Err(e),
    }
}

fn effacer(cle: &str) -> Result<(), u32> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(cle).as_ptr(), wide(NOM).as_ptr()) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        e => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Registry::{RegDeleteTreeW, REG_BINARY};

    /// Dans des clés à part : le vrai démarrage de Windows n'est jamais touché.
    #[test]
    fn s_allume_s_eteint_et_suit_l_appli() {
        let racine = format!(r"Software\CinnaSync-essai-{}", std::process::id());
        let (lances, eteints) = (format!(r"{racine}\Run"), format!(r"{racine}\Approved"));
        let c = Cles { lances: &lances, eteints: &eteints };
        let ici = std::env::current_exe().unwrap();
        let lue = || lire(&lances, RRF_RT_REG_SZ).map(|o| texte(&o));

        // Éteint au départ, et un lancement ne l'allume pas.
        c.suivre(&ici);
        assert!(!c.actif() && lue().is_none());
        assert_eq!(c.changer(false, &ici), Ok(()));

        c.changer(true, &ici).unwrap();
        assert!(c.actif());
        assert_eq!(lue().unwrap(), format!("\"{}\" --background", ici.display()));

        // Éteint dans Windows : l'interrupteur le montre, et un clic le rallume.
        let mettre = |o: &[u8]| assert_eq!(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(&eteints).as_ptr(), wide(NOM).as_ptr(), REG_BINARY, o.as_ptr().cast(), o.len() as u32) }, 0);
        mettre(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert!(c.actif());
        mettre(&[3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(!c.actif());
        c.changer(true, &ici).unwrap();
        assert!(c.actif());

        // Une deuxième copie ailleurs ne prend pas la place ; un exe déplacé est suivi.
        c.suivre(Path::new(r"C:\Autre dossier\CinnaSync.exe"));
        assert_eq!(lue().unwrap(), commande(&ici));
        c.changer(true, Path::new(r"C:\n'existe pas\CinnaSync.exe")).unwrap();
        c.suivre(&ici);
        assert_eq!(lue().unwrap(), commande(&ici));

        c.changer(false, &ici).unwrap();
        assert!(!c.actif() && lue().is_none());
        assert_eq!(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&racine).as_ptr()) }, 0);
    }
}
