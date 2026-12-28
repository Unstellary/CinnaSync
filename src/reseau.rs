//! Le seul endroit qui parle au réseau, en HTTPS. Sert à la mise à jour (`maj.rs`), aux icônes des
//! sites (`sites.rs`) et à l'accès donné par Discord (`discord.rs`), seul à envoyer quelque chose.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;

pub struct Reponse {
    pub statut: u32,
    pub redirection: Option<String>,
    pub corps: Vec<u8>,
}

pub enum Panne {
    /// Le numéro de l'erreur de Windows.
    Injoignable(u32),
    TropLong,
}

/// Que faire d'une réponse plus longue que prévu.
#[derive(Clone, Copy, PartialEq)]
pub enum Exces {
    Refuser,
    Couper,
}

struct Poignee(*mut c_void);

impl Poignee {
    fn nouvelle(h: *mut c_void) -> Result<Poignee, Panne> {
        if h.is_null() {
            Err(derniere())
        } else {
            Ok(Poignee(h))
        }
    }
}

impl Drop for Poignee {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn derniere() -> Panne {
    Panne::Injoignable(unsafe { GetLastError() })
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Un GET en HTTPS, certificat vérifié par Windows, sans suivre les redirections ni garder de
/// cookies. `entetes` : chacun fini par `\r\n`.
pub fn demander(hote: &str, chemin: &str, entetes: &str, max: usize, exces: Exces) -> Result<Reponse, Panne> {
    echanger("GET", hote, chemin, entetes, &[], max, exces)
}

/// Un POST, avec les mêmes précautions.
pub fn envoyer(hote: &str, chemin: &str, entetes: &str, corps: &[u8], max: usize) -> Result<Reponse, Panne> {
    echanger("POST", hote, chemin, entetes, corps, max, Exces::Refuser)
}

fn echanger(methode: &str, hote: &str, chemin: &str, entetes: &str, envoi: &[u8], max: usize, exces: Exces) -> Result<Reponse, Panne> {
    let entetes = wide(entetes);
    let verifier = |ok: i32| if ok == 0 { Err(derniere()) } else { Ok(()) };
    unsafe {
        let session = Poignee::nouvelle(WinHttpOpen(wide("CinnaSync").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        verifier(WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000))?;
        let connexion = Poignee::nouvelle(WinHttpConnect(session.0, wide(hote).as_ptr(), 443, 0))?;
        let requete = Poignee::nouvelle(WinHttpOpenRequest(connexion.0, wide(methode).as_ptr(), wide(chemin).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE))?;
        let sans = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        verifier(WinHttpSetOption(requete.0, WINHTTP_OPTION_DISABLE_FEATURE, &sans as *const u32 as *const c_void, 4))?;
        verifier(WinHttpSendRequest(requete.0, entetes.as_ptr(), u32::MAX, envoi.as_ptr().cast(), envoi.len() as u32, envoi.len() as u32, 0))?;
        verifier(WinHttpReceiveResponse(requete.0, null_mut()))?;

        let (mut statut, mut taille) = (0u32, 4u32);
        let quoi = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        verifier(WinHttpQueryHeaders(requete.0, quoi, null(), &mut statut as *mut u32 as *mut c_void, &mut taille, null_mut()))?;
        let mut lieu = vec![0u16; 8192];
        let mut taille = (lieu.len() * 2) as u32;
        let redirige = WinHttpQueryHeaders(requete.0, WINHTTP_QUERY_LOCATION, null(), lieu.as_mut_ptr().cast(), &mut taille, null_mut()) != 0;
        let redirection = redirige.then(|| String::from_utf16_lossy(&lieu[..taille as usize / 2]));

        let mut corps = Vec::new();
        let mut bloc = vec![0u8; 64 * 1024];
        loop {
            let mut lus = 0;
            verifier(WinHttpReadData(requete.0, bloc.as_mut_ptr().cast(), bloc.len() as u32, &mut lus))?;
            if lus == 0 {
                return Ok(Reponse { statut, redirection, corps });
            }
            corps.extend_from_slice(&bloc[..lus as usize]);
            if corps.len() > max {
                if exces == Exces::Refuser {
                    return Err(Panne::TropLong);
                }
                corps.truncate(max);
                return Ok(Reponse { statut, redirection, corps });
            }
        }
    }
}
