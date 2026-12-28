//! Un seul appel, pour que Windows garde COM ouvert tant que l'appli tourne.
//!
//! Sans lui, le dernier fil à dire `CoUninitialize` ferme COM pour tous : le bouton micro du casque
//! faisait parfois planter l'appli pendant que `musique.rs` s'en servait encore.

use std::sync::Once;
use windows_sys::Win32::System::Com::CoIncrementMTAUsage;

pub fn garder() {
    static UNE_FOIS: Once = Once::new();
    UNE_FOIS.call_once(|| unsafe {
        let mut jeton = std::ptr::null_mut();
        // Jamais rendu : Windows s'en charge à la fin du programme.
        CoIncrementMTAUsage(&mut jeton);
    });
}
