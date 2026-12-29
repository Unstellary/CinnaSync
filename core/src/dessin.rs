//! Les images des touches du Stream Deck : un SVG à partir de l'état réel, puis des pixels.
//! La page montre le même SVG que l'appareil. Modèles repris de `streamdeck/src/images.ts`.

use crate::commandes::Resume;
use crate::discord::{Etape, Faire as Discord};
use crate::reglages_souris::{Action, Aller, Clic, Media};
use crate::musique::{Faire, Morceau};
use crate::streamdeck::{Contenu, Lieu, Modele, ReglagesDeck, Rotation, Style, Touche};
use resvg::{tiny_skia, usvg};

const COTE: f32 = 144.0;
const FOND: &str = "#0e0c14";
const ACCENT: &str = "#8b5cf6";
const GRIS: &str = "#8f8a9e";
const BLANC: &str = "#ffffff";
const ETEINT: &str = "#4b4658";

fn propre(t: &str) -> String {
    let sans: String = t.chars().filter(|c| !c.is_control()).collect();
    sans.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn texte(t: &str, y: u32, taille: u32, couleur: &str) -> String {
    format!(r#"<text x="72" y="{y}" font-family="Segoe UI" font-size="{taille}" font-weight="700" text-anchor="middle" fill="{couleur}">{}</text>"#, propre(t))
}

fn cadre(dedans: &str, active: bool) -> String {
    let bord = if active { format!(r#"<rect x="4" y="4" width="136" height="136" rx="18" fill="none" stroke="{ACCENT}" stroke-width="7"/>"#) } else { String::new() };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" fill="{FOND}"/>{dedans}{bord}</svg>"#)
}

/// Un caractère japonais, chinois ou coréen prend presque deux lettres. En dixièmes de lettre.
fn poids(c: char) -> u32 {
    let large = matches!(c as u32, 0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x1f300..=0x1faff | 0x20000..=0x3ffff);
    if large { 18 } else { 10 }
}

fn longueur(t: &str) -> u32 {
    t.chars().map(poids).sum::<u32>().max(10)
}

/// Raccourcit à `max` lettres, points de suspension compris.
fn raccourcir(t: &str, max: u32) -> String {
    if longueur(t) <= max * 10 {
        return t.into();
    }
    let mut pris = 10;
    let garde = t.chars().take_while(|c| {
        pris += poids(*c);
        pris <= max * 10
    });
    garde.chain(['…']).collect()
}

/// Un nom en bas de la touche, jamais coupé au bord : plus petit, puis raccourci.
fn nom(t: &str, y: u32) -> String {
    let court = raccourcir(t, 15);
    texte(&court, y, (2150 / longueur(&court)).clamp(14, 22), BLANC)
}

fn soleil(cx: f32, cy: f32, r: f32, couleur: &str) -> String {
    let rayons: String = (0..8)
        .map(|i| {
            let (y, x) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            format!(r#"<path d="M{:.1} {:.1}L{:.1} {:.1}"/>"#, cx + x * (r + 10.0), cy + y * (r + 10.0), cx + x * (r + 18.0), cy + y * (r + 18.0))
        })
        .collect();
    format!(r#"<g stroke="{couleur}" stroke-width="7" stroke-linecap="round" fill="none"><circle cx="{cx}" cy="{cy}" r="{r}" fill="{couleur}"/>{rayons}</g>"#)
}

fn trait_(d: &str, couleur: &str) -> String {
    format!(r#"<path d="{d}" fill="none" stroke="{couleur}" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/>"#)
}

fn plein(d: &str) -> String {
    format!(r#"<path d="{d}" fill="{BLANC}"/>"#)
}

fn nom_de_page(deck: &ReglagesDeck, p: usize) -> String {
    deck.pages.get(p).map(|p| p.nom.as_str()).filter(|n| !n.is_empty()).map_or_else(|| format!("Page {}", p + 1), String::from)
}

/// L'heure qu'il est, à l'horloge de Windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Horloge {
    pub heure: u16,
    pub minute: u16,
    /// 0 = dimanche.
    pub semaine: u16,
    pub jour: u16,
    pub mois: u16,
}

impl Horloge {
    pub fn maintenant() -> Horloge {
        let mut t = unsafe { std::mem::zeroed() };
        unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
        Horloge { heure: t.wHour, minute: t.wMinute, semaine: t.wDayOfWeek, jour: t.wDay, mois: t.wMonth }
    }
}

/// Le petit écran du Neo, 248 x 58.
pub fn ecran(deck: &ReglagesDeck, lieu: &Lieu, r: &Resume, h: Horloge) -> String {
    let mut montres: Vec<&Contenu> = deck.ecran.iter().filter(|c| **c != Contenu::Rien).collect();
    // Deux fois la même chose : une seule, en grand.
    montres.dedup();
    // La musique a besoin de plus de place que l'heure ou la batterie.
    let coupe = match montres[..] {
        [Contenu::Musique, _] => 146,
        [_, Contenu::Musique] => 102,
        [_, _] => 124,
        _ => 248,
    };
    let dedans: String = montres
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let (debut, large) = if i == 0 { (0, coupe) } else { (coupe, 248 - coupe) };
            let x = debut + large / 2;
            // Jamais plus large que sa place : plus petit, puis raccourci.
            let ecrit = |t: &str, y: u32, taille: u32, couleur: &str| {
                let tient = (large - 12) * 100 / 62;
                let t = raccourcir(t, tient / 13);
                let taille = taille.min(tient * 10 / longueur(&t));
                format!(r#"<text x="{x}" y="{y}" font-family="Segoe UI" font-size="{taille}" font-weight="700" text-anchor="middle" fill="{couleur}">{}</text>"#, propre(&t))
            };
            match c {
                Contenu::Rien => String::new(),
                Contenu::Heure => ecrit(&format!("{:02}:{:02}", h.heure, h.minute), 41, 34, BLANC),
                Contenu::Date => {
                    const JOURS: [&str; 7] = ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."];
                    const MOIS: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
                    ecrit(&format!("{} {} {}", JOURS[h.semaine as usize % 7], h.jour, MOIS[(h.mois.max(1) as usize - 1) % 12]), 37, 22, BLANC)
                }
                Contenu::Page => {
                    let dossier = lieu.chemin.last().and_then(|id| deck.dossier(*id)).map(|d| if d.nom.is_empty() { "Dossier" } else { &d.nom });
                    let n = deck.pages.len();
                    let pas = ((large as f32 - 24.0) / n as f32).min(14.0);
                    let points: String = (0..n).map(|k| format!(r#"<circle cx="{:.1}" cy="46" r="{:.1}" fill="{}"/>"#, x as f32 + (k as f32 - (n as f32 - 1.0) / 2.0) * pas, pas / 3.6, if k == lieu.page { ACCENT } else { ETEINT })).collect();
                    ecrit(dossier.unwrap_or(&nom_de_page(deck, lieu.page)), 32, 22, BLANC) + &points
                }
                Contenu::Batterie => {
                    // Sans valeur, le petit écran dit pourquoi plutôt que « ? ».
                    let Some(b) = r.batterie.map(|b| u32::from(b.min(100))) else { return ecrit("Souris", 22, 13, GRIS) + &ecrit(if r.souris_mot.is_empty() { "Lecture…" } else { r.souris_mot }, 44, 18, BLANC) };
                    // Endormie : la dernière valeur connue, en gris.
                    let (couleur, encre) = if !r.souris { (GRIS, GRIS) } else if b <= 20 { ("#ef4444", BLANC) } else { ("#22c55e", BLANC) };
                    // Un peu plus petite à côté de la musique.
                    let e = if large < 124 { 0.86 } else { 1.0 };
                    format!(r#"<g transform="translate({:.2} {:.2}) scale({e})"><rect x="{}" y="19" width="34" height="20" rx="4" fill="none" stroke="{GRIS}" stroke-width="2.5"/><rect x="{}" y="26" width="3" height="6" fill="{GRIS}"/><rect x="{}" y="23" width="{}" height="12" rx="2" fill="{couleur}"/><text x="{}" y="37" font-family="Segoe UI" font-size="22" font-weight="700" fill="{encre}">{b} %</text></g>"#, x as f32 * (1.0 - e), 29.0 * (1.0 - e), x - 50, x - 15, x - 46, 26 * b / 100, x - 6)
                }
                Contenu::Ambiance => {
                    let nom = if !r.allumees { "Éteintes" } else { r.ambiances.iter().find(|a| a.id == r.ambiance).map_or("", |a| &a.nom) };
                    ecrit("Lumières", 22, 13, GRIS) + &ecrit(nom, 44, 21, BLANC)
                }
                Contenu::Musique => {
                    let Some(m) = r.musique.as_deref() else { return ecrit("Rien ne joue", 36, 17, GRIS) };
                    let gauche = debut;
                    let (pochette, bord) = if m.pochette.is_empty() { (String::new(), gauche + 10) } else { let cote = if large > 200 { 48 } else { 40 }; (image(&m.pochette, gauche + 5, (58 - cote) / 2, cote, 7), gauche + cote + 12) };
                    let place = gauche + large - bord - 6;
                    // Un long titre s'écrit plus petit avant d'être raccourci.
                    let ligne = |t: &str, y: u32, [mini, maxi]: [u32; 2], couleur: &str| {
                        // Environ 0,56 fois la taille par lettre.
                        let taille = (place * 1000 / (56 * longueur(t))).clamp(mini, maxi);
                        let t = raccourcir(t, (place * 100 / (taille * 56)).max(3));
                        format!(r#"<text x="{bord}" y="{y}" font-family="Segoe UI" font-size="{taille}" font-weight="700" fill="{couleur}">{}</text>"#, propre(&t))
                    };
                    let (petit, grand) = if large > 200 { ([12, 15], [13, 19]) } else { ([11, 13], [12, 15]) };
                    pochette + &ligne(&m.titre, 27, grand, if m.joue { BLANC } else { GRIS }) + &ligne(&m.artiste, 46, petit, GRIS)
                }
                Contenu::Texte { texte } => ecrit(texte, 37, 24, BLANC),
            }
        })
        .collect();
    let trait_ = if montres.len() == 2 { format!(r#"<path d="M{coupe} 14V44" stroke="{ETEINT}" stroke-width="1.5"/>"#) } else { String::new() };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="248" height="58" viewBox="0 0 248 58"><rect width="248" height="58" fill="{FOND}"/>{dedans}{trait_}</svg>"#)
}

/// Ce que la touche montre. `numero` évite que deux dégradés d'une même page se mélangent.
pub fn touche(t: &Touche, r: &Resume, numero: usize, deck: &ReglagesDeck, lieu: &Lieu) -> String {
    if t.style.est_simple() {
        return simple(t, r, numero, deck, lieu);
    }
    let s = &t.style;
    let svg = if s.symbole.is_empty() {
        simple(t, r, numero, deck, lieu)
    } else {
        let (dossier, titre) = match &t.action {
            Action::Deck { aller: Aller::Dossier { id } } => (true, deck.dossier(*id).map_or("", |d| &d.nom)),
            _ => (false, ""),
        };
        let titre = if t.titre.is_empty() { titre } else { &t.titre };
        // Sans titre, le dessin prend toute la touche.
        let (milieu, cote) = match (titre.is_empty(), s.titre_en_haut) { (true, _) => (72.0, 88.0), (_, false) => (58.0, 72.0), _ => (90.0, 72.0) };
        let encre = s.fond.map_or(ACCENT.into(), |f| f[0].hex());
        let dessin = if dossier {
            // Un dossier blanc, avec le dessin dedans.
            let (x, y) = (72.0 - cote * 0.6, milieu - cote * 0.48);
            let forme = format!(r#"<path transform="translate({x:.1} {y:.1}) scale({:.3})" d="M0 9Q0 0 9 0H34L45 11H91Q100 11 100 20V71Q100 80 91 80H9Q0 80 0 71Z" fill="{BLANC}"/>"#, cote * 0.012);
            forme + &symbole(&s.symbole, 72.0, milieu + cote * 0.07, cote * 0.62, &encre)
        } else {
            symbole(&s.symbole, 72.0, milieu, cote, BLANC)
        };
        cadre(&(dessin + &nom(titre, 122)), false)
    };
    // Sur un fond de couleur, un dossier blanc se voit mieux que violet.
    let svg = match (s.fond, &t.action) {
        (Some(f), Action::Deck { aller: Aller::Dossier { .. } }) if s.symbole.is_empty() => svg.replace(&format!(r#"fill="{ACCENT}""#), &format!(r#"fill="{BLANC}""#)).replace(&format!(r#"stroke="{FOND}""#), &format!(r#"stroke="{}""#, f[0].hex())),
        _ => svg,
    };
    habiller(svg, s, numero)
}

/// Le fond de couleur, et le titre en haut ou en bas, lisible sur n'importe quel fond.
fn habiller(svg: String, s: &Style, numero: usize) -> String {
    let mut svg = svg;
    if let Some([a, b]) = s.fond {
        let fond = format!(r#"<rect width="144" height="144" fill="{FOND}"/>"#);
        let neuf = format!(r#"<defs><linearGradient id="f{numero}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient></defs><rect width="144" height="144" fill="url(#f{numero})"/>"#, a.hex(), b.hex());
        svg = svg.replacen(&fond, &neuf, 1);
        svg = svg.replace(r##"text-anchor="middle" fill="#ffffff">"##, r##"text-anchor="middle" fill="#ffffff" stroke="#000000" stroke-opacity="0.55" stroke-width="5" stroke-linejoin="round" paint-order="stroke">"##);
    }
    if s.titre_en_haut {
        svg = svg.replace(r#"<text x="72" y="122""#, r#"<text x="72" y="32""#);
    }
    svg
}

/// Un emoji, ou une icône de `symboles`, centré en `x`, `y`.
fn symbole(s: &str, x: f32, y: f32, cote: f32, couleur: &str) -> String {
    match s.strip_prefix('@').and_then(crate::symboles::trace) {
        Some(d) => format!(r#"<path transform="translate({:.1} {:.1}) scale({:.3})" d="{d}" fill="none" stroke="{couleur}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#, x - cote / 2.0, y - cote / 2.0, cote / 24.0),
        None => format!(r#"<text x="{x:.1}" y="{:.1}" font-family="Segoe UI Emoji" font-size="{:.1}" text-anchor="middle">{}</text>"#, y + cote * 0.29, cote * 0.8, propre(s)),
    }
}

fn image(adresse: &str, x: u32, y: u32, cote: u32, coin: u32) -> String {
    format!(r#"<defs><clipPath id="p{x}"><rect x="{x}" y="{y}" width="{cote}" height="{cote}" rx="{coin}"/></clipPath></defs><image x="{x}" y="{y}" width="{cote}" height="{cote}" clip-path="url(#p{x})" href="{adresse}"/>"#)
}

fn spotify(faire: Faire, m: Option<&Morceau>, titre: &dyn Fn(&str) -> String) -> String {
    const VERT: &str = "#1ed760";
    let m = m.filter(|m| m.spotify);
    let (joue, aleatoire, repete) = m.map_or((false, false, false), |m| (m.joue, m.aleatoire, m.repete));
    let actif = |oui: bool| if oui { VERT } else { BLANC };
    let vert = |d: &str| format!(r#"<path d="{d}" fill="{VERT}"/>"#);
    let (triangle, barres) = ("M54 28L100 58L54 88Z", "M48 30H64V86H48ZM80 30H96V86H80Z");
    cadre(
        &match faire {
            Faire::EnCours => match m {
                Some(m) if !m.pochette.is_empty() => {
                    let voile = if joue { String::new() } else { format!(r##"<rect width="144" height="144" fill="#000" fill-opacity="0.45"/><path d="{barres}" fill="{BLANC}"/>"##) };
                    image(&m.pochette, 0, 0, 144, 0) + &voile + r##"<rect y="96" width="144" height="48" fill="#000" fill-opacity="0.62"/>"## + &titre(&m.titre)
                }
                Some(m) => vert(if joue { barres } else { triangle }) + &titre(&m.titre),
                None => vert(triangle) + &titre("Spotify"),
            },
            Faire::LecturePause => vert(if joue { barres } else { triangle }) + &titre(if joue { "Pause" } else { "Lecture" }),
            Faire::Suivant => vert("M40 30L82 58L40 86ZM88 30H102V86H88Z") + &titre("Suivant"),
            Faire::Precedent => vert("M104 30L62 58L104 86ZM42 30H56V86H42Z") + &titre("Précédent"),
            Faire::Aleatoire => trait_("M34 40H50L90 78H108M34 78H50L90 40H108M98 29L109 40L98 51M98 67L109 78L98 89", actif(aleatoire)) + &titre("Aléatoire"),
            Faire::Repeter => trait_("M38 56V50Q38 38 50 38H104M94 27L105 38L94 49M106 62V68Q106 80 94 80H40M50 69L39 80L50 91", actif(repete)) + &titre("Répéter"),
            Faire::Ouvrir => format!(r#"<circle cx="72" cy="56" r="34" fill="{VERT}"/>"#) + r##"<path d="M64 74V44L88 39V69M64 74A6 6 0 1 1 52 74A6 6 0 0 1 64 74ZM88 69A6 6 0 1 1 76 69A6 6 0 0 1 88 69Z" transform="translate(2 0)" fill="none" stroke="#0e0c14" stroke-width="6" stroke-linejoin="round"/>"## + &titre("Spotify"),
        },
        false,
    )
}

/// Le logo de Discord, dans un carré de 24, demandé par Luc pour la touche des pings. Il appartient à Discord.
const LOGO_DISCORD: &str = "M20.317 4.3698a19.7913 19.7913 0 00-4.8851-1.5152.0741.0741 0 00-.0785.0371c-.211.3753-.4447.8648-.6083 1.2495-1.8447-.2762-3.68-.2762-5.4868 0-.1636-.3933-.4058-.8742-.6177-1.2495a.077.077 0 00-.0785-.037 19.7363 19.7363 0 00-4.8852 1.515.0699.0699 0 00-.0321.0277C.5334 9.0458-.319 13.5799.0992 18.0578a.0824.0824 0 00.0312.0561c2.0528 1.5076 4.0413 2.4228 5.9929 3.0294a.0777.0777 0 00.0842-.0276c.4616-.6304.8731-1.2952 1.226-1.9942a.076.076 0 00-.0416-.1057c-.6528-.2476-1.2743-.5495-1.8722-.8923a.077.077 0 01-.0076-.1277c.1258-.0943.2517-.1923.3718-.2914a.0743.0743 0 01.0776-.0105c3.9278 1.7933 8.18 1.7933 12.0614 0a.0739.0739 0 01.0785.0095c.1202.099.246.1981.3728.2924a.077.077 0 01-.0066.1276 12.2986 12.2986 0 01-1.873.8914.0766.0766 0 00-.0407.1067c.3604.698.7719 1.3628 1.225 1.9932a.076.076 0 00.0842.0286c1.961-.6067 3.9495-1.5219 6.0023-3.0294a.077.077 0 00.0313-.0552c.5004-5.177-.8382-9.6739-3.5485-13.6604a.061.061 0 00-.0312-.0286zM8.02 15.3312c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9555-2.4189 2.157-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.9555 2.4189-2.1569 2.4189zm7.9748 0c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9554-2.4189 2.1569-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.946 2.4189-2.1568 2.4189Z";

/// Bleu : allumé. Rouge : coupé. Vert : on t'entend tant que tu appuies. Gris : pas connecté.
fn discord(faire: Discord, v: &crate::discord::Vue, titre: &dyn Fn(&str) -> String) -> String {
    const BLEU: &str = "#5865f2";
    const ROUGE: &str = "#dc2626";
    let ondes = |couleur: &str| format!(r#"<path d="M82 44Q89 54 82 64M91 37Q102 54 91 71" fill="none" stroke="{couleur}" stroke-width="4" stroke-linecap="round"/>"#);
    let barre = r#"<path d="M50 32L94 76" stroke="white" stroke-width="5" stroke-linecap="round"/>"#;
    let connecte = v.etape == Etape::Connecte;
    let (dessin, mot, fond) = match faire {
        Discord::Micro if connecte && !v.parle() => (symbole("@Micro coupé", 72.0, 54.0, 50.0, BLANC), "Micro coupé", ROUGE),
        Discord::Micro => (symbole("@Micro", 72.0, 54.0, 50.0, BLANC), "Micro", BLEU),
        Discord::Casque if v.sourd => (symbole("@Casque", 72.0, 54.0, 50.0, BLANC) + barre, "Son coupé", ROUGE),
        Discord::Casque => (symbole("@Casque", 72.0, 54.0, 50.0, BLANC), "Casque", BLEU),
        Discord::Parler => (symbole("@Micro", 60.0, 54.0, 44.0, BLANC) + &ondes(BLANC), "Parler", if v.parle() { "#16a34a" } else { BLEU }),
        Discord::SeTaire => (symbole("@Micro coupé", 72.0, 54.0, 50.0, BLANC), "Se taire", if v.parle() { BLEU } else { ROUGE }),
        Discord::Quitter => (format!(r#"<path d="M44 62Q44 44 72 44Q100 44 100 62V68L84 65V56Q72 53 60 56V65L44 68Z" fill="{BLANC}"/>"#), if v.vocal || !connecte { "Quitter" } else { "Pas en vocal" }, if v.vocal { ROUGE } else { ETEINT }),
        Discord::Ouvrir => (format!(r#"<path d="{LOGO_DISCORD}" transform="translate(46.8 28.6) scale(2.1)" fill="{BLANC}"/>"#), "Discord", BLEU),
    };
    let pings = v.pings.filter(|n| *n > 0 && connecte && faire == Discord::Ouvrir);
    let pastille = pings.map_or(String::new(), |n| {
        let n = if n > 99 { "99+".into() } else { n.to_string() };
        let l = 22 + 14 * n.len();
        format!(r##"<rect x="{}" y="8" width="{l}" height="36" rx="18" fill="{ROUGE}" stroke="#0e0c14" stroke-width="4"/><text x="{}" y="34" font-family="Segoe UI" font-weight="700" font-size="24" text-anchor="middle" fill="{BLANC}">{n}</text>"##, 136 - l, 136 - l / 2)
    });
    let mot = if pings.is_some() && !v.dernier.is_empty() { v.dernier.split(" (#").next().unwrap_or_default() } else { mot };
    let (mot, fond) = match v.etape {
        _ if connecte || faire == Discord::Ouvrir => (mot, fond),
        Etape::Ferme => ("Discord fermé", ETEINT),
        _ => ("À connecter", ETEINT),
    };
    cadre(&(format!(r#"<circle cx="72" cy="54" r="38" fill="{fond}"/>"#) + &dessin + &pastille + &titre(mot)), false)
}

fn simple(t: &Touche, r: &Resume, numero: usize, deck: &ReglagesDeck, lieu: &Lieu) -> String {
    let titre = |propose: &str| nom(if t.titre.is_empty() { propose } else { &t.titre }, 122);
    let vif = if r.allumees { "1" } else { "0.35" };
    let ambiance = |id: &str, suivante: bool| {
        let Some(a) = r.ambiances.iter().find(|a| a.id == id) else { return cadre(&titre("Ambiance"), false) };
        let seule = r.couleur.hex();
        let c: Vec<&str> = if a.apercu.is_empty() { vec![&seule] } else { a.apercu.iter().map(String::as_str).collect() };
        let ecart = (c.len().max(2) - 1) as f32;
        let bandes: String = c.iter().enumerate().map(|(i, c)| format!(r#"<stop offset="{:.2}" stop-color="{c}"/>"#, i as f32 / ecart)).collect();
        let fleche = if suivante { plein("M62 40L82 55L62 70Z") } else { String::new() };
        let dessin = format!(r#"<defs><linearGradient id="d{numero}" x1="0" y1="0" x2="1" y2="0">{bandes}</linearGradient></defs><rect x="20" y="24" width="104" height="62" rx="12" fill="url(#d{numero})" opacity="{vif}"/>{fleche}"#);
        cadre(&(dessin + &titre(&a.nom)), !suivante && r.ambiance == id)
    };
    let luminosite = |signe: &str| {
        let jauge = format!(r##"<rect x="22" y="{0}" width="100" height="8" rx="4" fill="#2a2536"/><rect x="22" y="{0}" width="{1}" height="8" rx="4" fill="{ACCENT}"/>"##, if t.titre.is_empty() { 116 } else { 88 }, r.luminosite);
        let bas = if t.titre.is_empty() { texte(&format!("{} %", r.luminosite), 102, 28, BLANC) } else { titre("") };
        cadre(&(soleil(50.0, 42.0, 11.0, "#facc15") + &trait_(signe, BLANC) + &bas + &jauge), false)
    };
    let vitesse = |fleche: &str| {
        let p = r.paliers.get(r.palier_dpi);
        let (haut, bas) = match (p, r.souris) {
            (Some(p), true) => (p.dpi.to_string(), "DPI"),
            (Some(p), false) => (p.dpi.to_string(), r.souris_mot),
            _ => ("?".into(), "DPI"),
        };
        let milieu = (r.paliers.len() as f32 - 1.0) / 2.0;
        let points: String = r.paliers.iter().enumerate().map(|(i, p)| format!(r#"<circle cx="{:.0}" cy="86" r="6" fill="{}"/>"#, 72.0 + (i as f32 - milieu) * 20.0, if i == r.palier_dpi { p.couleur.hex() } else { ETEINT.into() })).collect();
        cadre(&(texte(&haut, 64, 40, if r.souris { BLANC } else { GRIS }) + &points + &trait_(fleche, ACCENT) + &titre(bas)), false)
    };
    let nom_de_page = |p| nom_de_page(deck, p);
    // Un point par page, celui de la page affichée en violet.
    let points = || {
        let (n, pas) = (deck.pages.len(), (100.0 / deck.pages.len() as f32).min(18.0));
        (0..n).map(|i| format!(r#"<circle cx="{:.1}" cy="92" r="{:.1}" fill="{}"/>"#, 72.0 + (i as f32 - (n as f32 - 1.0) / 2.0) * pas, pas / 3.2, if i == lieu.page { ACCENT } else { ETEINT })).collect::<String>()
    };
    let en_marche = crate::bascules::en_marche(&t.action);
    match &t.action {
        Action::Deck { aller } => match aller {
            Aller::Dossier { id } => {
                let n = deck.dossier(*id).map(|d| d.nom.as_str()).filter(|n| !n.is_empty()).unwrap_or("Dossier");
                cadre(&(format!(r#"<path d="M32 34Q32 26 40 26H62L72 36H104Q112 36 112 44V80Q112 88 104 88H40Q32 88 32 80Z" fill="{ACCENT}"/><path d="M32 50H112" stroke="{FOND}" stroke-width="4"/>"#) + &titre(n)), false)
            }
            Aller::Retour => cadre(&(trait_("M62 32L38 56L62 80M40 56H92Q108 56 108 72V84", BLANC) + &titre("Retour")), false),
            Aller::PageSuivante => cadre(&(trait_("M60 26L84 50L60 74", BLANC) + &points() + &titre("Page suivante")), false),
            Aller::PagePrecedente => cadre(&(trait_("M84 26L60 50L84 74", BLANC) + &points() + &titre("Page précédente")), false),
            Aller::Page { numero } => cadre(&(texte(&numero.to_string(), 78, 56, BLANC) + &titre(&nom_de_page((*numero as usize).saturating_sub(1)))), lieu.page + 1 == *numero as usize),
            Aller::Numero => cadre(&(texte(&format!("{}/{}", lieu.page + 1, deck.pages.len()), 72, 44, BLANC) + &points() + &titre(&nom_de_page(lieu.page))), false),
        },
        Action::Normal | Action::Rien if t.titre.is_empty() => cadre("", false),
        Action::Normal | Action::Rien => cadre(&nom(&t.titre, 80), false),
        Action::Ambiance { id } => ambiance(id, false),
        Action::Discord { faire } => discord(*faire, &r.discord, &titre),
        Action::Spotify { faire } => spotify(*faire, r.musique.as_deref(), &titre),
        Action::DeckEcran => {
            let carres: String = (0..6).map(|i| format!(r#"<rect x="{}" y="{}" width="20" height="20" rx="5"/>"#, 34 + i % 3 * 28, 34 + i / 3 * 28)).collect();
            cadre(&(format!(r#"<g fill="{ACCENT}">{carres}</g>"#) + &titre("À l'écran")), false)
        }
        Action::AmbianceSuivante => ambiance(&r.ambiance, true),
        Action::Lumieres => cadre(&(soleil(72.0, 54.0, 16.0, if r.allumees { "#facc15" } else { ETEINT }) + &titre(if r.allumees { "Allumées" } else { "Éteintes" })), r.allumees),
        Action::LuminositePlus => luminosite("M92 42H120M106 28V56"),
        Action::LuminositeMoins => luminosite("M92 42H120"),
        Action::VitessePlus => vitesse("M118 30L126 20L134 30"),
        Action::VitesseMoins => vitesse("M118 20L126 30L134 20"),
        Action::VitesseSuivante => vitesse(""),
        Action::Precision => cadre(&(trait_("M72 26V44M72 72V90M40 58H58M86 58H104", BLANC) + r##"<circle cx="72" cy="58" r="24" fill="none" stroke="#8b5cf6" stroke-width="6"/>"## + &titre("Précision")), false),
        Action::Media { media } => {
            const HP: &str = "M36 46H50L68 30V86L50 70H36Z";
            let (dessin, mot) = match media {
                Media::LecturePause => (plein("M40 30L72 58L40 86ZM82 30H92V86H82ZM102 30H112V86H102Z"), "Lecture"),
                Media::Suivant => (plein("M36 32L66 58L36 84ZM66 32L96 58L66 84ZM98 32H108V84H98Z"), "Suivant"),
                Media::Precedent => (plein("M108 32L78 58L108 84ZM78 32L48 58L78 84ZM36 32H46V84H36Z"), "Précédent"),
                Media::Stop => (plein("M46 32H98V84H46Z"), "Stop"),
                Media::Muet => (plein(HP) + &trait_("M84 46L108 70M108 46L84 70", "#ef4444"), "Muet"),
                Media::VolumePlus => (plein(HP) + &trait_("M82 58H110M96 44V72", BLANC), "Son +"),
                Media::VolumeMoins => (plein(HP) + &trait_("M82 58H110", BLANC), "Son −"),
            };
            cadre(&(dessin + &titre(mot)), false)
        }
        Action::Touches { nom: n, .. } => {
            let taille = (1900 / longueur(n)).clamp(13, 38);
            let clavier = format!(r#"<rect x="14" y="26" width="116" height="62" rx="12" fill="none" stroke="{GRIS}" stroke-width="4"/>"#);
            cadre(&(clavier + &texte(n, 57 + taille / 3, taille, BLANC) + &titre(if en_marche { "Maintenue" } else { "Touche" })), en_marche)
        }
        Action::Clic { clic, .. } => {
            let mot = match clic { Clic::Gauche => "Clic gauche", Clic::Droit => "Clic droit", Clic::Milieu => "Clic molette", Clic::Avancer => "Suivante", Clic::Reculer => "Précédente", Clic::Double => "Double-clic" };
            cadre(&(plein("M54 26L54 84L68 71L78 92L89 87L79 66L98 65Z") + &titre(mot)), en_marche)
        }
        Action::Ouvrir { cible } if crate::sites::icone(cible).is_some() => {
            let i = crate::sites::icone(cible).unwrap_or_default();
            cadre(&(image(&i, 38, 20, 68, 14) + &titre(&nom_de_cible(cible))), false)
        }
        Action::Ouvrir { cible } => cadre(&(trait_("M62 34H42V86H94V66M76 30H98V52M98 30L66 62", BLANC) + &titre(&nom_de_cible(cible))), false),
        Action::Texte { texte: t } => cadre(&(texte("Aa", 74, 48, BLANC) + &titre(t)), false),
        Action::Macro { .. } => cadre(&(plein("M34 32L66 58L34 84ZM70 32L102 58L70 84Z") + &titre("Macro")), en_marche),
    }
}

/// `https://www.youtube.com/feed` devient « youtube », `C:\Jeux\jeu.exe` devient « jeu ».
fn nom_de_cible(cible: &str) -> String {
    let c = cible.trim().trim_matches('"');
    if c.contains('\\') || c.get(1..2) == Some(":") {
        let fin = c.trim_end_matches('\\').rsplit('\\').next().unwrap_or(c);
        return fin.rsplit_once('.').map_or(fin, |(n, _)| n).to_string();
    }
    let hote = c.split_once("://").map_or(c, |(_, r)| r).split('/').next().unwrap_or(c).trim_start_matches("www.");
    hote.rsplit_once('.').map_or(hote, |(n, _)| n).to_string()
}

/// Une pochette d'album en tout petit, prête à poser dans un SVG. `None` : image illisible.
pub fn miniature(octets: &[u8]) -> Option<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let genre = if octets.starts_with(&[0x89, b'P']) { "png" } else if octets.starts_with(&[0xff, 0xd8]) { "jpeg" } else { return None };
    let adresse = format!("data:image/{genre};base64,{}", STANDARD.encode(octets));
    let vue = |boite: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="{boite}"><image width="300" height="300" preserveAspectRatio="xMidYMid slice" href="{adresse}"/></svg>"#);
    let entiere = rendre(&vue("0 0 300 300"), 96)?;
    // Spotify entoure parfois la pochette de vide, avec son logo dessous : on ne garde qu'elle.
    let vide = |x: u32, y: u32| entiere.pixel(x, y).is_none_or(|p| p.alpha() < 8);
    if [20, 40, 60].iter().all(|y| vide(3, *y) && vide(92, *y)) {
        return pochette(&vue("33 0 234 234"));
    }
    jpeg_en_ligne(&entiere)
}

/// Un SVG carré, en petit JPEG.
pub(crate) fn pochette(svg: &str) -> Option<String> {
    jpeg_en_ligne(&rendre(svg, 96)?)
}

pub(crate) fn rendre(svg: &str, cote: u32) -> Option<tiny_skia::Pixmap> {
    let arbre = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let e = cote as f32 / arbre.size().width();
    let mut p = tiny_skia::Pixmap::new(cote, cote)?;
    resvg::render(&arbre, tiny_skia::Transform::from_scale(e, e), &mut p.as_mut());
    Some(p)
}

fn jpeg_en_ligne(p: &tiny_skia::Pixmap) -> Option<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut v = Vec::new();
    jpeg_encoder::Encoder::new(&mut v, 88).encode(p.data(), p.width() as u16, p.height() as u16, jpeg_encoder::ColorType::Rgba).ok()?;
    Some(format!("data:image/jpeg;base64,{}", STANDARD.encode(v)))
}

/// Les mesures du Stream Deck à l'écran, en pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grille {
    pub colonnes: usize,
    pub lignes: usize,
    pub cote: u32,
}

impl Grille {
    fn marge(&self) -> u32 {
        self.cote / 6
    }
    fn pas(&self) -> u32 {
        self.cote + self.cote / 10
    }
    pub fn taille(&self) -> (u32, u32) {
        let un = |n: usize| 2 * self.marge() + n as u32 * self.pas() - self.cote / 10;
        (un(self.colonnes), un(self.lignes))
    }
    fn coin(&self, i: usize) -> (u32, u32) {
        (self.marge() + (i % self.colonnes) as u32 * self.pas(), self.marge() + (i / self.colonnes) as u32 * self.pas())
    }
    /// La touche sous ce point. `None` : le bord, ou entre deux touches.
    pub fn touche(&self, x: i32, y: i32) -> Option<usize> {
        let dans = |v: i32, c: u32| (c as i32..(c + self.cote) as i32).contains(&v);
        (0..self.colonnes * self.lignes).find(|i| { let (a, b) = self.coin(*i); dans(x, a) && dans(y, b) })
    }
}

/// Dessine le Stream Deck à l'écran. Ne refait que les touches qui ont changé.
pub struct Dessinateur {
    peintre: Peintre,
    pretes: Vec<Option<(String, tiny_skia::Pixmap)>>,
}

impl Dessinateur {
    pub fn nouveau() -> Dessinateur {
        Dessinateur { peintre: Peintre::nouveau(), pretes: Vec::new() }
    }

    /// Bleu, vert, rouge, opacité, déjà multipliés par l'opacité, comme Windows les veut.
    pub fn panneau(&mut self, dessins: &[String], g: &Grille, appuis: u64) -> Option<Vec<u8>> {
        use tiny_skia::{Color, FillRule, FilterQuality, Paint, Pattern, SpreadMode, Stroke, Transform};
        let (l, h) = g.taille();
        let mut p = tiny_skia::Pixmap::new(l, h)?;
        let fond = arrondi(0.75, 0.75, l as f32 - 1.5, h as f32 - 1.5, g.cote as f32 * 0.22)?;
        let mut encre = Paint { anti_alias: true, ..Default::default() };
        encre.set_color(Color::from_rgba8(20, 16, 32, 240));
        p.fill_path(&fond, &encre, FillRule::Winding, Transform::identity(), None);
        encre.set_color(Color::from_rgba8(139, 92, 246, 130));
        p.stroke_path(&fond, &encre, &Stroke { width: 1.5, ..Default::default() }, Transform::identity(), None);
        self.pretes.resize_with(dessins.len(), || None);
        for (i, (svg, prete)) in dessins.iter().zip(&mut self.pretes).enumerate() {
            if prete.as_ref().is_none_or(|(s, p)| s != svg || p.width() != g.cote) {
                let m = Modele { pids: &[], nom: "", colonnes: 1, lignes: 1, image: g.cote as u16, rotation: Rotation::Aucune, capteurs: 0, ecran: None };
                *prete = self.peintre.pixels(svg, &m).map(|p| (svg.clone(), p));
            }
            let Some((_, image)) = prete else { continue };
            // Enfoncée, une touche rentre un peu.
            let e = if appuis & (1 << i) != 0 { 0.92 } else { 1.0 };
            let ((x, y), cote) = (g.coin(i), g.cote as f32);
            let (x, y) = (x as f32 + cote * (1.0 - e) / 2.0, y as f32 + cote * (1.0 - e) / 2.0);
            let motif = Pattern::new(image.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, Transform::from_row(e, 0.0, 0.0, e, x, y));
            let encre = Paint { shader: motif, anti_alias: true, ..Default::default() };
            p.fill_path(&arrondi(x, y, cote * e, cote * e, cote * 0.15)?, &encre, FillRule::Winding, Transform::identity(), None);
        }
        let mut v = p.take();
        v.chunks_exact_mut(4).for_each(|c| c.swap(0, 2));
        Some(v)
    }
}

fn arrondi(x: f32, y: f32, l: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let mut b = tiny_skia::PathBuilder::new();
    let (d, bas) = (x + l, y + h);
    b.move_to(x + r, y);
    b.line_to(d - r, y);
    b.quad_to(d, y, d, y + r);
    b.line_to(d, bas - r);
    b.quad_to(d, bas, d - r, bas);
    b.line_to(x + r, bas);
    b.quad_to(x, bas, x, bas - r);
    b.line_to(x, y + r);
    b.quad_to(x, y, x + r, y);
    b.close();
    b.finish()
}

/// Pour ce que Segoe UI n'a pas, dans l'ordre d'essai : emojis, japonais, coréen, chinois simplifié
/// et traditionnel, symboles, thaï, langues de l'Inde. Toutes livrées avec Windows. Elles pèsent
/// jusqu'à 17 Mo : laissées sur le disque, lues seulement si un texte en a besoin.
const SECOURS: [&str; 9] = ["seguiemj.ttf", "YuGothB.ttc", "malgunbd.ttf", "msyhbd.ttc", "msjhbd.ttc", "msgothic.ttc", "seguisym.ttf", "LeelaUIb.ttf", "Nirmala.ttc"];

/// Transforme les SVG en images pour l'appareil. Garde la police en mémoire, et rien d'autre.
pub struct Peintre {
    polices: usvg::FontdbResolver,
    options: usvg::Options,
}

impl Peintre {
    pub fn nouveau() -> Peintre {
        let polices = usvg::FontdbResolver::new(|| {
            let mut db = usvg::fontdb::Database::new();
            let dossier = std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), std::path::PathBuf::from).join("Fonts");
            if let Some(f) = ["segoeuib.ttf", "arialbd.ttf"].iter().find_map(|n| std::fs::read(dossier.join(n)).ok()) {
                db.load_font_data(f);
            }
            for f in SECOURS {
                let _ = db.load_font_file(dossier.join(f));
            }
            db
        });
        Peintre { polices, options: usvg::Options { font_family: "Segoe UI".into(), ..Default::default() } }
    }

    /// Le petit écran, tourné d'un demi-tour comme les touches.
    pub fn jpeg_ecran(&self, svg: &str, (l, h): (u16, u16)) -> Option<Vec<u8>> {
        let polices = usvg::Resolvers { font: &self.polices, ..Default::default() };
        let arbre = usvg::Tree::from_str(svg, &self.options, &polices).ok()?;
        let mut p = tiny_skia::Pixmap::new(l as u32, h as u32)?;
        resvg::render(&arbre, tiny_skia::Transform::from_row(-1.0, 0.0, 0.0, -1.0, l as f32, h as f32), &mut p.as_mut());
        let mut v = Vec::new();
        jpeg_encoder::Encoder::new(&mut v, 95).encode(p.data(), l, h, jpeg_encoder::ColorType::Rgba).ok()?;
        Some(v)
    }

    fn pixels(&self, svg: &str, m: &Modele) -> Option<tiny_skia::Pixmap> {
        let polices = usvg::Resolvers { font: &self.polices, ..Default::default() };
        let arbre = usvg::Tree::from_str(svg, &self.options, &polices).ok()?;
        let cote = m.image as f32;
        let e = cote / COTE;
        // Lignes : x' = a·x + c·y + e, y' = b·x + d·y + f.
        let t = match m.rotation {
            Rotation::Aucune => tiny_skia::Transform::from_row(e, 0.0, 0.0, e, 0.0, 0.0),
            Rotation::DemiTour => tiny_skia::Transform::from_row(-e, 0.0, 0.0, -e, cote, cote),
            Rotation::Gauche => tiny_skia::Transform::from_row(0.0, -e, e, 0.0, 0.0, cote),
        };
        let mut p = tiny_skia::Pixmap::new(m.image as u32, m.image as u32)?;
        resvg::render(&arbre, t, &mut p.as_mut());
        Some(p)
    }

    /// Prête à envoyer : à la bonne taille, tournée comme l'appareil la veut.
    pub fn jpeg(&self, svg: &str, m: &Modele) -> Option<Vec<u8>> {
        let p = self.pixels(svg, m)?;
        let mut v = Vec::new();
        jpeg_encoder::Encoder::new(&mut v, 92).encode(p.data(), m.image, m.image, jpeg_encoder::ColorType::Rgba).ok()?;
        Some(v)
    }

    /// Pour les essais : la touche telle qu'on la voit.
    pub fn droite(&self, svg: &str, cote: u16) -> Option<Vec<u8>> {
        self.jpeg(svg, &Modele { pids: &[], nom: "", colonnes: 1, lignes: 1, image: cote, rotation: Rotation::Aucune, capteurs: 0, ecran: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::couleur::Rgb;
    use crate::commandes::{Coeur, Reglages};
    use crate::streamdeck::MODELES;

    fn resume() -> Resume {
        Coeur::demo(Reglages::default()).resumer()
    }
    fn t(action: Action, titre: &str) -> Touche {
        Touche { action, titre: titre.into(), style: Default::default() }
    }

    #[test]
    fn la_batterie_se_montre_ou_dit_pourquoi() {
        let deck = ReglagesDeck { ecran: [Contenu::Batterie, Contenu::Heure], ..Default::default() };
        let vue = |souris, batterie, souris_mot| ecran(&deck, &Lieu::default(), &Resume { souris, batterie, souris_mot, ..resume() }, Horloge { heure: 0, minute: 41, semaine: 1, jour: 28, mois: 12 });
        assert!(vue(true, Some(84), "").contains("84 %"));
        assert!(vue(false, Some(84), "Endormie").contains("84 %"));
        for (mot, batterie_lue) in [("À connecter", false), ("Introuvable", false), ("", true)] {
            let v = vue(batterie_lue, None, mot);
            assert!(!v.contains('?') && v.contains(if mot.is_empty() { "Lecture" } else { mot }), "{v}");
        }
    }

    #[test]
    fn la_touche_discord_dit_la_verite() {
        let deck = ReglagesDeck::default();
        let vue = |faire, v: crate::discord::Vue| simple(&t(Action::Discord { faire }, ""), &Resume { discord: v, ..resume() }, 0, &deck, &Lieu::default());
        let ouvert = crate::discord::exemple();
        assert!(!vue(Discord::Micro, ouvert.clone()).contains("coupé"));
        assert!(vue(Discord::Micro, crate::discord::Vue { muet: true, ..ouvert.clone() }).contains("Micro coupé"));
        assert!(vue(Discord::Micro, crate::discord::Vue { sourd: true, ..ouvert.clone() }).contains("Micro coupé"));
        // Les pings : combien, et de qui. Rien sur les autres touches, ni sans ping.
        let pings = |n| crate::discord::Vue { pings: n, dernier: "Yuki (#général)".into(), ..ouvert.clone() };
        assert!(vue(Discord::Ouvrir, pings(Some(3))).contains(">3<") && vue(Discord::Ouvrir, pings(Some(3))).contains(">Yuki<"));
        assert!(vue(Discord::Ouvrir, pings(Some(120))).contains("99+"));
        for v in [vue(Discord::Micro, pings(Some(3))), vue(Discord::Ouvrir, pings(Some(0))), vue(Discord::Ouvrir, pings(None))] {
            assert!(!v.contains("Yuki"));
        }
        // Sans connexion, elle ne fait pas croire que le micro est ouvert.
        assert!(vue(Discord::Micro, Default::default()).contains("À connecter"));
        assert!(!vue(Discord::Ouvrir, Default::default()).contains("À connecter"));
    }

    #[test]
    fn deux_fois_la_meme_chose_prend_tout_le_petit_ecran() {
        let m = Morceau { titre: "Rosary of the night".into(), artiste: "Binary Haze".into(), joue: true, spotify: true, pochette: "data:image/jpeg;base64,AA".into(), ..Default::default() };
        let r = Resume { musique: Some(std::sync::Arc::new(m)), ..resume() };
        let vue = |a, b| ecran(&ReglagesDeck { ecran: [a, b], ..Default::default() }, &Lieu::default(), &r, Horloge { heure: 1, minute: 2, semaine: 1, jour: 28, mois: 12 });
        let double = vue(Contenu::Musique, Contenu::Musique);
        assert_eq!(double, vue(Contenu::Musique, Contenu::Rien));
        assert_eq!(double, vue(Contenu::Rien, Contenu::Musique));
        assert!(double.contains("Rosary of the night") && double.matches("<image").count() == 1);
        assert!(vue(Contenu::Heure, Contenu::Musique).contains("M102 14V44"));
        assert!(vue(Contenu::Heure, Contenu::Page).contains("M124 14V44"));
    }

    #[test]
    fn chaque_action_se_dessine_meme_avec_un_texte_piege() {
        let (r, p) = (resume(), Peintre::nouveau());
        let piege = r#"<b>&"' é☃ très très long titre"#;
        let aller = |aller| Action::Deck { aller };
        let actions = [
            Action::Normal, Action::Lumieres, Action::AmbianceSuivante, Action::Ambiance { id: "arc-en-ciel".into() }, Action::Ambiance { id: "couleur-fixe".into() },
            Action::LuminositePlus, Action::LuminositeMoins, Action::VitessePlus, Action::VitesseMoins, Action::VitesseSuivante, Action::Precision,
            Action::Media { media: Media::Muet }, Action::Clic { clic: Clic::Double, bascule: false }, Action::Ouvrir { cible: piege.into() }, Action::Texte { texte: piege.into() },
            Action::Touches { touches: vec![], nom: "Ctrl + Maj + <".into(), bascule: false }, Action::Macro { etapes: vec![], repeter: false, bascule: false },
            Action::Spotify { faire: Faire::EnCours }, Action::Spotify { faire: Faire::LecturePause }, Action::Spotify { faire: Faire::Aleatoire }, Action::Spotify { faire: Faire::Repeter }, Action::Spotify { faire: Faire::Ouvrir }, Action::Discord { faire: Discord::Micro }, Action::Discord { faire: Discord::Parler }, Action::Discord { faire: Discord::Ouvrir }, Action::DeckEcran,
            aller(Aller::Dossier { id: 1 }), aller(Aller::Retour), aller(Aller::PageSuivante), aller(Aller::PagePrecedente), aller(Aller::Page { numero: 1 }), aller(Aller::Page { numero: 0 }), aller(Aller::Numero),
        ];
        for a in actions {
            for titre in ["", piege] {
                let svg = touche(&t(a.clone(), titre), &r, 3, &ReglagesDeck::default(), &Lieu::default());
                let j = p.jpeg(&svg, &MODELES[0]).unwrap_or_else(|| panic!("{a:?} : {svg}"));
                assert!(j.starts_with(&[0xff, 0xd8]) && j.len() < 20_000);
            }
        }
    }

    /// Un coin rouge en haut à gauche montre où finit l'image tournée.
    #[test]
    fn l_image_est_tournee_comme_l_appareil_la_veut() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144"><rect width="144" height="144" fill="#000"/><rect width="40" height="40" fill="#f00"/></svg>"##;
        let p = Peintre::nouveau();
        for m in &MODELES {
            let img = p.pixels(svg, m).unwrap();
            let n = m.image as u32;
            let rouge = |x: u32, y: u32| img.pixel(x, y).unwrap().red() > 200;
            let coins = [rouge(4, 4), rouge(n - 5, 4), rouge(n - 5, n - 5), rouge(4, n - 5)];
            let attendu = match m.rotation { Rotation::Aucune => 0, Rotation::DemiTour => 2, Rotation::Gauche => 3 };
            assert_eq!(coins, std::array::from_fn(|i| i == attendu), "{}", m.nom);
        }
    }

    #[test]
    fn le_petit_ecran_montre_tout_ce_qu_on_choisit() {
        use Contenu::*;
        let (r, p, h) = (resume(), Peintre::nouveau(), Horloge { heure: 7, minute: 5, semaine: 0, jour: 27, mois: 12 });
        let d = |a: Contenu, b: Contenu| ecran(&ReglagesDeck { ecran: [a, b], ..Default::default() }, &Lieu::default(), &r, h);
        assert!(d(Heure, Date).contains(">07:05<") && d(Heure, Date).contains(">dim. 27 déc.<") && d(Page, Rien).contains(">Page 1<"));
        assert!(!d(Rien, Heure).contains("M124"));
        for c in [Heure, Date, Page, Batterie, Ambiance, Rien, Musique, Texte { texte: "<b>&\"très long texte é☃".into() }] {
            for autre in [Rien, Heure] {
                assert!(p.jpeg_ecran(&d(c.clone(), autre), (248, 58)).unwrap().starts_with(&[0xff, 0xd8]));
            }
        }
    }

    #[test]
    fn le_panneau_a_l_ecran_se_dessine_et_se_vise() {
        let g = Grille { colonnes: 4, lignes: 2, cote: 90 };
        assert_eq!((g.taille(), g.touche(3, 3), g.touche(16, 16), g.touche(107, 20), g.touche(115, 115)), ((417, 219), None, Some(0), None, Some(5)));
        let (r, d) = (resume(), ReglagesDeck::default());
        let svg: Vec<String> = (0..8).map(|i| touche(d.touche(&Lieu::default(), i).unwrap(), &r, i as usize, &d, &Lieu::default())).collect();
        let mut p = Dessinateur::nouveau();
        let normal = p.panneau(&svg, &g, 0).unwrap();
        assert_eq!((normal.len(), normal[3]), (417 * 219 * 4, 0), "le coin est transparent");
        assert_ne!(p.panneau(&svg, &g, 2).unwrap(), normal);
        assert_eq!(p.panneau(&svg, &g, 0).unwrap(), normal);
    }

    #[test]
    fn les_emojis_les_icones_et_les_fonds_se_voient() {
        let (r, p, d) = (resume(), Peintre::nouveau(), ReglagesDeck::default());
        let couleurs = |symbole: &str, fond| {
            let t = Touche { action: Action::Lumieres, titre: String::new(), style: Style { fond, symbole: symbole.into(), titre_en_haut: false } };
            let px = p.pixels(&touche(&t, &r, 0, &d, &Lieu::default()), &MODELES[1]).unwrap();
            // Des pixels vraiment jaunes, vraiment blancs.
            (px.pixels().iter().filter(|c| c.red() > 200 && c.green() > 150 && c.blue() < 120).count(), px.pixels().iter().filter(|c| c.red() > 240 && c.blue() > 240).count())
        };
        assert!(couleurs("😀", None).0 > 300, "l'emoji est en couleur : {:?}", couleurs("😀", None));
        assert!(couleurs("@Maison", None).1 > 100);
        assert!(couleurs("@Maison", Some([Rgb(255, 200, 0); 2])).0 > 5000);
        assert!(crate::symboles::SYMBOLES.iter().all(|(n, _)| couleurs(&format!("@{n}"), None).1 > 40));
    }

    #[test]
    fn une_pochette_devient_toute_petite() {
        let grande = |vide: bool| {
            let mut p = tiny_skia::Pixmap::new(300, 300).unwrap();
            let rouge = tiny_skia::Paint { shader: tiny_skia::Shader::SolidColor(tiny_skia::Color::from_rgba8(255, 0, 0, 255)), ..Default::default() };
            let zone = if vide { tiny_skia::Rect::from_xywh(33.0, 0.0, 234.0, 234.0) } else { tiny_skia::Rect::from_xywh(0.0, 0.0, 300.0, 300.0) };
            p.fill_rect(zone.unwrap(), &rouge, tiny_skia::Transform::identity(), None);
            p.encode_png().unwrap()
        };
        for vide in [false, true] {
            let m = miniature(&grande(vide)).unwrap();
            assert!(m.len() < 8000);
            let vue = rendre(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96">{}</svg>"#, image(&m, 0, 0, 96, 0)), 96).unwrap();
            for (x, y) in [(3, 3), (92, 92), (48, 48)] {
                assert!(vue.pixel(x, y).unwrap().red() > 230, "bord vide enlevé : {vide}");
            }
        }
        assert!(miniature(b"pas une image").is_none());
    }

    /// Signalé par Luc : « 神前 暁 » donnait trois carrés sur le vrai petit écran.
    #[test]
    fn les_autres_ecritures_ne_sont_pas_des_carres() {
        let p = Peintre::nouveau();
        let image = |t: &str| p.pixels(&cadre(&texte(t, 80, 40, BLANC), false), &MODELES[1]).unwrap().data().to_vec();
        // Un caractère absent de toutes les polices donne le même carré qu'un autre.
        let carre = image("\u{10fffd}");
        for t in ["神", "暁", "あ", "カ", "한", "国", "國", "ก", "я", "♪"] {
            assert_ne!(image(t), carre, "{t}");
        }
        assert_ne!(image("神"), image("前"));
        // Plus large, donc raccourci plus tôt, et jamais plus long que la place.
        assert_eq!(raccourcir("I Have to Do It", 15), "I Have to Do It");
        assert_eq!(raccourcir("神前 暁", 15), "神前 暁");
        assert!(raccourcir(&"神".repeat(20), 15).ends_with('…') && longueur(&raccourcir(&"神".repeat(20), 15)) <= 150);
    }

    #[test]
    fn le_texte_se_voit_vraiment() {
        let p = Peintre::nouveau();
        let clairs = |svg: &str| p.pixels(svg, &MODELES[1]).unwrap().pixels().iter().filter(|c| c.red() > 200).count();
        assert!(clairs(&cadre(&nom("Musique", 80), false)) > clairs(&cadre("", false)) + 100);
    }

    #[test]
    fn noms_des_programmes_et_des_sites() {
        for (c, n) in [("https://www.youtube.com/feed", "youtube"), ("youtube.com", "youtube"), (r"C:\Jeux\mon jeu.exe", "mon jeu"), (r"D:\work\", "work"), ("notepad", "notepad")] {
            assert_eq!(nom_de_cible(c), n);
        }
    }
}
