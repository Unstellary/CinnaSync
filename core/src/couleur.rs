//! Couleurs, luminosité et moyenne.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const NOIR: Rgb = Rgb(0, 0, 0);

    /// `#RRVVBB`, avec ou sans dièse.
    pub fn depuis_hex(s: &str) -> Option<Rgb> {
        let s = s.strip_prefix('#').unwrap_or(s);
        if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(s, 16).ok()?;
        Some(Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
    }

    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Luminosité en pour cent, arrondie au plus proche.
    pub fn attenuer(self, pourcent: u8) -> Rgb {
        let p = pourcent.min(100) as u32;
        let f = |c: u8| ((c as u32 * p + 50) / 100) as u8;
        Rgb(f(self.0), f(self.1), f(self.2))
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Rgb, D::Error> {
        let s = String::deserialize(d)?;
        Rgb::depuis_hex(&s).ok_or_else(|| serde::de::Error::custom("couleur attendue au format #rrvvbb"))
    }
}

/// Moyenne quadratique, comme icue-evga-sync : un mélange de couleurs vives reste vif au
/// lieu de virer au gris. Une liste vide donne du noir.
pub fn moyenne(couleurs: &[Rgb]) -> Rgb {
    if couleurs.is_empty() {
        return Rgb::NOIR;
    }
    let canal = |f: fn(&Rgb) -> u8| {
        let somme: f64 = couleurs.iter().map(|c| (f(c) as f64).powi(2)).sum();
        (somme / couleurs.len() as f64).sqrt().round().min(255.0) as u8
    };
    Rgb(canal(|c| c.0), canal(|c| c.1), canal(|c| c.2))
}

/// Répartit les LED d'un appareil sur les `n` LED d'un autre : chacune prend la moyenne
/// de sa part, pour qu'un effet qui traverse les ventilos traverse aussi la souris.
pub fn repartir(source: &[Rgb], n: usize) -> Vec<Rgb> {
    if source.is_empty() {
        return vec![Rgb::NOIR; n];
    }
    (0..n)
        .map(|i| {
            let debut = i * source.len() / n;
            let fin = ((i + 1) * source.len() / n).max(debut + 1);
            moyenne(&source[debut..fin])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hexadecimal() {
        assert_eq!(Rgb::depuis_hex("#8b5cf6"), Some(Rgb(0x8b, 0x5c, 0xf6)));
        assert_eq!(Rgb::depuis_hex("8B5CF6"), Some(Rgb(0x8b, 0x5c, 0xf6)));
        assert_eq!(Rgb(1, 2, 255).hex(), "#0102ff");
        for faux in ["", "#fff", "#gggggg", "#+12345", "#éééé"] {
            assert_eq!(Rgb::depuis_hex(faux), None, "{faux}");
        }
    }

    #[test]
    fn luminosite() {
        assert_eq!(Rgb(255, 100, 1).attenuer(100), Rgb(255, 100, 1));
        assert_eq!(Rgb(255, 100, 1).attenuer(50), Rgb(128, 50, 1));
        assert_eq!(Rgb(255, 100, 1).attenuer(0), Rgb::NOIR);
        assert_eq!(Rgb(255, 100, 1).attenuer(250), Rgb(255, 100, 1));
    }

    #[test]
    fn moyenne_quadratique() {
        assert_eq!(moyenne(&[]), Rgb::NOIR);
        assert_eq!(moyenne(&[Rgb(10, 20, 30)]), Rgb(10, 20, 30));
        // racine((255² + 0²) / 2) = 180,3 : plus vif que la moyenne simple (128).
        assert_eq!(moyenne(&[Rgb(255, 0, 0), Rgb(0, 0, 255)]), Rgb(180, 0, 180));
    }

    #[test]
    fn repartition() {
        let (r, v, b) = (Rgb(255, 0, 0), Rgb(0, 255, 0), Rgb(0, 0, 255));
        assert_eq!(repartir(&[r, r, v, v, b, b], 3), vec![r, v, b]);
        assert_eq!(repartir(&[r], 3), vec![r, r, r]);
        assert_eq!(repartir(&[r, b], 3).len(), 3);
        assert_eq!(repartir(&[], 3), vec![Rgb::NOIR; 3]);
    }
}
