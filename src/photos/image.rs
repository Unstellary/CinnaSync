//! Sépare la photo d'un produit en deux : le produit éteint, et sa lumière seule dans la
//! transparence, que la page recolore en direct.

use super::{Forme, Photo, Regle, Trait};

/// Une valeur entre 0 et 1 par pixel.
#[derive(Clone)]
struct Plan {
    l: usize,
    h: usize,
    v: Vec<f32>,
}

/// Rouge, vert, bleu, transparence.
#[derive(Clone)]
pub struct Image {
    pub l: usize,
    pub h: usize,
    p: Vec<[f32; 4]>,
}

impl Plan {
    fn de(im: &Image, f: impl Fn([f32; 4]) -> f32) -> Plan {
        Plan { l: im.l, h: im.h, v: im.p.iter().map(|p| f(*p)).collect() }
    }
    fn avec(&self, f: impl Fn(f32) -> f32) -> Plan {
        Plan { v: self.v.iter().map(|x| f(*x)).collect(), ..*self }
    }
    fn tourne(&self) -> Plan {
        let mut v = vec![0.0; self.v.len()];
        for y in 0..self.h {
            for x in 0..self.l {
                v[x * self.h + y] = self.v[y * self.l + x];
            }
        }
        Plan { l: self.h, h: self.l, v }
    }
    /// Une ligne à la fois, bords prolongés de `r` ; en large, puis en haut.
    fn par_lignes(&self, r: usize, f: impl Fn(&[f32]) -> f32 + Copy) -> Plan {
        let passe = |p: &Plan| {
            let mut v = Vec::with_capacity(p.v.len());
            let mut large = Vec::new();
            for ligne in p.v.chunks(p.l) {
                large.clear();
                large.extend(std::iter::repeat_n(ligne[0], r));
                large.extend_from_slice(ligne);
                large.extend(std::iter::repeat_n(ligne[p.l - 1], r));
                v.extend(large.windows(2 * r + 1).map(f));
            }
            Plan { v, ..*p }.tourne()
        };
        passe(&passe(self))
    }
    fn flou(&self, sigma: f32) -> Plan {
        let r = (sigma * 3.0).ceil() as usize;
        let brut: Vec<f32> = (0..=2 * r).map(|i| (-0.5 * ((i as f32 - r as f32) / sigma).powi(2)).exp()).collect();
        let somme: f32 = brut.iter().sum();
        self.par_lignes(r, |f| f.iter().zip(&brut).map(|(a, b)| a * b).sum::<f32>() / somme)
    }
    /// `n` : côté du carré, impair.
    fn max(&self, n: usize) -> Plan {
        self.par_lignes(n / 2, |f| f.iter().copied().fold(0.0, f32::max))
    }
    fn min(&self, n: usize) -> Plan {
        self.par_lignes(n / 2, |f| f.iter().copied().fold(1.0, f32::min))
    }
    /// La médiane sur 5 x 5 d'un plan qui ne contient que des 0 et des 1.
    fn mediane(&self) -> Plan {
        self.par_lignes(2, |f| f.iter().sum()).avec(|n| (n > 12.5) as u8 as f32)
    }
}

/// Dessine des formes blanches sur fond noir, coordonnées multipliées par `e`.
fn dessiner(l: usize, h: usize, e: f32, formes: &[Trait], flou: f32) -> Plan {
    let mut v = vec![0.0; l * h];
    for t in formes {
        let [x0, y0, x1, y1] = t.cadre().map(|c| c * e);
        for y in y0.max(0.0).round() as usize..=(y1.max(0.0).round() as usize).min(h - 1) {
            for x in x0.max(0.0).round() as usize..=(x1.max(0.0).round() as usize).min(l - 1) {
                if t.contient(x as f32 / e, y as f32 / e) {
                    v[y * l + x] = 1.0;
                }
            }
        }
    }
    Plan { l, h, v }.flou(flou * e)
}

