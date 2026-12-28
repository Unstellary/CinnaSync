//! Tout ce qui se règle sur la souris, tel que l'utilisateur l'a choisi.

use crate::couleur::Rgb;
use crate::souris::{DPI_MAX, DPI_MIN, NB_BOUTONS, NB_LED};
use crate::touches;
use serde::{Deserialize, Serialize};

pub const MAX_PALIERS: usize = 5;
/// Noms des boutons, dans l'ordre de la souris (OpenLinkHub `loadKeyAssignments`).
pub const NOMS_BOUTONS: [&str; NB_BOUTONS] = [
    "Clic gauche", "Clic droit", "Clic molette", "Molette vers la gauche", "Molette vers la droite", "Avancer", "Reculer", "Profil",
    "Vitesse +", "Vitesse −", "Stream Deck",
];
const MAX_TOUCHES: usize = 6;
const MAX_ETAPES: usize = 100;
const MAX_PAUSE: u32 = 10_000;
const MAX_TEXTE: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct Palier {
    pub dpi: u16,
    pub couleur: Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum Zone {
    Ambiance,
    Couleur { couleur: Rgb },
    Eteinte,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Media {
    LecturePause,
    Suivant,
    Precedent,
    Stop,
    Muet,
    VolumePlus,
    VolumeMoins,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Clic {
    Gauche,
    Droit,
    Milieu,
    Avancer,
    Reculer,
    Double,
}

fn est_faux(b: &bool) -> bool {
    !b
}

/// Une étape de macro.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Etape {
    /// Appuie puis relâche. Les noms sont ceux de `KeyboardEvent.code` : la place de la
    /// touche, qui ne change pas entre AZERTY et QWERTY.
    /// `tenir` : reste appuyée jusqu'à la fin de la macro.
    Touches {
        touches: Vec<String>,
        nom: String,
        #[serde(default, skip_serializing_if = "est_faux")]
        tenir: bool,
    },
    Clic {
        clic: Clic,
        #[serde(default, skip_serializing_if = "est_faux")]
        tenir: bool,
    },
    Pause { ms: u32 },
    Texte { texte: String },
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Action {
    /// Le rôle d'origine du bouton.
    Normal,
    Rien,
    /// Reste appuyé tant que le bouton l'est ; `bascule` : jusqu'au prochain appui.
    Touches {
        touches: Vec<String>,
        nom: String,
        #[serde(default, skip_serializing_if = "est_faux")]
        bascule: bool,
    },
    Media { media: Media },
    Clic {
        clic: Clic,
        #[serde(default, skip_serializing_if = "est_faux")]
        bascule: bool,
    },
    VitessePlus,
    VitesseMoins,
    VitesseSuivante,
    /// Vitesse lente tant que le bouton est appuyé.
    Precision,
    AmbianceSuivante,
    Ambiance { id: String },
    Lumieres,
    LuminositePlus,
    LuminositeMoins,
    /// Programme, dossier ou site.
    Ouvrir { cible: String },
    Texte { texte: String },
    /// `repeter` : tant que le bouton est tenu ; `bascule` : jusqu'au prochain appui.
    Macro {
        etapes: Vec<Etape>,
        #[serde(default)]
        repeter: bool,
        #[serde(default, skip_serializing_if = "est_faux")]
        bascule: bool,
    },
    /// Se déplacer dans les pages et les dossiers du Stream Deck.
    Deck { aller: Aller },
    /// Seulement Spotify, même si autre chose joue.
    Spotify { faire: crate::musique::Faire },
    /// Par les raccourcis de Discord : ni compte, ni réseau.
    Discord { faire: Discord },
    /// Montre ou cache le Stream Deck à l'écran.
    DeckEcran,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Discord {
    /// Coupe ou rallume.
    Micro,
    Casque,
    /// Tant qu'on appuie.
    Parler,
    SeTaire,
    Ouvrir,
}

impl Discord {
    /// La touche à enregistrer dans Discord. Aucun clavier courant ne les a, et elles vont seules :
    /// Ctrl ou Alt tenues pendant qu'on parle gêneraient le jeu.
    pub fn touche(self) -> Option<&'static str> {
        match self {
            Discord::Micro => Some("F21"),
            Discord::Casque => Some("F22"),
            Discord::Parler => Some("F23"),
            Discord::SeTaire => Some("F24"),
            Discord::Ouvrir => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(tag = "vers", rename_all = "kebab-case")]
pub enum Aller {
    Dossier { id: u32 },
    /// Sort du dossier.
    Retour,
    /// Après la dernière page, la première.
    PageSuivante,
    PagePrecedente,
    /// À partir de 1.
    Page { numero: u8 },
    /// Montre seulement où on est.
    Numero,
}

/// `None` = CinnaSync n'envoie rien, la souris garde son réglage.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ReglagesSouris {
    /// Faux tant que l'utilisateur n'a pas dit oui : rien n'est envoyé avant.
    pub pilotee: bool,
    pub paliers: Vec<Palier>,
    pub precision: u16,
    /// Montre un instant la couleur de la vitesse choisie.
    pub montrer_palier: bool,
    /// Logo, molette, dessous.
    pub zones: [Zone; NB_LED],
    pub boutons: [Action; NB_BOUTONS],
    pub frequence: Option<u8>,
    pub hauteur: Option<u8>,
    pub surface: Option<u8>,
    pub lignes_droites: Option<bool>,
    pub anti_ondulation: Option<bool>,
    pub synchro_mouvement: Option<bool>,
    /// En minutes.
    pub veille: Option<u8>,
}

impl Default for ReglagesSouris {
    fn default() -> Self {
        let p = |dpi, r, v, b| Palier { dpi, couleur: Rgb(r, v, b) };
        ReglagesSouris {
            pilotee: false,
            paliers: vec![p(400, 59, 130, 246), p(800, 34, 197, 94), p(1200, 234, 179, 8), p(1600, 249, 115, 22), p(3200, 239, 68, 68)],
            precision: 400,
            montrer_palier: true,
            zones: [Zone::Ambiance; NB_LED],
            boutons: std::array::from_fn(|_| Action::Normal),
            frequence: None,
            hauteur: None,
            surface: None,
            lignes_droites: None,
            anti_ondulation: None,
            synchro_mouvement: None,
            veille: None,
        }
    }
}

impl ReglagesSouris {
    /// Refuse tout ce que la souris ou l'utilisateur regretterait.
    pub fn verifier(&self) -> Result<(), String> {
        if self.paliers.is_empty() || self.paliers.len() > MAX_PALIERS {
            return Err(format!("Il faut entre 1 et {MAX_PALIERS} vitesses."));
        }
        if self.paliers.iter().map(|p| p.dpi).chain([self.precision]).any(|d| !(DPI_MIN..=DPI_MAX).contains(&d)) {
            return Err(format!("La vitesse doit être entre {DPI_MIN} et {DPI_MAX}."));
        }
        if self.boutons[0] != Action::Normal {
            return Err("Le clic gauche garde toujours son rôle : sans lui, plus rien n'est cliquable.".into());
        }
        let borne = |v: Option<u8>, ok: fn(u8) -> bool, nom: &str| if v.is_none_or(ok) { Ok(()) } else { Err(format!("Valeur inconnue pour : {nom}.")) };
        borne(self.frequence, |v| (1..=7).contains(&v), "fréquence")?;
        borne(self.hauteur, |v| (2..=4).contains(&v), "hauteur de détection")?;
        borne(self.surface, |v| v <= 5, "surface")?;
        borne(self.veille, |v| [1, 5, 10, 15, 30, 60].contains(&v), "mise en veille")?;
        self.boutons.iter().try_for_each(verifier_action)
    }
}

impl Action {
    /// Un appui la lance, le suivant l'arrête. Un double-clic ne se maintient pas.
    pub fn bascule(&self) -> bool {
        match self {
            Action::Touches { bascule, .. } | Action::Macro { bascule, .. } => *bascule,
            Action::Clic { clic, bascule } => *bascule && *clic != Clic::Double,
            _ => false,
        }
    }
}

pub fn verifier_action(a: &Action) -> Result<(), String> {
    match a {
        Action::Touches { touches, bascule, .. } => verifier_touches(touches).and_then(|_| verifier_tenues(touches, *bascule)),
        Action::Ouvrir { cible } if cible.trim().is_empty() || cible.len() > 1000 => Err("Indique le programme, le dossier ou le site à ouvrir.".into()),
        Action::Ambiance { id } if crate::ambiances::trouver(id, &[]).is_none() && !crate::presets::est_un_preset(id) => Err("Cette ambiance n'existe pas.".into()),
        Action::Texte { texte } => verifier_texte(texte),
        Action::Macro { etapes, .. } => {
            if etapes.is_empty() || etapes.len() > MAX_ETAPES {
                return Err(format!("Une macro a entre 1 et {MAX_ETAPES} étapes."));
            }
            etapes.iter().try_for_each(|e| match e {
                Etape::Touches { touches, tenir, .. } => verifier_touches(touches).and_then(|_| verifier_tenues(touches, *tenir)),
                Etape::Pause { ms } if *ms > MAX_PAUSE => Err("Une pause dure 10 secondes au plus.".into()),
                Etape::Pause { .. } | Etape::Clic { .. } => Ok(()),
                Etape::Texte { texte } => verifier_texte(texte),
            })
        }
        _ => Ok(()),
    }
}

fn verifier_touches(t: &[String]) -> Result<(), String> {
    if t.is_empty() || t.len() > MAX_TOUCHES {
        return Err(format!("Choisis entre 1 et {MAX_TOUCHES} touches."));
    }
    match t.iter().find(|t| touches::code(t).is_none()) {
        Some(t) => Err(format!("Je ne connais pas la touche {t}.")),
        None => Ok(()),
    }
}

/// Alt ou Windows maintenues sans la main dessus bloqueraient Alt+Tab et tout le PC.
fn verifier_tenues(t: &[String], tenir: bool) -> Result<(), String> {
    if tenir && t.iter().any(|t| t.starts_with("Alt") || t.starts_with("Meta")) {
        return Err("Alt et la touche Windows ne peuvent pas rester enfoncées toutes seules : elles bloqueraient le PC.".into());
    }
    Ok(())
}

fn verifier_texte(t: &str) -> Result<(), String> {
    if t.is_empty() || t.chars().count() > MAX_TEXTE {
        return Err(format!("Le texte doit faire entre 1 et {MAX_TEXTE} caractères."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_reglages_de_depart_sont_bons_et_ne_pilotent_rien() {
        let r = ReglagesSouris::default();
        r.verifier().unwrap();
        assert!(!r.pilotee && r.frequence.is_none() && r.veille.is_none());
        let relu: ReglagesSouris = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(relu, r);
        assert_eq!(serde_json::from_str::<ReglagesSouris>("{}").unwrap(), r);
    }

    #[test]
    fn refuse_ce_qui_est_dangereux_ou_inconnu() {
        let essai = |f: fn(&mut ReglagesSouris)| {
            let mut r = ReglagesSouris::default();
            f(&mut r);
            r.verifier()
        };
        assert!(essai(|r| r.boutons[0] = Action::Rien).is_err());
        assert!(essai(|r| r.boutons[1] = Action::Rien).is_ok());
        assert!(essai(|r| r.paliers.clear()).is_err());
        assert!(essai(|r| r.paliers[0].dpi = 99).is_err());
        assert!(essai(|r| r.precision = 26001).is_err());
        assert!(essai(|r| r.frequence = Some(0)).is_err());
        assert!(essai(|r| r.frequence = Some(8)).is_err());
        assert!(essai(|r| r.hauteur = Some(5)).is_err());
        assert!(essai(|r| r.surface = Some(6)).is_err());
        assert!(essai(|r| r.veille = Some(2)).is_err());
        assert!(essai(|r| r.boutons[5] = Action::Touches { touches: vec!["KeyA".into()], nom: "Q".into(), bascule: false }).is_ok());
        assert!(essai(|r| r.boutons[5] = Action::Touches { touches: vec!["AltLeft".into(), "Tab".into()], nom: String::new(), bascule: false }).is_ok());
        assert!(essai(|r| r.boutons[5] = Action::Touches { touches: vec!["AltLeft".into()], nom: String::new(), bascule: true }).is_err());
        assert!(essai(|r| r.boutons[5] = Action::Touches { touches: vec!["Inconnue".into()], nom: String::new(), bascule: false }).is_err());
        assert!(essai(|r| r.boutons[5] = Action::Macro { etapes: vec![Etape::Pause { ms: 10_001 }], repeter: false, bascule: false }).is_err());
        assert!(essai(|r| r.boutons[5] = Action::Ouvrir { cible: " ".into() }).is_err());
    }
}
