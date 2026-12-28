//! Le Stream Deck à l'écran : un panneau de touches qui s'ouvre près du curseur, comme celui que
//! lance le bouton Stream Deck de la Nightsword v2 dans l'appli d'Elgato. Il a ses propres pages, ou
//! celles du Stream Deck du bureau (`Forme::comme_bureau`).
//! La fenêtre elle-même est dans l'appli (`src/virtuel.rs`) ; ici, ce qu'il montre et ce qu'il fait.

use crate::actions::Boutons;
use crate::commandes::{Commande, Resume};
use crate::deck::{Deck, VueDeck};
use crate::streamdeck::Lieu;
use crate::reglages_souris::{Action, Aller};
use crate::streamdeck::{Modele, ReglagesDeck, Rotation};
use serde::{Deserialize, Serialize};
use std::sync::mpsc::Sender;

const fn grille(nom: &'static str, colonnes: u8, lignes: u8) -> Modele {
    Modele { pids: &[], nom, colonnes, lignes, image: 96, rotation: Rotation::Aucune, capteurs: 0, ecran: None }
}

pub static GRILLES: [Modele; 6] = [grille("3x2", 3, 2), grille("4x2", 4, 2), grille("3x3", 3, 3), grille("4x3", 4, 3), grille("5x3", 5, 3), grille("8x4", 8, 4)];

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Forme {
    pub grille: String,
    /// Côté d'une touche, avant l'agrandissement de Windows.
    pub taille: u16,
    /// Toujours au même endroit, au lieu d'apparaître sous le curseur.
    pub fixe: bool,
    /// Le coin en haut à gauche, là où on l'a posé.
    pub place: Option<(i32, i32)>,
    /// Se ferme dès qu'une touche a fait son travail.
    pub se_ferme: bool,
    /// Montre les touches du Stream Deck du bureau à la place des siennes, qui sont gardées.
    pub comme_bureau: bool,
}

impl Default for Forme {
    fn default() -> Self {
        Forme { grille: "4x2".into(), taille: 84, fixe: false, place: None, se_ferme: false, comme_bureau: false }
    }
}

impl Forme {
    fn modele(&self) -> Option<&'static Modele> {
        GRILLES.iter().find(|g| g.nom == self.grille)
    }

    /// Synchronisé, il prend la grille du Stream Deck du bureau, si on en a vu un.
    pub fn suivre(&self, colonnes: u8, lignes: u8) -> Forme {
        let bureau = Forme { grille: format!("{colonnes}x{lignes}"), ..self.clone() };
        if self.comme_bureau && bureau.modele().is_some() { bureau } else { self.clone() }
    }

    pub fn verifier(&self) -> Result<(), String> {
        if self.modele().is_none() {
            return Err("Cette grille n'existe pas.".into());
        }
        if !(48..=160).contains(&self.taille) {
            return Err("Une touche fait entre 48 et 160 points de côté.".into());
        }
        Ok(())
    }
}

/// Ce que la fenêtre doit montrer.
#[derive(Debug, Clone, PartialEq)]
pub struct Panneau {
    pub forme: Forme,
    pub colonnes: usize,
    pub dessins: Vec<String>,
    pub appuis: u64,
}

pub struct Virtuel {
    deck: Deck,
    /// Absents en démo : les touches s'enfoncent et changent de page, sans rien lancer.
    boutons: Option<Boutons>,
    visible: bool,
    /// La touche enfoncée, et ce qu'elle a déclenché.
    tenue: Option<Action>,
    /// La page du Stream Deck du bureau, vue la dernière fois.
    bureau: Option<Lieu>,
}

impl Virtuel {
    pub fn nouveau(commandes: Option<Sender<Commande>>) -> Virtuel {
        let deck = Deck::a_l_ecran();
        let boutons = commandes.map(|c| deck.boutons(c));
        Virtuel { deck, boutons, visible: false, tenue: None, bureau: None }
    }

    pub fn montrer(&self, r: &ReglagesDeck, f: &Forme, resume: &Resume) {
        self.deck.changer_modele(f.modele().unwrap_or(&GRILLES[1]));
        self.deck.montrer(r, resume);
    }

    /// Synchronisé : quand le Stream Deck du bureau change de page, celui-ci l'y suit.
    pub fn accompagner(&mut self, lieu: Option<Lieu>) {
        if self.bureau != lieu {
            if let Some(l) = &lieu {
                self.relacher();
                self.deck.aller_a(l.clone());
            }
            self.bureau = lieu;
        }
    }

    pub fn naviguer(&self, aller: Aller, r: &ReglagesDeck) {
        self.deck.naviguer(aller, r);
    }

