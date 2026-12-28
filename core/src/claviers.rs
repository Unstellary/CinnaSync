//! Les claviers Corsair cousins du K100, sans iCUE. Ce module construit, il n'envoie rien.
//!
//! Ils parlent comme lui, à quelques octets près : c'est tout ce que dit `MODELES`. Chaque ligne
//! vient d'OpenLinkHub (Nikola Jurkovic, GPL-3.0), commit 4bf0a064 : le fichier `.go` du modèle
//! dans `src/devices/` et son plan de touches dans `database/keyboard/`.
//!
//! Le rôle des touches n'est jamais envoyé : elles gardent toutes le leur.

use crate::couleur::Rgb;
use crate::k100::{self, Led, GROUPE_DIVERS};
use crate::souris::Trame;

pub struct Modele {
    /// Le nom que lui donne iCUE.
    pub nom: &'static str,
    pub pids: &'static [u16],
    ouvrir: [u8; 3],
    /// Pour le premier morceau des couleurs, puis pour les suivants.
    ecrire: [[u8; 2]; 2],
    taille: usize,
    /// Selon le modèle, la longueur annoncée compte ou non les deux octets du type.
    en_plus: usize,
    /// Ce qu'un rapport porte après son en-tête et sa commande.
    morceau: usize,
    pub battement: bool,
    luminosite: bool,
    /// Touches du K100 qu'il n'a pas.
    sans: &'static [(u8, u8)],
    /// Touches du haut du K100 qu'il a aussi : médias, cadenas, muet.
    avec: &'static [u8],
    /// Logo et boutons : numéro chez les « divers », place, puis x et y dans le repère du K100.
    divers: &'static [(u32, u8, f32, f32)],
    /// Lumières de plus sous la barre d'espace.
    espace: &'static [u8],
}

const A: [[u8; 2]; 2] = [[6, 1], [7, 1]];
const B: [[u8; 2]; 2] = [[6, 0], [7, 0]];
const LED_1: [u8; 3] = [0x0d, 0x01, 0x22];
const LED_0: [u8; 3] = [0x0d, 0x00, 0x22];

const TKL: &[(u8, u8)] = &[(70, 72), (83, 99)];
const MINI: &[(u8, u8)] = &[(53, 53), (58, 99)];
const HAUT: &[u8] = &[123, 124, 125, 126, 102, 114];
const LOGO_PRO: &[(u32, u8, f32, f32)] = &[(1, 137, 690.0, 125.0), (2, 138, 751.0, 125.0), (12, 128, 137.0, 125.0), (14, 113, 198.0, 125.0)];

const BASE: Modele = Modele {
    nom: "",
    pids: &[],
    ouvrir: LED_1,
    ecrire: A,
    taille: 371,
    en_plus: 0,
    morceau: 61,
    battement: true,
    luminosite: true,
    sans: &[],
    avec: &[],
    divers: &[],
    espace: &[],
};