impl Trait {
    fn cadre(&self) -> [f32; 4] {
        match *self {
            Trait::Rect(x, y, a, b) | Trait::Ellipse(x, y, a, b) | Trait::Arrondi(x, y, a, b, _) => [x, y, a, b],
            Trait::Poly(p) => p.iter().fold([f32::MAX, f32::MAX, 0.0, 0.0], |c, (x, y)| [c[0].min(*x), c[1].min(*y), c[2].max(*x), c[3].max(*y)]),
        }
    }
    fn contient(&self, x: f32, y: f32) -> bool {
        match *self {
            Trait::Rect(..) => true,
            Trait::Ellipse(x0, y0, x1, y1) => ((2.0 * x - x0 - x1) / (x1 - x0)).powi(2) + ((2.0 * y - y0 - y1) / (y1 - y0)).powi(2) <= 1.0,
            Trait::Arrondi(x0, y0, x1, y1, r) => {
                let loin = |v: f32, a: f32, b: f32| (a + r - v).max(v - b + r).max(0.0);
                loin(x, x0, x1).hypot(loin(y, y0, y1)) <= r
            }
            Trait::Poly(p) => (0..p.len()).fold(false, |dedans, i| {
                let ((ax, ay), (bx, by)) = (p[i], p[(i + 1) % p.len()]);
                dedans ^ ((ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax)
            }),
        }
    }
}

impl Image {
    pub fn lire(octets: &[u8]) -> Result<Image, String> {
        let faux = |e: &dyn std::fmt::Display| format!("photo illisible : {e}");
        let mut d = png::Decoder::new(std::io::Cursor::new(octets));
        d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut r = d.read_info().map_err(|e| faux(&e))?;
        let mut b = vec![0; r.output_buffer_size().filter(|n| *n <= 4 * 2500 * 2500).ok_or("photo trop grande")?];
        let i = r.next_frame(&mut b).map_err(|e| faux(&e))?;
        if i.color_type != png::ColorType::Rgba {
            return Err("photo sans transparence".into());
        }
        let p = b[..i.buffer_size()].chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]].map(|x| x as f32 / 255.0)).collect();
        Image { l: i.width as usize, h: i.height as usize, p }.rogner()
    }

    /// Enlève le vide autour du produit.
    fn rogner(&self) -> Result<Image, String> {
        let plein = |x: usize, y: usize| self.p[y * self.l + x][3] > 0.0;
        let lignes: Vec<usize> = (0..self.h).filter(|y| (0..self.l).any(|x| plein(x, *y))).collect();
        let colonnes: Vec<usize> = (0..self.l).filter(|x| (0..self.h).any(|y| plein(*x, y))).collect();
        let (Some(haut), Some(bas), Some(g), Some(d)) = (lignes.first(), lignes.last(), colonnes.first(), colonnes.last()) else { return Err("photo vide".into()) };
        Ok(self.morceau(*g, *haut, d + 1, bas + 1))
    }

    fn morceau(&self, g: usize, haut: usize, d: usize, bas: usize) -> Image {
        Image { l: d - g, h: bas - haut, p: (haut..bas).flat_map(|y| self.p[y * self.l + g..y * self.l + d].iter().copied()).collect() }
    }

    pub fn ecrire(&self) -> Result<Vec<u8>, String> {
        let mut sortie = Vec::new();
        let octets: Vec<u8> = self.p.iter().flat_map(|p| p.map(|x| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)).collect();
        let mut e = png::Encoder::new(&mut sortie, self.l as u32, self.h as u32);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().and_then(|mut w| w.write_image_data(&octets)).map_err(|e| e.to_string())?;
        Ok(sortie)
    }

    /// Lanczos, couleurs pondérées par la transparence.
    fn reduire(&self, l: usize) -> Image {
        if l == self.l {
            return self.clone();
        }
        let h = (self.h as f32 * l as f32 / self.l as f32).round() as usize;
        let poids = |de: usize, vers: usize| -> Vec<(usize, Vec<f32>)> {
            let pas = de as f32 / vers as f32;
            let large = pas.max(1.0);
            (0..vers)
                .map(|i| {
                    let c = (i as f32 + 0.5) * pas;
                    let (a, b) = ((c - 3.0 * large).max(0.0) as usize, ((c + 3.0 * large).ceil() as usize).min(de));
                    let sinc = |x: f32| if x.abs() < 1e-6 { 1.0 } else { (std::f32::consts::PI * x).sin() / (std::f32::consts::PI * x) };
                    let p: Vec<f32> = (a..b).map(|j| (j as f32 + 0.5 - c) / large).map(|x| if x.abs() < 3.0 { sinc(x) * sinc(x / 3.0) } else { 0.0 }).collect();
                    let somme: f32 = p.iter().sum();
                    (a, p.iter().map(|x| x / somme).collect())
                })
                .collect()
        };
        let ajouter = |s: &mut [f32; 4], p: &[f32; 4], q: f32| (0..4).for_each(|k| s[k] += p[k] * q);
        let (px, py) = (poids(self.l, l), poids(self.h, h));
        let mut large = vec![[0f32; 4]; l * self.h];
        for y in 0..self.h {
            let ligne: Vec<[f32; 4]> = self.p[y * self.l..(y + 1) * self.l].iter().map(|p| [p[0] * p[3], p[1] * p[3], p[2] * p[3], p[3]]).collect();
            for (x, (a, q)) in px.iter().enumerate() {
                q.iter().enumerate().for_each(|(i, q)| ajouter(&mut large[y * l + x], &ligne[a + i], *q));
            }
        }
        let mut p = vec![[0f32; 4]; l * h];
        for (y, (a, q)) in py.iter().enumerate() {
            for (i, q) in q.iter().enumerate() {
                for x in 0..l {
                    ajouter(&mut p[y * l + x], &large[(a + i) * l + x], *q);
                }
            }
        }
        for p in &mut p {
            let a = p[3].clamp(0.0, 1.0);
            *p = if a > 0.002 { [p[0] / a, p[1] / a, p[2] / a, a].map(|x| x.clamp(0.0, 1.0)) } else { [0.0; 4] };
        }
        Image { l, h, p }
    }
}

