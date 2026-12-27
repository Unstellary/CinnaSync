//! Le pilote signé PawnIO (namazso, <https://pawnio.eu>) : l'accès au bus SMBus.
//!
//! Interface d'après `PawnIOLib.cpp` et `pawnio_um.h`, puis `SmbusI801.p` et `SmbusPIIX4.p` pour
//! les modules. On ne peut écrire que les couleurs, aux adresses des lumières : voir `permis`.
//! Le pilote n'accepte que les administrateurs.

use crate::ram::{Bus, BLOC, REGISTRES};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows_sys::Win32::System::IO::DeviceIoControl;

const fn code(fonction: u32) -> u32 {
    (41394 << 16) | (fonction << 2)
}
const CHARGER: u32 = code(0x821);
const EXECUTER: u32 = code(0x841);
/// Longueur du nom de fonction, devant les paramètres.
const NOM: usize = 32;
const ECRITURE: u64 = 0;
const LECTURE: u64 = 1;
/// I2C_SMBUS_BYTE_DATA : un octet d'un registre.
const UN_OCTET: u64 = 2;
/// I2C_SMBUS_BLOCK_DATA : une longueur, puis 32 octets au plus.
const EN_BLOC: u64 = 5;
/// Quatre paramètres, puis cinq cases pour un bloc.
const CASES: usize = 9;

#[derive(Debug, PartialEq)]
pub enum Echec {
    /// Le pilote n'est pas installé, ou pas démarré.
    Absent,
    /// Ce module n'est pas fait pour cette carte mère, ou le pilote l'a refusé.
    Module(u32),
    /// Un autre programme garde le bus.
    Occupe,
    Windows(u32),
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Le verrou partagé par tous les programmes qui parlent au bus. Pris tant qu'il existe.
struct Verrou(OwnedHandle);

impl Verrou {
    fn prendre() -> Result<Verrou, Echec> {
        unsafe {
            let h = CreateMutexW(null(), 0, wide(r"Global\Access_SMBUS.HTP.Method").as_ptr());
            if h.is_null() {
                return Err(Echec::Windows(GetLastError()));
            }
            let h = OwnedHandle::from_raw_handle(h as _);
            match WaitForSingleObject(h.as_raw_handle() as _, 3000) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Verrou(h)),
                _ => Err(Echec::Occupe),
            }
        }
    }
}

impl Drop for Verrou {
    fn drop(&mut self) {
        unsafe { ReleaseMutex(self.0.as_raw_handle() as _) };
    }
}

pub struct Pilote {
    appareil: OwnedHandle,
}

/// Le bus, pour nous seuls le temps d'un échange. À lâcher vite : d'autres programmes l'attendent.
pub struct Session<'a> {
    pilote: &'a Pilote,
    _verrou: Verrou,
}

impl Pilote {
    /// Ouvre le pilote et y charge le module signé de la carte mère.
    pub fn ouvrir(module: &[u8]) -> Result<Pilote, Echec> {
        let chemin = wide(r"\\?\GLOBALROOT\Device\PawnIO");
        let h = unsafe { CreateFileW(chemin.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, null(), OPEN_EXISTING, 0, null_mut()) };
        if h == INVALID_HANDLE_VALUE {
            return Err(match unsafe { GetLastError() } {
                ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Echec::Absent,
                e => Echec::Windows(e),
            });
        }
        let appareil = unsafe { OwnedHandle::from_raw_handle(h as _) };
        let p = Pilote { appareil };
        let _verrou = Verrou::prendre()?;
        p.demander(CHARGER, module, &mut []).map_err(Echec::Module)?;
        Ok(p)
    }

    pub fn prendre(&self) -> Result<Session<'_>, Echec> {
        Ok(Session { pilote: self, _verrou: Verrou::prendre()? })
    }

    fn demander(&self, code: u32, entree: &[u8], sortie: &mut [u64]) -> Result<(), u32> {
        let mut ecrits = 0u32;
        let ok = unsafe {
            DeviceIoControl(self.appareil.as_raw_handle() as _, code, entree.as_ptr() as _, entree.len() as u32, sortie.as_mut_ptr() as _, std::mem::size_of_val(sortie) as u32, &mut ecrits, null_mut())
        };
        if ok == 0 { Err(unsafe { GetLastError() }) } else { Ok(()) }
    }
}