pub const MODELES: &[Modele] = &[
    Modele { nom: "K70 CORE RGB", pids: &[0x1bfd, 0x1bff, 0x2b0a], en_plus: 2, ..BASE },
    Modele { nom: "K70 CORE TKL", pids: &[0x2b01], taille: 377, sans: TKL, avec: &[124], ..BASE },
    Modele { nom: "K70 CORE TKL WIRELESS", pids: &[0x2b02], sans: TKL, ..BASE },
    Modele { nom: "K70 PRO", pids: &[0x1bc4, 0x1bc6, 0x1bb3, 0x1bd4], taille: 428, morceau: 1021, battement: false, avec: HAUT, divers: LOGO_PRO, espace: &[140, 141], ..BASE },
    Modele { nom: "K70 MAX", pids: &[0x1bc0], taille: 428, morceau: 125, battement: false, avec: HAUT, divers: LOGO_PRO, espace: &[140, 141], ..BASE },
    Modele { nom: "K70 PRO TKL", pids: &[0x2b14], taille: 395, morceau: 253, sans: TKL, avec: &[124], ..BASE },
    Modele {
        nom: "K70 RGB TKL",
        pids: &[0x1bb9, 0x1b73],
        ouvrir: LED_0,
        ecrire: B,
        taille: 389,
        morceau: 1021,
        sans: &[(83, 99)],
        avec: HAUT,
        divers: &[(1, 1, 690.0, 125.0), (2, 3, 751.0, 125.0), (12, 128, 137.0, 125.0), (14, 113, 198.0, 125.0)],
        ..BASE
    },
    Modele { nom: "K70 PRO MINI", pids: &[0x1bb6], morceau: 1021, sans: MINI, espace: &[0, 1], ..BASE },
    Modele { nom: "K65 RGB MINI", pids: &[0x1bcf, 0x1baf, 0x1bc3], morceau: 1021, luminosite: false, sans: MINI, espace: &[0, 1], ..BASE },
    Modele {
        nom: "K65 PRO MINI",
        pids: &[0x1bd7],
        ouvrir: LED_0,
        ecrire: B,
        taille: 392,
        en_plus: 2,
        morceau: 125,
        battement: false,
        luminosite: false,
        sans: &[(50, 50), (53, 53), (58, 74), (77, 77), (83, 101), (109, 109)],
        divers: &[(1, 129, 690.0, 125.0)],
        espace: &[0, 1],
        ..BASE
    },
    // La deuxième lumière de l'espace reste éteinte, comme dans OpenLinkHub.
    Modele { nom: "K65 PLUS WIRELESS", pids: &[0x2b10, 0x2b11, 0x2b23], ouvrir: LED_0, ecrire: B, en_plus: 2, sans: &[(70, 73), (77, 77), (83, 99), (101, 101)], espace: &[0], ..BASE },
    Modele {
        nom: "K100 AIR",
        pids: &[0x1bab],
        ecrire: [[6, 1], [7, 0]],
        taille: 413,
        morceau: 1021,
        avec: &[124, 125, 126, 102, 114],
        divers: &[(1, 135, 690.0, 125.0), (2, 136, 751.0, 125.0), (12, 128, 137.0, 125.0), (14, 113, 198.0, 125.0)],
        ..BASE
    },
];

pub fn modele(pid: u16) -> Option<&'static Modele> {
    MODELES.iter().find(|m| m.pids.contains(&pid))
}

impl Modele {
    /// Ses lumières, avec les numéros du K100 dans iCUE : même touche, même numéro.
    pub fn leds(&self) -> Vec<Led> {
        let a = |t: u8| match t {
            102 | 114 | 123..=126 => self.avec.contains(&t),
            _ => !self.sans.iter().any(|(de, au)| (*de..=*au).contains(&t)),
        };
        let mut v: Vec<(u32, u8, f32, f32)> = k100::touches().filter(|(_, t, ..)| a(*t)).collect();
        v.extend(self.divers.iter().map(|&(n, t, x, y)| (GROUPE_DIVERS + n, t, x, y)));
        // Le repère du K100, resserré autour de ce que ce clavier possède. Une touche fait 61 de côté.
        let bornes = |f: fn(&(u32, u8, f32, f32)) -> f32| {
            let (min, max) = v.iter().map(f).fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
            (min - 30.0, max - min + 60.0)
        };
        let ((x0, l), (y0, h)) = (bornes(|t| t.2), bornes(|t| t.3));
        v.into_iter().map(|(id, t, x, y)| Led { id, place: t as usize * 3, position: [(x - x0) / l, (y - y0) / h] }).collect()
    }

    pub fn ouvrir_led(&self) -> Trame {
        k100::trame(&self.ouvrir, &[])
    }

    pub fn pleine_luminosite(&self) -> Option<Trame> {
        self.luminosite.then(|| k100::pleine_luminosite()[0].clone())
    }