    pub fn vue(&self) -> VueDeck {
        self.deck.vue()
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn basculer(&mut self, visible: Option<bool>) {
        self.visible = visible.unwrap_or(!self.visible);
        if !self.visible {
            self.relacher();
        }
    }

    pub fn panneau(&self, f: &Forme) -> Option<Panneau> {
        self.visible.then(|| {
            let v = self.deck.vue();
            Panneau { forme: f.clone(), colonnes: v.colonnes as usize, dessins: v.dessins, appuis: v.appuis }
        })
    }

    pub fn appuyer(&mut self, touche: u8, enfoncee: bool, r: &ReglagesDeck, f: &Forme) {
        if !enfoncee {
            // Une touche vide ou un changement de page ne ferme rien.
            let agi = self.relacher().is_some_and(|a| !matches!(a, Action::Normal | Action::Deck { .. }));
            self.visible &= !(agi && f.se_ferme);
            return;
        }
        let actions = self.deck.actions();
        if !self.visible || touche as usize >= self.deck.vue().dessins.len() {
            return;
        }
        self.relacher();
        let a = actions[touche as usize].clone();
        self.deck.appuyer(1 << touche);
        match (&mut self.boutons, &a) {
            (Some(b), _) => {
                b.definir(&actions);
                b.changer(1 << touche);
            }
            (None, Action::Deck { aller }) => self.deck.naviguer(*aller, r),
            _ => {}
        }
        self.tenue = Some(a);
    }

    fn relacher(&mut self) -> Option<Action> {
        self.deck.appuyer(0);
        if let Some(b) = &mut self.boutons {
            b.changer(0);
        }
        self.tenue.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commandes::{Coeur, Reglages};
    use crate::streamdeck::{Page, Touche};
    use std::sync::mpsc::channel;

    #[test]
    fn les_touches_agissent_et_les_pages_tournent() {
        let (tx, rx) = channel();
        let mut v = Virtuel::nouveau(Some(tx));
        let page = |a| Page { touches: [(0, Touche { action: a, titre: String::new(), style: Default::default() })].into(), ..Default::default() };
        let r = ReglagesDeck { pilote: true, pages: vec![page(Action::Deck { aller: Aller::PageSuivante }), page(Action::Lumieres)], ..Default::default() };
        let mut f = Forme::default();
        let resume = Coeur::demo(Reglages::default()).resumer();
        v.montrer(&r, &f, &resume);
        assert!(v.panneau(&f).is_none());
        // Fermé, il n'écoute pas.
        v.appuyer(0, true, &r, &f);
        assert_eq!(v.vue().lieu.page, 0);
        v.basculer(None);
        assert_eq!(v.panneau(&f).unwrap().dessins.len(), 8);
        f.se_ferme = true;
        v.appuyer(0, true, &r, &f);
        assert_eq!((v.vue().lieu.page, v.panneau(&f).unwrap().appuis), (1, 1));
        v.appuyer(0, false, &r, &f);
        assert!(v.visible(), "changer de page ne ferme pas");
        assert_eq!(rx.try_iter().count(), 0, "le changement de page reste dans ce panneau");
        v.appuyer(0, true, &r, &f);
        v.appuyer(0, false, &r, &f);
        assert!(!v.visible());
        assert_eq!(rx.try_iter().count(), 1);
        v.basculer(Some(true));
        v.appuyer(200, true, &r, &f);
        assert_eq!(v.vue().appuis, 0);
    }

    #[test]
    fn synchronise_avec_le_bureau_puis_seul() {
        let mut c = Coeur::demo(Reglages::default());
        let mut dire = |t: serde_json::Value| c.executer(serde_json::from_value(t).unwrap()).unwrap();
        let avant = dire(serde_json::json!({"commande": "piloter-stream-deck", "actif": true})).reglages;
        let forme = |oui: bool| serde_json::json!({"commande": "former-deck-ecran", "forme": {"grille": "3x3", "comme_bureau": oui}});
        let e = dire(forme(true));
        assert_eq!((&e.deck_ecran.dessins, e.deck_ecran.colonnes, e.deck_ecran.lignes), (&e.stream_deck.dessins, e.stream_deck.colonnes, e.stream_deck.lignes));
        // Changer une touche d'un côté la change des deux.
        let mut touches = serde_json::to_value(&avant.stream_deck).unwrap();
        touches["pages"][0]["touches"]["0"] = serde_json::json!({"action": {"type": "lumieres"}, "titre": "Ici"});
        let e = dire(serde_json::json!({"commande": "regler-deck-ecran", "reglages": touches}));
        assert_eq!(e.reglages.stream_deck.pages[0].touches[&0].titre, "Ici");
        assert_eq!((e.reglages.stream_deck.pilote, &e.reglages.deck_ecran), (avant.stream_deck.pilote, &avant.deck_ecran));
        assert_eq!(e.deck_ecran.dessins, e.stream_deck.dessins);
        // Il suit la page du bureau.
        touches["pages"].as_array_mut().unwrap().push(serde_json::json!({}));
        dire(serde_json::json!({"commande": "regler-stream-deck", "reglages": touches}));
        let e = dire(serde_json::json!({"commande": "naviguer-stream-deck", "aller": {"vers": "page-suivante"}}));
        assert_eq!((e.stream_deck.lieu.page, e.deck_ecran.lieu.page), (1, 1));
        let e = dire(serde_json::json!({"commande": "naviguer-deck-ecran", "aller": {"vers": "page-precedente"}}));
        assert_eq!((e.stream_deck.lieu.page, e.deck_ecran.lieu.page), (1, 0));
        // Éteint, il retrouve ses touches et sa grille.
        let e = dire(forme(false));
        assert_eq!((e.deck_ecran.colonnes, e.deck_ecran.dessins.len()), (3, 9));
        assert_ne!(e.deck_ecran.dessins[0], e.stream_deck.dessins[0]);
    }

    #[test]
    fn les_mauvaises_formes_sont_refusees() {
        assert!(Forme::default().verifier().is_ok());
        assert!(Forme { grille: "9x9".into(), ..Default::default() }.verifier().is_err());
        assert!(Forme { taille: 5000, ..Default::default() }.verifier().is_err());
        assert!(GRILLES.iter().all(|g| g.touches() <= crate::streamdeck::MAX_TOUCHES));
    }
}
