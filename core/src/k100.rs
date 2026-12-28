//! Trames du clavier K100 RGB. Ce module construit et lit, il n'envoie rien.
//!
//! Tout vient d'OpenLinkHub (Nikola Jurkovic, GPL-3.0), commit 4bf0a064 :
//! `src/devices/k100/k100.go` et `database/keyboard/k100-fr.json`.

use crate::couleur::Rgb;
use crate::souris::Trame;

pub const PIDS: [u16; 3] = [0x1b7c, 0x1b7d, 0x1bc5];
/// Le nom que lui donne iCUE : ses réglages restent les mêmes avec ou sans iCUE.
pub const MODELE: &str = "K100 RGB";
pub const NB_G: u8 = 6;

const TAILLE_COULEURS: usize = 581;
const NB_ROLES: usize = 138;
/// Place des touches dans la liste des touches appuyées.
const G1: u8 = 131;
const VERROU: u8 = 114;

const GROUPE_G: u32 = 1 << 16;
const GROUPE_BORD: u32 = 2 << 16;
pub(crate) const GROUPE_DIVERS: u32 = 3 << 16;

/// Suites de touches voisines : numéro de la première dans iCUE, y, x, puis la place de chacune
/// dans le clavier. Sa lumière est trois fois plus loin dans la trame (rouge, vert, bleu).
const TOUCHES: &[(u32, f32, f32, &[u8])] = &[
    (1, 225.0, 137.0, &[41]),
    (2, 225.0, 240.0, &[58, 59, 60, 61]),
    (6, 225.0, 524.0, &[62, 63, 64, 65]),
    (10, 225.0, 808.0, &[66, 67, 68, 69]),
    (84, 225.0, 1067.0, &[70, 71, 72]),
    (101, 225.0, 1267.0, &[123, 126, 124, 125]),
    (14, 285.0, 137.0, &[53, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 45, 46]),
    (27, 285.0, 960.0, &[42]),
    (87, 285.0, 1067.0, &[73, 74, 75]),
    (105, 285.0, 1267.0, &[83, 84, 85, 86]),
    (28, 346.0, 152.0, &[43]),
    (29, 346.0, 229.0, &[20, 26, 8, 21, 23, 28, 24, 12, 18, 19, 47, 48]),
    (54, 375.0, 980.0, &[40]),
    (90, 346.0, 1067.0, &[76, 77, 78]),
    (109, 346.0, 1267.0, &[95, 96, 97]),
    (112, 380.0, 1450.0, &[87]),
    (41, 407.0, 160.0, &[57]),
    (42, 407.0, 244.0, &[4, 22, 7, 9, 10, 11, 13, 14, 15, 51, 52]),
    (97, 407.0, 915.0, &[50]),
    (113, 407.0, 1267.0, &[92, 93, 94]),
    (55, 468.0, 146.0, &[106]),
    (56, 468.0, 213.0, &[100, 29, 27, 6, 25, 5, 17, 16, 54, 55, 56]),
    (67, 468.0, 937.0, &[110]),
    (93, 468.0, 1128.0, &[82]),
    (116, 468.0, 1267.0, &[89, 90, 91]),
    (120, 500.0, 1450.0, &[88]),
    (68, 530.0, 146.0, &[105, 108, 107]),
    (71, 530.0, 526.0, &[44]),
    (72, 530.0, 754.0, &[111]),
    (129, 530.0, 831.0, &[122]),
    (74, 530.0, 906.0, &[101, 109]),
    (94, 530.0, 1067.0, &[80, 81, 79]),
    (121, 530.0, 1297.0, &[98]),
    (122, 530.0, 1389.0, &[99]),
    (99, 125.0, 268.0, &[VERROU]),
    (100, 125.0, 1266.0, &[102]),
];

pub struct Led {
    /// Numéro dans iCUE.
    pub id: u32,
    /// Place de son rouge dans la trame.
    pub place: usize,
    /// Entre 0 et 1, du coin haut gauche au coin bas droit.
    pub position: [f32; 2],
}

