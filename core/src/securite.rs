//! Ce qui évite de laisser un appareil bloqué : le mode sans échec, et la note de ce que
//! CinnaSync a pris en main. La note est un fichier : si l'appli est tuée, le gardien
//! (`src/gardien.rs`) ou le lancement suivant sait à qui rendre la main.

use crate::lien::{insister, Hid, Panne};
use crate::souris::{self, Cible, Trame};
use crate::{casque, hid, k100};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

pub const SANS_ECHEC: &str = "Mode sans échec : CinnaSync n'envoie rien à tes appareils. Il s'éteint dans les Réglages.";

static ACTIF: AtomicBool = AtomicBool::new(false);

/// Tant qu'il est actif, aucun appareil ne s'ouvre en écriture et rien n'est simulé.
pub fn sans_echec() -> bool {
    ACTIF.load(Ordering::SeqCst)
}

pub fn mettre_sans_echec(actif: bool) {
    ACTIF.store(actif, Ordering::SeqCst);
}

/// Numéro USB, et place de la souris dans sa clé (0 : la clé seule, ou un autre appareil).
type Prises = BTreeMap<u16, u8>;

struct Note {
    fichier: Option<PathBuf>,
    prises: Prises,
}

static NOTE: Mutex<Note> = Mutex::new(Note { fichier: None, prises: Prises::new() });

fn note() -> MutexGuard<'static, Note> {
    NOTE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Où garder la note. Sans fichier (démo, essais), rien n'est écrit.
pub fn noter_dans(fichier: PathBuf) {
    let mut n = note();
    // Ce qui n'a pas pu être rendu la dernière fois reste noté.
    n.prises = lire(&fichier);
    n.fichier = Some(fichier);
}

/// À appeler **avant** la première trame.
pub fn prise(pid: u16, place: u8) {
    changer(|p| p.insert(pid, place));
}

pub fn rendue(pid: u16) {
    changer(|p| p.remove(&pid));
}

fn changer(f: impl FnOnce(&mut Prises) -> Option<u8>) {
    let mut n = note();
    let avant = n.prises.clone();
    f(&mut n.prises);
    if let Some(fichier) = n.fichier.as_ref().filter(|_| n.prises != avant) {
        ecrire(fichier, &n.prises);
    }
}

fn ecrire(fichier: &Path, prises: &Prises) {
    if prises.is_empty() {
        let _ = std::fs::remove_file(fichier);
        return;
    }
    let texte: String = prises.iter().map(|(pid, place)| format!("{pid:04x} {place}\n")).collect();
    let provisoire = fichier.with_extension("tmp");
    if std::fs::write(&provisoire, texte).and_then(|_| std::fs::rename(&provisoire, fichier)).is_err() {
        let _ = std::fs::remove_file(&provisoire);
    }
}

/// Seulement des appareils connus : le fichier ne fait jamais écrire ailleurs.
pub fn lire(fichier: &Path) -> Prises {
    let ligne = |l: &str| {
        let (pid, place) = l.split_once(' ')?;
        let (pid, place) = (u16::from_str_radix(pid, 16).ok()?, place.trim().parse().ok()?);
        (crate::lien::permis(pid) && place <= 8).then_some((pid, place))
    };
    std::fs::read_to_string(fichier).unwrap_or_default().lines().filter_map(ligne).collect()
}

/// Ce qui rend un appareil à ses réglages internes. Dans l'ordre d'OpenLinkHub.
pub fn retour(pid: u16, place: u8) -> Vec<Trame> {
    match pid {
        hid::PID_CLE if place == 0 => vec![souris::mode_materiel(Cible::Cle)],
        hid::PID_CLE => vec![souris::mode_materiel(Cible::SourisParCle(place)), souris::mode_materiel(Cible::Cle)],
        casque::PID => vec![casque::mode_materiel(casque::Cible::Casque), casque::mode_materiel(casque::Cible::Cle)],
        _ => vec![k100::mode_materiel()],
    }
}

/// Rend un appareil par un nouvel accès. `Err` : pourquoi il n'a pas répondu.
pub fn rendre(i: &hid::Interface, place: u8) -> Result<(), String> {
    let mut h = Hid::ouvrir_pour_rendre(i)?;
    let mut tout = Ok(());
    for t in retour(i.pid, place) {
        if let Err(e) = insister(&mut h, &t) {
            tout = Err(match e {
                Panne::Muet => "pas de réponse".to_string(),
                Panne::Perdu(e) => e,
            });
        }
    }
    tout
}

/// Rend tout ce que la note contient encore. Rend ce qui s'est passé, une ligne par appareil ;
/// ce qui n'a pas répondu reste noté.
pub fn rendre_ce_qui_reste(fichier: &Path) -> Vec<String> {
    let mut reste = lire(fichier);
    if reste.is_empty() {
        return Vec::new();
    }
    let inventaire = hid::inventaire().map(|i| i.corsair).unwrap_or_default();
    let mut dit = Vec::new();
    for (pid, place) in reste.clone() {
        let i = inventaire.iter().find(|i| i.pid == pid && i.rapports.as_ref().is_some_and(|r| (r.usage_page, r.usage) == (0xff42, 1)));
        let r = match i {
            Some(i) => rendre(i, place),
            None => Err("débranché".into()),
        };
        dit.push(format!("{pid:04X} : {}", r.as_ref().map_or_else(|e| e.as_str(), |_| "rendu à ses réglages internes")));
        if r.is_ok() {
            reste.remove(&pid);
        }
    }
    ecrire(fichier, &reste);
    dit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_note_ne_garde_que_des_appareils_connus() {
        let f = std::env::temp_dir().join(format!("cinnasync-note-{}.txt", std::process::id()));
        ecrire(&f, &Prises::from([(hid::PID_CLE, 1), (k100::PIDS[0], 0)]));
        assert_eq!(lire(&f), Prises::from([(hid::PID_CLE, 1), (k100::PIDS[0], 0)]));
        // Le hub iCUE LINK, une place impossible, du charabia.
        std::fs::write(&f, "0c3f 0\n2b1b 200\nzzz\n\n1b7c 0\n").unwrap();
        assert_eq!(lire(&f), Prises::from([(k100::PIDS[0], 0)]));
        ecrire(&f, &Prises::new());
        assert!(!f.exists() && lire(&f).is_empty());
    }

    #[test]
    fn le_retour_finit_toujours_par_le_mode_materiel() {
        assert_eq!(retour(hid::PID_CLE, 1), [souris::mode_materiel(Cible::SourisParCle(1)), souris::mode_materiel(Cible::Cle)]);
        assert_eq!(retour(hid::PID_CLE, 0), [souris::mode_materiel(Cible::Cle)]);
        assert_eq!(retour(k100::PIDS[0], 0).last(), Some(&k100::mode_materiel()));
    }
}
