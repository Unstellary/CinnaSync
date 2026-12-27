//! Le Stream Deck sans l'appli Elgato : modèles, trames et réglages.
//!
//! Tout vient de la doc officielle d'Elgato, relevée dans `docs/streamdeck-hid.md`. Rien de ce
//! qui suit n'écrit dans la mémoire de l'appareil : débranché, il redevient comme avant.

use crate::reglages_appareil::par_numero;
use crate::reglages_souris::{verifier_action, Action, Aller, Media};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const VID_ELGATO: u16 = 0x0fd9;
/// Taille des rapports, numéro compris.
pub const SORTIE: usize = 1024;
pub const FONCTION: usize = 32;
const EN_TETE: usize = 8;
pub const MAX_TOUCHES: usize = 36;
const MAX_TITRE: usize = 24;
pub const MAX_PAGES: usize = 20;
const MAX_DOSSIERS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rotation {
    Aucune,
    DemiTour,
    /// Un quart de tour vers la gauche.
    Gauche,
}

#[derive(Debug, PartialEq)]
pub struct Modele {
    pub pids: &'static [u16],
    pub nom: &'static str,
    pub colonnes: u8,
    pub lignes: u8,
    /// Côté de l'image d'une touche, en pixels.
    pub image: u16,
    pub rotation: Rotation,
}

/// Le Mini et le tout premier modèle parlent autrement : pas gérés.
pub static MODELES: [Modele; 5] = [
    Modele { pids: &[0x006d, 0x0080, 0x00a5, 0x00b9], nom: "Stream Deck", colonnes: 5, lignes: 3, image: 72, rotation: Rotation::DemiTour },
    Modele { pids: &[0x006c, 0x008f, 0x00ba], nom: "Stream Deck XL", colonnes: 8, lignes: 4, image: 96, rotation: Rotation::DemiTour },
    Modele { pids: &[0x009a], nom: "Stream Deck Neo", colonnes: 4, lignes: 2, image: 96, rotation: Rotation::DemiTour },
    Modele { pids: &[0x0084], nom: "Stream Deck +", colonnes: 4, lignes: 2, image: 120, rotation: Rotation::Aucune },
    Modele { pids: &[0x00c6], nom: "Stream Deck + XL", colonnes: 9, lignes: 4, image: 112, rotation: Rotation::Gauche },
];

impl Modele {
    pub fn touches(&self) -> usize {
        self.colonnes as usize * self.lignes as usize
    }
}

pub fn modele(vid: u16, pid: u16) -> Option<&'static Modele> {
    MODELES.iter().find(|m| vid == VID_ELGATO && m.pids.contains(&pid))
}

// ------------------------------------------------------------------ trames

/// L'image d'une touche, en morceaux prêts à envoyer.
pub fn image(touche: u8, jpeg: &[u8]) -> Vec<Vec<u8>> {
    let morceaux: Vec<&[u8]> = jpeg.chunks(SORTIE - EN_TETE).collect();
    (0u16..)
        .zip(&morceaux)
        .map(|(n, m)| {
            let mut t = vec![0u8; SORTIE];
            t[..4].copy_from_slice(&[0x02, 0x07, touche, (n as usize + 1 == morceaux.len()) as u8]);
            t[4..6].copy_from_slice(&(m.len() as u16).to_le_bytes());
            t[6..8].copy_from_slice(&n.to_le_bytes());
            t[EN_TETE..EN_TETE + m.len()].copy_from_slice(m);
            t
        })
        .collect()
}

fn fonction(debut: &[u8]) -> Vec<u8> {
    let mut t = vec![0u8; FONCTION];
    t[0] = 0x03;
    t[1..1 + debut.len()].copy_from_slice(debut);
    t
}

/// Le logo d'Elgato : ce qu'il montre quand personne ne s'en occupe.
pub fn logo() -> Vec<u8> {
    fonction(&[0x02])
}