/// Chaque touche : numéro dans iCUE, place dans le clavier, puis x et y sur 1500 de large.
/// `claviers` s'en sert aussi : la même touche a la même place chez ses cousins.
pub(crate) fn touches() -> impl Iterator<Item = (u32, u8, f32, f32)> {
    TOUCHES.iter().flat_map(|(premier, y, x, suite)| suite.iter().enumerate().map(move |(i, t)| (premier + i as u32, *t, x + 61.0 * i as f32, *y)))
}

pub fn leds() -> Vec<Led> {
    let mut v = Vec::new();
    let mut led = |id, place, x: f32, y: f32| v.push(Led { id, place, position: [x / 1500.0, (y - 88.0) / 487.0] });
    for (id, t, x, y) in touches() {
        led(id, t as usize * 3, x, y);
    }
    for i in 0..NB_G as usize {
        led(GROUPE_G + 1 + i as u32, (G1 as usize + i) * 3, 54.0, 225.0 + 61.0 * i as f32);
    }
    // Le logo, l'anneau de la molette, le bouton de profil et le centre de la molette.
    for i in 0..3 {
        led(GROUPE_DIVERS + 1 + i as u32, 570 + 3 * i, 690.0 + 61.0 * i as f32, 125.0);
    }
    for i in 0..8 {
        let angle = i as f32 * std::f32::consts::FRAC_PI_4;
        led(GROUPE_DIVERS + 4 + i as u32, 546 + 3 * i, 190.0 + 30.0 * angle.cos(), 125.0 + 30.0 * angle.sin());
    }
    led(GROUPE_DIVERS + 12, 384, 60.0, 125.0);
    led(GROUPE_DIVERS + 13, 411, 190.0, 125.0);
    // Le bord : 22 LED en haut, puis 11 à gauche et 11 à droite, de haut en bas.
    for i in 0..22 {
        led(GROUPE_BORD + 1 + i as u32, 414 + 3 * i, 60.0 + 1380.0 * i as f32 / 21.0, 88.0);
    }
    for i in 0..22 {
        led(GROUPE_BORD + 23 + i as u32, 480 + 3 * i, if i < 11 { 0.0 } else { 1500.0 }, 104.0 + 471.0 * (i % 11) as f32 / 10.0);
    }
    v
}

pub(crate) fn trame(commande: &[u8], donnees: &[u8]) -> Trame {
    Trame::libre([&[0x00, 0x08], commande, donnees].concat())
}

/// Le clavier tape toujours seul, mais sa molette et ses lumières passent au PC.
pub fn mode_logiciel() -> Trame {
    trame(&[0x01, 0x03, 0x00, 0x02], &[])
}

pub fn mode_materiel() -> Trame {
    trame(&[0x01, 0x03, 0x00, 0x01], &[])
}

pub fn ouvrir_led() -> Trame {
    trame(&[0x0d, 0x01, 0x22], &[])
}

pub fn demander_firmware() -> Trame {
    trame(&[0x02, 0x13], &[])
}

pub fn battement() -> Trame {
    trame(&[0x12], &[])
}

/// À fond : c'est CinnaSync qui atténue les couleurs.
pub fn pleine_luminosite() -> [Trame; 2] {
    [[0x01, 0x02, 0x00], [0x01, 0x6d, 0x00]].map(|c| trame(&c, &1000u16.to_le_bytes()))
}

/// Le cadenas du clavier : coupe la touche Windows.
pub fn verrou(actif: bool) -> [Trame; 2] {
    [trame(&[0x01, 0x4a, 0x00], &[actif as u8]), trame(&[0x01], &[0x45, 0x00, actif as u8])]
}

/// Les trois trames, dans l'ordre, qui disent quelles touches G sont à CinnaSync. Toutes les
/// autres touches gardent leur rôle.
pub fn roles(prises: &[u8]) -> [Trame; 3] {
    let mut roles = [1u8; NB_ROLES];
    for g in prises.iter().filter(|g| (1..=NB_G).contains(g)) {
        roles[(G1 + g - 1) as usize] = 0;
    }
    let longueur = (NB_ROLES as u16).to_le_bytes();
    [trame(&[0x0d, 0x02, 0x02], &[]), trame(&[0x06, 0x02], &[&longueur[..], &[0, 0], &roles].concat()), trame(&[0x05, 0x01, 0x02], &[])]
}

