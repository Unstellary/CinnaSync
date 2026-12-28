//! Les icônes des touches « Site web ». L'appli va les chercher (`src/sites.rs`) ; ici, on les
//! reconnaît, on les lit et on les garde en mémoire pour le dessin des touches.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// L'icône de chaque site, en `data:`. `None` : le site ne l'a pas donnée.
static ICONES: Mutex<BTreeMap<String, Option<Arc<str>>>> = Mutex::new(BTreeMap::new());
/// Au-delà, une icône ne sert à rien sur une touche de 144 pixels.
const COTE_MAX: usize = 1024;

/// Le site d'une touche, ou `None` si c'est un programme ou un dossier. Même règle que la page.
pub fn hote(cible: &str) -> Option<String> {
    let c = cible.trim();
    let bas = c.to_ascii_lowercase();
    let reste = match bas.strip_prefix("https://").or_else(|| bas.strip_prefix("http://")) {
        Some(r) => r,
        None if c.contains('\\') || [".exe", ".lnk", ".bat"].iter().any(|f| bas.ends_with(f)) => return None,
        None => &bas,
    };
    let h = reste.split(['/', '?', '#']).next()?;
    let mots: Vec<&str> = h.split('.').collect();
    let bons = mots.len() > 1 && mots.iter().all(|m| !m.is_empty() && m.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    // Ni un fichier « 1.2 », ni l'adresse d'une machine de la maison.
    (bons && h.len() < 254 && mots.last()?.starts_with(|c: char| c.is_ascii_alphabetic())).then(|| h.to_string())
}

pub fn retenir(hote: &str, png: Option<&[u8]>) {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let adresse = png.map(|p| format!("data:image/png;base64,{}", STANDARD.encode(p)).into());
    ICONES.lock().unwrap().insert(hote.into(), adresse);
}

pub fn connu(hote: &str) -> bool {
    ICONES.lock().unwrap().contains_key(hote)
}

pub fn icone(cible: &str) -> Option<Arc<str>> {
    ICONES.lock().unwrap().get(&hote(cible)?)?.clone()
}

/// Les sites qui n'ont pas donné leur icône.
pub fn sans_icone() -> Vec<String> {
    ICONES.lock().unwrap().iter().filter(|(_, i)| i.is_none()).map(|(h, _)| h.clone()).collect()
}

/// Les adresses des icônes qu'une page annonce, la plus grande d'abord : `(adresse, taille)`.
pub fn annoncees(page: &str) -> Vec<(String, u32)> {
    let mut v = Vec::new();
    // Même longueur que `page` : les places trouvées dans l'une valent dans l'autre.
    let bas = page.to_ascii_lowercase();
    for (i, _) in bas.match_indices("<link") {
        let Some(fin) = bas[i..].find('>') else { break };
        let balise = &page[i + 5..i + fin];
        let a = |nom| attribut(balise, nom);
        let rel = a("rel").unwrap_or_default().to_ascii_lowercase();
        let pomme = rel.contains("apple-touch-icon");
        if !(pomme || rel.split_whitespace().any(|m| m == "icon")) {
            continue;
        }
        let Some(adresse) = a("href").map(|h| h.trim().replace("&amp;", "&")).filter(|h| !h.is_empty()) else { continue };
        let fin = adresse.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
        if [".svg", ".webp", ".gif"].iter().any(|f| fin.ends_with(f)) || adresse.starts_with("data:") {
            continue;
        }
        let taille = a("sizes").and_then(|s| s.split(['x', 'X']).next()?.trim().parse().ok()).unwrap_or(if pomme { 180 } else { 32 });
        v.push((adresse, taille));
    }
    // Inutile d'en prendre une énorme ; à égalité, l'ordre de la page.
    v.sort_by_key(|(_, t)| if *t > 256 { *t } else { 256 - *t });
    v
}

fn attribut(balise: &str, nom: &str) -> Option<String> {
    let mut reste = balise.trim_start();
    while !reste.is_empty() {
        let n = reste.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(reste.len());
        let (cle, suite) = reste.split_at(n);
        let suite = suite.trim_start();
        let Some(suite) = suite.strip_prefix('=') else {
            // Un attribut sans valeur. `/` en fait partie.
            reste = suite;
            continue;
        };
        let suite = suite.trim_start();
        let (valeur, apres) = match suite.chars().next() {
            Some(g @ ('"' | '\'')) => suite[1..].split_once(g).unwrap_or((&suite[1..], "")),
            _ => suite.split_at(suite.find(char::is_whitespace).unwrap_or(suite.len())),
        };
        if cle.eq_ignore_ascii_case(nom) {
            return Some(valeur.into());
        }
        reste = apres.trim_start();
    }
    None
}

/// L'adresse complète d'un lien trouvé sur `hote` + `chemin` : `(hôte, chemin)`, en HTTPS seulement.
pub fn suivre(ici: &str, chemin: &str, lien: &str) -> Option<(String, String)> {
    let lien = lien.trim().split('#').next()?.replace(' ', "%20");
    if !lien.is_ascii() || lien.contains(|c: char| c.is_ascii_control()) {
        return None;
    }
    let absolu = lien.strip_prefix("https:").or_else(|| lien.strip_prefix("http:")).unwrap_or(&lien);
    if let Some(r) = absolu.strip_prefix("//") {
        let n = r.find(['/', '?']).unwrap_or(r.len());
        let (h, c) = r.split_at(n);
        return Some((hote(&format!("https://{h}"))?, if c.starts_with('/') { c.into() } else { format!("/{c}") }));
    }
    if lien.split(['/', '?']).next()?.contains(':') {
        return None;
    }
    let dossier = chemin.split('?').next()?.rsplit_once('/').map_or("", |(d, _)| d);
    Some((ici.into(), if lien.starts_with('/') { lien } else { format!("{dossier}/{lien}") }))
}

/// Lit une icône (PNG, JPEG ou ICO) et la rend en petit PNG carré, visible sur une touche sombre.
pub fn preparer(octets: &[u8]) -> Option<Vec<u8>> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let ico = if octets.starts_with(&[0, 0, 1, 0]) { Some(lire_ico(octets)?) } else { None };
    let octets = ico.as_deref().unwrap_or(octets);
    let genre = if octets.starts_with(b"\x89PNG") { "png" } else if octets.starts_with(&[0xff, 0xd8]) { "jpeg" } else { return None };
    if genre == "png" {
        // La taille est écrite au début : une image énorme n'est même pas ouverte.
        let cote = |i: usize| octets.get(i..i + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()) as usize);
        if ![cote(16)?, cote(20)?].iter().all(|c| (1..=COTE_MAX).contains(c)) {
            return None;
        }
    }
    let vue = |fond: &str, marge: u32| {
        let dedans = 96 - 2 * marge;
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96">{fond}<image x="{marge}" y="{marge}" width="{dedans}" height="{dedans}" href="data:image/{genre};base64,{}"/></svg>"#, STANDARD.encode(octets));
        crate::dessin::rendre(&svg, 96)
    };
    let nue = vue("", 0)?;
    let vus: Vec<_> = nue.pixels().iter().filter(|p| p.alpha() > 128).map(|p| p.demultiply()).collect();
    if vus.len() < 96 {
        return None;
    }
    let clarte = vus.iter().map(|p| p.red().max(p.green()).max(p.blue()) as usize).sum::<usize>() / vus.len();
    // Un logo noir sur du vide ne se verrait pas : il a droit à un fond clair.
    let image = if vus.len() < 96 * 96 * 9 / 10 && clarte < 70 { vue(r##"<rect width="96" height="96" rx="20" fill="#ffffff"/>"##, 10)? } else { nue };
    let rgba: Vec<u8> = image.pixels().iter().map(|p| p.demultiply()).flat_map(|p| [p.red(), p.green(), p.blue(), p.alpha()]).collect();
    ecrire_png(&rgba, 96, 96)
}

fn ecrire_png(rgba: &[u8], l: usize, h: usize) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    let mut e = png::Encoder::new(&mut v, l as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(v)
}

/// La plus grande image d'un fichier ICO, en PNG.
fn lire_ico(o: &[u8]) -> Option<Vec<u8>> {
    let u16_ = |i: usize| o.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let u32_ = |i: usize| o.get(i..i + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let cote = |i: usize| o.get(i).map(|c| if *c == 0 { 256 } else { *c as usize });
    // À taille égale, celle qui a le plus de couleurs.
    let e = (0..u16_(4)?.min(32)).map(|n| 6 + n * 16).filter(|e| o.len() >= e + 16).max_by_key(|e| (cote(*e), u16_(e + 6)))?;
    let (taille, debut) = (u32_(e + 8)?, u32_(e + 12)?);
    let image = o.get(debut..debut.checked_add(taille)?)?;
    if image.starts_with(b"\x89PNG") {
        return Some(image.to_vec());
    }
    // Un BMP sans en-tête de fichier, deux fois trop haut : l'image, puis son masque.
    let (entete, l, h, bits) = (u32_(debut)?, u32_(debut + 4)?, u32_(debut + 8)? / 2, u16_(debut + 14)?);
    if entete < 40 || u32_(debut + 16)? != 0 || !(1..=256).contains(&l) || !(1..=256).contains(&h) || ![1, 4, 8, 24, 32].contains(&bits) {
        return None;
    }
    let couleurs = if bits > 8 { 0 } else { match u32_(debut + 32)? { 0 => 1 << bits, n => n.min(256) } };
    let palette = debut.checked_add(entete)?;
    let pixels = palette.checked_add(couleurs * 4)?;
    let (pas, pas_masque) = ((l * bits).div_ceil(32) * 4, l.div_ceil(32) * 4);
    let mut rgba = Vec::with_capacity(l * h * 4);
    for y in (0..h).rev() {
        for x in 0..l {
            let ligne = pixels + y * pas;
            let p = match bits {
                24 | 32 => ligne + x * bits / 8,
                _ => palette + 4 * (*o.get(ligne + x * bits / 8)? as usize >> (8 - bits - x * bits % 8) & ((1 << bits) - 1)),
            };
            let c = o.get(p..p + 3)?;
            let cache = || o.get(pixels + h * pas + y * pas_masque + x / 8).is_some_and(|m| m >> (7 - x % 8) & 1 == 1);
            let a = if bits == 32 { *o.get(p + 3)? } else if cache() { 0 } else { 255 };
            rgba.extend([c[2], c[1], c[0], a]);
        }
    }
    ecrire_png(&rgba, l, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnait_un_site() {
        for (c, h) in [("https://www.CurseForge.com/notifications", "www.curseforge.com"), ("youtube.com", "youtube.com"), (" http://a-b.fr?x=1", "a-b.fr")] {
            assert_eq!(hote(c).as_deref(), Some(h));
        }
        for c in ["C:\\Jeux\\jeu.exe", "jeu.exe", "https://192.168.1.1/", "https://localhost", "https://moi@mechant.fr", "https://a.fr:8080/", "", "https://", "steam://run/1"] {
            assert_eq!(hote(c), None, "{c}");
        }
    }

    #[test]
    fn trouve_les_icones_d_une_page() {
        let page = r#"<html><LINK rel=icon href=/petite.png sizes=16x16><link rel="mask-icon" href="/m.svg"><link crossorigin href='https://cdn.a.fr/g.png?a=1&amp;b=2' rel='apple-touch-icon' />
            <link rel="icon" href="/v.svg"><link rel="shortcut icon" href="favicon.ico"><link rel="stylesheet" href="/x.css"><link rel="icon" href="/enorme.png" sizes="512x512"><link rel="icon"#;
        let v: Vec<_> = annoncees(page).into_iter().map(|(a, _)| a).collect();
        assert_eq!(v, ["https://cdn.a.fr/g.png?a=1&b=2", "favicon.ico", "/petite.png", "/enorme.png"]);
    }

    #[test]
    fn suit_les_liens_en_https_seulement() {
        let va = |l: &str| suivre("a.fr", "/fr/page?x=/y", l).map(|(h, c)| h + &c);
        assert_eq!(va("/i.png").as_deref(), Some("a.fr/i.png"));
        assert_eq!(va("i.png").as_deref(), Some("a.fr/fr/i.png"));
        assert_eq!(va("//b.fr/i (2).png").as_deref(), Some("b.fr/i%20(2).png"));
        assert_eq!(va("http://b.fr").as_deref(), Some("b.fr/"));
        for l in ["javascript:alert(1)", "file:///C:/x", "https://127.0.0.1/x", "https://moi@b.fr/", "https://b.fr:81/", "/a\r\nHost: b"] {
            assert_eq!(va(l), None, "{l}");
        }
    }

    #[test]
    fn lit_les_images_et_refuse_le_reste() {
        let carre = |c: [u8; 4], l: usize| ecrire_png(&c.repeat(l * l), l, l).unwrap();
        let coin = |png: &[u8]| {
            let mut r = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
            let mut b = vec![0; r.output_buffer_size().unwrap()];
            r.next_frame(&mut b).unwrap();
            let i = (48 * 96 + 48) * 4;
            [b[i], b[i + 1], b[i + 2], b[i + 3]]
        };
        assert_eq!(coin(&preparer(&carre([200, 30, 10, 255], 32)).unwrap()), [200, 30, 10, 255]);
        // Un ICO de 2 x 2 en 32 bits : bleu, vert, rouge, transparence.
        let mut ico = vec![0, 0, 1, 0, 1, 0, 2, 2, 0, 0, 1, 0, 32, 0];
        let mut bmp = Vec::new();
        for n in [40u32, 2, 4, 32 << 16 | 1, 0, 0, 0, 0, 0, 0] {
            bmp.extend(n.to_le_bytes());
        }
        bmp.extend([10, 30, 200, 255].repeat(4));
        ico.extend((bmp.len() as u32).to_le_bytes());
        ico.extend(22u32.to_le_bytes());
        ico.extend(&bmp);
        assert_eq!(coin(&preparer(&ico).unwrap()), [200, 30, 10, 255]);
        // Coupé n'importe où, il ne fait jamais planter.
        for n in 0..ico.len() {
            let _ = preparer(&ico[..n]);
        }
        assert!(preparer(b"<html>403</html>").is_none());
        assert!(preparer(&carre([0; 4], 32)).is_none(), "une image vide");
    }
}
