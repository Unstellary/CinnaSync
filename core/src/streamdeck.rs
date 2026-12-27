//! Le Stream Deck sans l'appli Elgato : modèles, trames et réglages.
//!
//! Tout vient de la doc officielle d'Elgato, relevée dans `docs/streamdeck-hid.md`. Rien de ce
//! qui suit n'écrit dans la mémoire de l'appareil : débranché, il redevient comme avant.

use crate::reglages_appareil::par_numero;
use crate::reglages_souris::{verifier_action, Action, Media};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const VID_ELGATO: u16 = 0x0fd9;
/// Taille des rapports, numéro compris.
pub const SORTIE: usize = 1024;
pub const FONCTION: usize = 32;
const EN_TETE: usize = 8;
pub const MAX_TOUCHES: usize = 36;
const MAX_TITRE: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rotation {
    Aucune,
    DemiTour,
    /// Un quart de tour vers la gauche.
    Gauche,
}

#[derive(Debug, PartialEq)]
pub struct Modele {
    pub pids: &'static [u16],
    pub nom: &'static str,
    pub colonnes: u8,
    pub lignes: u8,
    /// Côté de l'image d'une touche, en pixels.
    pub image: u16,
    pub rotation: Rotation,
}

/// Le Mini et le tout premier modèle parlent autrement : pas gérés.
pub static MODELES: [Modele; 5] = [
    Modele { pids: &[0x006d, 0x0080, 0x00a5, 0x00b9], nom: "Stream Deck", colonnes: 5, lignes: 3, image: 72, rotation: Rotation::DemiTour },
    Modele { pids: &[0x006c, 0x008f, 0x00ba], nom: "Stream Deck XL", colonnes: 8, lignes: 4, image: 96, rotation: Rotation::DemiTour },
    Modele { pids: &[0x009a], nom: "Stream Deck Neo", colonnes: 4, lignes: 2, image: 96, rotation: Rotation::DemiTour },
    Modele { pids: &[0x0084], nom: "Stream Deck +", colonnes: 4, lignes: 2, image: 120, rotation: Rotation::Aucune },
    Modele { pids: &[0x00c6], nom: "Stream Deck + XL", colonnes: 9, lignes: 4, image: 112, rotation: Rotation::Gauche },
];

impl Modele {
    pub fn touches(&self) -> usize {
        self.colonnes as usize * self.lignes as usize
    }
}

pub fn modele(vid: u16, pid: u16) -> Option<&'static Modele> {
    MODELES.iter().find(|m| vid == VID_ELGATO && m.pids.contains(&pid))
}

// ------------------------------------------------------------------ trames

/// L'image d'une touche, en morceaux prêts à envoyer.
pub fn image(touche: u8, jpeg: &[u8]) -> Vec<Vec<u8>> {
    let morceaux: Vec<&[u8]> = jpeg.chunks(SORTIE - EN_TETE).collect();
    (0u16..)
        .zip(&morceaux)
        .map(|(n, m)| {
            let mut t = vec![0u8; SORTIE];
            t[..4].copy_from_slice(&[0x02, 0x07, touche, (n as usize + 1 == morceaux.len()) as u8]);
            t[4..6].copy_from_slice(&(m.len() as u16).to_le_bytes());
            t[6..8].copy_from_slice(&n.to_le_bytes());
            t[EN_TETE..EN_TETE + m.len()].copy_from_slice(m);
            t
        })
        .collect()
}

fn fonction(debut: &[u8]) -> Vec<u8> {
    let mut t = vec![0u8; FONCTION];
    t[0] = 0x03;
    t[1..1 + debut.len()].copy_from_slice(debut);
    t
}

/// Le logo d'Elgato : ce qu'il montre quand personne ne s'en occupe.
pub fn logo() -> Vec<u8> {
    fonction(&[0x02])
}

pub fn luminosite(pour_cent: u8) -> Vec<u8> {
    fonction(&[0x08, pour_cent.min(100)])
}

/// Un bit par touche appuyée, ou `None` si le rapport parle d'autre chose (molettes, écran).
/// `d` commence après le numéro de rapport.
pub fn appuis(d: &[u8], touches: usize) -> Option<u64> {
    let ([0, l0, l1], reste) = d.split_first_chunk::<3>()? else { return None };
    let n = (u16::from_le_bytes([*l0, *l1]) as usize).min(touches).min(reste.len());
    Some(reste[..n].iter().enumerate().fold(0, |m, (i, v)| m | ((*v != 0) as u64) << i))
}

