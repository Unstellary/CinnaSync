//! Le fil avec la clé de la souris : envoyer une trame et lire sa réponse, avec délai.
//!
//! C'est le seul endroit qui ouvre un appareil en écriture, et il n'ouvre **que** ceux de
//! `permis` et les Stream Deck connus. Le hub ne passe jamais ici.

use crate::hid::{self, Interface};
use crate::securite;
use crate::souris::Trame;
use crate::streamdeck;
use std::time::Instant;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{HidD_FlushQueue, HidD_SetFeature};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_IO_PENDING, ERROR_SHARING_VIOLATION, GENERIC_READ, GENERIC_WRITE, HANDLE,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

const DELAI_ECRITURE: u32 = 500;
const DELAI_REPONSE: u32 = 300;

#[derive(Debug, Clone, PartialEq)]
pub enum Panne {
    /// Pas de réponse à temps : la souris dort ou est éteinte.
    Muet,
    /// La clé n'est plus là, ou Windows refuse.
    Perdu(String),
}

/// Remplaçable par un faux dans les tests.
pub trait Lien {
    /// La réponse est rendue sans numéro de rapport, comme dans OpenLinkHub.
    fn echanger(&mut self, t: &Trame) -> Result<Vec<u8>, Panne>;
}

/// Pour ce qui doit passer : jusqu'à trois essais si l'appareil se tait.
pub fn insister(l: &mut (impl Lien + ?Sized), t: &Trame) -> Result<(), Panne> {
    let mut r = Err(Panne::Muet);
    for _ in 0..3 {
        r = l.echanger(t).map(|_| ());
        if r != Err(Panne::Muet) {
            break;
        }
    }
    r
}

pub struct Hid {
    h: HANDLE,
    evenement: HANDLE,
    entree: usize,
    sortie: usize,
    fonction: usize,
    /// Ses réponses reprennent la demande : on peut écarter celle d'avant.
    reconnait: bool,
}

/// Les seuls appareils de Corsair à qui CinnaSync a le droit d'écrire.
pub fn permis(pid: u16) -> bool {
    pid == hid::PID_CLE || pid == crate::casque::PID || crate::k100::PIDS.contains(&pid) || crate::claviers::modele(pid).is_some()
}

unsafe impl Send for Hid {}

/// Les deux interfaces de la clé : commandes, puis écoute des boutons.
pub fn trouver_cle() -> Result<(Interface, Interface), String> {
    let inventaire = hid::inventaire()?;
    let chercher = |usage: u16| {
        inventaire.corsair.iter().find(|i| i.pid == hid::PID_CLE && i.rapports.as_ref().is_some_and(|r| (r.usage_page, r.usage) == (0xff42, usage))).cloned()
    };
    match (chercher(1), chercher(2)) {
        (Some(c), Some(e)) => Ok((c, e)),
        _ => Err("La clé USB de la souris n'est pas branchée.".into()),
    }
}

impl Hid {
    pub fn ouvrir(i: &Interface, ecrire: bool) -> Result<Hid, String> {
        if ecrire && securite::sans_echec() {
            return Err(securite::SANS_ECHEC.into());
        }
        Hid::acceder(i, ecrire)
    }

    /// Même en mode sans échec : pour remettre un appareil sur ses réglages internes, et rien d'autre.
    pub fn ouvrir_pour_rendre(i: &Interface) -> Result<Hid, String> {
        Hid::acceder(i, true)
    }

    fn acceder(i: &Interface, ecrire: bool) -> Result<Hid, String> {
        let r = i.rapports.as_ref().ok_or("interface illisible")?;
        let connu = (i.vid == hid::VID_CORSAIR && permis(i.pid)) || streamdeck::modele(i.vid, i.pid).is_some();
        if !connu {
            return Err("CinnaSync ne connaît pas cet appareil.".into());
        }
        let chemin: Vec<u16> = i.chemin.encode_utf16().chain(std::iter::once(0)).collect();
        let acces = if ecrire { GENERIC_READ | GENERIC_WRITE } else { GENERIC_READ };
        unsafe {
            let h = CreateFileW(chemin.as_ptr(), acces, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, null_mut());
            if h == INVALID_HANDLE_VALUE {
                return Err(match GetLastError() {
                    ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION => if i.vid == streamdeck::VID_ELGATO { "Un autre programme utilise le Stream Deck." } else if i.pid == hid::PID_CLE { "Un autre programme utilise la souris : ferme l'onglet du Web Hub de Corsair." } else { "Un autre programme utilise cet appareil : ferme iCUE et le Web Hub de Corsair." }.into(),
                    e => format!("Windows refuse l'accès à l'appareil (erreur {e})."),
                });
            }
            let evenement = CreateEventW(null(), 1, 0, null());
            Ok(Hid { h, evenement, entree: r.entree as usize, sortie: r.sortie as usize, fonction: r.fonction as usize, reconnait: i.pid == hid::PID_CLE })
        }
    }