fn haut(p: [f32; 4]) -> f32 {
    p[0].max(p[1]).max(p[2])
}

fn bas(p: [f32; 4]) -> f32 {
    p[0].min(p[1]).min(p[2])
}

fn entre(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

fn melange(a: [f32; 3], b: [f32; 3], part: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] * (1.0 - part) + b[k] * part)
}

/// Le produit éteint, puis sa lumière. `autre` : la photo dont on reprend des touches.
pub fn separer(im: &Image, p: &Photo, largeur: usize, autre: Option<(&Image, &Photo)>) -> (Image, Image) {
    let e = im.l as f32 / p.repere;
    let im = im.morceau(0, (p.rogne * e).round() as usize, im.l, im.h);
    let (mut base, mut lumiere) = match &p.regle {
        Regle::Zones { formes, colore, reflets } => zones(&im, e, formes, *colore, *reflets),
        Regle::K70 { teintes, colorees } => k70(&im, e, *teintes, colorees),
    };
    if let Some((teinte, zone)) = &p.metal {
        metal(&im, *teinte, &dessiner(im.l, im.h, e, &[zone.trait_()], 0.01), &mut base, &mut lumiere);
    }
    if let (Some(g), Some((photo, q))) = (&p.greffe, autre) {
        let (touches, eclat) = separer(photo, q, im.l, None);
        let decales: Vec<Trait> = g.zones.iter().map(|z| Trait::Arrondi(z.0, z.1 + g.decalage, z.2, z.3 + g.decalage, 6.0)).collect();
        let m = dessiner(im.l, im.h, im.l as f32 / 1500.0, &decales, 1.2);
        let d = (g.decalage * im.l as f32 / 1500.0).round() as usize;
        for y in d..im.h.min(touches.h + d) {
            for x in 0..im.l {
                let (i, j) = (y * im.l + x, (y - d) * im.l + x);
                let t = touches.p[j];
                base[i] = melange(base[i], [t[0], t[1], t[2]], m.v[i]);
                lumiere[i] = lumiere[i] * (1.0 - m.v[i]) + eclat.p[j][3] * m.v[i];
            }
        }
    }
    let faire = |f: &dyn Fn(usize) -> [f32; 4]| Image { l: im.l, h: im.h, p: (0..im.p.len()).map(f).collect() }.reduire(largeur);
    (faire(&|i| [base[i][0], base[i][1], base[i][2], im.p[i][3]]), faire(&|i| [1.0, 1.0, 1.0, entre(lumiere[i]) * im.p[i][3]]))
}

