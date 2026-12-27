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
    Casque,
    Ram,
    Autre,
}

impl Genre {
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

/// Un appareil piloté par iCUE, avec ce qu'il affiche en ce moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Suivi {
    pub id: String,
    pub nom: String,
    pub genre: Genre,
    pub positions: Vec<[f32; 2]>,
    pub leds: Vec<Rgb>,
}

/// D'où viennent les couleurs de « Suivre iCUE ».
pub trait Source: Send {
    /// Ne doit jamais attendre : l'interface l'appelle dix fois par seconde.
    fn appareils(&mut self) -> Result<Vec<Suivi>, String>;
}
