//! Trames du casque VIRTUOSO MAX, à travers sa clé (2A02). Ce module n'envoie rien.
//!
//! Tout vient d'OpenLinkHub (Nikola Jurkovic, GPL-3.0), commit 4bf0a064 :
//! `virtuosomaxdongle.go` et `virtuosomaxW.go`. Les réponses et les annonces sont lues sans leur
//! numéro de rapport : une case de moins que dans OpenLinkHub.

use crate::couleur::Rgb;
use crate::reglages_appareil::SonCasque;
use crate::souris::Trame;

pub const PID: u16 = 0x2a02;
pub const MODELE: &str = "VIRTUOSO MAX WIRELESS";
pub const NB_LED: usize = 6;

const TAILLE_COULEURS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cible {
    Cle = 0x08,
    Casque = 0x09,
}

fn trame(cible: Cible, commande: &[u8], donnees: &[u8]) -> Trame {
    Trame::libre([&[0x02, cible as u8], commande, donnees].concat())
}

pub fn mode_logiciel(c: Cible) -> Trame {
    trame(c, &[0x01, 0x03, 0x00, 0x02], &[])
}

pub fn mode_materiel(c: Cible) -> Trame {
    trame(c, &[0x01, 0x03, 0x00, 0x01], &[])
}

pub fn demander_firmware(c: Cible) -> Trame {
    trame(c, &[0x02, 0x13], &[])
}

pub fn battement(c: Cible) -> Trame {
    trame(c, &[0x12], &[])
}

pub fn demander_batterie() -> Trame {
    trame(Cible::Casque, &[0x02, 0x0f], &[])
}

pub fn ouvrir_led() -> Trame {
    trame(Cible::Casque, &[0x0d, 0x00, 0x22], &[])
}

/// Trois LED à gauche, puis trois à droite.
pub fn couleurs(leds: &[Rgb]) -> Trame {
    let mut d = [0u8; TAILLE_COULEURS];
    for (case, c) in d.chunks_exact_mut(3).zip(leds) {
        case.copy_from_slice(&[c.0, c.1, c.2]);
    }
    trame(Cible::Casque, &[0x06, 0x00], &[&[TAILLE_COULEURS as u8, 0, 0, 0, 0x12, 0x00][..], &d].concat())
}

/// Ce qu'OpenLinkHub envoie à chaque connexion : les boutons gardent leur rôle, le voyant du
/// micro marche, et les deux molettes règlent le son du PC.
pub fn depart() -> Vec<Trame> {
    let c = Cible::Casque;
    vec![
        trame(c, &[0x0d, 0x01, 0x02], &[]),
        trame(c, &[0x06, 0x01], &[4, 0, 0, 0, 1, 1, 0, 0]),
        trame(c, &[0x05, 0x01, 0x01], &[]),
        trame(c, &[0x01, 0xd4, 0x00], &[0x02]),
        trame(c, &[0x01, 0xd2, 0x00], &[1]),
        trame(c, &[0x01, 0xd3, 0x00], &[1]),
    ]
}

/// Seulement ce que l'utilisateur a choisi. Le retour de voix coupe la réduction de bruit.
pub fn regler(s: &SonCasque) -> Vec<Trame> {
    let c = Cible::Casque;
    let bruit = |v: u8| trame(c, &[0x01, 0xd1, 0x00], &[v]);
    // 0 = le retour de voix est en marche.
    let retour_coupe = |v: u8| trame(c, &[0x01, 0x46, 0x00], &[v]);
    let mut t = Vec::new();
    match s.retour_voix {
        Some(v @ 1..) => {
            t.extend([bruit(0), retour_coupe(0), trame(c, &[0x01, 0x47, 0x00], &(v as u16 * 10).to_le_bytes())]);
        }
        r => {
            if r.is_some() || s.bruit.is_some() {
                t.push(retour_coupe(1));
            }
            t.extend(s.bruit.map(bruit));
        }
    }
    match s.veille {
        Some(0) => t.push(trame(c, &[0x01, 0x0d, 0x00], &[0])),
        Some(m) => t.extend([trame(c, &[0x01, 0x0d, 0x00], &[1]), trame(c, &[0x01, 0x0e, 0x00], &(m as u32 * 60_000).to_le_bytes())]),
        None => {}
    }
    t
}

