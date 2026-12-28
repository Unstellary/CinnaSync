//! Coupe ou rallume le micro par défaut de Windows. Sans iCUE, le bouton du casque prévient le
//! PC, et c'est à lui de couper le micro (`NotifyMuteChanged` d'OpenLinkHub fait pareil).
//!
//! `windows-sys` ne décrit pas les interfaces COM : seules les trois méthodes utiles sont
//! appelées, à leur place dans la table (mmdeviceapi.h, endpointvolume.h).

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;
use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};

const ENUMERATEUR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
const I_ENUMERATEUR: GUID = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
const I_VOLUME: GUID = GUID::from_u128(0x5CDF2C82_841E_4546_9722_0CF74078229A);
const CAPTURE: i32 = 1;
const COMMUNICATIONS: i32 = 2;

/// La force du petit son : 0 aucun, 1 doux, 2 normal, 3 fort.
static FORCE: AtomicU8 = AtomicU8::new(2);

pub fn regler_son(force: u8) {
    FORCE.store(force.min(3), Ordering::Relaxed);
}

/// Le bouton du casque : change le micro, et le fait entendre.
pub fn appuyer() {
    if let Some(coupe) = basculer() {
        jouer(coupe);
    }
}

/// Deux notes qui descendent : coupé. Deux notes qui montent : rallumé.
pub fn jouer(coupe: bool) {
    static SONS: [OnceLock<Vec<u8>>; 6] = [const { OnceLock::new() }; 6];
    let force = FORCE.load(Ordering::Relaxed);
    if force == 0 {
        return;
    }
    // Windows lit le son pendant qu'il joue : il doit rester en mémoire.
    let son = SONS[(force as usize - 1) * 2 + coupe as usize].get_or_init(|| fabriquer(coupe, force));
    unsafe { PlaySoundW(son.as_ptr().cast(), null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

/// Un fichier WAV, calculé : rien à copier de personne.
fn fabriquer(coupe: bool, force: u8) -> Vec<u8> {
    const TAUX: u32 = 44_100;
    const NOTE: f32 = 0.085;
    let notes = if coupe { [659.3, 440.0] } else { [659.3, 987.8] };
    let volume = [0.0, 0.10, 0.22, 0.45][force as usize];
    // Un peu de silence d'abord : certains casques avalent le début d'un son.
    let mut points = vec![0i16; TAUX as usize / 40];
    for (i, f) in notes.into_iter().enumerate() {
        let duree = if i == 0 { NOTE } else { NOTE * 2.2 };
        points.extend((0..(duree * TAUX as f32) as u32).map(|n| {
            let t = n as f32 / TAUX as f32;
            // Arrive et part en douceur, sinon ça claque.
            let forme = (t / 0.006).min(1.0) * ((duree - t) / duree).max(0.0).powf(1.4);
            let onde = (std::f32::consts::TAU * f * t).sin() + 0.25 * (2.0 * std::f32::consts::TAU * f * t).sin();
            (onde / 1.25 * forme * volume * i16::MAX as f32) as i16
        }));
    }
    let taille = points.len() as u32 * 2;
    let mut v = [&b"RIFF"[..], &(36 + taille).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &[1, 0, 1, 0], &TAUX.to_le_bytes(), &(TAUX * 2).to_le_bytes(), &[2, 0, 16, 0], b"data", &taille.to_le_bytes()].concat();
    v.extend(points.iter().flat_map(|p| p.to_le_bytes()));
    v
}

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
        crate::com::garder();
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
    use super::*;
    use windows_sys::Win32::Media::Audio::SND_SYNC;

    #[test]
    fn les_deux_sons_sont_differents_et_lisibles() {
        let (coupe, rallume) = (fabriquer(true, 2), fabriquer(false, 2));
        assert_ne!(coupe, rallume);
        let fort = |v: &[u8]| v[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs()).max().unwrap();
        assert!(fort(&fabriquer(true, 1)) < fort(&coupe) && fort(&coupe) < fort(&fabriquer(true, 3)));
        assert_eq!(u32::from_le_bytes(coupe[40..44].try_into().unwrap()) as usize, coupe.len() - 44);
        // Windows accepte le fichier : le même, au volume zéro. Rend 0 sur un PC sans sortie son.
        let muet = fabriquer(true, 0);
        println!("joué par Windows : {}", unsafe { PlaySoundW(muet.as_ptr().cast(), null_mut(), SND_MEMORY | SND_SYNC | SND_NODEFAULT) });
    }

    /// Sur un PC sans micro, `None`. Sinon, deux bascules remettent le micro comme avant.
    #[test]
    fn deux_bascules_ne_changent_rien() {
        if let Some(a) = super::basculer() {
            assert_eq!(super::basculer(), Some(!a));
        }
    }
}
