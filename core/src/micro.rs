//! Coupe ou rallume le micro par défaut de Windows. Sans iCUE, le bouton du casque prévient le
//! PC, et c'est à lui de couper le micro (`NotifyMuteChanged` d'OpenLinkHub fait pareil).
//!
//! `windows-sys` ne décrit pas les interfaces COM : seules les trois méthodes utiles sont
//! appelées, à leur place dans la table (mmdeviceapi.h, endpointvolume.h).

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};

const ENUMERATEUR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
const I_ENUMERATEUR: GUID = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
const I_VOLUME: GUID = GUID::from_u128(0x5CDF2C82_841E_4546_9722_0CF74078229A);
const CAPTURE: i32 = 1;
const COMMUNICATIONS: i32 = 2;

/// Un objet COM, relâché à la fin.
struct Objet(*mut c_void);

impl Objet {
    /// La méthode numéro `n` de sa table.
    unsafe fn methode(&self, n: usize) -> *const c_void {
        *(*(self.0 as *const *const *const c_void)).add(n)
    }
}

impl Drop for Objet {
    fn drop(&mut self) {
        type Release = unsafe extern "system" fn(*mut c_void) -> u32;
        unsafe { std::mem::transmute::<*const c_void, Release>(self.methode(2))(self.0) };
    }
}

/// Rend `true` si le micro est maintenant coupé, ou `None` s'il n'y en a pas.
pub fn basculer() -> Option<bool> {
    unsafe {
        let com = CoInitializeEx(null(), COINIT_MULTITHREADED as u32) >= 0;
        let r = inverser();
        if com {
            CoUninitialize();
        }
        r
    }
}

unsafe fn inverser() -> Option<bool> {
    type Trouver = unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> HRESULT;
    type Activer = unsafe extern "system" fn(*mut c_void, *const GUID, u32, *const c_void, *mut *mut c_void) -> HRESULT;
    type Regler = unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> HRESULT;
    type Lire = unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT;
    let objet = |r: HRESULT, p: *mut c_void| (r >= 0 && !p.is_null()).then(|| Objet(p));
    let mut p = null_mut();
    let r = CoCreateInstance(&ENUMERATEUR, null_mut(), CLSCTX_ALL, &I_ENUMERATEUR, &mut p);
    let liste = objet(r, p)?;
    let mut p = null_mut();
    let r = std::mem::transmute::<*const c_void, Trouver>(liste.methode(4))(liste.0, CAPTURE, COMMUNICATIONS, &mut p);
    let micro = objet(r, p)?;
    let mut p = null_mut();
    let r = std::mem::transmute::<*const c_void, Activer>(micro.methode(3))(micro.0, &I_VOLUME, CLSCTX_ALL, null(), &mut p);
    let volume = objet(r, p)?;
    let mut coupe = 0;
    if std::mem::transmute::<*const c_void, Lire>(volume.methode(15))(volume.0, &mut coupe) < 0 {
        return None;
    }
    let voulu = (coupe == 0) as i32;
    (std::mem::transmute::<*const c_void, Regler>(volume.methode(14))(volume.0, voulu, null()) >= 0).then_some(voulu == 1)
}

#[cfg(test)]
mod tests {
    /// Sur un PC sans micro, `None`. Sinon, deux bascules remettent le micro comme avant.
    #[test]
    fn deux_bascules_ne_changent_rien() {
        if let Some(a) = super::basculer() {
            assert_eq!(super::basculer(), Some(!a));
        }
    }
}
