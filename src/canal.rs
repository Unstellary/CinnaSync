//! Le canal du plugin Stream Deck : `\\.\pipe\CinnaSync.<utilisateur>`, ouvert à
//! l'utilisateur courant seulement et jamais au réseau.
//!
//! Une demande JSON par ligne, une réponse par ligne :
//! - `{"plugin":"0.5.0"}` : juste l'état ;
//! - `{"plugin":"0.5.0","commande":{"commande":"ambiance-suivante"}}` : agit, puis l'état.
//!
//! La réponse est `{"etat":{…}}`, avec `"erreur"` en plus si la commande n'a pas marché.

use crate::{config, serveur};
use cinnasync_core::commandes::Commande;
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::FromRawHandle;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{GetTokenInformation, TokenUser, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::System::WindowsProgramming::GetUserNameW;
use windows_sys::Win32::UI::Shell::ShellExecuteW;

/// Le plugin prêt à installer, s'il a été construit (voir build.rs) : version et contenu.
static PLUGIN: Option<(&str, &[u8])> = include!(concat!(env!("OUT_DIR"), "/plugin.rs"));
const MAX_LIGNE: u64 = 4096;
const MAX_CLIENTS: u32 = 4;
/// Le plugin donne des nouvelles au moins toutes les dix secondes.
const SILENCE: Duration = Duration::from_secs(25);

/// Version du plugin et heure de sa dernière demande.
static VU: Mutex<Option<(String, Instant)>> = Mutex::new(None);

#[derive(Deserialize)]
struct Demande {
    plugin: String,
    commande: Option<Commande>,
}

/// Ce qu'une touche a le droit de demander. Connecter la souris ou changer ses réglages reste
/// réservé à la fenêtre de CinnaSync.
fn permise(c: &Commande) -> bool {
    use Commande::*;
    matches!(
        c,
        Ambiance { .. } | AmbianceSuivante | CouleurFixe { .. } | SuivreIcue { .. } | Lumieres { .. } | Luminosite { .. }
            | LuminositeEcart { .. } | PalierDpi { .. } | PalierDpiSuivant | PalierDpiEcart { .. } | BasculerDeckEcran { .. }
    )
}

fn repondre(ligne: &[u8]) -> String {
    let erreur = match serde_json::from_slice::<Demande>(ligne) {
        Err(e) => Some(format!("Demande inconnue : {e}")),
        Ok(d) => {
            let version: String = d.plugin.chars().take(20).collect();
            *VU.lock().unwrap() = Some((version, Instant::now()));
            match d.commande {
                None => None,
                Some(c) if permise(&c) => serveur::commander(c).err(),
                Some(_) => Some("Ça se règle dans la fenêtre de CinnaSync.".into()),
            }
        }
    };
    let mut r = serde_json::json!({ "etat": serveur::resumer() });
    if let Some(e) = erreur {
        r["erreur"] = e.into();
    }
    r.to_string()
}

fn servir(tuyau: File) -> std::io::Result<()> {
    let mut ecrire = tuyau.try_clone()?;
    let mut lire = BufReader::new(tuyau);
    let mut ligne = Vec::new();
    loop {
        ligne.clear();
        (&mut lire).take(MAX_LIGNE).read_until(b'\n', &mut ligne)?;
        if ligne.last() != Some(&b'\n') {
            return Ok(()); // parti, ou ligne trop longue
        }
        let mut r = repondre(&ligne);
        r.push('\n');
        ecrire.write_all(r.as_bytes())?;
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn nom() -> Option<String> {
    let (mut t, mut n) = ([0u16; 257], 257u32);
    let ok = unsafe { GetUserNameW(t.as_mut_ptr(), &mut n) } != 0 && n > 1;
    ok.then(|| format!(r"\\.\pipe\CinnaSync.{}", String::from_utf16_lossy(&t[..n as usize - 1])))
}

/// L'identifiant Windows de l'utilisateur courant.
pub fn mon_sid() -> Option<String> {
    unsafe {
        let mut jeton: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut jeton) == 0 {
            return None;
        }
        // Des u64 pour l'alignement ; un SID tient toujours dans 68 octets.
        let (mut place, mut lu) = ([0u64; 16], 0u32);
        let ok = GetTokenInformation(jeton, TokenUser, place.as_mut_ptr().cast(), size_of_val(&place) as u32, &mut lu);
        CloseHandle(jeton);
        let mut texte: *mut u16 = null_mut();
        if ok == 0 || ConvertSidToStringSidW((*place.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut texte) == 0 {
            return None;
        }
        let n = (0..).take_while(|&i| *texte.add(i) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(texte, n));
        LocalFree(texte.cast());
        Some(sid)
    }
}

/// Un descripteur de sécurité qui n'autorise que l'utilisateur courant. Gardé pour toute la
/// vie de l'appli.
pub fn pour_moi_seul() -> Option<*mut c_void> {
    let sid = mon_sid()?;
    unsafe {
        let mut d: *mut c_void = null_mut();
        let sddl = wide(&format!("D:P(A;;GA;;;{sid})"));
        let ok = ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut d, null_mut());
        (ok != 0).then_some(d)
    }
}

/// Attend le plugin, pour toujours. `nom` sert aux tests.
fn ecouter(nom: &str) -> Result<(), String> {
    let securite = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: pour_moi_seul().ok_or("utilisateur Windows inconnu")?,
        bInheritHandle: 0,
    };
    let nom = wide(nom);
    // Refuse de démarrer si un autre programme a déjà pris ce nom.
    let mut premier = FILE_FLAG_FIRST_PIPE_INSTANCE;
    loop {
        let h = unsafe {
            let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
            CreateNamedPipeW(nom.as_ptr(), PIPE_ACCESS_DUPLEX | premier, mode, MAX_CLIENTS, 4096, 4096, 0, &securite)
        };
        if h == INVALID_HANDLE_VALUE {
            let e = unsafe { GetLastError() };
            if premier != 0 {
                return Err(format!("canal impossible à ouvrir (erreur {e})"));
            }
            // Tous les canaux sont pris : on attend qu'un client s'en aille.
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        premier = 0;
        let tuyau = unsafe { File::from_raw_handle(h) };
        if unsafe { ConnectNamedPipe(h, null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED } {
            serveur::fil("stream deck", move || {
                let _ = servir(tuyau);
            });
        }
    }
}

pub fn demarrer() {
    serveur::fil("canal", || {
        if let Err(e) = nom().ok_or("nom d'utilisateur inconnu".into()).and_then(|n| ecouter(&n)) {
            log::warn!("Stream Deck indisponible : {e}");
        }
    });
}

// ---------------------------------------------------------------- pour la page

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
pub enum Action {
    Etat,
    /// Donne le plugin à l'appli Stream Deck, qui demande confirmation.
    Installer,
}

#[derive(Serialize)]
pub struct Vue {
    /// Version du plugin qui parle à CinnaSync en ce moment.
    connecte: Option<String>,
    /// Version livrée avec CinnaSync.
    livre: Option<&'static str>,
}

pub fn agir(a: Action) -> Result<Vue, String> {
    if let Action::Installer = a {
        let (_, octets) = PLUGIN.ok_or("Cette version de CinnaSync a été compilée sans le plugin.")?;
        let fichier = config::path("CinnaSync.streamDeckPlugin");
        std::fs::write(&fichier, octets).map_err(|e| format!("Le plugin n'a pas pu être préparé : {e}"))?;
        let chemin = wide(&fichier.display().to_string());
        // Au-dessus de 32, Windows a trouvé une appli pour l'ouvrir.
        if unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), chemin.as_ptr(), null(), null(), 1) } as usize <= 32 {
            return Err("L'appli Stream Deck d'Elgato n'est pas installée sur ce PC. Installe-la, puis recommence.".into());
        }
    }
    let vu = VU.lock().unwrap();
    Ok(Vue {
        connecte: vu.as_ref().filter(|(_, quand)| quand.elapsed() < SILENCE).map(|(v, _)| v.clone()),
        livre: PLUGIN.map(|(v, _)| v),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parle_au_plugin_et_refuse_le_reste() {
        let _seul = serveur::SEUL.lock().unwrap();
        serveur::demarrer(Default::default(), true);
        let nom = format!(r"\\.\pipe\CinnaSync.essai.{}", std::process::id());
        let n = nom.clone();
        std::thread::spawn(move || ecouter(&n));
        let ouvrir = || {
            (0..50)
                .find_map(|_| {
                    std::thread::sleep(Duration::from_millis(20));
                    File::options().read(true).write(true).open(&nom).ok()
                })
                .expect("canal ouvert")
        };
        let demander = |f: &mut File, t: &str| {
            writeln!(f, "{t}").unwrap();
            let mut r = String::new();
            BufReader::new(f).read_line(&mut r).unwrap();
            serde_json::from_str::<serde_json::Value>(&r).unwrap()
        };
        let mut f = ouvrir();
        let r = demander(&mut f, r#"{"plugin":"1.2.3"}"#);
        assert_eq!((r["etat"]["ambiance"].as_str(), r["etat"]["batterie"].as_u64()), (Some("suivre-icue"), Some(84)));
        assert_eq!(agir(Action::Etat).unwrap().connecte.as_deref(), Some("1.2.3"));
        // Deux clients à la fois, et l'état suit.
        let mut g = ouvrir();
        assert!(demander(&mut g, r#"{"plugin":"1","commande":{"commande":"luminosite-ecart","ecart":-30}}"#)["erreur"].is_null());
        assert_eq!(demander(&mut f, r#"{"plugin":"1"}"#)["etat"]["luminosite"], 70);
        for refus in [r#"{"commande":"piloter-souris","actif":true}"#, r#"{"commande":"annuler"}"#, r#"{"commande":"ambiance","id":"inconnue"}"#] {
            let r = demander(&mut f, &format!(r#"{{"plugin":"1","commande":{refus}}}"#));
            assert!(r["erreur"].is_string() && r["etat"].is_object(), "{refus}");
        }
        assert!(demander(&mut f, "pas du json")["erreur"].is_string());
        // Une ligne sans fin coupe la connexion.
        let _ = f.write_all(&[b'x'; 5000]);
        assert_eq!(f.read(&mut [0; 10]).unwrap_or(0), 0);
        serveur::arreter();
        assert!(demander(&mut g, r#"{"plugin":"1"}"#)["etat"].is_null());
    }
}
