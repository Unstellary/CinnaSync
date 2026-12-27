//! Les presets : les ambiances que Luc crée lui-même, avec ses couleurs et un mouvement.

use crate::couleur::Rgb;
use serde::{Deserialize, Serialize};

pub const MAX_PRESETS: usize = 40;
const MAX_COULEURS: usize = 8;
const MAX_NOM: usize = 24;
const DEBUT: &str = "preset-";

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mouvement {
    /// Un dégradé qui ne bouge pas.
    Fixe,
    /// Les couleurs se suivent d'un bord à l'autre, sans fin.
    Defile,
    /// Tout s'allume et s'éteint doucement, une couleur après l'autre.
    Respire,
    /// Tout passe doucement d'une couleur à la suivante.
    Fondu,
    /// La Nébuleuse, avec ses couleurs à soi.
    Nuages,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    /// « preset-3 ». Vide pour en créer un.
    #[serde(default)]
    pub id: String,
    pub nom: String,
    pub mouvement: Mouvement,
    pub couleurs: Vec<Rgb>,
    /// De 1, très lent, à 10.
    pub vitesse: u8,
}

/// Ce qui ressemble au numéro d'un preset. Une touche peut en garder un qui a été supprimé.
pub fn est_un_preset(id: &str) -> bool {
    numero(id).is_some()
}

fn numero(id: &str) -> Option<u32> {
    id.strip_prefix(DEBUT)?.parse().ok()
}

/// Le premier numéro jamais pris par ceux-ci.
pub fn nouvel_id(presets: &[Preset]) -> String {
    format!("{DEBUT}{}", presets.iter().filter_map(|p| numero(&p.id)).max().unwrap_or(0) + 1)
}

impl Preset {
    pub fn verifier(&self) -> Result<(), String> {
        if self.nom.trim().is_empty() || self.nom.chars().count() > MAX_NOM {
            return Err(format!("Donne-lui un nom de {MAX_NOM} lettres au plus."));
        }
        if self.couleurs.is_empty() || self.couleurs.len() > MAX_COULEURS {
            return Err(format!("Choisis entre 1 et {MAX_COULEURS} couleurs."));
        }
        if !(1..=10).contains(&self.vitesse) {
            return Err("La vitesse va de 1 à 10.".into());
        }
        if !est_un_preset(&self.id) {
            return Err("Ce preset n'existe pas.".into());
        }
        Ok(())
    }

    /// Les couleurs de `n` lumières en ligne. `t` : le temps écoulé, déjà accéléré par la vitesse.
    /// Rien pour les nuages, qui ont besoin de la place de chaque lumière.
    pub fn bande(&self, n: usize, t: f64) -> Vec<Rgb> {
        let c = &self.couleurs;
        match self.mouvement {
            Mouvement::Nuages => Vec::new(),
            Mouvement::Fixe => (0..n).map(|i| melange(c, i as f64 / (n.max(2) - 1) as f64 * (c.len() - 1) as f64)).collect(),
            Mouvement::Defile => {
                // Une seule couleur : une vague de lumière, sinon rien ne se verrait bouger.
                let seule = [c[0], c[0].attenuer(8)];
                let c = if c.len() == 1 { &seule[..] } else { c };
                (0..n).map(|i| melange(c, (i as f64 / n.max(1) as f64 - t / 9.0).rem_euclid(1.0) * c.len() as f64)).collect()
            }
            Mouvement::Fondu => vec![melange(c, t / 4.0); n],
            Mouvement::Respire => {
                let souffle = t / 5.0;
                let force = (1.0 - (souffle * std::f64::consts::TAU).cos()) / 2.0;
                // La couleur change quand tout est éteint : on ne voit pas le passage.
                vec![mele(Rgb::NOIR, c[souffle as usize % c.len()], force); n]
            }
        }
    }
}

/// La couleur à la place `x` dans la suite, qui revient au début après la dernière.
fn melange(c: &[Rgb], x: f64) -> Rgb {
    let i = x.floor() as usize;
    mele(c[i % c.len()], c[(i + 1) % c.len()], x.fract())
}

fn mele(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let f = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round() as u8;
    Rgb(f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Rgb = Rgb(255, 0, 0);
    const B: Rgb = Rgb(0, 0, 255);
    fn preset(mouvement: Mouvement, couleurs: &[Rgb]) -> Preset {
        Preset { id: "preset-1".into(), nom: "Essai".into(), mouvement, couleurs: couleurs.into(), vitesse: 5 }
    }

    #[test]
    fn un_degrade_fixe_va_d_un_bout_a_l_autre() {
        let p = preset(Mouvement::Fixe, &[R, B]);
        let v = p.bande(5, 0.0);
        assert_eq!((v[0], v[2], v[4]), (R, Rgb(128, 0, 128), B));
        assert_eq!(p.bande(5, 99.0), v);
        assert_eq!(p.bande(1, 0.0), [R]);
        assert_eq!(preset(Mouvement::Fixe, &[B]).bande(3, 0.0), [B; 3]);
    }

    #[test]
    fn rien_ne_saute_meme_au_plus_vite() {
        for m in [Mouvement::Defile, Mouvement::Fondu, Mouvement::Respire] {
            for c in [&[R][..], &[R, B], &[R, B, Rgb(0, 255, 0), Rgb(255, 255, 255)]] {
                let p = preset(m, c);
                for k in 0..2000 {
                    let (a, b) = (p.bande(48, k as f64 * 0.05), p.bande(48, k as f64 * 0.05 + 0.05));
                    let pire = a.iter().zip(&b).map(|(a, b)| a.0.abs_diff(b.0).max(a.1.abs_diff(b.1)).max(a.2.abs_diff(b.2))).max().unwrap();
                    assert!(pire <= 9, "{m:?} {} couleurs, image {k} : {pire}", c.len());
                }
            }
        }
    }

    #[test]
    fn les_mauvais_sont_refuses() {
        assert!(preset(Mouvement::Fixe, &[R]).verifier().is_ok());
        assert!(preset(Mouvement::Fixe, &[]).verifier().is_err() && preset(Mouvement::Fixe, &[R; 9]).verifier().is_err());
        assert!(Preset { nom: "  ".into(), ..preset(Mouvement::Fixe, &[R]) }.verifier().is_err());
        assert!(Preset { vitesse: 0, ..preset(Mouvement::Fixe, &[R]) }.verifier().is_err());
        assert!(Preset { id: "violet".into(), ..preset(Mouvement::Fixe, &[R]) }.verifier().is_err());
        assert_eq!(nouvel_id(&[Preset { id: "preset-7".into(), ..preset(Mouvement::Fixe, &[R]) }]), "preset-8");
        assert_eq!(nouvel_id(&[]), "preset-1");
    }
}
