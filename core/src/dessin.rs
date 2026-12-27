//! Les images des touches du Stream Deck : un SVG à partir de l'état réel, puis des pixels.
//! La page montre le même SVG que l'appareil. Modèles repris de `streamdeck/src/images.ts`.

use crate::ambiances;
use crate::commandes::Resume;
use crate::reglages_souris::{Action, Aller, Clic, Media};
use crate::streamdeck::{Lieu, Modele, ReglagesDeck, Rotation, Touche};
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

/// Un nom en bas de la touche, jamais coupé au bord : plus petit, puis raccourci.
fn nom(t: &str, y: u32) -> String {
    let n = t.chars().count().max(1) as u32;
    let court = if n > 15 { t.chars().take(14).chain(['…']).collect() } else { t.to_string() };
    texte(&court, y, (215 / n.min(15)).clamp(14, 22), BLANC)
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

/// Ce que la touche montre. `numero` évite que deux dégradés d'une même page se mélangent.
pub fn touche(t: &Touche, r: &Resume, numero: usize, deck: &ReglagesDeck, lieu: &Lieu) -> String {
    let titre = |propose: &str| nom(if t.titre.is_empty() { propose } else { &t.titre }, 122);
    let vif = if r.allumees { "1" } else { "0.35" };
    let ambiance = |id: &str, suivante: bool| {
        let Some(a) = ambiances::trouver(id) else { return cadre(&titre("Ambiance"), false) };
        let seule = r.couleur.hex();
        let c: Vec<&str> = if a.apercu.is_empty() { vec![&seule] } else { a.apercu.to_vec() };
        let ecart = (c.len().max(2) - 1) as f32;
        let bandes: String = c.iter().enumerate().map(|(i, c)| format!(r#"<stop offset="{:.2}" stop-color="{c}"/>"#, i as f32 / ecart)).collect();
        let fleche = if suivante { plein("M62 40L82 55L62 70Z") } else { String::new() };
        let dessin = format!(r#"<defs><linearGradient id="d{numero}" x1="0" y1="0" x2="1" y2="0">{bandes}</linearGradient></defs><rect x="20" y="24" width="104" height="62" rx="12" fill="url(#d{numero})" opacity="{vif}"/>{fleche}"#);
        cadre(&(dessin + &titre(a.nom)), !suivante && r.ambiance == id)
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
            (Some(p), false) => (p.dpi.to_string(), "Souris absente"),
            _ => ("?".into(), "DPI"),
        };
        let milieu = (r.paliers.len() as f32 - 1.0) / 2.0;
        let points: String = r.paliers.iter().enumerate().map(|(i, p)| format!(r#"<circle cx="{:.0}" cy="86" r="6" fill="{}"/>"#, 72.0 + (i as f32 - milieu) * 20.0, if i == r.palier_dpi { p.couleur.hex() } else { ETEINT.into() })).collect();
        cadre(&(texte(&haut, 64, 40, if r.souris { BLANC } else { GRIS }) + &points + &trait_(fleche, ACCENT) + &titre(bas)), false)
    };
    let nom_de_page = |p: usize| deck.pages.get(p).map(|p| p.nom.as_str()).filter(|n| !n.is_empty()).map_or_else(|| format!("Page {}", p + 1), String::from);
    // Un point par page, celui de la page affichée en violet.
    let points = || {
        let (n, pas) = (deck.pages.len(), (100.0 / deck.pages.len() as f32).min(18.0));
        (0..n).map(|i| format!(r#"<circle cx="{:.1}" cy="92" r="{:.1}" fill="{}"/>"#, 72.0 + (i as f32 - (n as f32 - 1.0) / 2.0) * pas, pas / 3.2, if i == lieu.page { ACCENT } else { ETEINT })).collect::<String>()
    };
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
            let taille = (190 / n.chars().count().max(1) as u32).clamp(13, 38);
            let clavier = format!(r#"<rect x="14" y="26" width="116" height="62" rx="12" fill="none" stroke="{GRIS}" stroke-width="4"/>"#);
            cadre(&(clavier + &texte(n, 57 + taille / 3, taille, BLANC) + &titre("Touche")), false)
        }
        Action::Clic { clic } => {
            let mot = match clic { Clic::Gauche => "Clic gauche", Clic::Droit => "Clic droit", Clic::Milieu => "Clic molette", Clic::Avancer => "Suivante", Clic::Reculer => "Précédente", Clic::Double => "Double-clic" };
            cadre(&(plein("M54 26L54 84L68 71L78 92L89 87L79 66L98 65Z") + &titre(mot)), false)
        }
        Action::Ouvrir { cible } => cadre(&(trait_("M62 34H42V86H94V66M76 30H98V52M98 30L66 62", BLANC) + &titre(&nom_de_cible(cible))), false),
        Action::Texte { texte: t } => cadre(&(texte("Aa", 74, 48, BLANC) + &titre(t)), false),
        Action::Macro { .. } => cadre(&(plein("M34 32L66 58L34 84ZM70 32L102 58L70 84Z") + &titre("Macro")), false),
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
            db
        });
        Peintre { polices, options: usvg::Options { font_family: "Segoe UI".into(), ..Default::default() } }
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
        self.jpeg(svg, &Modele { pids: &[], nom: "", colonnes: 1, lignes: 1, image: cote, rotation: Rotation::Aucune })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commandes::{Coeur, Reglages};
    use crate::streamdeck::MODELES;

    fn resume() -> Resume {
        Coeur::demo(Reglages::default()).resumer()
    }
    fn t(action: Action, titre: &str) -> Touche {
        Touche { action, titre: titre.into() }
    }

    #[test]
    fn chaque_action_se_dessine_meme_avec_un_texte_piege() {
        let (r, p) = (resume(), Peintre::nouveau());
        let piege = r#"<b>&"' é☃ très très long titre"#;
        let aller = |aller| Action::Deck { aller };
        let actions = [
            Action::Normal, Action::Lumieres, Action::AmbianceSuivante, Action::Ambiance { id: "arc-en-ciel".into() }, Action::Ambiance { id: "couleur-fixe".into() },
            Action::LuminositePlus, Action::LuminositeMoins, Action::VitessePlus, Action::VitesseMoins, Action::VitesseSuivante, Action::Precision,
            Action::Media { media: Media::Muet }, Action::Clic { clic: Clic::Double }, Action::Ouvrir { cible: piege.into() }, Action::Texte { texte: piege.into() },
            Action::Touches { touches: vec![], nom: "Ctrl + Maj + <".into() }, Action::Macro { etapes: vec![], repeter: false },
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