/// Chaque zone a la clarté maximale de sa matière éteinte : ce qui dépasse est de la lumière.
fn zones(im: &Image, e: f32, formes: &[Forme], colore: Option<f32>, reflets: bool) -> (Vec<[f32; 3]>, Vec<f32>) {
    let mut plafond = vec![1f32; im.p.len()];
    for f in formes {
        let m = dessiner(im.l, im.h, e, &[f.0], 1.2);
        plafond.iter_mut().zip(&m.v).for_each(|(p, m)| *p = *p * (1.0 - m) + f.1 * m);
    }
    if let Some(seuil) = colore {
        // Seules les parties colorées sont éclairées : le métal gris à côté ne bouge pas.
        let c = Plan::de(im, |p| (haut(p) - bas(p) > seuil) as u8 as f32).mediane().max(7).flou(2.0);
        plafond.iter_mut().zip(&c.v).for_each(|(p, c)| *p = 1.0 - (1.0 - *p) * c);
    }
    im.p.iter()
        .zip(&plafond)
        .map(|(&p, &plafond)| {
            let touche = entre((1.0 - plafond) * 8.0);
            let matiere = bas(p).min(plafond);
            let l = entre((haut(p) - matiere) / (1.0 - matiere + 1e-6)) * touche;
            // Le gris neutre d'une matière sombre n'est pas de la lumière.
            let l = entre((l - 0.03) / 0.97);
            // Éteint, un marquage lumineux est gris sombre, pas noir.
            let eteint = matiere * (1.0 - l) + matiere.max(0.15) * l;
            let reste = if reflets { [bas(p); 3] } else { [p[0], p[1], p[2]] };
            (melange(reste, [eteint; 3], touche), l)
        })
        .unzip()
}

/// Un châssis coloré : ce qui dépasse de sa teinte est de la lumière. Les touches sombres
/// gardent la règle habituelle.
fn metal(im: &Image, teinte: [f32; 3], zone: &Plan, base: &mut [[f32; 3]], lumiere: &mut [f32]) {
    // Les lettres claires font partie des touches, les petites ombres du châssis non.
    let sombre = Plan::de(im, |p| (haut(p) < 0.40) as u8 as f32).max(13).min(13).min(9).max(9).flou(1.0);
    for (i, p) in im.p.iter().enumerate() {
        let chassis = zone.v[i] * (1.0 - sombre.v[i]);
        let ombre = (0..3).map(|k| p[k] / teinte[k]).fold(1.0, f32::min);
        let eclat = entre((0..3).map(|k| p[k] - teinte[k] * ombre).fold(f32::MIN, f32::max) * 2.4 - 0.26);
        let nu = ombre.max(if eclat > 0.0 { 0.45 } else { 0.0 });
        base[i] = melange(base[i], teinte.map(|t| t * nu), chassis);
        lumiere[i] = lumiere[i] * (1.0 - chassis) + eclat * chassis;
    }
}

