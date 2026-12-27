//! Les touches G d'un clavier (et M, S) : iCUE dit laquelle est appuyée, CinnaSync agit.

use crate::actions::{Boutons, Windows};
use crate::commandes::Commande;
use crate::reglages_appareil::{ReglagesAppareil, MAX_TOUCHES_G};
use crate::reglages_souris::Action;
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;

/// Pour chaque modèle d'appareil, l'action de chaque touche.
pub type Actions = BTreeMap<String, BTreeMap<u8, Action>>;

pub fn actions(reglages: &BTreeMap<String, ReglagesAppareil>) -> Actions {
    reglages.iter().map(|(nom, r)| (nom.clone(), r.touches_g.clone())).collect()
}

pub enum Message {
    /// Modèle de l'appareil, numéro de la touche, appuyée ou relâchée.
    Touche(String, u8, bool),
    Actions(Actions),
    /// iCUE s'est fermé : rien ne doit rester enfoncé.
    ToutRelacher,
}

pub fn demarrer(commandes: Sender<Commande>) -> Sender<Message> {
    let (tx, rx) = channel();
    let fil = std::thread::Builder::new().name("touches-g".into()).spawn(move || {
        let precision = commandes.clone();
        let sortie = Arc::new(Windows { commandes, precision: Box::new(move |active| drop(precision.send(Commande::Precision { active }))) });
        let mut actions = Actions::new();
        let mut claviers: HashMap<String, (Boutons, u32)> = HashMap::new();
        for m in rx {
            match m {
                Message::Touche(modele, n @ 1..=MAX_TOUCHES_G, appuyee) => {
                    let (boutons, masque) = claviers.entry(modele).or_insert_with_key(|modele| {
                        let mut b = Boutons::nouveaux(sortie.clone(), MAX_TOUCHES_G as usize, false);
                        b.definir(&liste(actions.get(modele)));
                        (b, 0)
                    });
                    let bit = 1 << (n - 1);
                    *masque = if appuyee { *masque | bit } else { *masque & !bit };
                    boutons.changer((*masque).into());
                }
                Message::Touche(..) => {}
                Message::Actions(a) => {
                    actions = a;
                    for (modele, (b, _)) in &mut claviers {
                        b.definir(&liste(actions.get(modele)));
                    }
                }
                Message::ToutRelacher => claviers.clear(),
            }
        }
    });
    drop(fil);
    tx
}

fn liste(a: Option<&BTreeMap<u8, Action>>) -> Vec<Action> {
    (1..=MAX_TOUCHES_G).map(|n| a.and_then(|a| a.get(&n)).cloned().unwrap_or(Action::Normal)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn une_touche_g_agit_et_se_relache() {
        let (tx, rx) = channel();
        let t = demarrer(tx);
        let un = |n, a| Message::Actions([("K100".to_string(), [(n, a)].into())].into());
        let touche = |n, bas| Message::Touche("K100".into(), n, bas);
        let recu = || rx.recv_timeout(Duration::from_secs(2)).unwrap();
        for m in [un(3, Action::Precision), touche(1, true), touche(3, true), Message::ToutRelacher] {
            t.send(m).unwrap();
        }
        // G1 n'a pas de rôle ; G3 est relâchée même si iCUE disparaît.
        assert_eq!((recu(), recu()), (Commande::Precision { active: true }, Commande::Precision { active: false }));
        for m in [un(6, Action::AmbianceSuivante), touche(6, true), touche(6, false), touche(0, true), touche(21, true)] {
            t.send(m).unwrap();
        }
        assert_eq!(recu(), Commande::AmbianceSuivante);
        assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
    }
}
