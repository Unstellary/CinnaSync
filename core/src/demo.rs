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

/// Place approchée des LED du K100 français, relevée sur la photo du produit. Le vrai
/// clavier donne les siennes par iCUE.
fn touches_k100() -> Vec<[f32; 2]> {
    let mut p = Vec::new();
    let mut rangee = |y: f32, debut: f32, n: usize| p.extend((0..n).map(|i| [debut + 61.0 * i as f32, y]));
    for i in 0..6 {
        rangee(225.0 + 61.0 * i as f32, 54.0, 1); // touches G
    }
    for (debut, n) in [(137.0, 1), (240.0, 4), (524.0, 4), (808.0, 4), (1067.0, 3), (1267.0, 4)] {
        rangee(225.0, debut, n);
    }
    for (y, debut, n) in [
        (285.0, 137.0, 13), (285.0, 960.0, 1), (285.0, 1067.0, 3), (285.0, 1267.0, 4),
        (346.0, 152.0, 1), (346.0, 229.0, 12), (375.0, 980.0, 1), (346.0, 1067.0, 3), (346.0, 1267.0, 3), (380.0, 1450.0, 1),
        (407.0, 160.0, 1), (407.0, 244.0, 12), (407.0, 1267.0, 3),
        (468.0, 146.0, 1), (468.0, 213.0, 11), (468.0, 937.0, 1), (468.0, 1128.0, 1), (468.0, 1267.0, 3), (500.0, 1450.0, 1),
        (530.0, 146.0, 1), (530.0, 221.0, 1), (530.0, 297.0, 1), (530.0, 526.0, 1), (530.0, 754.0, 1), (530.0, 831.0, 1), (530.0, 906.0, 1), (530.0, 984.0, 1),
        (530.0, 1067.0, 3), (530.0, 1297.0, 1), (530.0, 1389.0, 1),
        (125.0, 112.0, 1), (125.0, 190.0, 1), (125.0, 268.0, 1), (125.0, 750.0, 1), (125.0, 1266.0, 1),
    ] {
        rangee(y, debut, n);
    }
    // Le bord lumineux : 22 LED en haut, 11 de chaque côté.
    p.extend((0..22).map(|i| [1500.0 * i as f32 / 21.0, 88.0]));
    p.extend((0..11).flat_map(|i| [0.0, 1500.0].map(|x| [x, 104.0 + 471.0 * i as f32 / 10.0])));
    p.iter().map(|[x, y]| [x / 1500.0, (y - 88.0) / 487.0]).collect()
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
                let positions = if clavier { touches_k100() } else { Vec::new() };
                let n = n.max(positions.len());
                let son = |son, valeur| VueSon { son, valeur, reglable: true };
                let casque = genre == Genre::Casque;
                Suivi {
                    id: id.into(),
                    nom: nom.into(),
                    genre,
                    positions,
                    leds: vec![Rgb::NOIR; n],
                    ids: (1..=n as u32).collect(),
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
        assert!(p.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
    }
}
