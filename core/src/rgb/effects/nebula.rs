use super::hsb_to_rgb;
use crate::rgb::{elapsed_ms, lerp, ActiveRgb};
use std::f64::consts::PI;
use std::time::Instant;

/// interstellarPalette: flowing blue-violet-cyan space gradient as (h, s, v).
fn interstellar_palette(t: f64) -> (f64, f64, f64) {
    if t < 0.45 {
        (lerp(220.0, 300.0, t / 0.45), 0.9, 0.4 + 0.5 * t)
    } else if t < 0.75 {
        // CinnaSync : la clarté rejoint celle des morceaux voisins, sans marche visible.
        (lerp(300.0, 180.0, (t - 0.45) / 0.30), 0.9, lerp(0.625, 0.5, (t - 0.45) / 0.30))
    } else {
        (lerp(180.0, 220.0, (t - 0.75) / 0.25), 0.9, 0.5)
    }
}

/// generateInterstellarColors: scrolling nebula.
/// CinnaSync : sans les étincelles au hasard de l'original. Un clavier se colore par
/// bandes : chaque étincelle y allumait d'un coup toute une colonne de touches.
fn generate_interstellar_colors(light_channels: usize, progress: f64, brightness: f64) -> Vec<[u8; 3]> {
    let colors: Vec<(i32, i32, i32)> = (0..light_channels)
        .map(|i| {
            let pos = i as f64 / light_channels as f64 + progress;
            let t = ((pos * PI * 2.0).sin() + 1.0) * 0.5;
            let (h, s, v) = interstellar_palette(t);
            hsb_to_rgb(h, s, v * brightness * 0.6)
        })
        .collect();

    colors.into_iter().map(|(r, g, b)| [r as u8, g as u8, b as u8]).collect()
}

impl ActiveRgb {
    /// Nebula: slow space-like gradient.
    pub fn nebula(&mut self, start: &mut Instant) {
        let elapsed = elapsed_ms(start);
        let mut progress = (elapsed as f64 / (self.rgb_mode_speed * 5000.0)) % 1.0;
        if progress >= 1.0 {
            *start = Instant::now();
            progress = 0.0;
        }
        let px = generate_interstellar_colors(self.light_channels, progress, self.brightness);
        self.set_pixels(px);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ecart(a: &[u8; 3], b: &[u8; 3]) -> u8 {
        (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap()
    }

    /// Un tour de 25 s à 30 images par seconde, sur un clavier : aucun flash, aucune marche.
    #[test]
    fn rien_ne_saute() {
        let image = |n: usize| generate_interstellar_colors(174, n as f64 / 750.0, 1.0);
        for n in 0..750 {
            let (a, b) = (image(n), image(n + 1));
            for i in 0..174 {
                assert!(ecart(&a[i], &b[i]) <= 8, "image {n}, LED {i} : {:?} puis {:?}", a[i], b[i]);
                assert!(ecart(&a[i], &a[(i + 1) % 174]) <= 24, "image {n}, LED {i} et sa voisine");
            }
        }
    }
}
