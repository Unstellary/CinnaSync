//! Le boîtier du PC : les modèles de Corsair, leurs places de ventilos, et ce que
//! l'utilisateur a posé dessus. **Un dessin seulement** : rien ici n'ouvre le hub iCUE LINK
//! ni n'envoie quoi que ce soit aux ventilos ou à la pompe.
//!
//! Places et dimensions : guides de Corsair (corsair.com/explorer), complétés par les
//! fiches de TechPowerUp, Tom's Hardware, Guru3D et PC Gamer, relevés le 29/12/2026. Un
//! modèle dont les places n'ont pas été trouvées n'est pas dans la liste. Ventilos et
//! nombre de LED : `lsh.json` d'OpenLinkHub.

use crate::hid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PID_HUB: u16 = 0x0c3f;
const NOM_MAX: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Face {
    Avant,
    Dessus,
    Arriere,
    /// Le long de la carte mère.
    Cote,
    /// Sur le cache de l'alimentation.
    Cache,
    Bas,
}
use Face::*;

/// Combien de ventilos de 120 mm **ou** de 140 mm sur une face.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Places {
    pub face: Face,
    pub p120: u8,
    pub p140: u8,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Boitier {
    pub id: &'static str,
    pub nom: &'static str,
    /// Longueur, largeur et hauteur en mm.
    pub taille: [u16; 3],
    /// Carte mère la plus grande : `atx`, `matx` ou `itx`.
    pub carte: &'static str,
    pub places: &'static [Places],
}

const fn p(face: Face, p120: u8, p140: u8) -> Places {
    Places { face, p120, p140 }
}
const fn b(id: &'static str, nom: &'static str, taille: [u16; 3], carte: &'static str, places: &'static [Places]) -> Boitier {
    Boitier { id, nom, taille, carte, places }
}