/// Le contour de chaque touche d'un K70 CORE, sur 1500 de large.
fn touches_k70() -> Vec<[f32; 4]> {
    const PAS: f32 = 64.6;
    let mut v = Vec::new();
    let mut suite = |mut x: f32, y: f32, h: f32, tailles: &[f32]| {
        for l in tailles {
            v.push([x + 2.0, y + 2.0, x + l * PAS - 2.0, y + PAS * h - 2.0]);
            x += l * PAS;
        }
    };
    let un = [1f32; 13];
    let r = |i: usize| 102.0 + PAS * i as f32;
    for (x, n) in [(25.3, 1), (154.5, 4), (445.2, 4), (736.0, 4), (1008.0, 3)] {
        suite(x, 30.0, 1.0, &un[..n]);
    }
    let rangees: [(f32, usize, f32); 4] = [(1.0, 12, 2.0), (1.5, 12, 1.5), (1.75, 11, 2.25), (2.25, 10, 2.75)];
    for (i, (debut, n, fin)) in rangees.into_iter().enumerate() {
        suite(25.3, r(i), 1.0, &[&[debut][..], &un[..n], &[fin]].concat());
    }
    suite(25.3, r(4), 1.0, &[1.25, 1.25, 1.25, 6.25, 1.25, 1.25, 1.25, 1.25]);
    for (x, i, n) in [(1008.0, 0, 3), (1008.0, 1, 3), (1072.6, 3, 1), (1008.0, 4, 3), (1214.0, 0, 4), (1214.0, 1, 3), (1214.0, 2, 3), (1214.0, 3, 3)] {
        suite(x, r(i), 1.0, &un[..n]);
    }
    suite(1214.0, r(4), 1.0, &[2.0, 1.0]);
    suite(1407.8, r(1), 2.0, &[1.0]);
    suite(1407.8, r(3), 2.0, &[1.0]);
    v
}

fn teinte(p: [f32; 4]) -> f32 {
    let ([r, v, b, _], h) = (p, haut(p));
    let ecart = h - bas(p) + 1e-6;
    60.0 * if h == r { ((v - b) / ecart).rem_euclid(6.0) } else if h == v { (b - r) / ecart + 2.0 } else { (r - v) / ecart + 4.0 }
}

