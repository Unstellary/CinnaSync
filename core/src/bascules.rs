//! Les actions en marche / arrêt : un appui lance, le même appui arrête. Elles vivent ici, à part
//! des boutons : une souris qui s'endort ou une page qui change ne les coupe pas, et n'importe
//! quel bouton qui a la même action peut l'arrêter.

use crate::reglages_souris::Action;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

static EN_MARCHE: Mutex<Vec<(Action, Arc<AtomicBool>)>> = Mutex::new(Vec::new());

fn liste() -> MutexGuard<'static, Vec<(Action, Arc<AtomicBool>)>> {
    EN_MARCHE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lance l'action et rend son témoin, ou l'arrête si elle tournait déjà.
pub(crate) fn basculer(a: &Action) -> Option<Arc<AtomicBool>> {
    let mut l = liste();
    if let Some(i) = l.iter().position(|(b, _)| b == a) {
        l.remove(i).1.store(false, Ordering::SeqCst);
        return None;
    }
    let temoin = Arc::new(AtomicBool::new(true));
    l.push((a.clone(), temoin.clone()));
    Some(temoin)
}

/// Elle s'est arrêtée d'elle-même.
pub(crate) fn finie(temoin: &Arc<AtomicBool>) {
    temoin.store(false, Ordering::SeqCst);
    liste().retain(|(_, t)| !Arc::ptr_eq(t, temoin));
}

pub fn en_marche(a: &Action) -> bool {
    a.bascule() && liste().iter().any(|(b, _)| b == a)
}

/// Arrête celles que plus aucun bouton ne pourrait arrêter.
pub fn garder(encore: impl Fn(&Action) -> bool) {
    liste().retain(|(a, temoin)| {
        let oui = encore(a);
        temoin.store(oui, Ordering::SeqCst);
        oui
    });
}

pub fn tout_arreter() {
    garder(|_| false);
}

/// Les bascules sont communes à toute l'appli : les essais qui y touchent passent un par un.
#[cfg(test)]
pub(crate) fn seul() -> MutexGuard<'static, ()> {
    static SEUL: Mutex<()> = Mutex::new(());
    SEUL.lock().unwrap_or_else(|e| e.into_inner())
}