    /// Lance une lecture ou une écriture et attend au plus `delai` ms.
    unsafe fn attendre(&self, delai: u32, lancer: impl FnOnce(*mut OVERLAPPED) -> i32) -> Result<usize, Panne> {
        let perdu = |e: u32| Panne::Perdu(format!("L'appareil ne répond plus (erreur Windows {e})."));
        let mut o: OVERLAPPED = std::mem::zeroed();
        o.hEvent = self.evenement;
        let mut n = 0u32;
        if lancer(&mut o) == 0 {
            let e = GetLastError();
            if e != ERROR_IO_PENDING {
                return Err(perdu(e));
            }
            if WaitForSingleObject(self.evenement, delai) != WAIT_OBJECT_0 {
                CancelIoEx(self.h, &o);
                // `o` et le tampon doivent vivre jusqu'à la fin réelle de l'opération.
                if GetOverlappedResult(self.h, &o, &mut n, 1) == 0 {
                    return Err(Panne::Muet);
                }
                return Ok(n as usize);
            }
        }
        if GetOverlappedResult(self.h, &o, &mut n, 1) == 0 {
            return Err(perdu(GetLastError()));
        }
        Ok(n as usize)
    }

    pub fn lire(&mut self, delai: u32) -> Result<Vec<u8>, Panne> {
        let mut b = vec![0u8; self.entree];
        let (h, p, l) = (self.h, b.as_mut_ptr(), b.len() as u32);
        let n = unsafe { self.attendre(delai, |o| ReadFile(h, p, l, null_mut(), o))? };
        b.truncate(n);
        Ok(b.split_off(1.min(b.len())))
    }

    fn ecrire(&mut self, octets: &[u8]) -> Result<(), Panne> {
        let (h, p, l) = (self.h, octets.as_ptr(), octets.len() as u32);
        unsafe { self.attendre(DELAI_ECRITURE, |o| WriteFile(h, p, l, null_mut(), o)).map(|_| ()) }
    }
}

/// Un Stream Deck : il ne répond pas aux envois, et parle quand on l'appuie.
impl crate::deck::Tuyau for Hid {
    fn lire(&mut self, delai: u32) -> Result<Vec<u8>, Panne> {
        Hid::lire(self, delai)
    }
    fn image(&mut self, morceau: &[u8]) -> Result<(), Panne> {
        self.ecrire(morceau)
    }
    fn regler(&mut self, rapport: &[u8]) -> Result<(), Panne> {
        // Windows veut la taille annoncée par l'appareil.
        let mut rapport = rapport.to_vec();
        rapport.resize(self.fonction.max(rapport.len()), 0);
        let ok = unsafe { HidD_SetFeature(self.h, rapport.as_ptr().cast(), rapport.len() as u32) };
        if ok { Ok(()) } else { Err(Panne::Perdu(format!("Le Stream Deck refuse un réglage (erreur {}).", unsafe { GetLastError() }))) }
    }
}

impl Lien for Hid {
    fn echanger(&mut self, t: &Trame) -> Result<Vec<u8>, Panne> {
        let octets = t.a_la_taille(self.sortie).map_err(Panne::Perdu)?;
        // Une vieille réponse en attente ne doit pas être prise pour la nouvelle.
        unsafe { HidD_FlushQueue(self.h) };
        self.ecrire(&octets)?;
        // Une réponse en retard à la demande d'avant se reconnaît à sa commande : on l'écarte.
        let debut = Instant::now();
        loop {
            let reste = DELAI_REPONSE.saturating_sub(debut.elapsed().as_millis() as u32);
            let r = self.lire(reste)?;
            if !self.reconnait || repond_a(&octets, &r) {
                return Ok(r);
            }
            if reste == 0 {
                return Err(Panne::Muet);
            }
        }
    }
}

/// La réponse reprend la cible et la commande de la demande (vu dans le journal de Luc).
fn repond_a(demande: &[u8], reponse: &[u8]) -> bool {
    matches!((demande, reponse), ([_, cible, _, sorte, commande, ..], [c, _, s, k, ..]) if (c, s, k) == (cible, sorte, commande))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecarte_une_reponse_en_retard() {
        // Échanges relevés sur la vraie souris de Luc.
        let batterie = [0, 1, 1, 1, 2, 0x0f];
        assert!(repond_a(&batterie, &[1, 0, 1, 2, 0, 0x8e, 3]));
        assert!(!repond_a(&batterie, &[1, 0, 1, 0x12, 0, 0]));
        assert!(!repond_a(&batterie, &[0, 0, 2, 2, 5]));
        assert!(repond_a(&[0, 0, 1, 1, 0x1b, 1, 0x9d], &[0, 0, 1, 0x1b, 0, 0x9d]));
        assert!(!repond_a(&batterie, &[]));
    }
}

impl Drop for Hid {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.h);
            CloseHandle(self.evenement);
        }
    }
}
