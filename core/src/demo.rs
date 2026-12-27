//! Faux appareils, pour travailler l'interface sur un PC sans matériel Corsair.

use crate::appareil::{Appareil, Genre, Source};
use crate::couleur::Rgb;
use std::time::Instant;

pub struct Faux {
    id: &'static str,
    nom: &'static str,
    genre: Genre,
    leds: Vec<Rgb>,
    batterie: Option<u8>,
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
    fn regler_dpi(&mut self, _dpi: u16) -> Result<(), String> {
        if self.genre == Genre::Souris {
            Ok(())
        } else {
            Err("cet appareil n'a pas de vitesse de curseur".into())
        }
    }
}

pub fn appareils() -> Vec<Box<dyn Appareil>> {
    let faux = |id, nom, genre, n, batterie| Box::new(Faux { id, nom, genre, leds: vec![Rgb::NOIR; n], batterie }) as Box<dyn Appareil>;
    vec![
        faux("souris", "Nightsword v2", Genre::Souris, 3, Some(84)),
        faux("ventilos", "Ventilos RX RGB", Genre::Ventilos, 24, None),
        faux("pompe", "Titan 360 RX", Genre::Pompe, 20, None),
        faux("clavier", "Clavier", Genre::Clavier, 60, None),
        faux("ram", "Mémoire", Genre::Ram, 20, None),
    ]
}

/// Un faux iCUE, dont chaque appareil fait tourner doucement ses couleurs.
pub struct FauxIcue(Instant);

impl FauxIcue {
    pub fn nouveau() -> FauxIcue {
        FauxIcue(Instant::now())
    }
}

impl Source for FauxIcue {
    fn appareils(&self) -> Vec<(String, String)> {
        vec![("ventilos".into(), "Ventilos RX RGB".into()), ("clavier".into(), "Clavier".into())]
    }

    fn couleurs(&mut self, id: &str) -> Result<Vec<Rgb>, String> {
        let (n, decalage) = match id {
            "ventilos" => (24, 0.0),
            "clavier" => (60, 120.0),
            _ => return Err("cet appareil n'est plus dans iCUE : choisis-en un autre".into()),
        };
        let t = self.0.elapsed().as_secs_f64() * 30.0 + decalage;
        Ok((0..n).map(|i| teinte(t + i as f64 * 90.0 / n as f64)).collect())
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
