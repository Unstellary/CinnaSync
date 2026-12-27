//! Interface commune à toutes les familles d'appareils. Ajouter une famille (souris, hub,
//! clavier...), c'est écrire un module qui respecte ces deux contrats, sans toucher au reste.

use crate::couleur::Rgb;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Genre {
    Souris,
    Ventilos,
    Pompe,
    Clavier,
    Ram,
}

pub trait Appareil: Send {
    fn id(&self) -> &str;
    fn nom(&self) -> &str;
    fn genre(&self) -> Genre;
    fn nb_led(&self) -> usize;
    /// Batterie en pour cent, si l'appareil en a une et qu'elle est connue.
    fn batterie(&self) -> Option<u8> {
        None
    }
    /// Un appareil réel n'écrit que si la couleur a changé, 20 fois par seconde au plus.
    fn afficher(&mut self, leds: &[Rgb]) -> Result<(), String>;
    /// Revient aux réglages internes de l'appareil.
    fn rendre_la_main(&mut self) -> Result<(), String>;
    fn regler_dpi(&mut self, _dpi: u16) -> Result<(), String> {
        Err("cet appareil n'a pas de vitesse de curseur".into())
    }
}

/// D'où viennent les couleurs de « Suivre iCUE ».
pub trait Source: Send {
    /// Appareils qu'on peut suivre : identifiant et nom.
    fn appareils(&self) -> Vec<(String, String)>;
    /// Couleurs affichées en ce moment par l'appareil choisi.
    fn couleurs(&mut self, id: &str) -> Result<Vec<Rgb>, String>;
}