pub fn luminosite(pour_cent: u8) -> Vec<u8> {
    fonction(&[0x08, pour_cent.min(100)])
}

/// Un bit par touche appuyée, ou `None` si le rapport parle d'autre chose (molettes, écran).
/// `d` commence après le numéro de rapport.
pub fn appuis(d: &[u8], touches: usize) -> Option<u64> {
    let ([0, l0, l1], reste) = d.split_first_chunk::<3>()? else { return None };
    let n = (u16::from_le_bytes([*l0, *l1]) as usize).min(touches).min(reste.len());
    Some(reste[..n].iter().enumerate().fold(0, |m, (i, v)| m | ((*v != 0) as u64) << i))
}

// ------------------------------------------------------------------ réglages

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Touche {
    pub action: Action,
    /// Remplace le nom proposé par CinnaSync.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub titre: String,
}

/// Par numéro, de gauche à droite puis de haut en bas. Une touche absente est vide.
pub type Touches = BTreeMap<u8, Touche>;

/// Une page, ou l'intérieur d'un dossier.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Page {
    /// Pour un dossier : ce que sa touche désigne. 0 pour une page.
    #[serde(skip_serializing_if = "est_zero")]
    pub id: u32,
    pub nom: String,
    #[serde(deserialize_with = "par_numero")]
    pub touches: Touches,
}

fn est_zero(n: &u32) -> bool {
    *n == 0
}

/// Dans un dossier, la première touche ramène toujours en arrière : on ne reste jamais coincé.
static RETOUR: Touche = Touche { action: Action::Deck { aller: Aller::Retour }, titre: String::new() };

/// Ce que l'appareil montre : une page, puis les dossiers ouverts l'un dans l'autre.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Lieu {
    /// À partir de 0.
    pub page: usize,
    pub chemin: Vec<u32>,
}

impl Lieu {
    pub fn aller(&mut self, aller: Aller, r: &ReglagesDeck) {
        let n = r.pages.len();
        let page = match aller {
            Aller::Dossier { id } => {
                // Déjà ouvert plus haut : on y revient au lieu de tourner en rond.
                let deja = self.chemin.iter().position(|d| *d == id);
                self.chemin.truncate(deja.unwrap_or(self.chemin.len()));
                self.chemin.push(id);
                return self.corriger(r);
            }
            Aller::Retour => {
                self.chemin.pop();
                return;
            }
            Aller::Numero => return,
            Aller::PageSuivante => (self.page + 1) % n,
            Aller::PagePrecedente => (self.page + n - 1) % n,
            Aller::Page { numero } if (1..=n).contains(&(numero as usize)) => numero as usize - 1,
            Aller::Page { .. } => return,
        };
        *self = Lieu { page, chemin: Vec::new() };
    }