/// La lumière sort entre les touches, plus forte au ras de chacune. Sans `teintes`, les lettres
/// s'éclairent aussi ; avec, ces teintes-là sont des motifs imprimés, à garder.
fn k70(im: &Image, e: f32, teintes: Option<&[(f32, f32)]>, colorees: &[(f32, f32)]) -> (Vec<[f32; 3]>, Vec<f32>) {
    let touches = touches_k70();
    let masque = |formes: &[Trait], flou: f32| dessiner(im.l, im.h, e, formes, flou);
    let rond = |t: &[[f32; 4]], b: [f32; 4]| t.iter().map(|t| Trait::Arrondi(t[0] + b[0], t[1] + b[1], t[2] - b[2], t[3] - b[3], 8.0)).collect::<Vec<_>>();
    let plaque = masque(&[Trait::Rect(28.0, 30.0, 1210.0, 426.0), Trait::Rect(1210.0, 104.0, 1472.0, 426.0)], 1.5);
    let contour = masque(&rond(&touches, [0.0; 4]), 1.2);
    let dessus = masque(&rond(&touches, [9.0, 5.0, 9.0, 13.0]), 3.0);
    let pres = masque(&rond(&touches, [0.0; 4]), 9.0);
    let lueur = |i: usize| plaque.v[i] * entre(pres.v[i] * 1.7) * ((1.0 - contour.v[i]) * 0.9 + contour.v[i] * (1.0 - dessus.v[i]) * 0.38);
    let rvb = |i: usize| [im.p[i][0], im.p[i][1], im.p[i][2]];
    let Some(teintes) = teintes else {
        // Une lettre est plus claire que le dessus de sa touche, qu'elle soit noire ou grise. Un
        // minimum puis un maximum effacent les traits fins et gardent la touche.
        let n = 2 * (3.5 * e).round() as usize + 1;
        let fond = Plan::de(im, bas).min(n).max(n).flou(e);
        return (0..im.p.len())
            .map(|i| {
                let (p, fond, dessus) = (im.p[i], fond.v[i], dessus.v[i]);
                let lettre = entre((haut(p) - fond - 0.10) / (0.72 - fond)) * dessus;
                let nu = bas(p).min(fond + 0.05) * (1.0 - lettre) + (fond * 0.6 + 0.04) * lettre;
                (melange(rvb(i), [if dessus > 0.5 { nu } else { bas(p) }; 3], plaque.v[i]), lettre.max(lueur(i) * 0.8))
            })
            .unzip();
    };
    let motif = Plan::de(im, |p| {
        let t = teinte(p);
        teintes.iter().any(|(de, a)| (t >= *de && t <= *a) || t + 360.0 <= *a) as u8 as f32
    });
    let motif = motif.mediane().flou(1.0);
    let pleines: Vec<[f32; 4]> = touches.iter().filter(|t| colorees.iter().any(|(x, y)| t[0] < *x && *x < t[2] && t[1] < *y && *y < t[3])).copied().collect();
    let pleines = masque(&rond(&pleines, [0.0; 4]), 1.0);
    (0..im.p.len())
        .map(|i| {
            let garde = (motif.v[i] * contour.v[i]).max(pleines.v[i]);
            let neutre = [(haut(im.p[i]) + bas(im.p[i])) / 2.0; 3];
            (melange(rvb(i), melange(neutre, rvb(i), garde), plaque.v[i]), lueur(i))
        })
        .unzip()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour_et_reduction() {
        let im = Image { l: 40, h: 20, p: (0..800).map(|i| if i % 40 < 30 { [0.5, 0.25, 1.0, 1.0] } else { [0.0; 4] }).collect() };
        let relue = Image::lire(&im.ecrire().unwrap()).unwrap();
        assert_eq!((relue.l, relue.h), (30, 20), "le vide est enlevé");
        let petite = relue.reduire(15);
        assert_eq!((petite.l, petite.h), (15, 10));
        assert!(petite.p.iter().all(|p| (p[0] - 0.5).abs() < 0.01 && p[3] > 0.99));
        assert!(Image::lire(b"abime").is_err());
    }

    #[test]
    fn les_formes_et_les_filtres() {
        let m = dessiner(20, 20, 1.0, &[Trait::Ellipse(4.0, 4.0, 16.0, 16.0)], 0.01);
        assert_eq!((m.v[10 * 20 + 10], m.v[4 * 20 + 4]), (1.0, 0.0));
        let un = Plan { l: 9, h: 9, v: (0..81).map(|i| (i == 40) as u8 as f32).collect() };
        assert_eq!(un.max(3).v.iter().sum::<f32>(), 9.0);
        assert_eq!(un.max(3).min(3).v, un.v);
        assert_eq!(un.mediane().v.iter().sum::<f32>(), 0.0);
        assert!((un.flou(1.0).v.iter().sum::<f32>() - 1.0).abs() < 0.01);
        assert_eq!(touches_k70().len(), 104);
    }

    /// Compare avec les photos de l'ancien outil Python : `cargo test --release anciennes -- --ignored`.
    #[test]
    #[ignore]
    fn comme_les_anciennes_photos() {
        let dossier = std::path::Path::new("web/photos");
        let ouvrir = |p: &Photo| Image::lire(&std::fs::read(dossier.join("originales").join(format!("{}.png", p.nom))).unwrap()).unwrap();
        for p in super::super::PHOTOS {
            let t = std::time::Instant::now();
            let q = p.greffe.as_ref().and_then(|g| super::super::photo(g.de)).map(|q| (ouvrir(q), q));
            let (base, lumiere) = separer(&ouvrir(p), p, p.largeur, q.as_ref().map(|(i, q)| (i, *q)));
            println!("{} : {}x{} en {:.1} s", p.nom, base.l, base.h, t.elapsed().as_secs_f32());
            std::fs::create_dir_all("target/photos").unwrap();
            std::fs::write(format!("target/photos/{}.png", p.nom), base.ecrire().unwrap()).unwrap();
            std::fs::write(format!("target/photos/{}-lumiere.png", p.nom), lumiere.ecrire().unwrap()).unwrap();
        }
    }
}
