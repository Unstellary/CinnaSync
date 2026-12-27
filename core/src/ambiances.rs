//! Les ambiances : ce que Luc choisit d'un clic.

use crate::couleur::Rgb;
use crate::rgb::{run_effect, ActiveRgb, FrameInputs, Profile, RgbState};
use serde::Serialize;
use std::time::Instant;

pub const SUIVRE_ICUE: &str = "suivre-icue";
pub const COULEUR_FIXE: &str = "couleur-fixe";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Recette {
    SuivreIcue,
    /// La couleur choisie par l'utilisateur.
    AuChoix,
    Fixe(Rgb),
    /// Va-et-vient doux entre la couleur et le noir, en tant de secondes.
    Respiration(Rgb, f64),
    /// Effet d'OpenLinkHub et sa durée (plus grand = plus lent).
    Effet(&'static str, f64),
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Ambiance {
    pub id: &'static str,
    pub nom: &'static str,
    pub aide: &'static str,
    /// Couleurs de la vignette, en CSS.
    pub apercu: &'static [&'static str],
    #[serde(skip)]
    recette: Recette,
}

const TOUTES: &[Ambiance] = &[
    Ambiance { id: SUIVRE_ICUE, nom: "Suivre iCUE", aide: "Tout suit les couleurs choisies dans iCUE", apercu: &["#8b5cf6", "#ec4899", "#22d3ee"], recette: Recette::SuivreIcue },
    Ambiance { id: "violet", nom: "Violet", aide: "Une couleur calme et unie", apercu: &["#7c3aed", "#7c3aed"], recette: Recette::Fixe(Rgb(0x7c, 0x3a, 0xed)) },
    Ambiance { id: "nebuleuse", nom: "Nébuleuse", aide: "Bleu et violet qui dérivent lentement", apercu: &["#1e3a8a", "#7e22ce", "#0891b2"], recette: Recette::Effet("nebula", 5.0) },
    Ambiance { id: "respiration", nom: "Respiration", aide: "Le violet monte et descend doucement", apercu: &["#2e1065", "#a855f7", "#2e1065"], recette: Recette::Respiration(Rgb(0xa8, 0x55, 0xf7), 4.0) },
    Ambiance { id: "arc-en-ciel", nom: "Arc-en-ciel", aide: "Toutes les couleurs, en mouvement", apercu: &["#ef4444", "#eab308", "#22c55e", "#3b82f6", "#a855f7"], recette: Recette::Effet("rainbow", 8.0) },
    Ambiance { id: "pastel", nom: "Pastel", aide: "Un arc-en-ciel tout doux", apercu: &["#fbcfe8", "#ddd6fe", "#bae6fd", "#bbf7d0"], recette: Recette::Effet("watercolor", 40.0) },
    Ambiance { id: "blanc-chaud", nom: "Blanc chaud", aide: "Comme une lampe de bureau", apercu: &["#ffb46b", "#ffb46b"], recette: Recette::Fixe(Rgb(0xff, 0xb4, 0x6b)) },
    Ambiance { id: COULEUR_FIXE, nom: "Ma couleur", aide: "Choisis la couleur que tu veux", apercu: &[], recette: Recette::AuChoix },
];

pub fn toutes() -> &'static [Ambiance] {
    TOUTES
}

pub fn trouver(id: &str) -> Option<&'static Ambiance> {
    TOUTES.iter().find(|a| a.id == id)
}

/// Avancement d'une animation. À recréer quand l'ambiance change.
pub struct Animation {
    debut: Instant,
    /// Certains effets remettent leur propre départ à zéro : un état par appareil.
    par_appareil: Vec<(Instant, RgbState)>,
}

impl Animation {
    pub fn nouvelle() -> Animation {
        Animation { debut: Instant::now(), par_appareil: Vec::new() }
    }

    /// Couleurs d'un appareil à cet instant, avant luminosité. `None` pour « Suivre iCUE »,
    /// dont les couleurs viennent d'ailleurs.
    pub fn image(&mut self, a: &Ambiance, choisie: Rgb, appareil: usize, nb_led: usize) -> Option<Vec<Rgb>> {
        let unie = |c| Some(vec![c; nb_led]);
        match a.recette {
            Recette::SuivreIcue => None,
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
        assert_eq!(toutes()[0].id, SUIVRE_ICUE);
    }

    #[test]
    fn identifiants_uniques() {
        for (i, a) in toutes().iter().enumerate() {
            assert!(toutes()[..i].iter().all(|b| b.id != a.id), "{} en double", a.id);
        }
    }

    #[test]
    fn chaque_ambiance_donne_une_couleur_par_led() {
        let mut anim = Animation::nouvelle();
        for a in toutes().iter().filter(|a| a.id != SUIVRE_ICUE) {
            for (i, n) in [3, 34, 1].into_iter().enumerate() {
                let image = anim.image(a, Rgb(1, 2, 3), i, n).unwrap();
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
