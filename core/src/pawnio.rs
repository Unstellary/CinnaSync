//! Le pilote signé PawnIO (namazso, <https://pawnio.eu>) : l'accès au bus SMBus.
//!
//! Interface d'après `PawnIOLib.cpp` et `pawnio_um.h`, puis `SmbusI801.p` et `SmbusPIIX4.p` pour
//! les modules. Le sens de l'échange est figé en lecture : ce fichier ne sait pas écrire.
//! Le pilote n'accepte que les administrateurs.

use crate::ram::Bus;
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
const LECTURE: u64 = 1;
/// I2C_SMBUS_BYTE_DATA : un octet d'un registre.
const UN_OCTET: u64 = 2;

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
        let p = Pilote { appareil, _verrou: Verrou::prendre()? };
        p.demander(CHARGER, module, &mut []).map_err(Echec::Module)?;
        Ok(p)
    }

    fn demander(&self, code: u32, entree: &[u8], sortie: &mut [u64]) -> Result<(), u32> {
        let mut ecrits = 0u32;
        let ok = unsafe {
            DeviceIoControl(self.appareil.as_raw_handle() as _, code, entree.as_ptr() as _, entree.len() as u32, sortie.as_mut_ptr() as _, std::mem::size_of_val(sortie) as u32, &mut ecrits, null_mut())
        };
        if ok == 0 { Err(unsafe { GetLastError() }) } else { Ok(()) }
    }
}

/// La demande de lecture d'un octet : nom de la fonction, puis adresse, sens, registre, protocole.
fn trame_de_lecture(adresse: u8, registre: u8) -> [u8; NOM + 32] {
    let mut t = [0u8; NOM + 32];
    let nom = b"ioctl_smbus_xfer";
    t[..nom.len()].copy_from_slice(nom);
    for (i, v) in [adresse as u64, LECTURE, registre as u64, UN_OCTET].into_iter().enumerate() {
        t[NOM + i * 8..NOM + i * 8 + 8].copy_from_slice(&v.to_le_bytes());
    }
    t
}

impl Bus for Pilote {
    fn lire(&mut self, adresse: u8, registre: u8) -> Option<u8> {
        // Les lumières, et rien d'autre.
        if !matches!(adresse, 0x58..=0x5F | 0x18..=0x1F) {
            return None;
        }
        let mut sortie = [0u64; 1];
        self.demander(EXECUTER, &trame_de_lecture(adresse, registre), &mut sortie).ok()?;
        Some(sortie[0] as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_demande_est_une_lecture() {
        let t = trame_de_lecture(0x5B, 0x43);
        assert_eq!(&t[..17], b"ioctl_smbus_xfer\0");
        assert_eq!(t[NOM..].chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect::<Vec<_>>(), [0x5B, 1, 0x43, 2]);
        assert_eq!((CHARGER, EXECUTER), (0xA1B2_2084, 0xA1B2_2104));
    }
}
