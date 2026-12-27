//! Quand le PC s'endort, la souris retrouve ses réglages internes ; au réveil, CinnaSync la
//! reprend.

use crate::serveur;
use std::ffi::c_void;
use windows_sys::Win32::System::Power::{PowerRegisterSuspendResumeNotification, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS};
use windows_sys::Win32::UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND};

unsafe extern "system" fn prevenu(_contexte: *const c_void, quoi: u32, _: *const c_void) -> u32 {
    match quoi {
        PBT_APMSUSPEND => serveur::veille_du_pc(true),
        PBT_APMRESUMEAUTOMATIC => serveur::veille_du_pc(false),
        _ => {}
    }
    0
}

/// Vaut jusqu'à la fin de l'appli.
pub fn surveiller() {
    // Windows garde l'adresse de cette structure : elle ne doit jamais disparaître.
    let p = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(prevenu), Context: std::ptr::null_mut() }));
    let mut poignee = std::ptr::null_mut();
    let r = unsafe { PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, (p as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS).cast(), &mut poignee) };
    if r != 0 {
        log::warn!("Mise en veille du PC non suivie (erreur {r})");
    }
}