    /// `couleurs` : dans l'ordre de `leds`. Une trame par morceau.
    pub fn couleurs(&self, leds: &[Led], couleurs: &[Rgb]) -> Vec<Trame> {
        let mut d = vec![0u8; self.taille];
        for (l, c) in leds.iter().zip(couleurs) {
            let mut poser = |place: usize| d[place..place + 3].copy_from_slice(&[c.0, c.1, c.2]);
            poser(l.place);
            if l.place == 44 * 3 {
                self.espace.iter().for_each(|t| poser(*t as usize * 3));
            }
        }
        let longueur = ((self.taille + self.en_plus) as u16).to_le_bytes();
        let tout = [&longueur[..], &[0, 0, 0x12, 0x00], &d].concat();
        tout.chunks(self.morceau).enumerate().map(|(i, m)| k100::trame(&self.ecrire[i.min(1)], m)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn chaque_modele_tient_debout() {
        let mut pids = HashSet::from([crate::hid::PID_CLE, crate::casque::PID]);
        pids.extend(k100::PIDS);
        for m in MODELES {
            assert!(m.pids.iter().all(|p| pids.insert(*p)), "{} : numéro déjà pris", m.nom);
            let l = m.leds();
            assert_eq!(l.iter().map(|l| l.id).collect::<HashSet<_>>().len(), l.len(), "{}", m.nom);
            assert_eq!(l.iter().map(|l| l.place).collect::<HashSet<_>>().len(), l.len(), "{}", m.nom);
            assert!(l.iter().all(|l| l.place + 3 <= m.taille), "{}", m.nom);
            assert!(m.espace.iter().all(|t| l.iter().all(|l| l.place != *t as usize * 3)), "{}", m.nom);
            assert!(l.iter().flat_map(|l| l.position).all(|v| (0.0..=1.0).contains(&v)), "{}", m.nom);
        }
    }

    /// Les touches de k70core-fr.json, sauf la touche iCUE qui n'a pas de lumière connue.
    #[test]
    fn le_k70_core_a_ses_105_touches() {
        let l = modele(0x1bff).unwrap().leds();
        assert_eq!(l.len(), 105);
        for place in [123, 174, 126, 150, 300, 366, 264, 297] {
            assert!(l.iter().any(|l| l.place == place), "{place}");
        }
    }

    /// Les mêmes octets que `writeColor` et `ProcessMultiChunkPacket` d'OpenLinkHub.
    #[test]
    fn les_couleurs_du_k70_core_partent_en_morceaux() {
        let m = modele(0x1bfd).unwrap();
        let l = m.leds();
        let c: Vec<Rgb> = (0..l.len()).map(|i| Rgb(i as u8, 1, 2)).collect();
        let t = m.couleurs(&l, &c);
        assert_eq!(t.len(), 7);
        assert!(t.iter().all(|t| t.a_la_taille(65).is_ok()));
        assert_eq!(t[0].octets()[..10], [0, 8, 6, 1, 0x75, 1, 0, 0, 0x12, 0]);
        assert!(t[1..].iter().all(|t| t.octets()[..4] == [0, 8, 7, 1]));
        let recolle: Vec<u8> = t.iter().flat_map(|t| t.octets()[4..].to_vec()).collect();
        assert_eq!(recolle.len(), 6 + 371);
        let echap = l.iter().position(|l| l.place == 123).unwrap();
        assert_eq!(recolle[6 + 123..6 + 126], [echap as u8, 1, 2]);
    }

    #[test]
    fn la_barre_d_espace_s_allume_en_entier() {
        let m = modele(0x1baf).unwrap();
        let l = m.leds();
        let t = m.couleurs(&l, &vec![Rgb(7, 7, 7); l.len()]);
        assert_eq!((t.len(), &t[0].octets()[4..6], &t[0].octets()[10..16]), (1, &[0x73, 1][..], &[7; 6][..]));
    }
}