// ------------------------------------------------------------------ réglages

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Touche {
    pub action: Action,
    /// Remplace le nom proposé par CinnaSync.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub titre: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ReglagesDeck {
    /// Faux tant que l'utilisateur n'a pas dit oui : rien n'est envoyé avant.
    pub pilote: bool,
    pub luminosite: u8,
    /// Par numéro, de gauche à droite puis de haut en bas. Une touche absente est vide.
    #[serde(deserialize_with = "par_numero")]
    pub touches: BTreeMap<u8, Touche>,
}

impl Default for ReglagesDeck {
    fn default() -> Self {
        use Action::*;
        let media = |media| Media { media };
        let depart = [
            Lumieres, AmbianceSuivante, LuminositeMoins, LuminositePlus, VitesseSuivante,
            media(self::Media::Precedent), media(self::Media::LecturePause), media(self::Media::Suivant),
            media(self::Media::VolumeMoins), media(self::Media::VolumePlus), media(self::Media::Muet),
        ];
        ReglagesDeck { pilote: false, luminosite: 70, touches: (0..).zip(depart.map(|action| Touche { action, titre: String::new() })).collect() }
    }
}

impl ReglagesDeck {
    pub fn verifier(&self) -> Result<(), String> {
        if self.luminosite > 100 {
            return Err("La luminosité va de 0 à 100.".into());
        }
        for (n, t) in &self.touches {
            if *n as usize >= MAX_TOUCHES {
                return Err(format!("La touche {} n'existe pas.", *n as u32 + 1));
            }
            if t.titre.chars().count() > MAX_TITRE {
                return Err(format!("Un nom de touche fait {MAX_TITRE} lettres au plus."));
            }
            verifier_action(&t.action)?;
        }
        Ok(())
    }

    /// Une action par touche de l'appareil.
    pub fn actions(&self, nombre: usize) -> Vec<Action> {
        (0..nombre).map(|n| self.touches.get(&(n as u8)).map_or(Action::Normal, |t| t.action.clone())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_image_part_en_morceaux_numerotes() {
        let jpeg: Vec<u8> = (0..2500u32).map(|i| i as u8).collect();
        let t = image(4, &jpeg);
        assert!(t.len() == 3 && t.iter().all(|m| m.len() == 1024));
        assert_eq!(t[0][..8], [2, 7, 4, 0, 0xf8, 0x03, 0, 0]); // 1016 octets
        assert_eq!(t[2][..8], [2, 7, 4, 1, 0xd4, 0x01, 2, 0]); // les 468 derniers
        let recolle: Vec<u8> = t.iter().flat_map(|m| m[8..8 + u16::from_le_bytes([m[4], m[5]]) as usize].to_vec()).collect();
        assert_eq!(recolle, jpeg);
    }

    #[test]
    fn logo_et_luminosite() {
        assert_eq!((logo().len(), &logo()[..3]), (32, &[3, 2, 0][..]));
        assert_eq!(luminosite(70)[..3], [3, 8, 70]);
        assert_eq!(luminosite(255)[2], 100);
    }

    #[test]
    fn lit_les_appuis_et_ignore_le_reste() {
        let mut d = vec![0u8; 511];
        d[1] = 15;
        (d[3], d[3 + 14]) = (1, 1);
        assert_eq!(appuis(&d, 15), Some(1 | 1 << 14));
        assert_eq!(appuis(&d, 8), Some(1)); // jamais au-delà des touches du modèle
        d[0] = 3; // molettes
        assert_eq!(appuis(&d, 15), None);
        assert_eq!(appuis(&[], 15), None);
        assert_eq!(appuis(&[0, 200, 0, 1], 36), Some(1)); // rapport trop court
    }

    #[test]
    fn modeles_et_reglages() {
        assert_eq!(modele(VID_ELGATO, 0x0080).unwrap().touches(), 15);
        assert!(modele(0x1b1c, 0x0080).is_none() && modele(VID_ELGATO, 0x0063).is_none());
        assert!(MODELES.iter().all(|m| m.touches() <= MAX_TOUCHES));
        let r = ReglagesDeck::default();
        r.verifier().unwrap();
        assert!(!r.pilote);
        assert_eq!(serde_json::from_str::<ReglagesDeck>(&serde_json::to_string(&r).unwrap()).unwrap(), r);
        let avec = |n, action, titre: &str| ReglagesDeck { touches: [(n, Touche { action, titre: titre.into() })].into(), ..r.clone() }.verifier();
        assert!(avec(35, Action::Lumieres, "Salon").is_ok());
        assert!(avec(36, Action::Lumieres, "").is_err());
        assert!(avec(0, Action::Lumieres, &"a".repeat(25)).is_err());
        assert!(avec(0, Action::Ouvrir { cible: "".into() }, "").is_err());
        assert!(avec(0, Action::Ambiance { id: "nulle-part".into() }, "").is_err());
    }
}