pub const BOITIERS: &[Boitier] = &[
    b("frame-4000d", "FRAME 4000D", [487, 239, 486], "atx", &[p(Avant, 3, 2), p(Dessus, 3, 2), p(Cote, 3, 2), p(Arriere, 1, 1), p(Cache, 2, 0)]),
    b("frame-4000x", "FRAME 4000X", [487, 239, 486], "atx", &[p(Avant, 3, 2), p(Dessus, 3, 2), p(Cote, 3, 2), p(Arriere, 1, 1), p(Cache, 2, 0), p(Bas, 1, 0)]),
    b("frame-4000d-lcd", "FRAME 4000D LCD", [487, 239, 486], "atx", &[p(Avant, 3, 2), p(Dessus, 3, 2), p(Cote, 3, 2), p(Arriere, 1, 1), p(Cache, 2, 0), p(Bas, 1, 0)]),
    b("frame-4000d-wood", "FRAME 4000D WOOD", [487, 239, 486], "atx", &[p(Avant, 3, 2), p(Dessus, 3, 2), p(Cote, 3, 2), p(Arriere, 1, 1), p(Cache, 2, 0), p(Bas, 1, 0)]),
    b("frame-4500x", "FRAME 4500X", [542, 250, 556], "atx", &[p(Dessus, 3, 2), p(Cote, 3, 2), p(Arriere, 1, 1), p(Cache, 2, 0), p(Bas, 1, 0)]),
    b("frame-5000d", "FRAME 5000D", [542, 250, 556], "atx", &[p(Avant, 3, 3), p(Dessus, 3, 3), p(Cote, 3, 3), p(Arriere, 1, 1), p(Cache, 2, 0), p(Bas, 2, 2)]),
    b("frame-5000d-wood", "FRAME 5000D WOOD", [542, 250, 556], "atx", &[p(Avant, 3, 3), p(Dessus, 3, 3), p(Cote, 3, 3), p(Arriere, 1, 1), p(Bas, 1, 0)]),
    b("warthog", "WARTHOG", [546, 284, 534], "atx", &[p(Avant, 3, 2), p(Dessus, 3, 2), p(Cote, 3, 2), p(Arriere, 1, 1), p(Cache, 2, 0), p(Bas, 1, 0)]),
    b("air-5400", "AIR 5400", [470, 340, 467], "atx", &[p(Avant, 3, 0), p(Dessus, 3, 0), p(Bas, 3, 0), p(Arriere, 1, 0)]),
    b("2000d", "2000D AIRFLOW", [271, 200, 458], "itx", &[p(Avant, 3, 0), p(Cote, 3, 2), p(Arriere, 2, 0)]),
    b("2500x", "2500X", [479, 304, 376], "matx", &[p(Dessus, 3, 2), p(Cote, 2, 0), p(Bas, 3, 2), p(Arriere, 1, 0)]),
    b("2500d", "2500D AIRFLOW", [479, 304, 376], "matx", &[p(Avant, 2, 2), p(Dessus, 3, 2), p(Cote, 2, 0), p(Bas, 3, 2), p(Arriere, 1, 0)]),
    b("2800x", "2800X", [436, 232, 447], "matx", &[p(Dessus, 3, 2), p(Cote, 3, 0), p(Arriere, 1, 0), p(Cache, 2, 0), p(Bas, 1, 0)]),
    b("3000d", "3000D AIRFLOW", [462, 230, 466], "atx", &[p(Avant, 3, 2), p(Dessus, 2, 2), p(Arriere, 1, 0), p(Cache, 2, 0)]),
    b("3500x", "3500X", [460, 240, 506], "atx", &[p(Dessus, 3, 2), p(Cote, 3, 2), p(Bas, 3, 2), p(Arriere, 1, 0)]),
    b("4000d", "4000D AIRFLOW", [453, 230, 466], "atx", &[p(Avant, 3, 2), p(Dessus, 2, 2), p(Arriere, 1, 0)]),
    b("4000x", "4000X RGB", [453, 230, 466], "atx", &[p(Avant, 3, 2), p(Dessus, 2, 2), p(Arriere, 1, 0)]),
    b("5000d", "5000D AIRFLOW", [520, 245, 520], "atx", &[p(Avant, 3, 2), p(Dessus, 3, 2), p(Cote, 3, 0), p(Arriere, 1, 0), p(Cache, 2, 0)]),
    b("5000x", "5000X RGB", [520, 245, 520], "atx", &[p(Avant, 3, 2), p(Dessus, 3, 2), p(Cote, 3, 0), p(Arriere, 1, 0), p(Cache, 2, 0)]),
    b("6500x", "6500X", [481, 328, 496], "atx", &[p(Dessus, 3, 3), p(Cote, 3, 0), p(Bas, 3, 3), p(Arriere, 1, 1)]),
    b("6500d", "6500D AIRFLOW", [481, 328, 496], "atx", &[p(Avant, 3, 2), p(Dessus, 3, 3), p(Cote, 3, 0), p(Bas, 3, 3), p(Arriere, 1, 1)]),
    b("7000d", "7000D AIRFLOW", [550, 248, 600], "atx", &[p(Avant, 4, 3), p(Dessus, 3, 3), p(Cote, 4, 0), p(Arriere, 1, 1)]),
    b("7000x", "7000X RGB", [550, 248, 600], "atx", &[p(Avant, 4, 3), p(Dessus, 3, 3), p(Cote, 4, 0), p(Arriere, 1, 1)]),
    b("9000d", "9000D RGB AIRFLOW", [698, 307, 698], "atx", &[p(Avant, 8, 3), p(Dessus, 8, 3), p(Cote, 3, 0), p(Arriere, 2, 1)]),
    b("465x", "465X RGB", [467, 216, 455], "atx", &[p(Avant, 3, 2), p(Dessus, 2, 1), p(Arriere, 1, 0)]),
    b("680x", "680X RGB", [423, 344, 505], "atx", &[p(Avant, 3, 2), p(Dessus, 2, 2), p(Bas, 2, 2), p(Arriere, 1, 1)]),
];

/// Un ventilo. `anneau` dit comment il s'éclaire : `double`, `bord`, `moyeu` ou `aucun`.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Modele {
    pub id: &'static str,
    pub nom: &'static str,
    pub leds: u8,
    pub anneau: &'static str,
    pub link: bool,
}

