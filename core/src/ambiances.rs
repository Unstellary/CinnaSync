//! Les ambiances : ce que Luc choisit d'un clic.

use crate::couleur::Rgb;
use crate::nebuleuse;
use crate::presets::{Mouvement, Preset};
use crate::rgb::{run_effect, ActiveRgb, FrameInputs, Profile, RgbState};
use serde::Serialize;
use std::time::{Instant, SystemTime};

/// Finesse d'une ambiance sur un appareil dont on connaît la place des LED.
pub(crate) const TRANCHES: usize = 48;

pub const SUIVRE_ICUE: &str = "suivre-icue";
pub const COULEUR_FIXE: &str = "couleur-fixe";

#[derive(Debug, Clone, PartialEq)]
enum Recette {
    SuivreIcue,
    /// La couleur choisie par l'utilisateur.
    AuChoix,
    Fixe(Rgb),
    /// Va-et-vient doux entre la couleur et le noir, en tant de secondes.
    Respiration(Rgb, f64),
    /// Effet d'OpenLinkHub et sa durée (plus grand = plus lent).
    Effet(&'static str, f64),
    /// La seule à deux dimensions : elle a besoin de la place de chaque lumière.
    Nebuleuse,
    Preset(Preset),
}

#[derive(Debug, Clone, Serialize)]
pub struct Ambiance {
    pub id: String,
    pub nom: String,
    pub aide: &'static str,
    /// Couleurs de la vignette, en CSS.
    pub apercu: Vec<String>,
    #[serde(skip)]
    recette: Recette,
}

struct Modele {
    id: &'static str,
    nom: &'static str,
    aide: &'static str,
    apercu: &'static [&'static str],
    recette: Recette,
}

const TOUTES: &[Modele] = &[
    Modele { id: SUIVRE_ICUE, nom: "Suivre iCUE", aide: "Les couleurs choisies dans iCUE", apercu: &["#8b5cf6", "#ec4899", "#22d3ee"], recette: Recette::SuivreIcue },
    Modele { id: "violet", nom: "Violet", aide: "Une couleur calme et unie", apercu: &["#7c3aed", "#7c3aed"], recette: Recette::Fixe(Rgb(0x7c, 0x3a, 0xed)) },
    Modele { id: "nebuleuse", nom: "Nébuleuse", aide: "Des nuages de couleurs qui dérivent", apercu: &["#1d4ed8", "#7e22ce", "#db2777", "#0891b2"], recette: Recette::Nebuleuse },
    Modele { id: "respiration", nom: "Respiration", aide: "Le violet va et vient", apercu: &["#2e1065", "#a855f7", "#2e1065"], recette: Recette::Respiration(Rgb(0xa8, 0x55, 0xf7), 4.0) },
    Modele { id: "arc-en-ciel", nom: "Arc-en-ciel", aide: "Toutes les couleurs, en mouvement", apercu: &["#ef4444", "#eab308", "#22c55e", "#3b82f6", "#a855f7"], recette: Recette::Effet("rainbow", 8.0) },
    Modele { id: "pastel", nom: "Pastel", aide: "Un arc-en-ciel tout doux", apercu: &["#fbcfe8", "#ddd6fe", "#bae6fd", "#bbf7d0"], recette: Recette::Effet("watercolor", 40.0) },
    Modele { id: "blanc-chaud", nom: "Blanc chaud", aide: "Comme une lampe de bureau", apercu: &["#ffb46b", "#ffb46b"], recette: Recette::Fixe(Rgb(0xff, 0xb4, 0x6b)) },
    Modele { id: COULEUR_FIXE, nom: "Ma couleur", aide: "Choisis la couleur que tu veux", apercu: &[], recette: Recette::AuChoix },
];

impl From<&Modele> for Ambiance {
    fn from(m: &Modele) -> Self {
        Ambiance { id: m.id.into(), nom: m.nom.into(), aide: m.aide, apercu: m.apercu.iter().map(|c| c.to_string()).collect(), recette: m.recette.clone() }
    }
}

impl From<&Preset> for Ambiance {
    fn from(p: &Preset) -> Self {
        let aide = match p.mouvement {
            Mouvement::Fixe => "Mon preset, immobile",
            Mouvement::Defile => "Mon preset, qui défile",
            Mouvement::Respire => "Mon preset, qui respire",
            Mouvement::Fondu => "Mon preset, en fondu",
            Mouvement::Nuages => "Mon preset, en nuages",
        };
        let mut apercu: Vec<String> = p.couleurs.iter().map(|c| c.hex()).collect();
        if apercu.len() == 1 {
            apercu.push(apercu[0].clone());
        }
        Ambiance { id: p.id.clone(), nom: p.nom.clone(), aide, apercu, recette: Recette::Preset(p.clone()) }
    }
}

/// Celles de CinnaSync, puis celles de l'utilisateur.
pub fn toutes(presets: &[Preset]) -> Vec<Ambiance> {
    TOUTES.iter().map(Ambiance::from).chain(presets.iter().map(Ambiance::from)).collect()
}

pub fn trouver(id: &str, presets: &[Preset]) -> Option<Ambiance> {
    TOUTES.iter().find(|a| a.id == id).map(Ambiance::from).or_else(|| presets.iter().find(|p| p.id == id).map(Ambiance::from))
}

/// Avancement d'une animation. À recréer quand l'ambiance change.
pub struct Animation {
    debut: Instant,
    /// Secondes déjà passées dans la Nébuleuse : elle ne recommence jamais au même endroit.
    ciel: f64,
    /// Le temps des presets : il avance plus ou moins vite, sans sauter quand on règle la vitesse.
    temps: f64,
    vu: Instant,
    /// Certains effets remettent leur propre départ à zéro : un état par appareil.
    par_appareil: Vec<(Instant, RgbState)>,
}