fn pourcent(d: &[u8]) -> Option<u8> {
    let dixiemes = u16::from_le_bytes([*d.first()?, *d.get(1)?]);
    (10..=1000).contains(&dixiemes).then_some((dixiemes / 10) as u8)
}

pub fn lire_batterie(reponse: &[u8]) -> Option<u8> {
    pourcent(reponse.get(3..)?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evenement {
    Batterie(u8),
    /// Le casque s'allume ou s'éteint.
    Presence(bool),
    /// Le bouton du micro : c'est au PC de couper le micro.
    Micro,
}

pub fn lire_evenement(d: &[u8]) -> Option<Evenement> {
    match (*d.first()?, *d.get(1)?, *d.get(2)?) {
        (0x01, _, 0x0f) => pourcent(d.get(4..)?).map(Evenement::Batterie),
        (0x00, _, 0x36) => match *d.get(4)? {
            0 => Some(Evenement::Presence(false)),
            2 => Some(Evenement::Presence(true)),
            _ => None,
        },
        (_, 0x02, 0x01) => Some(Evenement::Micro),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trames_comme_dans_openlinkhub() {
        assert_eq!(mode_logiciel(Cible::Cle).octets(), [2, 8, 1, 3, 0, 2]);
        assert_eq!(battement(Cible::Casque).octets(), [2, 9, 0x12]);
        let t = couleurs(&[Rgb(1, 2, 3); NB_LED]);
        let o = t.a_la_taille(64).unwrap();
        assert_eq!(o[..13], [2, 9, 6, 0, 20, 0, 0, 0, 0x12, 0, 1, 2, 3]);
        assert_eq!(o[10 + 15..10 + 20], [1, 2, 3, 0, 0]);
    }

    #[test]
    fn n_envoie_que_les_sons_choisis() {
        let o = |s: SonCasque| regler(&s).iter().map(|t| t.octets()[2..].to_vec()).collect::<Vec<_>>();
        let rien = SonCasque::default();
        assert!(o(rien).is_empty());
        assert_eq!(o(SonCasque { bruit: Some(2), ..rien }), [vec![1, 0x46, 0, 1], vec![1, 0xd1, 0, 2]]);
        assert_eq!(o(SonCasque { retour_voix: Some(50), bruit: Some(1), ..rien }), [vec![1, 0xd1, 0, 0], vec![1, 0x46, 0, 0], vec![1, 0x47, 0, 0xf4, 1]]);
        assert_eq!(o(SonCasque { veille: Some(10), ..rien }), [vec![1, 0x0d, 0, 1], vec![1, 0x0e, 0, 0xc0, 0x27, 9, 0]]);
    }

    #[test]
    fn lit_batterie_presence_et_micro() {
        assert_eq!(lire_batterie(&[9, 2, 0, 0x8e, 3]), Some(91));
        assert_eq!((lire_batterie(&[9, 2, 0, 0, 0]), lire_batterie(&[9])), (None, None));
        assert_eq!(lire_evenement(&[1, 0, 0x0f, 0, 0x8e, 3]), Some(Evenement::Batterie(91)));
        assert_eq!(lire_evenement(&[0, 1, 0x36, 0, 2]), Some(Evenement::Presence(true)));
        assert_eq!(lire_evenement(&[0, 1, 0x36, 0, 0]), Some(Evenement::Presence(false)));
        assert_eq!(lire_evenement(&[1, 2, 1, 0, 1]), Some(Evenement::Micro));
        assert_eq!(lire_evenement(&[]), None);
    }
}