const fn v(id: &'static str, nom: &'static str, leds: u8, anneau: &'static str) -> Modele {
    Modele { id, nom, leds, anneau, link: true }
}
pub const VENTILOS: &[Modele] = &[
    v("rx-rgb", "RX RGB", 8, "moyeu"),
    v("rx-max-rgb", "RX MAX RGB", 8, "moyeu"),
    v("lx-rgb", "LX RGB", 18, "bord"),
    v("qx-rgb", "QX RGB", 34, "double"),
    v("rx", "RX", 0, "aucun"),
    v("rx-max", "RX MAX", 0, "aucun"),
    Modele { id: "autre", nom: "Autre ventilo", leds: 0, anneau: "aucun", link: false },
];

/// Un refroidisseur à eau iCUE LINK : `nb` ventilos de `taille` mm sur son radiateur.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Watercooling {
    pub id: &'static str,
    pub nom: &'static str,
    pub taille: u8,
    pub nb: u8,
}
const fn w(id: &'static str, nom: &'static str, taille: u8, nb: u8) -> Watercooling {
    Watercooling { id, nom, taille, nb }
}
pub const REFROIDISSEURS: &[Watercooling] = &[
    w("titan-240", "TITAN 240", 120, 2),
    w("titan-280", "TITAN 280", 140, 2),
    w("titan-360", "TITAN 360", 120, 3),
    w("titan-420", "TITAN 420", 140, 3),
    w("h100i", "H100i iCUE LINK", 120, 2),
    w("h115i", "H115i iCUE LINK", 140, 2),
    w("h150i", "H150i iCUE LINK", 120, 3),
    w("h170i", "H170i iCUE LINK", 140, 3),
];

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Ventilo {
    pub modele: String,
    #[serde(default)]
    pub nom: String,
    /// `true` : il souffle vers l'extérieur.
    #[serde(default)]
    pub sortie: bool,
}

