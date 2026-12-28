//! La fenêtre de Spotify, quand il ne se montre pas aux boutons de lecture de Windows : son titre
//! dit ce qui joue, et elle accepte les mêmes commandes qu'une touche multimédia.
//! Rien n'est lu dans Spotify lui-même.

use crate::musique::Faire;
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, PostMessageW, WM_APPCOMMAND};

const SUIVANT: isize = 11;
const PRECEDENT: isize = 12;
const LECTURE_PAUSE: isize = 14;

pub struct Fenetre {
    h: HWND,
    pub titre: String,
}

/// « Artiste - Titre » pendant la lecture. En pause : « Spotify », « Spotify Premium »…
pub fn chanson(titre: &str) -> Option<(&str, &str)> {
    titre.split_once(" - ").map(|(a, t)| (a.trim(), t.trim())).filter(|(a, t)| !a.is_empty() && !t.is_empty())
}

/// Même cachée près de l'heure, elle garde son titre.
pub fn trouver() -> Option<Fenetre> {
    unsafe extern "system" fn voir(h: HWND, l: LPARAM) -> BOOL {
        let trouvees = unsafe { &mut *(l as *mut Vec<Fenetre>) };
        let mut t = [0u16; 512];
        let n = unsafe { GetClassNameW(h, t.as_mut_ptr(), t.len() as i32) }.max(0) as usize;
        if String::from_utf16_lossy(&t[..n]).starts_with("Chrome_WidgetWin") {
            let n = unsafe { GetWindowTextW(h, t.as_mut_ptr(), t.len() as i32) }.max(0) as usize;
            if n > 0 && de_spotify(h) {
                trouvees.push(Fenetre { h, titre: String::from_utf16_lossy(&t[..n]) });
            }
        }
        1
    }
    let mut trouvees: Vec<Fenetre> = Vec::new();
    unsafe { EnumWindows(Some(voir), &mut trouvees as *mut _ as LPARAM) };
    let i = trouvees.iter().position(|f| chanson(&f.titre).is_some()).unwrap_or(0);
    (i < trouvees.len()).then(|| trouvees.swap_remove(i))
}

fn de_spotify(h: HWND) -> bool {
    programme(h) == "spotify.exe"
}

/// Le programme de la fenêtre de devant.
pub fn devant() -> String {
    programme(unsafe { GetForegroundWindow() })
}

/// Le nom du programme d'une fenêtre, en minuscules. Vide si Windows ne le dit pas.
fn programme(h: HWND) -> String {
    let (mut pid, mut chemin, mut n) = (0, [0u16; 1024], 1024);
    unsafe {
        GetWindowThreadProcessId(h, &mut pid);
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return String::new();
        }
        let bien = QueryFullProcessImageNameW(p, 0, chemin.as_mut_ptr(), &mut n) != 0;
        CloseHandle(p);
        let chemin = String::from_utf16_lossy(&chemin[..if bien { n as usize } else { 0 }]).to_ascii_lowercase();
        chemin.rsplit('\\').next().unwrap_or_default().to_string()
    }
}

impl Fenetre {
    /// Faux : cette voie ne sait pas le faire (aléatoire, répéter).
    pub fn faire(&self, f: Faire) -> bool {
        let ordre = match f {
            Faire::EnCours | Faire::LecturePause => LECTURE_PAUSE,
            Faire::Suivant => SUIVANT,
            Faire::Precedent => PRECEDENT,
            Faire::Aleatoire | Faire::Repeter | Faire::Ouvrir => return false,
        };
        unsafe { PostMessageW(self.h, WM_APPCOMMAND, self.h as usize, ordre << 16) != 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_titre_de_la_fenetre_dit_ce_qui_joue() {
        assert_eq!(chanson("Daft Punk - One More Time"), Some(("Daft Punk", "One More Time")));
        assert_eq!(chanson("Queen - Radio Ga Ga - Remastered 2011"), Some(("Queen", "Radio Ga Ga - Remastered 2011")));
        for pause in ["Spotify", "Spotify Premium", "Spotify Free", " - ", ""] {
            assert_eq!(chanson(pause), None);
        }
    }
}
