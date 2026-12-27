//! Faux appareils, pour travailler l'interface sur un PC sans matériel Corsair.

use crate::appareil::{Appareil, Genre, Pilotage, Source, Suivi};
use crate::couleur::Rgb;
use crate::reglages_souris::ReglagesSouris;
use std::time::Instant;

pub struct Faux {
    id: &'static str,
    nom: &'static str,
    genre: Genre,
    leds: Vec<Rgb>,
    positions: Vec<[f32; 2]>,
    batterie: Option<u8>,
    pilotee: bool,
}

impl Appareil for Faux {
    fn id(&self) -> &str {
        self.id
    }
    fn nom(&self) -> &str {
        self.nom
    }
    fn genre(&self) -> Genre {
        self.genre
    }
    fn nb_led(&self) -> usize {
        self.leds.len()
    }
    fn positions(&self) -> &[[f32; 2]] {
        &self.positions
    }
    fn etat(&self) -> String {
        if self.genre == Genre::Souris && !self.pilotee { "Pas encore connectée à CinnaSync" } else { "Connecté" }.into()
    }
    fn pilotage(&self) -> Option<Pilotage> {
        (self.genre == Genre::Souris).then_some(if self.pilotee { Pilotage::Ok } else { Pilotage::Non })
    }
    fn batterie(&self) -> Option<u8> {
        self.batterie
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

/// Identifiant, nom, genre, nombre de LED : le matériel de Luc, plus la pompe de Yujin.
const MATERIEL: [(&str, &str, Genre, usize); 7] = [
    ("souris", "NIGHTSWORD v2 WIRELESS SD", Genre::Souris, 3),
    ("clavier", "K100 RGB", Genre::Clavier, 0),
    ("casque", "VIRTUOSO MAX WIRELESS", Genre::Casque, 6),
    ("dominator", "DOMINATOR PLATINUM RGB", Genre::Ram, 24),
    ("vengeance", "VENGEANCE RGB PRO", Genre::Ram, 20),
    ("ventilos", "Ventilos RX RGB", Genre::Ventilos, 24),
    ("pompe", "TITAN 360 RX RGB", Genre::Pompe, 20),
];

pub fn appareils() -> Vec<Box<dyn Appareil>> {
    MATERIEL
        .iter()
        .map(|&(id, nom, genre, n)| {
            let positions = if genre == Genre::Clavier { touches_k100() } else { Vec::new() };
            let batterie = (genre == Genre::Souris).then_some(84);
            Box::new(Faux { id, nom, genre, leds: vec![Rgb::NOIR; n.max(positions.len())], positions, batterie, pilotee: false }) as Box<dyn Appareil>
        })
        .collect()
}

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
pub struct FauxIcue(Instant);

impl FauxIcue {
    pub fn nouveau() -> FauxIcue {
        FauxIcue(Instant::now())
    }
}

impl Source for FauxIcue {
    fn appareils(&mut self) -> Result<Vec<Suivi>, String> {
        let t = self.0.elapsed().as_secs_f64() * 30.0;
        let faux = |id: &str, nom: &str, genre, decalage: f64| Suivi {
            id: id.into(),
            nom: nom.into(),
            genre,
            positions: Vec::new(),
            leds: (0..24).map(|i| teinte(t + decalage + i as f64 * 6.0)).collect(),
        };
        Ok(vec![faux("clavier", "K100 RGB", Genre::Clavier, 0.0), faux("ventilos", "Ventilos RX RGB", Genre::Ventilos, 120.0)])
    }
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
