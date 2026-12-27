//! Ce qui se règle sur un appareil géré par iCUE : ses lumières et ses touches G.

use crate::couleur::Rgb;
use crate::reglages_souris::{verifier_action, Action};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

/// Les touches G, M et S vont de 1 à 20 dans le SDK.
pub const MAX_TOUCHES_G: u8 = 20;
const MAX_LED: usize = 512;

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum Lumiere {
    /// L'ambiance de CinnaSync. Avec « Suivre iCUE », iCUE garde la main.
    #[default]
    Ambiance,
    /// Toujours iCUE, quelle que soit l'ambiance.
    Icue,
    Couleur { couleur: Rgb },
    Eteinte,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ReglagesAppareil {
    pub lumiere: Lumiere,
    /// LED peintes une par une, par-dessus le reste. La clé est leur numéro dans iCUE.
    #[serde(deserialize_with = "par_numero")]
    pub leds: BTreeMap<u32, Rgb>,
    #[serde(deserialize_with = "par_numero")]
    pub touches_g: BTreeMap<u8, Action>,
    /// Sans iCUE seulement.
    pub son: SonCasque,
    /// La couleur du produit, pour montrer la bonne photo : aucun appareil ne la dit au PC.
    /// Le nom d'une photo de la page, ou rien pour celle proposée d'office.
    pub finition: Option<String>,
}

/// Le son du casque, quand CinnaSync le pilote. `None` = ne pas y toucher.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct SonCasque {
    /// 0 coupée, 1 en marche, 2 transparence.
    pub bruit: Option<u8>,
    /// De 0 (coupé) à 100.
    pub retour_voix: Option<u8>,
    /// En minutes, 0 = jamais.
    pub veille: Option<u8>,
    /// Le petit son quand le micro se coupe ou se rallume : 0 aucun, 1 doux, 2 normal, 3 fort.
    pub son_micro: u8,
}

impl Default for SonCasque {
    fn default() -> Self {
        SonCasque { bruit: None, retour_voix: None, veille: None, son_micro: 2 }
    }
}

/// En JSON, une clé est toujours un texte, et serde ne la convertit pas à l'intérieur d'une
/// commande.
pub fn par_numero<'de, D: Deserializer<'de>, K: Ord + std::str::FromStr, V: Deserialize<'de>>(d: D) -> Result<BTreeMap<K, V>, D::Error> {
    let m = BTreeMap::<String, V>::deserialize(d)?;
    m.into_iter().map(|(k, v)| k.parse().map(|k| (k, v)).map_err(|_| serde::de::Error::custom(format!("numéro attendu : {k}")))).collect()
}

impl ReglagesAppareil {
    pub fn verifier(&self) -> Result<(), String> {
        if self.leds.len() > MAX_LED {
            return Err("Trop de touches peintes.".into());
        }
        if self.touches_g.keys().any(|n| !(1..=MAX_TOUCHES_G).contains(n)) {
            return Err("Cette touche G n'existe pas.".into());
        }
        if self.finition.as_ref().is_some_and(|f| f.is_empty() || f.len() > 32 || !f.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) {
            return Err("Cette couleur de produit n'existe pas.".into());
        }
        let s = &self.son;
        if s.bruit.is_some_and(|v| v > 2) || s.retour_voix.is_some_and(|v| v > 100) || s.veille.is_some_and(|v| ![0, 1, 5, 10, 15, 30, 60].contains(&v)) {
            return Err("Ce réglage de son n'existe pas.".into());
        }
        self.touches_g.values().try_for_each(verifier_action)
    }
}

/// Réglages de son d'un casque. Les numéros sont ceux du SDK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Son {
    Micro = 2,
    Surround = 3,
    RetourVoix = 4,
    /// De 1 à 5.
    Egaliseur = 5,
}

impl Son {
    pub const TOUS: [Son; 4] = [Son::Micro, Son::RetourVoix, Son::Surround, Son::Egaliseur];

    pub fn accepte(self, valeur: i32) -> bool {
        if self == Son::Egaliseur { (1..=5).contains(&valeur) } else { (0..=1).contains(&valeur) }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VueSon {
    pub son: Son,
    pub valeur: i32,
    /// iCUE accepte qu'on le change.
    pub reglable: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_couleur_du_produit_est_un_simple_nom() {
        let avec = |f: &str| ReglagesAppareil { finition: Some(f.into()), ..Default::default() }.verifier();
        assert!(avec("k100-or").is_ok() && ReglagesAppareil::default().verifier().is_ok());
        assert!(avec("").is_err() && avec("../k100").is_err() && avec(&"a".repeat(33)).is_err());
        // Des réglages d'avant cette version se relisent.
        assert_eq!(serde_json::from_str::<ReglagesAppareil>("{}").unwrap(), ReglagesAppareil::default());
    }
}