/// Ce qui est posé sur une face, place par place.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rangee {
    /// 120 ou 140.
    pub taille: u8,
    pub ventilos: Vec<Option<Ventilo>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Radiateur {
    pub modele: String,
    pub face: Face,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Couleur {
    #[default]
    Noir,
    Blanc,
    /// Le WARTHOG.
    Olive,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReglagesBoitier {
    /// Vide : pas encore choisi.
    pub modele: String,
    pub couleur: Couleur,
    pub faces: BTreeMap<Face, Rangee>,
    pub radiateur: Option<Radiateur>,
}

impl ReglagesBoitier {
    pub fn verifier(&self) -> Result<(), String> {
        if self.modele.is_empty() {
            return if *self == ReglagesBoitier::default() { Ok(()) } else { Err("Choisis d'abord ton boîtier.".into()) };
        }
        let b = BOITIERS.iter().find(|b| b.id == self.modele).ok_or("Ce boîtier n'est pas dans la liste.")?;
        let places = |face: Face, taille: u8| b.places.iter().find(|p| p.face == face).map_or(0, |p| if taille == 140 { p.p140 } else { p.p120 });
        for (face, r) in &self.faces {
            if !matches!(r.taille, 120 | 140) {
                return Err("Un ventilo fait 120 ou 140 mm.".into());
            }
            if r.ventilos.len() > places(*face, r.taille) as usize {
                return Err(format!("Il n'y a pas assez de places de {} mm ici sur ce boîtier.", r.taille));
            }
            for x in r.ventilos.iter().flatten() {
                if VENTILOS.iter().all(|m| m.id != x.modele) {
                    return Err("Ce ventilo n'est pas dans la liste.".into());
                }
                if x.nom.chars().count() > NOM_MAX || x.nom.chars().any(char::is_control) {
                    return Err(format!("Un nom fait {NOM_MAX} caractères au plus."));
                }
            }
        }
        if let Some(r) = &self.radiateur {
            let m = REFROIDISSEURS.iter().find(|m| m.id == r.modele).ok_or("Ce refroidisseur n'est pas dans la liste.")?;
            if r.face == Cache || places(r.face, m.taille) < m.nb {
                return Err(format!("Le {} ne tient pas à cet endroit.", m.nom));
            }
            if self.faces.get(&r.face).is_some_and(|f| f.taille != m.taille) {
                return Err(format!("Le {} prend des ventilos de {} mm.", m.nom, m.taille));
            }
        }
        Ok(())
    }
}

/// Le catalogue, pour la page.
#[derive(Debug, Serialize)]
pub struct Catalogue {
    pub boitiers: &'static [Boitier],
    pub ventilos: &'static [Modele],
    pub refroidisseurs: &'static [Watercooling],
}
pub const CATALOGUE: Catalogue = Catalogue { boitiers: BOITIERS, ventilos: VENTILOS, refroidisseurs: REFROIDISSEURS };

/// Un hub iCUE LINK est-il branché ? D'après la liste de Windows, sans jamais l'ouvrir.
pub fn hub_branche() -> bool {
    static VU: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut vu = VU.lock().unwrap();
    match *vu {
        Some((quand, oui)) if quand.elapsed() < Duration::from_secs(5) => oui,
        _ => {
            let oui = hid::branches().contains(&PID_HUB);
            *vu = Some((Instant::now(), oui));
            oui
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lire(s: &str) -> Result<(), String> {
        serde_json::from_str::<ReglagesBoitier>(s).map_err(|e| e.to_string())?.verifier()
    }

    #[test]
    fn catalogue_coherent() {
        for (i, b) in BOITIERS.iter().enumerate() {
            assert!(BOITIERS[..i].iter().all(|x| x.id != b.id && x.nom != b.nom), "{}", b.id);
            for (j, x) in b.places.iter().enumerate() {
                assert!(b.places[..j].iter().all(|y| y.face != x.face) && x.p120 > 0, "{} {:?}", b.id, x.face);
                // Des dimensions dans le mauvais ordre se verraient ici. Huit : deux rangées.
                let long = b.taille[if matches!(x.face, Dessus | Bas | Cache) { 0 } else { 2 }];
                for (n, t) in [(x.p120, 120), (x.p140, 140)] {
                    assert!(if n > 4 { n / 2 } else { n } as u16 * t <= long, "{} {:?}", b.id, x.face);
                }
            }
        }
        assert_eq!(hid::nom_protege(PID_HUB), Some("Hub iCUE LINK"));
    }

    #[test]
    fn pas_plus_de_ventilos_que_de_places() {
        let rx = r#"{"modele":"rx-rgb"}"#;
        assert_eq!(lire("{}"), Ok(()));
        assert_eq!(lire(&format!(r#"{{"modele":"4000d","faces":{{"avant":{{"taille":120,"ventilos":[{rx},null,{rx}]}}}}}}"#)), Ok(()));
        assert!(lire(&format!(r#"{{"modele":"4000d","faces":{{"avant":{{"taille":140,"ventilos":[{rx},null,{rx}]}}}}}}"#)).is_err());
        assert!(lire(&format!(r#"{{"modele":"4000d","faces":{{"cote":{{"taille":120,"ventilos":[{rx}]}}}}}}"#)).is_err());
        assert!(lire(r#"{"modele":"4000d","faces":{"avant":{"taille":120,"ventilos":[{"modele":"inconnu"}]}}}"#).is_err());
        assert!(lire(r#"{"modele":"inconnu"}"#).is_err());
    }

    #[test]
    fn un_radiateur_a_sa_place() {
        assert_eq!(lire(r#"{"modele":"4000d","radiateur":{"modele":"titan-360","face":"avant"}}"#), Ok(()));
        assert!(lire(r#"{"modele":"4000d","radiateur":{"modele":"titan-360","face":"dessus"}}"#).is_err());
        assert!(lire(r#"{"modele":"5000d","radiateur":{"modele":"titan-240","face":"cache"}}"#).is_err());
        assert!(lire(r#"{"modele":"4000d","radiateur":{"modele":"titan-360","face":"avant"},"faces":{"avant":{"taille":140,"ventilos":[]}}}"#).is_err());
    }
}