impl Animation {
    pub fn nouvelle() -> Animation {
        let maintenant = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        Animation { debut: Instant::now(), ciel: (maintenant % 1_000_000) as f64, temps: 0.0, vu: Instant::now(), par_appareil: Vec::new() }
    }

    /// Une couleur par lumière, avant luminosité. `None` pour « Suivre iCUE », dont les couleurs
    /// viennent d'ailleurs. Sans positions, l'appareil est une ligne.
    pub fn image(&mut self, a: &Ambiance, choisie: Rgb, appareil: usize, nb_led: usize, positions: &[[f32; 2]]) -> Option<Vec<Rgb>> {
        if a.recette == Recette::Nebuleuse {
            return Some(nebuleuse::image(positions, nb_led, appareil, self.ciel + self.debut.elapsed().as_secs_f64(), &nebuleuse::GAZ));
        }
        if let Recette::Preset(p) = &a.recette {
            self.temps += self.vu.elapsed().as_secs_f64() * p.vitesse as f64 / 5.0;
            self.vu = Instant::now();
            if p.mouvement == Mouvement::Nuages {
                let gaz: Vec<[f64; 3]> = p.couleurs.iter().map(|c| [c.0, c.1, c.2].map(|v| v as f64 / 255.0)).collect();
                return Some(nebuleuse::image(positions, nb_led, appareil, self.ciel + self.temps, &gaz));
            }
        }
        // Un clavier se colore de gauche à droite, pas touche après touche.
        let n = if positions.is_empty() { nb_led } else { TRANCHES };
        self.bande(a, choisie, appareil, n).map(|b| etaler(&b, positions))
    }

    fn bande(&mut self, a: &Ambiance, choisie: Rgb, appareil: usize, nb_led: usize) -> Option<Vec<Rgb>> {
        let unie = |c| Some(vec![c; nb_led]);
        match a.recette {
            Recette::Preset(ref p) => Some(p.bande(nb_led, self.temps)),
            Recette::SuivreIcue | Recette::Nebuleuse => None,
            Recette::AuChoix => unie(choisie),
            Recette::Fixe(c) => unie(c),
            Recette::Respiration(c, duree) => unie(c.attenuer(respiration(self.debut.elapsed().as_secs_f64(), duree))),
            Recette::Effet(nom, vitesse) => Some(self.effet(nom, vitesse, appareil, nb_led)),
        }
    }

    fn effet(&mut self, nom: &str, vitesse: f64, appareil: usize, nb_led: usize) -> Vec<Rgb> {
        while self.par_appareil.len() <= appareil {
            self.par_appareil.push((self.debut, RgbState::new()));
        }
        let (start, state) = &mut self.par_appareil[appareil];
        let mut r = ActiveRgb::new(nb_led, vitesse, 1.0);
        run_effect(nom, &mut r, FrameInputs { start, state, profile: &Profile::default(), temperature: 0.0 });
        r.output.chunks_exact(3).map(|c| Rgb(c[0], c[1], c[2])).collect()
    }
}

/// Étale une bande de couleurs sur des LED, de gauche à droite, ou de haut en bas pour une
/// barrette debout. Sans positions, une couleur par LED.
pub(crate) fn etaler(bande: &[Rgb], positions: &[[f32; 2]]) -> Vec<Rgb> {
    if positions.is_empty() || bande.is_empty() {
        return bande.to_vec();
    }
    let axe = if positions.iter().all(|p| p[0] == positions[0][0]) { 1 } else { 0 };
    positions.iter().map(|p| bande[(p[axe].clamp(0.0, 1.0) * (bande.len() - 1) as f32).round() as usize]).collect()
}

/// De 10 % à 100 % et retour, en `duree` secondes.
fn respiration(t: f64, duree: f64) -> u8 {
    let onde = (1.0 - (t / duree * std::f64::consts::TAU).cos()) / 2.0;
    (10.0 + 90.0 * onde).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suivre_icue_est_la_premiere() {
        assert_eq!(toutes(&[])[0].id, SUIVRE_ICUE);
    }

    #[test]
    fn identifiants_uniques() {
        for (i, a) in toutes(&[]).iter().enumerate() {
            assert!(toutes(&[])[..i].iter().all(|b| b.id != a.id), "{} en double", a.id);
        }
    }

    #[test]
    fn chaque_ambiance_donne_une_couleur_par_led() {
        let mut anim = Animation::nouvelle();
        let p = |mouvement| Preset { id: "preset-1".into(), nom: "x".into(), mouvement, couleurs: vec![Rgb(255, 0, 0)], vitesse: 5 };
        for a in toutes(&[p(Mouvement::Fixe), p(Mouvement::Defile), p(Mouvement::Fondu), p(Mouvement::Nuages)]).iter().filter(|a| a.id != SUIVRE_ICUE) {
            for (i, n) in [3, 34, 1].into_iter().enumerate() {
                let image = anim.image(a, Rgb(1, 2, 3), i, n, &[]).unwrap();
                assert_eq!(image.len(), n, "{}", a.id);
                assert!(image.iter().any(|c| *c != Rgb::NOIR), "{} est tout noir", a.id);
            }
        }
    }

    #[test]
    fn respiration_douce() {
        assert_eq!(respiration(0.0, 4.0), 10);
        assert_eq!(respiration(2.0, 4.0), 100);
        assert_eq!(respiration(4.0, 4.0), 10);
    }
}