/// Une demande : nom de la fonction, puis adresse, sens, registre, protocole.
fn trame(adresse: u8, sens: u64, registre: u8, protocole: u64) -> [u8; NOM + CASES * 8] {
    let mut t = [0u8; NOM + CASES * 8];
    let nom = b"ioctl_smbus_xfer";
    t[..nom.len()].copy_from_slice(nom);
    for (i, v) in [adresse as u64, sens, registre as u64, protocole].into_iter().enumerate() {
        t[NOM + i * 8..NOM + i * 8 + 8].copy_from_slice(&v.to_le_bytes());
    }
    t
}

/// Les lumières, et rien d'autre : jamais la carte d'identité des barrettes (0x50 à 0x57).
fn permis(adresse: u8) -> bool {
    matches!(adresse, 0x58..=0x5F | 0x18..=0x1F)
}

/// `None` si ce n'est pas un bloc de couleurs.
fn trame_d_ecriture(adresse: u8, registre: u8, bloc: &[u8]) -> Option<[u8; NOM + CASES * 8]> {
    if !permis(adresse) || !REGISTRES.contains(&registre) || !(1..=BLOC).contains(&bloc.len()) {
        return None;
    }
    let mut t = trame(adresse, ECRITURE, registre, EN_BLOC);
    t[NOM + 32] = bloc.len() as u8;
    t[NOM + 33..NOM + 33 + bloc.len()].copy_from_slice(bloc);
    Some(t)
}

impl Bus for Session<'_> {
    fn lire(&mut self, adresse: u8, registre: u8) -> Option<u8> {
        if !permis(adresse) {
            return None;
        }
        let mut sortie = [0u64; 1];
        self.pilote.demander(EXECUTER, &trame(adresse, LECTURE, registre, UN_OCTET)[..NOM + 32], &mut sortie).ok()?;
        Some(sortie[0] as u8)
    }
    fn ecrire(&mut self, adresse: u8, registre: u8, bloc: &[u8]) -> bool {
        trame_d_ecriture(adresse, registre, bloc).is_some_and(|t| self.pilote.demander(EXECUTER, &t, &mut []).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_demande_est_une_lecture() {
        let t = &trame(0x5B, LECTURE, 0x43, UN_OCTET)[..NOM + 32];
        assert_eq!(&t[..17], b"ioctl_smbus_xfer\0");
        assert_eq!(t[NOM..].chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect::<Vec<_>>(), [0x5B, 1, 0x43, 2]);
        assert_eq!((CHARGER, EXECUTER), (0xA1B2_2084, 0xA1B2_2104));
    }

    #[test]
    fn on_n_ecrit_que_des_couleurs() {
        let bloc: Vec<u8> = (1..=32).collect();
        let t = trame_d_ecriture(0x59, 0x31, &bloc).unwrap();
        let case = |i: usize| u64::from_le_bytes(t[NOM + i * 8..NOM + i * 8 + 8].try_into().unwrap());
        assert_eq!([case(0), case(1), case(2), case(3)], [0x59, 0, 0x31, 5]);
        assert_eq!((t[NOM + 32], &t[NOM + 33..NOM + 65]), (32, &bloc[..]));
        // Tout le reste est refusé, d'abord la carte d'identité des barrettes.
        for a in (0..=255u8).filter(|a| !permis(*a)) {
            assert!(trame_d_ecriture(a, 0x31, &bloc).is_none());
        }
        assert!((0x50..=0x57).all(|a| !permis(a)));
        for r in (0..=255u8).filter(|r| ![0x31, 0x32].contains(r)) {
            assert!(trame_d_ecriture(0x59, r, &bloc).is_none());
        }
        assert!(trame_d_ecriture(0x59, 0x31, &[]).is_none() && trame_d_ecriture(0x59, 0x31, &[0; 33]).is_none());
    }
}