/// `couleurs` : dans l'ordre de `leds`.
pub fn couleurs(leds: &[Led], couleurs: &[Rgb]) -> Trame {
    let mut d = vec![0u8; TAILLE_COULEURS];
    for (l, c) in leds.iter().zip(couleurs) {
        d[l.place..l.place + 3].copy_from_slice(&[c.0, c.1, c.2]);
    }
    let longueur = (TAILLE_COULEURS as u16).to_le_bytes();
    trame(&[0x06, 0x01], &[&longueur[..], &[0, 0, 0x12, 0x00], &d].concat())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evenement {
    /// Touches G appuyées, un bit chacune, et la touche cadenas.
    Touches { g: u8, verrou: bool },
    /// Un cran de molette.
    Molette { droite: bool },
}

pub fn lire_evenement(d: &[u8]) -> Option<Evenement> {
    match *d.get(1)? {
        0x02 => {
            let appuyees = d.get(2..22)?;
            let bas = |t: u8| appuyees[t as usize / 8] >> (t % 8) & 1;
            Some(Evenement::Touches { g: (0..NB_G).fold(0, |m, i| m | bas(G1 + i) << i), verrou: bas(VERROU) == 1 })
        }
        0x05 => match *d.get(4)? {
            1 => Some(Evenement::Molette { droite: true }),
            255 => Some(Evenement::Molette { droite: false }),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn chaque_lumiere_a_sa_place() {
        let l = leds();
        assert_eq!(l.iter().map(|l| l.id).collect::<HashSet<_>>().len(), l.len());
        assert_eq!(l.iter().map(|l| l.place).collect::<HashSet<_>>().len(), l.len());
        assert!(l.iter().all(|l| l.place % 3 == 0 && l.place + 3 <= TAILLE_COULEURS));
        assert!(l.iter().flat_map(|l| l.position).all(|v| (0.0..=1.0).contains(&v)));
    }

    #[test]
    fn les_couleurs_tiennent_dans_un_rapport() {
        let l = leds();
        let t = couleurs(&l, &vec![Rgb(1, 2, 3); l.len()]);
        let o = t.a_la_taille(1025).unwrap();
        assert_eq!(o[..10], [0, 8, 6, 1, 0x45, 2, 0, 0, 0x12, 0]);
        // Échap : 123 dans k100-fr.json.
        assert_eq!(o[10 + 123..10 + 126], [1, 2, 3]);
        assert_eq!(o[10..22], [0; 12]);
    }

    #[test]
    fn seules_les_touches_g_choisies_changent_de_role() {
        let [ouvrir, ecrire, fermer] = roles(&[1, 6, 9]);
        assert_eq!((ouvrir.octets(), fermer.octets()), (&[0, 8, 0x0d, 2, 2][..], &[0, 8, 5, 1, 2][..]));
        let o = ecrire.octets();
        assert_eq!((&o[..8], o.len()), (&[0, 8, 6, 2, 138, 0, 0, 0][..], 8 + 138));
        let zeros: Vec<usize> = (0..138).filter(|i| o[8 + i] == 0).collect();
        assert_eq!(zeros, [131, 136]);
    }

    #[test]
    fn lit_les_touches_et_la_molette() {
        let mut d = [0u8; 64];
        d[1] = 2;
        // Valeur de G2 dans k100-fr.json : 2^132.
        d[2 + 132 / 8] = 1 << (132 % 8);
        assert_eq!(lire_evenement(&d), Some(Evenement::Touches { g: 0b10, verrou: false }));
        d[2 + 114 / 8] = 1 << (114 % 8);
        assert_eq!(lire_evenement(&d), Some(Evenement::Touches { g: 0b10, verrou: true }));
        assert_eq!(lire_evenement(&[0, 5, 0, 0, 1]), Some(Evenement::Molette { droite: true }));
        assert_eq!(lire_evenement(&[0, 5, 0, 0, 255]), Some(Evenement::Molette { droite: false }));
        assert_eq!((lire_evenement(&[0, 2, 0]), lire_evenement(&[])), (None, None));
    }
}