    /// Une page ou un dossier a pu être supprimé.
    pub fn corriger(&mut self, r: &ReglagesDeck) {
        self.page = self.page.min(r.pages.len() - 1);
        let bons = self.chemin.iter().take_while(|id| r.dossier(**id).is_some()).count();
        self.chemin.truncate(bons);
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(from = "Lus")]
pub struct ReglagesDeck {
    /// Faux tant que l'utilisateur n'a pas dit oui : rien n'est envoyé avant.
    pub pilote: bool,
    pub luminosite: u8,
    /// Toujours au moins une.
    pub pages: Vec<Page>,
    pub dossiers: Vec<Page>,
    /// Présentes partout où la page n'a rien mis à leur place.
    pub epinglees: Touches,
}

/// Les réglages du fichier. Avant la 0.9.0, il n'y avait qu'une page, dans `touches`.
#[derive(Deserialize)]
struct Lus {
    #[serde(default)]
    pilote: bool,
    luminosite: Option<u8>,
    #[serde(default, deserialize_with = "peut_etre")]
    touches: Option<Touches>,
    #[serde(default)]
    pages: Vec<Page>,
    #[serde(default)]
    dossiers: Vec<Page>,
    #[serde(default, deserialize_with = "par_numero")]
    epinglees: Touches,
}

fn peut_etre<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Touches>, D::Error> {
    par_numero(d).map(Some)
}

impl From<Lus> for ReglagesDeck {
    fn from(l: Lus) -> Self {
        let depart = ReglagesDeck::default();
        let pages = match (l.pages.is_empty(), l.touches) {
            (false, _) => l.pages,
            (true, Some(touches)) => vec![Page { touches, ..Default::default() }],
            (true, None) => depart.pages,
        };
        ReglagesDeck { pilote: l.pilote, luminosite: l.luminosite.unwrap_or(depart.luminosite), pages, dossiers: l.dossiers, epinglees: l.epinglees }
    }
}

impl Default for ReglagesDeck {
    fn default() -> Self {
        use Action::*;
        let media = |media| Media { media };
        let depart = [
            Lumieres, AmbianceSuivante, LuminositeMoins, LuminositePlus, VitesseSuivante,
            media(self::Media::Precedent), media(self::Media::LecturePause), media(self::Media::Suivant),
            media(self::Media::VolumeMoins), media(self::Media::VolumePlus), media(self::Media::Muet),
        ];
        let touches = (0..).zip(depart.map(|action| Touche { action, titre: String::new() })).collect();
        ReglagesDeck { pilote: false, luminosite: 70, pages: vec![Page { touches, ..Default::default() }], dossiers: Vec::new(), epinglees: BTreeMap::new() }
    }
}

impl ReglagesDeck {
    pub fn verifier(&self) -> Result<(), String> {
        if self.luminosite > 100 {
            return Err("La luminosité va de 0 à 100.".into());
        }
        if self.pages.is_empty() || self.pages.len() > MAX_PAGES {
            return Err(format!("Il faut entre 1 et {MAX_PAGES} pages."));
        }
        let ids: BTreeSet<u32> = self.dossiers.iter().map(|d| d.id).collect();
        if self.dossiers.len() > MAX_DOSSIERS || ids.len() != self.dossiers.len() || ids.contains(&0) {
            return Err(format!("Il y a trop de dossiers ({MAX_DOSSIERS} au plus), ou deux avec le même numéro."));
        }
        let toutes = || self.pages.iter().chain(&self.dossiers);
        if toutes().any(|p| p.nom.chars().count() > MAX_TITRE) {
            return Err(format!("Un nom de page ou de dossier fait {MAX_TITRE} lettres au plus."));
        }
        for (n, t) in toutes().flat_map(|p| &p.touches).chain(&self.epinglees) {
            if *n as usize >= MAX_TOUCHES {
                return Err(format!("La touche {} n'existe pas.", *n as u32 + 1));
            }
            if t.titre.chars().count() > MAX_TITRE {
                return Err(format!("Un nom de touche fait {MAX_TITRE} lettres au plus."));
            }
            verifier_action(&t.action)?;
        }
        Ok(())
    }

    pub fn dossier(&self, id: u32) -> Option<&Page> {
        self.dossiers.iter().find(|d| d.id == id)
    }

    /// Ce que fait une touche à cet endroit. `None` : elle est vide.
    pub fn touche(&self, lieu: &Lieu, n: u8) -> Option<&Touche> {
        let dossier = lieu.chemin.last().and_then(|id| self.dossier(*id));
        if dossier.is_some() && n == 0 {
            return Some(&RETOUR);
        }
        dossier.or(self.pages.get(lieu.page))?.touches.get(&n).or(self.epinglees.get(&n))
    }

    /// Une action par touche de l'appareil.
    pub fn actions(&self, lieu: &Lieu, nombre: usize) -> Vec<Action> {
        (0..nombre).map(|n| self.touche(lieu, n as u8).map_or(Action::Normal, |t| t.action.clone())).collect()
    }

