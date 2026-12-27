//! Faux appareils, pour travailler l'interface sur un PC sans matériel Corsair.

use crate::appareil::{Appareil, Genre, Pilotage, Source, Suivi};
use crate::couleur::Rgb;
use crate::reglages_appareil::{Son, VueSon};
use crate::reglages_souris::ReglagesSouris;
use crate::touches_g::Actions;
use std::time::Instant;

struct FausseSouris {
    leds: [Rgb; 3],
    pilotee: bool,
}

impl Appareil for FausseSouris {
    fn id(&self) -> &str {
        "souris"
    }
    fn nom(&self) -> &str {
        "NIGHTSWORD v2 WIRELESS SD"
    }
    fn genre(&self) -> Genre {
        Genre::Souris
    }
    fn nb_led(&self) -> usize {
        self.leds.len()
    }
    fn etat(&self) -> String {
        if self.pilotee { "Connectée" } else { "Pas encore connectée à CinnaSync" }.into()
    }
    fn pilotage(&self) -> Option<Pilotage> {
        Some(if self.pilotee { Pilotage::Ok } else { Pilotage::Non })
    }
    fn batterie(&self) -> Option<u8> {
        Some(84)
    }
    fn afficher(&mut self, leds: &[Rgb]) -> Result<(), String> {
        self.leds.copy_from_slice(leds);
        Ok(())
    }
    fn rendre_la_main(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn regler_souris(&mut self, r: &ReglagesSouris, _palier: usize) -> Result<(), String> {
        self.pilotee = r.pilotee;
        Ok(())
    }
}

pub fn souris() -> Box<dyn Appareil> {
    Box::new(FausseSouris { leds: [Rgb::NOIR; 3], pilotee: false })
}

/// Identifiant, nom, genre, nombre de LED : le matériel de Luc, plus celui de Yujin.
const MATERIEL: [(&str, &str, Genre, usize); 6] = [
    ("clavier", "K100 RGB", Genre::Clavier, 0),
    ("casque", "VIRTUOSO MAX WIRELESS", Genre::Casque, 6),
    ("dominator", "DOMINATOR PLATINUM RGB", Genre::Ram, 24),
    ("vengeance", "VENGEANCE RGB PRO", Genre::Ram, 20),
    ("ventilos", "Ventilos RX RGB", Genre::Ventilos, 24),
    ("pompe", "TITAN 360 RX RGB", Genre::Pompe, 20),
];

/// Numéro (celui du SDK d'iCUE) et place approchée des LED du K100 français, relevée sur la
/// photo du produit. Le vrai clavier donne les siens par iCUE.
fn touches_k100() -> Vec<(u32, [f32; 2])> {
    const G: u32 = 1 << 16;
    const BORD: u32 = 2 << 16;
    const DIVERS: u32 = 3 << 16;
    let mut p = Vec::new();
    for (premier, y, debut, n) in [
        (1, 225.0, 137.0, 1), (2, 225.0, 240.0, 4), (6, 225.0, 524.0, 4), (10, 225.0, 808.0, 4), (84, 225.0, 1067.0, 3), (101, 225.0, 1267.0, 4),
        (14, 285.0, 137.0, 13), (27, 285.0, 960.0, 1), (87, 285.0, 1067.0, 3), (105, 285.0, 1267.0, 4),
        (28, 346.0, 152.0, 1), (29, 346.0, 229.0, 12), (54, 375.0, 980.0, 1), (90, 346.0, 1067.0, 3), (109, 346.0, 1267.0, 3), (112, 380.0, 1450.0, 1),
        (41, 407.0, 160.0, 1), (42, 407.0, 244.0, 11), (97, 407.0, 915.0, 1), (113, 407.0, 1267.0, 3),
        (55, 468.0, 146.0, 1), (56, 468.0, 213.0, 11), (67, 468.0, 937.0, 1), (93, 468.0, 1128.0, 1), (116, 468.0, 1267.0, 3), (120, 500.0, 1450.0, 1),
        (68, 530.0, 146.0, 3), (71, 530.0, 526.0, 1), (72, 530.0, 754.0, 1), (129, 530.0, 831.0, 1), (74, 530.0, 906.0, 2),
        (94, 530.0, 1067.0, 3), (121, 530.0, 1297.0, 1), (122, 530.0, 1389.0, 1),
        (99, 125.0, 268.0, 1), (100, 125.0, 1266.0, 1), (DIVERS + 1, 125.0, 690.0, 3),
    ] {
        p.extend((0..n).map(|i| (premier + i, [debut + 61.0 * i as f32, y])));
    }
    p.extend((0..6).map(|i| (G + 1 + i, [54.0, 225.0 + 61.0 * i as f32])));
    // L'anneau de la molette.
    p.extend((0..8).map(|i| (DIVERS + 4 + i, [190.0 + 30.0 * (i as f32 * 0.785).cos(), 125.0 + 30.0 * (i as f32 * 0.785).sin()])));
    // Le bord lumineux : 22 LED en haut, 11 de chaque côté.
    p.extend((0..22).map(|i| (BORD + 1 + i, [60.0 + 1380.0 * i as f32 / 21.0, 88.0])));
    p.extend((0..22).map(|i| (BORD + 23 + i, [if i < 11 { 0.0 } else { 1500.0 }, 104.0 + 471.0 * (i % 11) as f32 / 10.0])));
    p.into_iter().map(|(id, [x, y])| (id, [x / 1500.0, (y - 88.0) / 487.0])).collect()
}

/// Un faux iCUE, dont chaque appareil fait tourner doucement ses couleurs.
pub struct FauxIcue {
    debut: Instant,
    suivis: Vec<Suivi>,
}

impl FauxIcue {
    pub fn nouveau() -> FauxIcue {
        let suivis = MATERIEL
            .iter()
            .map(|&(id, nom, genre, n)| {
                let clavier = genre == Genre::Clavier;
                let (ids, positions): (Vec<u32>, Vec<_>) = if clavier { touches_k100() } else { Vec::new() }.into_iter().unzip();
                let n = n.max(positions.len());
                let son = |son, valeur| VueSon { son, valeur, reglable: true };
                let casque = genre == Genre::Casque;
                Suivi {
                    id: id.into(),
                    nom: nom.into(),
                    genre,
                    positions,
                    leds: vec![Rgb::NOIR; n],
                    ids: if clavier { ids } else { (1..=n as u32).collect() },
                    batterie: casque.then_some(71),
                    sons: if casque { vec![son(Son::Micro, 1), son(Son::RetourVoix, 0), son(Son::Surround, 0), son(Son::Egaliseur, 1)] } else { Vec::new() },
                    touches_g: if clavier { (1..=6).collect() } else { Vec::new() },
                    probleme: None,
                }
            })
            .collect();
        FauxIcue { debut: Instant::now(), suivis }
    }
}

impl Source for FauxIcue {
    fn appareils(&mut self, _regarder: bool) -> Result<Vec<Suivi>, String> {
        let t = self.debut.elapsed().as_secs_f64() * 30.0;
        for (k, s) in self.suivis.iter_mut().enumerate() {
            let n = s.leds.len() as f64;
            for (i, c) in s.leds.iter_mut().enumerate() {
                let place = s.positions.get(i).map_or(i as f64 / n, |p| p[0] as f64);
                *c = teinte(t + k as f64 * 60.0 + place * 150.0);
            }
        }
        Ok(self.suivis.clone())
    }
    fn peindre(&mut self, _id: &str, _leds: Vec<Option<Rgb>>) {}
    fn regler_son(&mut self, id: &str, son: Son, valeur: i32) -> Result<(), String> {
        let sons = self.suivis.iter_mut().filter(|s| s.id == id).flat_map(|s| &mut s.sons);
        sons.filter(|s| s.son == son).for_each(|s| s.valeur = valeur);
        Ok(())
    }
    fn definir_touches(&mut self, _actions: Actions) {}
}

/// Couleur vive d'une teinte en degrés.
fn teinte(h: f64) -> Rgb {
    let h = h.rem_euclid(360.0) / 60.0;
    let x = ((1.0 - (h % 2.0 - 1.0).abs()) * 255.0) as u8;
    match h as u8 {
        0 => Rgb(255, x, 0),
        1 => Rgb(x, 255, 0),
        2 => Rgb(0, 255, x),
        3 => Rgb(0, x, 255),
        4 => Rgb(x, 0, 255),
        _ => Rgb(255, 0, x),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toutes_les_touches_sont_sur_le_clavier() {
        let p = touches_k100();
        assert!((150..=190).contains(&p.len()), "{} LED", p.len());
        assert!(p.iter().flat_map(|(_, p)| p).all(|v| (0.0..=1.0).contains(v)));
        let numeros: std::collections::HashSet<_> = p.iter().map(|(id, _)| id).collect();
        assert_eq!(numeros.len(), p.len(), "un numéro par LED");
    }
}
