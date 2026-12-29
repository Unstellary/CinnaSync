//! Faux appareils, pour travailler l'interface sur un PC sans matériel Corsair.

use crate::appareil::{Appareil, Genre, Pilotage, Source, Suivi};
use crate::couleur::Rgb;
use crate::reglages_appareil::{ReglagesAppareil, Son, VueSon};
use crate::reglages_souris::ReglagesSouris;
use std::collections::BTreeMap;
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

/// Un faux iCUE, dont chaque appareil fait tourner doucement ses couleurs.
pub struct FauxIcue {
    debut: Instant,
    suivis: Vec<Suivi>,
    sans_icue: bool,
}

impl FauxIcue {
    pub fn nouveau() -> FauxIcue {
        // Pour voir la page avec un autre clavier : CINNASYNC_CLAVIER="K70 CORE RGB".
        let voulu = std::env::var("CINNASYNC_CLAVIER").ok();
        let autre = crate::claviers::MODELES.iter().find(|m| voulu.as_deref() == Some(m.nom));
        let suivis = MATERIEL
            .iter()
            .map(|&(id, nom, genre, n)| {
                let clavier = genre == Genre::Clavier;
                let (ids, positions): (Vec<u32>, Vec<_>) = if clavier { autre.map_or_else(crate::k100::leds, |m| m.leds()) } else { Vec::new() }.into_iter().map(|l| (l.id, l.position)).unzip();
                let n = n.max(positions.len());
                let son = |son, valeur| VueSon { son, valeur, reglable: true };
                let casque = genre == Genre::Casque;
                Suivi {
                    id: id.into(),
                    nom: autre.filter(|_| clavier).map_or(nom, |m| m.nom).into(),
                    genre,
                    positions,
                    leds: vec![Rgb::NOIR; n],
                    ids: if clavier { ids } else { (1..=n as u32).collect() },
                    batterie: casque.then_some(71),
                    sons: if casque { vec![son(Son::Micro, 1), son(Son::RetourVoix, 0), son(Son::Surround, 0), son(Son::Egaliseur, 1)] } else { Vec::new() },
                    touches_g: if clavier && autre.is_none() { (1..=6).collect() } else { Vec::new() },
                    probleme: None,
                    natif: false,
                }
            })
            .collect();
        FauxIcue { debut: Instant::now(), suivis, sans_icue: false }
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
        let mut suivis = self.suivis.clone();
        if self.sans_icue {
            let ram: Vec<String> = crate::ram::ALLUMEES.lock().unwrap().iter().map(|r| r.modele.clone()).collect();
            suivis.retain(|s| matches!(s.genre, Genre::Clavier | Genre::Casque) || ram.contains(&s.nom));
            suivis.iter_mut().for_each(|s| (s.natif, s.sons) = (true, Vec::new()));
        }
        Ok(suivis)
    }
    fn peindre(&mut self, _id: &str, _leds: Vec<Option<Rgb>>) {}
    fn regler_son(&mut self, id: &str, son: Son, valeur: i32) -> Result<(), String> {
        let sons = self.suivis.iter_mut().filter(|s| s.id == id).flat_map(|s| &mut s.sons);
        sons.filter(|s| s.son == son).for_each(|s| s.valeur = valeur);
        Ok(())
    }
    fn definir_reglages(&mut self, _reglages: &BTreeMap<String, ReglagesAppareil>) {}
    fn sans_icue(&mut self, actif: bool) {
        self.sans_icue = actif;
        crate::ram::SANS_ICUE.store(actif, std::sync::atomic::Ordering::SeqCst);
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
