//! La Nébuleuse : des nuages de gaz qui dérivent, se déforment et changent de couleur.
//!
//! Chaque lumière est un point du ciel, d'après sa vraie place sur l'appareil. Trois champs de
//! bruit continu se superposent : un courant qui déforme tout, la densité du gaz et sa couleur.
//! Le dessin ne se répète pas, et rien n'y saute : tout est lisse dans l'espace et dans le temps.

use crate::couleur::Rgb;

/// Bleu profond, violet, magenta, rose, bleu ciel : du plus froid au plus chaud, puis retour.
pub const GAZ: [[f64; 3]; 6] = [[0.02, 0.10, 1.0], [0.28, 0.02, 1.0], [0.75, 0.0, 0.85], [1.0, 0.04, 0.38], [0.45, 0.02, 1.0], [0.0, 0.55, 0.95]];
/// Vitesse du vent et de la transformation des nuages, par seconde.
const VENT: f64 = 0.17;
const VIE: f64 = 0.15;

fn hasard(x: i64, y: i64, z: i64) -> u64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ (z as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

/// Bruit de gradient en trois dimensions (Perlin), environ entre -1 et 1.
fn bruit(x: f64, y: f64, z: f64) -> f64 {
    let (xi, yi, zi) = (x.floor(), y.floor(), z.floor());
    let (xf, yf, zf) = (x - xi, y - yi, z - zi);
    let doux = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let coin = |i: i64, j: i64, k: i64| {
        let (dx, dy, dz) = (xf - i as f64, yf - j as f64, zf - k as f64);
        match hasard(xi as i64 + i, yi as i64 + j, zi as i64 + k) % 12 {
            0 => dx + dy, 1 => dx - dy, 2 => dy - dx, 3 => -dx - dy,
            4 => dx + dz, 5 => dx - dz, 6 => dz - dx, 7 => -dx - dz,
            8 => dy + dz, 9 => dy - dz, 10 => dz - dy, _ => -dy - dz,
        }
    };
    let mele = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let (u, v, w) = (doux(xf), doux(yf), doux(zf));
    let face = |k| mele(mele(coin(0, 0, k), coin(1, 0, k), u), mele(coin(0, 1, k), coin(1, 1, k), u), v);
    mele(face(0), face(1), w)
}

fn marche(de: f64, a: f64, v: f64) -> f64 {
    let t = ((v - de) / (a - de)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// La couleur du ciel en un point, à un instant en secondes.
fn ciel(x: f64, y: f64, t: f64, gazs: &[[f64; 3]]) -> Rgb {
    // Le courant : il tord les nuages au lieu de les faire glisser d'un bloc.
    let (cx, cy) = (bruit(x * 0.8, y * 0.8, t * VIE * 0.8), bruit(x * 0.8 + 41.0, y * 0.8 + 17.0, t * VIE * 0.8));
    let (px, py) = (x + 0.9 * cx + t * VENT, y + 0.9 * cy + t * VENT * 0.35);
    let gaz = bruit(px, py, t * VIE) + 0.35 * bruit(px * 2.1 + 9.0, py * 2.1, t * VIE * 1.7);
    let densite = marche(-0.85, 0.45, gaz);
    let teinte = (bruit(px * 0.45 + 73.0, py * 0.45 + 5.0, t * VIE * 0.9) * 0.9 + 0.5 + t * 0.013).rem_euclid(1.0) * gazs.len() as f64;
    let (i, f) = (teinte as usize % gazs.len(), marche(0.0, 1.0, teinte.fract()));
    // Un fond jamais tout à fait noir, des volutes vives, et un cœur plus clair.
    // Une LED à 10 % paraît déjà claire à l'œil : le creux des nuages descend donc bien plus bas.
    let (force, coeur) = (0.045 + 0.955 * densite.powf(1.7), 0.22 * marche(0.80, 1.0, densite));
    let c = |k: usize| {
        let g = gazs[i][k] + (gazs[(i + 1) % gazs.len()][k] - gazs[i][k]) * f;
        (((g + (1.0 - g) * coeur) * force).clamp(0.0, 1.0) * 255.0).round() as u8
    };
    Rgb(c(0), c(1), c(2))
}

/// Une couleur par lumière. Sans positions, l'appareil est une ligne. `rang` décale chaque appareil
/// dans le même ciel : ils se ressemblent sans se copier.
pub fn image(positions: &[[f32; 2]], n: usize, rang: usize, t: f64, gazs: &[[f64; 3]]) -> Vec<Rgb> {
    let decalage = rang as f64 * 1.7;
    let debout = !positions.is_empty() && positions.iter().all(|p| p[0] == positions[0][0]);
    if positions.is_empty() {
        let pas = 1.6 / n.max(2) as f64;
        return (0..n).map(|i| ciel(i as f64 * pas, decalage, t, gazs)).collect();
    }
    let mut colonne = 0.0;
    positions
        .iter()
        .enumerate()
        .map(|(i, p)| {
            // Une barrette de RAM après l'autre : chacune a son coin de ciel.
            if debout && i > 0 && p[1] < positions[i - 1][1] {
                colonne += 0.6;
            }
            let (large, haut) = if debout { (0.0, 1.6) } else { (3.4, 1.15) };
            ciel(p[0] as f64 * large + colonne, p[1] as f64 * haut + decalage, t, gazs)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clavier() -> Vec<[f32; 2]> {
        crate::k100::leds().iter().map(|l| l.position).collect()
    }
    fn ecart(a: Rgb, b: Rgb) -> u8 {
        a.0.abs_diff(b.0).max(a.1.abs_diff(b.1)).max(a.2.abs_diff(b.2))
    }

    /// Dix minutes : aucun flash d'une image à la suivante (Luc en avait vu dans l'ancienne).
    #[test]
    fn rien_ne_saute() {
        let p = clavier();
        for s in 0..200 {
            let t = s as f64 * 3.0;
            let (a, b) = (image(&p, p.len(), 0, t, &GAZ), image(&p, p.len(), 0, t + 0.05, &GAZ));
            let pire = a.iter().zip(&b).map(|(a, b)| ecart(*a, *b)).max().unwrap();
            assert!(pire <= 24, "à {t} s, une touche change de {pire}");
        }
    }

    /// Elle bouge pour de vrai, avec du relief et plusieurs couleurs à la fois.
    #[test]
    fn elle_vit() {
        let p = clavier();
        let (mut bouge, mut relief) = (0.0, 0.0);
        for s in 0..60 {
            let t = s as f64 * 7.0;
            let (a, b) = (image(&p, p.len(), 0, t, &GAZ), image(&p, p.len(), 0, t + 2.0, &GAZ));
            bouge += a.iter().zip(&b).map(|(a, b)| ecart(*a, *b) as f64).sum::<f64>() / p.len() as f64 / 60.0;
            let forces: Vec<u8> = a.iter().map(|c| c.0.max(c.1).max(c.2)).collect();
            relief += (*forces.iter().max().unwrap() - *forces.iter().min().unwrap()) as f64 / 60.0;
        }
        assert!(bouge > 35.0, "changement moyen en 2 s : {bouge}");
        assert!(relief > 150.0, "relief moyen : {relief}");
    }

    #[test]
    fn chaque_appareil_a_son_image() {
        assert_eq!(image(&[], 3, 1, 5.0, &GAZ).len(), 3);
        let ram: Vec<[f32; 2]> = (0..24).map(|i| [0.5, (i % 12) as f32 / 11.0]).collect();
        let v = image(&ram, 24, 0, 5.0, &GAZ);
        assert_ne!(v[..12], v[12..]);
        assert!(image(&[], 0, 0, 0.0, &GAZ).is_empty());
    }
}
