//! Interface commune à toutes les familles d'appareils. Ajouter une famille (souris, hub,
//! clavier...), c'est écrire un module qui respecte ces deux contrats, sans toucher au reste.

use crate::couleur::Rgb;
use crate::reglages_appareil::{ReglagesAppareil, Son, VueSon};
use crate::reglages_souris::ReglagesSouris;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Genre {
    Souris,
    Ventilos,
    Pompe,
    Clavier,
    Casque,
    Ram,
    Autre,
}

impl Genre {
    /// Règle du projet : CinnaSync n'envoie rien aux ventilos ni à la pompe, pas même une
    /// couleur, tant que Luc n'a pas validé l'étape 4.
    pub fn laisse_a_icue(self) -> bool {
        matches!(self, Genre::Ventilos | Genre::Pompe)
    }

    /// D'après `CorsairDeviceType` du SDK iCUE.
    pub fn d_icue(genre: i32) -> Genre {
        match genre {
            0x0001 => Genre::Clavier,
            0x0002 => Genre::Souris,
            0x0008 => Genre::Casque,
            0x0020 => Genre::Ventilos,
            0x0080 => Genre::Ram,
            0x0100 => Genre::Pompe,
            _ => Genre::Autre,
        }
    }
}

/// Où en est la connexion d'un appareil que CinnaSync pilote lui-même.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Pilotage {
    /// L'utilisateur ne l'a pas demandé : on n'y touche pas.
    Non,
    Attente,
    Ok,
    Erreur,
}

pub trait Appareil: Send {
    fn id(&self) -> &str;
    fn nom(&self) -> &str;
    fn genre(&self) -> Genre;
    fn nb_led(&self) -> usize;
    /// Place de chaque LED, entre 0 et 1, du coin haut gauche au coin bas droit. Vide si
    /// l'appareil n'est qu'une simple suite de LED.
    fn positions(&self) -> &[[f32; 2]] {
        &[]
    }
    fn etat(&self) -> String {
        "Connecté".into()
    }
    fn pilotage(&self) -> Option<Pilotage> {
        None
    }
    /// Boutons enfoncés depuis la dernière question, un bit chacun.
    fn boutons_vus(&mut self) -> u16 {
        0
    }
    /// Batterie en pour cent, si l'appareil en a une et qu'elle est connue.
    fn batterie(&self) -> Option<u8> {
        None
    }
    /// Un appareil réel n'écrit que si la couleur a changé, 20 fois par seconde au plus.
    fn afficher(&mut self, leds: &[Rgb]) -> Result<(), String>;
    /// Revient aux réglages internes de l'appareil.
    fn rendre_la_main(&mut self) -> Result<(), String>;
    /// Pour une souris. Ne doit jamais attendre le matériel.
    fn regler_souris(&mut self, _r: &ReglagesSouris, _palier: usize) -> Result<(), String> {
        Ok(())
    }
    /// Vitesse lente de la souris, le temps d'un appui.
    fn precision(&mut self, _active: bool) {}
    /// Le PC s'endort (rendre la main avant de revenir), ou se réveille.
    fn veille_du_pc(&mut self, _dort: bool) {}
}

/// Un appareil piloté par iCUE, avec ce qu'il affiche en ce moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Suivi {
    pub id: String,
    pub nom: String,
    pub genre: Genre,
    pub positions: Vec<[f32; 2]>,
    pub leds: Vec<Rgb>,
    /// Numéro de chaque LED dans iCUE.
    pub ids: Vec<u32>,
    pub batterie: Option<u8>,
    pub sons: Vec<VueSon>,
    /// Touches G que l'appareil possède.
    pub touches_g: Vec<u8>,
    pub probleme: Option<String>,
    /// Piloté par CinnaSync, sans iCUE.
    pub natif: bool,
}

/// Les appareils d'iCUE : ce qu'ils affichent, et ce que CinnaSync y ajoute.
pub trait Source: Send {
    /// Ne doit jamais attendre : l'interface l'appelle dix fois par seconde. `regarder` : les
    /// couleurs doivent être à jour ; sinon, la liste suffit.
    fn appareils(&mut self, regarder: bool) -> Result<Vec<Suivi>, String>;
    /// Une couleur par LED. `None` laisse voir iCUE.
    fn peindre(&mut self, id: &str, leds: Vec<Option<Rgb>>);
    fn regler_son(&mut self, id: &str, son: Son, valeur: i32) -> Result<(), String>;
    /// Réglages de chaque appareil, par modèle.
    fn definir_reglages(&mut self, reglages: &BTreeMap<String, ReglagesAppareil>);
    /// Ce qui est branché sans que CinnaSync sache le piloter.
    fn inconnus(&self) -> Vec<String> {
        Vec::new()
    }
    /// Se passer d'iCUE, ou y revenir.
    fn sans_icue(&mut self, _actif: bool) {}
    fn veille_du_pc(&mut self, _dort: bool) {}
}