    /// Sans les dossiers dont plus aucune touche ne parle.
    pub fn rangees(mut self) -> ReglagesDeck {
        let vers = |t: &Touches| t.values().filter_map(|t| match t.action { Action::Deck { aller: Aller::Dossier { id } } => Some(id), _ => None }).collect::<Vec<_>>();
        let mut a_voir: Vec<u32> = self.pages.iter().flat_map(|p| vers(&p.touches)).chain(vers(&self.epinglees)).collect();
        let mut vus = BTreeSet::new();
        while let Some(id) = a_voir.pop() {
            if vus.insert(id) {
                a_voir.extend(self.dossier(id).map(|d| vers(&d.touches)).unwrap_or_default());
            }
        }
        self.dossiers.retain(|d| vus.contains(&d.id));
        self
    }

    pub fn memes_touches(&self, autre: &ReglagesDeck) -> bool {
        (&self.pages, &self.dossiers, &self.epinglees) == (&autre.pages, &autre.dossiers, &autre.epinglees)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(touches: &[(u8, Action, &str)]) -> Page {
        Page { touches: touches.iter().map(|(n, action, titre)| (*n, Touche { action: action.clone(), titre: titre.to_string() })).collect(), ..Default::default() }
    }
    fn vers(aller: Aller) -> Action {
        Action::Deck { aller }
    }
    /// Deux pages ; un dossier 5 dans la première, un dossier 6 dans le 5.
    fn range() -> ReglagesDeck {
        ReglagesDeck {
            pages: vec![page(&[(3, vers(Aller::Dossier { id: 5 }), "")]), page(&[(2, Action::Rien, "")])],
            dossiers: vec![Page { id: 5, ..page(&[(0, Action::Lumieres, ""), (1, vers(Aller::Dossier { id: 6 }), "")]) }, Page { id: 6, ..page(&[(1, vers(Aller::Dossier { id: 5 }), "")]) }],
            epinglees: page(&[(2, Action::Lumieres, ""), (0, Action::Precision, "")]).touches,
            ..Default::default()
        }
    }

    #[test]
    fn on_se_promene_sans_jamais_se_perdre() {
        let (r, mut l) = (range(), Lieu::default());
        r.verifier().unwrap();
        l.aller(Aller::PagePrecedente, &r);
        assert_eq!(l.page, 1);
        l.aller(Aller::PageSuivante, &r);
        assert_eq!(l.page, 0);
        l.aller(Aller::Page { numero: 9 }, &r);
        l.aller(Aller::Page { numero: 0 }, &r);
        l.aller(Aller::Dossier { id: 99 }, &r);
        l.aller(Aller::Retour, &r);
        assert_eq!(l, Lieu::default());
        for id in [5, 6] {
            l.aller(Aller::Dossier { id }, &r);
        }
        assert_eq!(l.chemin, [5, 6]);
        assert_eq!(r.touche(&l, 0).unwrap().action, vers(Aller::Retour));
        l.aller(Aller::Dossier { id: 5 }, &r); // un dossier qui se contient
        assert_eq!(l.chemin, [5]);
        assert_eq!(r.touche(&l, 0).unwrap().action, vers(Aller::Retour)); // même si le fichier dit autre chose
        l.corriger(&ReglagesDeck::default());
        assert_eq!(l, Lieu::default());
    }

    #[test]
    fn epinglees_partout_sauf_si_la_page_a_mieux() {
        let r = range();
        let a = |page, chemin: &[u32], n| r.touche(&Lieu { page, chemin: chemin.into() }, n).map(|t| t.action.clone());
        assert_eq!((a(0, &[], 2), a(1, &[], 2), a(0, &[5], 2)), (Some(Action::Lumieres), Some(Action::Rien), Some(Action::Lumieres)));
        assert_eq!((a(0, &[], 0), a(0, &[], 7)), (Some(Action::Precision), None));
    }

    #[test]
    fn un_dossier_sans_touche_disparait_avec_ce_qu_il_contient() {
        let mut r = range();
        assert_eq!(r.clone().rangees(), r);
        r.pages[0].touches.clear();
        assert!(r.rangees().dossiers.is_empty());
    }

    #[test]
    fn les_anciens_reglages_deviennent_la_premiere_page() {
        let r: ReglagesDeck = serde_json::from_str(r#"{"pilote":true,"luminosite":40,"touches":{"3":{"action":{"type":"lumieres"},"titre":"Nuit"}}}"#).unwrap();
        assert!(r.pilote && r.luminosite == 40);
        assert_eq!(r.pages, [page(&[(3, Action::Lumieres, "Nuit")])]);
        assert_eq!(serde_json::from_str::<ReglagesDeck>("{}").unwrap(), ReglagesDeck::default());
        let r = range();
        assert_eq!(serde_json::from_str::<ReglagesDeck>(&serde_json::to_string(&r).unwrap()).unwrap(), r);
    }

    #[test]
    fn une_image_part_en_morceaux_numerotes() {
        let jpeg: Vec<u8> = (0..2500u32).map(|i| i as u8).collect();
        let t = image(4, &jpeg);
        assert!(t.len() == 3 && t.iter().all(|m| m.len() == 1024));
        assert_eq!(t[0][..8], [2, 7, 4, 0, 0xf8, 0x03, 0, 0]); // 1016 octets
        assert_eq!(t[2][..8], [2, 7, 4, 1, 0xd4, 0x01, 2, 0]); // les 468 derniers
        let recolle: Vec<u8> = t.iter().flat_map(|m| m[8..8 + u16::from_le_bytes([m[4], m[5]]) as usize].to_vec()).collect();
        assert_eq!(recolle, jpeg);
    }

    #[test]
    fn logo_et_luminosite() {
        assert_eq!((logo().len(), &logo()[..3]), (32, &[3, 2, 0][..]));
        assert_eq!(luminosite(70)[..3], [3, 8, 70]);
        assert_eq!(luminosite(255)[2], 100);
    }

    #[test]
    fn lit_les_appuis_et_ignore_le_reste() {
        let mut d = vec![0u8; 511];
        d[1] = 15;
        (d[3], d[3 + 14]) = (1, 1);
        assert_eq!(appuis(&d, 15), Some(1 | 1 << 14));
        assert_eq!(appuis(&d, 8), Some(1)); // jamais au-delà des touches du modèle
        d[0] = 3; // molettes
        assert_eq!(appuis(&d, 15), None);
        assert_eq!(appuis(&[], 15), None);
        assert_eq!(appuis(&[0, 200, 0, 1], 36), Some(1)); // rapport trop court
    }

    #[test]
    fn modeles_et_reglages() {
        assert_eq!(modele(VID_ELGATO, 0x0080).unwrap().touches(), 15);
        assert!(modele(0x1b1c, 0x0080).is_none() && modele(VID_ELGATO, 0x0063).is_none());
        assert!(MODELES.iter().all(|m| m.touches() <= MAX_TOUCHES));
        let r = ReglagesDeck::default();
        r.verifier().unwrap();
        assert!(!r.pilote);
        assert_eq!(serde_json::from_str::<ReglagesDeck>(&serde_json::to_string(&r).unwrap()).unwrap(), r);
        let avec = |n, action, titre: &str| ReglagesDeck { pages: vec![page(&[(n, action, titre)])], ..r.clone() }.verifier();
        assert!(avec(35, Action::Lumieres, "Salon").is_ok());
        assert!(avec(36, Action::Lumieres, "").is_err());
        assert!(avec(0, Action::Lumieres, &"a".repeat(25)).is_err());
        assert!(avec(0, Action::Ouvrir { cible: "".into() }, "").is_err());
        assert!(avec(0, Action::Ambiance { id: "nulle-part".into() }, "").is_err());
    }
}
