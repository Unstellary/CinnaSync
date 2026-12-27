//! **La** commande interne unique. L'interface, l'icône près de l'horloge et, plus tard, le
//! plugin Stream Deck passent tous par [`Coeur::executer`], et par rien d'autre.
//!
//! En JSON, une commande s'écrit `{"commande":"luminosite","valeur":60}`. La réponse est
//! toujours l'état complet, pour que chacun affiche la réalité.

use crate::ambiances::{self, Ambiance, Animation, COULEUR_FIXE, SUIVRE_ICUE};
use crate::appareil::{Appareil, Genre, Pilotage, Source, Suivi};
use crate::couleur::{moyenne, repartir, Rgb};
use crate::reglages_souris::{ReglagesSouris, Zone, NOMS_BOUTONS};
use serde::{Deserialize, Serialize};
use std::mem::{discriminant, Discriminant};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// Finesse d'une ambiance sur un appareil dont on connaît la place des LED.
const TRANCHES: usize = 48;
const MAX_ANNULER: usize = 50;
/// Une glissade de curseur ou un tour de molette compte pour un seul « Annuler ».
const MEME_GESTE: Duration = Duration::from_millis(800);
/// Temps pendant lequel la souris montre la couleur de sa nouvelle vitesse.
const MONTRER_PALIER: Duration = Duration::from_millis(1200);

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "commande", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Commande {
    /// Ne change rien, renvoie l'état.
    Etat,
    Ambiance { id: String },
    AmbianceSuivante,
    CouleurFixe { couleur: Rgb },
    /// `false` revient à l'ambiance d'avant.
    SuivreIcue { actif: bool },
    /// Quel appareil d'iCUE donne ses couleurs.
    SourceIcue { id: String },
    /// Sans valeur : inverse.
    Lumieres { allumees: Option<bool> },
    Luminosite { valeur: u8 },
    /// Pour une molette.
    LuminositeEcart { ecart: i16 },
    /// Compté à partir de 0.
    PalierDpi { palier: usize },
    PalierDpiSuivant,
    /// Monte ou descend, sans revenir au début.
    PalierDpiEcart { ecart: i8 },
    /// `true` : CinnaSync prend la souris en main. `false` : elle revient à ses réglages internes.
    PiloterSouris { actif: bool },
    /// Tous les réglages de la souris d'un coup. `pilotee` n'est pas pris en compte ici.
    ReglerSouris { souris: Box<ReglagesSouris> },
    Annuler,
}

/// Ce que Luc a choisi, gardé d'un lancement à l'autre.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Reglages {
    pub ambiance: String,
    /// Dernière ambiance autre que « Suivre iCUE ».
    pub ambiance_perso: String,
    pub couleur: Rgb,
    pub source: String,
    pub allumees: bool,
    pub luminosite: u8,
    pub palier_dpi: usize,
    pub souris: ReglagesSouris,
}

impl Default for Reglages {
    fn default() -> Self {
        Reglages {
            ambiance: SUIVRE_ICUE.into(),
            ambiance_perso: "violet".into(),
            couleur: Rgb(0x8b, 0x5c, 0xf6),
            source: String::new(),
            allumees: true,
            luminosite: 100,
            palier_dpi: 1,
            souris: ReglagesSouris::default(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct VueAppareil {
    pub id: String,
    pub nom: String,
    pub genre: Genre,
    pub etat: String,
    /// Seulement pour ce que CinnaSync pilote lui-même.
    pub pilotage: Option<Pilotage>,
    /// Boutons enfoncés à l'instant, un bit chacun.
    pub boutons: u16,
    pub batterie: Option<u8>,
    /// Couleur d'ensemble, puis LED par LED.
    pub couleur: Rgb,
    pub leds: Vec<Rgb>,
    /// Place de chaque LED entre 0 et 1, ou vide.
    pub positions: Vec<[f32; 2]>,
}

#[derive(Debug, Serialize)]
pub struct VueSource {
    pub id: String,
    pub nom: String,
}

#[derive(Debug, Serialize)]
pub struct Etat {
    pub demo: bool,
    pub reglages: Reglages,
    pub peut_annuler: bool,
    pub ambiances: &'static [Ambiance],
    pub sources: Vec<VueSource>,
    pub noms_boutons: &'static [&'static str],
    pub appareils: Vec<VueAppareil>,
    /// Un problème à montrer, avec ce qu'il faut faire.
    pub message: Option<String>,
}

pub struct Coeur {
    demo: bool,
    reglages: Reglages,
    avant: Vec<Reglages>,
    dernier_glissement: Option<(Discriminant<Commande>, Instant)>,
    /// Couleur de vitesse à montrer, et jusqu'à quand.
    palier_montre: Option<(Rgb, Instant)>,
    appareils: Vec<Box<dyn Appareil>>,
    source: Box<dyn Source>,
    animation: Animation,
}

impl Coeur {
    pub fn nouveau(demo: bool, reglages: Reglages, appareils: Vec<Box<dyn Appareil>>, source: Box<dyn Source>) -> Coeur {
        let reglages = assainir(reglages);
        let mut appareils = appareils;
        for a in &mut appareils {
            let _ = a.regler_souris(&reglages.souris, reglages.palier_dpi);
        }
        Coeur {
            demo,
            reglages,
            avant: Vec::new(),
            dernier_glissement: None,
            palier_montre: None,
            appareils,
            source,
            animation: Animation::nouvelle(),
        }
    }

    pub fn demo(reglages: Reglages) -> Coeur {
        Coeur::nouveau(true, reglages, crate::demo::appareils(), Box::new(crate::demo::FauxIcue::nouveau()))
    }

    /// Le vrai matériel : iCUE en lecture seule, depuis la DLL de `dossier`, et la souris.
    /// Ce que demandent ses boutons arrive dans `commandes`, à repasser à [`Coeur::executer`].
    pub fn direct(reglages: Reglages, dossier: PathBuf, commandes: Sender<Commande>, journal: PathBuf) -> Coeur {
        let reglages = assainir(reglages);
        let souris = crate::pilote::PiloteSouris::demarrer(&reglages.souris, reglages.palier_dpi, commandes, journal);
        Coeur::nouveau(false, reglages, vec![Box::new(souris)], Box::new(crate::direct::Direct::demarrer(dossier)))
    }

    pub fn reglages(&self) -> &Reglages {
        &self.reglages
    }

    /// Le seul point d'entrée. En cas d'erreur, rien n'a changé.
    pub fn executer(&mut self, commande: Commande) -> Result<Etat, String> {
        let mut r = self.reglages.clone();
        let glissement = matches!(
            commande,
            Commande::Luminosite { .. } | Commande::LuminositeEcart { .. } | Commande::CouleurFixe { .. } | Commande::ReglerSouris { .. }
        )
        .then(|| discriminant(&commande));
        match commande {
            Commande::Etat => return Ok(self.etat()),
            Commande::Annuler => {
                let Some(ancien) = self.avant.pop() else { return Err("Il n'y a rien à annuler.".into()) };
                self.dernier_glissement = None;
                self.appliquer(ancien)?;
                return Ok(self.etat());
            }
            Commande::Ambiance { id } => choisir(&mut r, &id)?,
            Commande::AmbianceSuivante => {
                let toutes = ambiances::toutes();
                let i = toutes.iter().position(|a| a.id == r.ambiance).map_or(0, |i| (i + 1) % toutes.len());
                choisir(&mut r, toutes[i].id)?;
            }
            Commande::CouleurFixe { couleur } => {
                r.couleur = couleur;
                choisir(&mut r, COULEUR_FIXE)?;
            }
            Commande::SuivreIcue { actif: true } => choisir(&mut r, SUIVRE_ICUE)?,
            Commande::SuivreIcue { actif: false } => {
                if r.ambiance == SUIVRE_ICUE {
                    let perso = r.ambiance_perso.clone();
                    choisir(&mut r, &perso)?;
                }
            }
            Commande::SourceIcue { id } => {
                if !self.source.appareils()?.iter().any(|s| s.id == id) {
                    return Err("Cet appareil n'est pas dans iCUE.".into());
                }
                r.source = id;
            }
            Commande::Lumieres { allumees } => r.allumees = allumees.unwrap_or(!r.allumees),
            Commande::Luminosite { valeur } => r.luminosite = valeur.min(100),
            Commande::LuminositeEcart { ecart } => r.luminosite = (r.luminosite as i32 + ecart as i32).clamp(0, 100) as u8,
            Commande::PalierDpi { palier } => {
                if palier >= r.souris.paliers.len() {
                    return Err(format!("Il y a {} vitesses de curseur.", r.souris.paliers.len()));
                }
                r.palier_dpi = palier;
            }
            Commande::PalierDpiSuivant => r.palier_dpi = (r.palier_dpi + 1) % r.souris.paliers.len(),
            Commande::PalierDpiEcart { ecart } => {
                r.palier_dpi = (r.palier_dpi as i32 + ecart as i32).clamp(0, r.souris.paliers.len() as i32 - 1) as usize;
            }
            Commande::PiloterSouris { actif } => r.souris.pilotee = actif,
            Commande::ReglerSouris { souris } => {
                souris.verifier()?;
                r.souris = ReglagesSouris { pilotee: r.souris.pilotee, ..*souris };
                r.palier_dpi = r.palier_dpi.min(r.souris.paliers.len() - 1);
            }
        }
        if r != self.reglages {
            let ancien = self.reglages.clone();
            self.appliquer(r)?;
            let meme_geste = self.dernier_glissement.is_some_and(|(quoi, t)| Some(quoi) == glissement && t.elapsed() < MEME_GESTE);
            if !meme_geste {
                self.avant.push(ancien);
                if self.avant.len() > MAX_ANNULER {
                    self.avant.remove(0);
                }
            }
        }
        self.dernier_glissement = glissement.map(|g| (g, Instant::now()));
        Ok(self.etat())
    }

    fn appliquer(&mut self, nouveaux: Reglages) -> Result<(), String> {
        if nouveaux.palier_dpi != self.reglages.palier_dpi || nouveaux.souris != self.reglages.souris {
            for a in self.appareils.iter_mut().filter(|a| a.genre() == Genre::Souris) {
                a.regler_souris(&nouveaux.souris, nouveaux.palier_dpi)?;
            }
        }
        if nouveaux.palier_dpi != self.reglages.palier_dpi && nouveaux.souris.montrer_palier {
            self.palier_montre = Some((nouveaux.souris.paliers[nouveaux.palier_dpi].couleur, Instant::now() + MONTRER_PALIER));
        }
        if nouveaux.ambiance != self.reglages.ambiance {
            self.animation = Animation::nouvelle();
        }
        self.reglages = nouveaux;
        Ok(())
    }

    /// À appeler en boucle, fenêtre ouverte ou non : garde la souris en couleurs. Ne calcule
    /// rien si CinnaSync ne pilote rien. Rend le temps à attendre avant la prochaine fois.
    pub fn battre(&mut self) -> Duration {
        if !self.appareils.iter().any(|a| pilote(&**a)) {
            return Duration::from_millis(500);
        }
        // iCUE n'est lu en arrière-plan que si la souris le suit.
        let suivis = if self.reglages.ambiance == SUIVRE_ICUE { self.source.appareils().unwrap_or_default() } else { Vec::new() };
        for i in (0..self.appareils.len()).filter(|i| pilote(&*self.appareils[*i])).collect::<Vec<_>>() {
            let leds = self.image(i, &suivis);
            let _ = self.appareils[i].afficher(&leds);
        }
        Duration::from_millis(50)
    }

    /// Le PC s'endort ou se réveille.
    pub fn veille_du_pc(&mut self, dort: bool) {
        self.appareils.iter_mut().for_each(|a| a.veille_du_pc(dort));
    }

    /// Les couleurs d'un appareil à cet instant.
    fn image(&mut self, i: usize, suivis: &[Suivi]) -> Vec<Rgb> {
        let (a, r) = (&self.appareils[i], &self.reglages);
        let positions = a.positions();
        // Un clavier se colore de gauche à droite, pas touche après touche.
        let n = if positions.is_empty() { a.nb_led() } else { TRANCHES };
        let ambiance = ambiances::trouver(&r.ambiance).unwrap_or(&ambiances::toutes()[0]);
        let suivie = || suivis.iter().find(|s| s.id == r.source).or(suivis.first()).map(|s| s.leds.as_slice()).unwrap_or_default();
        let mut leds = self.animation.image(ambiance, r.couleur, i, n).unwrap_or_else(|| repartir(suivie(), n));
        if !positions.is_empty() {
            leds = positions.iter().map(|p| leds[(p[0].clamp(0.0, 1.0) * (n - 1) as f32).round() as usize]).collect();
        }
        if a.genre() == Genre::Souris {
            for (c, z) in leds.iter_mut().zip(&r.souris.zones) {
                match z {
                    Zone::Ambiance => {}
                    Zone::Couleur { couleur } => *c = *couleur,
                    Zone::Eteinte => *c = Rgb::NOIR,
                }
            }
            if let Some((couleur, _)) = self.palier_montre.filter(|(_, fin)| Instant::now() < *fin) {
                leds.fill(couleur);
            }
        }
        let luminosite = if r.allumees { r.luminosite } else { 0 };
        leds.iter_mut().for_each(|c| *c = c.attenuer(luminosite));
        leds
    }

    /// Calcule l'image du moment, l'envoie aux appareils, et décrit le tout.
    fn etat(&mut self) -> Etat {
        let mut message = None;
        let suivis = self.source.appareils().unwrap_or_else(|e| {
            message = Some(e);
            Vec::new()
        });
        // Premier lancement, ou appareil débranché : on suit le premier de la liste.
        if let Some(premier) = suivis.first().filter(|_| !suivis.iter().any(|s| s.id == self.reglages.source)) {
            self.reglages.source = premier.id.clone();
        }
        let mut appareils = Vec::new();
        for i in 0..self.appareils.len() {
            let leds = self.image(i, &suivis);
            let a = &mut self.appareils[i];
            let etat = a.afficher(&leds).err().unwrap_or_else(|| a.etat());
            appareils.push(VueAppareil {
                id: a.id().into(),
                nom: a.nom().into(),
                genre: a.genre(),
                etat,
                pilotage: a.pilotage(),
                boutons: a.boutons_vus(),
                batterie: a.batterie(),
                couleur: moyenne(&leds),
                leds,
                positions: a.positions().to_vec(),
            });
        }
        let sources = suivis.iter().map(|s| VueSource { id: s.id.clone(), nom: s.nom.clone() }).collect();
        // Ce qu'iCUE pilote se montre tel quel, sauf si CinnaSync l'a déjà dans sa liste.
        let deja: Vec<String> = appareils.iter().map(|a: &VueAppareil| a.id.clone()).collect();
        appareils.extend(suivis.into_iter().filter(|s| !deja.contains(&s.id)).map(vue_directe));
        Etat {
            demo: self.demo,
            peut_annuler: !self.avant.is_empty(),
            ambiances: ambiances::toutes(),
            sources,
            noms_boutons: &NOMS_BOUTONS,
            appareils,
            message,
            reglages: self.reglages.clone(),
        }
    }
}

fn pilote(a: &dyn Appareil) -> bool {
    a.pilotage() == Some(Pilotage::Ok)
}

fn vue_directe(s: Suivi) -> VueAppareil {
    VueAppareil {
        couleur: moyenne(&s.leds),
        id: s.id,
        nom: s.nom,
        genre: s.genre,
        etat: "En direct d'iCUE".into(),
        pilotage: None,
        boutons: 0,
        batterie: None,
        leds: s.leds,
        positions: s.positions,
    }
}

impl Drop for Coeur {
    /// À la fermeture, chaque appareil retrouve ses réglages internes.
    fn drop(&mut self) {
        for a in &mut self.appareils {
            let _ = a.rendre_la_main();
        }
    }
}

fn choisir(r: &mut Reglages, id: &str) -> Result<(), String> {
    let a = ambiances::trouver(id).ok_or_else(|| format!("L'ambiance « {id} » n'existe pas."))?;
    r.ambiance = a.id.into();
    if a.id != SUIVRE_ICUE {
        r.ambiance_perso = a.id.into();
    }
    Ok(())
}

/// Un fichier de réglages abîmé ou d'une autre version ne doit jamais bloquer l'appli.
fn assainir(mut r: Reglages) -> Reglages {
    let defaut = Reglages::default();
    if ambiances::trouver(&r.ambiance).is_none() {
        r.ambiance = defaut.ambiance;
    }
    if ambiances::trouver(&r.ambiance_perso).is_none() || r.ambiance_perso == SUIVRE_ICUE {
        r.ambiance_perso = defaut.ambiance_perso;
    }
    r.luminosite = r.luminosite.min(100);
    if r.souris.verifier().is_err() {
        r.souris = ReglagesSouris { pilotee: r.souris.pilotee, ..defaut.souris };
    }
    if r.palier_dpi >= r.souris.paliers.len() {
        r.palier_dpi = defaut.palier_dpi.min(r.souris.paliers.len() - 1);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coeur() -> Coeur {
        Coeur::demo(Reglages::default())
    }

    fn json(c: &mut Coeur, s: &str) -> Result<Etat, String> {
        c.executer(serde_json::from_str(s).map_err(|e| e.to_string())?)
    }

    #[test]
    fn toutes_les_commandes_en_json() {
        let mut c = coeur();
        for s in [
            r#"{"commande":"etat"}"#,
            r#"{"commande":"ambiance","id":"arc-en-ciel"}"#,
            r##"{"commande":"couleur-fixe","couleur":"#00ff80"}"##,
            r#"{"commande":"suivre-icue","actif":true}"#,
            r#"{"commande":"source-icue","id":"clavier"}"#,
            r#"{"commande":"lumieres","allumees":false}"#,
            r#"{"commande":"lumieres"}"#,
            r#"{"commande":"luminosite","valeur":60}"#,
            r#"{"commande":"luminosite-ecart","ecart":-10}"#,
            r#"{"commande":"palier-dpi","palier":3}"#,
            r#"{"commande":"palier-dpi-suivant"}"#,
            r#"{"commande":"palier-dpi-ecart","ecart":1}"#,
            r#"{"commande":"ambiance-suivante"}"#,
            r#"{"commande":"regler-souris","souris":{"hauteur":2}}"#,
            r#"{"commande":"piloter-souris","actif":true}"#,
            r#"{"commande":"annuler"}"#,
        ] {
            json(&mut c, s).unwrap_or_else(|e| panic!("{s} : {e}"));
        }
        assert_eq!(c.reglages().luminosite, 50);
        assert_eq!(c.reglages().palier_dpi, 4);
    }

    #[test]
    fn commandes_refusees_sans_rien_changer() {
        let mut c = coeur();
        let avant = c.reglages().clone();
        for s in [
            r#"{"commande":"formater"}"#,
            r#"{"commande":"ambiance","id":"disco"}"#,
            r#"{"commande":"couleur-fixe","couleur":"rouge"}"#,
            r#"{"commande":"palier-dpi","palier":9}"#,
            r#"{"commande":"regler-souris","souris":{"paliers":[]}}"#,
            r#"{"commande":"regler-souris","souris":{"hauteur":9}}"#,
            r#"{"commande":"rendre-la-main"}"#,
            r#"{"commande":"source-icue","id":"grille-pain"}"#,
            r#"{"commande":"luminosite","valeur":60,"extra":1}"#,
            r#"{"commande":"annuler"}"#,
        ] {
            assert!(json(&mut c, s).is_err(), "{s} aurait dû être refusée");
        }
        assert_eq!(*c.reglages(), avant);
    }

    #[test]
    fn la_souris_suit_icue() {
        let mut c = coeur();
        let e = c.executer(Commande::Etat).unwrap();
        assert!(e.message.is_none());
        assert_eq!(e.appareils[0].leds.len(), 3);
        assert_ne!(e.appareils[0].couleur, Rgb::NOIR);
    }

    struct SourisEssai;
    impl Appareil for SourisEssai {
        fn id(&self) -> &str {
            "souris"
        }
        fn nom(&self) -> &str {
            "SOURIS"
        }
        fn genre(&self) -> Genre {
            Genre::Souris
        }
        fn nb_led(&self) -> usize {
            3
        }
        fn afficher(&mut self, _leds: &[Rgb]) -> Result<(), String> {
            Ok(())
        }
        fn rendre_la_main(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    /// Une fausse connexion à iCUE, qui peut tomber.
    struct SourceEssai(Result<Vec<Suivi>, String>);
    impl Source for SourceEssai {
        fn appareils(&mut self) -> Result<Vec<Suivi>, String> {
            self.0.clone()
        }
    }

    fn suivi(id: &str, c: Rgb) -> Suivi {
        Suivi { id: id.into(), nom: id.to_uppercase(), genre: Genre::Clavier, positions: vec![[0.0, 0.0], [1.0, 1.0]], leds: vec![c; 2] }
    }

    #[test]
    fn en_direct_les_appareils_d_icue_gardent_leurs_couleurs() {
        let source = SourceEssai(Ok(vec![suivi("clavier", Rgb(255, 0, 0)), suivi("ram", Rgb(0, 0, 255))]));
        let mut c = Coeur::nouveau(false, Reglages::default(), vec![Box::new(SourisEssai)], Box::new(source));
        let e = c.executer(Commande::Etat).unwrap();
        assert_eq!(e.appareils.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["souris", "clavier", "ram"]);
        assert_eq!((e.reglages.source.as_str(), e.appareils[0].couleur), ("clavier", Rgb(255, 0, 0)));
        // Une ambiance et l'extinction ne changent que la souris.
        c.executer(Commande::SourceIcue { id: "ram".into() }).unwrap();
        assert_eq!(c.executer(Commande::Etat).unwrap().appareils[0].couleur, Rgb(0, 0, 255));
        let e = c.executer(Commande::Lumieres { allumees: Some(false) }).unwrap();
        assert_eq!((e.appareils[0].couleur, e.appareils[1].couleur), (Rgb::NOIR, Rgb(255, 0, 0)));
    }

    #[test]
    fn icue_ferme_garde_la_source_et_dit_quoi_faire() {
        let r = Reglages { source: "ram".into(), ..Reglages::default() };
        let mut c = Coeur::nouveau(false, r, vec![Box::new(SourisEssai)], Box::new(SourceEssai(Err("ouvre iCUE".into()))));
        let e = c.executer(Commande::Etat).unwrap();
        assert_eq!((e.message.as_deref(), e.reglages.source.as_str(), e.appareils.len()), (Some("ouvre iCUE"), "ram", 1));
    }

    #[test]
    fn eteindre_garde_l_ambiance() {
        let mut c = coeur();
        c.executer(Commande::Ambiance { id: "violet".into() }).unwrap();
        let e = c.executer(Commande::Lumieres { allumees: None }).unwrap();
        assert!(e.appareils.iter().all(|a| a.couleur == Rgb::NOIR));
        let e = c.executer(Commande::Lumieres { allumees: None }).unwrap();
        assert_eq!(e.appareils[0].couleur, Rgb(0x7c, 0x3a, 0xed));
    }

    #[test]
    fn annuler_remonte_pas_a_pas_et_groupe_un_glissement() {
        let mut c = coeur();
        c.executer(Commande::Ambiance { id: "violet".into() }).unwrap();
        for v in [90, 70, 50, 30] {
            c.executer(Commande::Luminosite { valeur: v }).unwrap();
        }
        assert_eq!(c.executer(Commande::Annuler).unwrap().reglages.luminosite, 100);
        let e = c.executer(Commande::Annuler).unwrap();
        assert_eq!(e.reglages.ambiance, SUIVRE_ICUE);
        assert!(!e.peut_annuler);
    }

    #[test]
    fn ne_plus_suivre_icue_revient_a_l_ambiance_d_avant() {
        let mut c = coeur();
        c.executer(Commande::Ambiance { id: "pastel".into() }).unwrap();
        c.executer(Commande::SuivreIcue { actif: true }).unwrap();
        assert_eq!(c.executer(Commande::SuivreIcue { actif: false }).unwrap().reglages.ambiance, "pastel");
    }

    #[test]
    fn connecter_la_souris_demande_un_vrai_oui() {
        let mut c = coeur();
        assert_eq!(c.executer(Commande::Etat).unwrap().appareils[0].pilotage, Some(Pilotage::Non));
        // Un réglage envoyé avec `pilotee` ne suffit pas.
        let souris = Box::new(ReglagesSouris { pilotee: true, veille: Some(5), ..Default::default() });
        let e = c.executer(Commande::ReglerSouris { souris }).unwrap();
        assert_eq!((e.reglages.souris.pilotee, e.reglages.souris.veille, e.appareils[0].pilotage), (false, Some(5), Some(Pilotage::Non)));
        assert_eq!(c.battre(), Duration::from_millis(500));
        let e = c.executer(Commande::PiloterSouris { actif: true }).unwrap();
        assert_eq!(e.appareils[0].pilotage, Some(Pilotage::Ok));
        assert_eq!(c.battre(), Duration::from_millis(50));
        assert_eq!(c.executer(Commande::PiloterSouris { actif: false }).unwrap().appareils[0].pilotage, Some(Pilotage::Non));
    }

    #[test]
    fn zones_et_couleur_de_la_vitesse() {
        let mut c = coeur();
        c.executer(Commande::Ambiance { id: "violet".into() }).unwrap();
        let mut souris = Box::new(ReglagesSouris { zones: [Zone::Ambiance, Zone::Couleur { couleur: Rgb(0, 255, 0) }, Zone::Eteinte], ..Default::default() });
        let leds = |c: &mut Coeur| c.executer(Commande::Etat).unwrap().appareils[0].leds.clone();
        c.executer(Commande::ReglerSouris { souris: souris.clone() }).unwrap();
        assert_eq!(leds(&mut c), [Rgb(0x7c, 0x3a, 0xed), Rgb(0, 255, 0), Rgb::NOIR]);
        c.executer(Commande::PalierDpi { palier: 4 }).unwrap();
        assert_eq!(leds(&mut c), [souris.paliers[4].couleur; 3]);
        c.palier_montre = None;
        // Moins de vitesses : le choix reste dans la liste, et la molette ne déborde pas.
        souris.paliers.truncate(2);
        assert_eq!(c.executer(Commande::ReglerSouris { souris }).unwrap().reglages.palier_dpi, 1);
        assert_eq!(c.executer(Commande::PalierDpiEcart { ecart: 1 }).unwrap().reglages.palier_dpi, 1);
        assert_eq!(c.executer(Commande::PalierDpiEcart { ecart: -9 }).unwrap().reglages.palier_dpi, 0);
    }

    #[test]
    fn reglages_abimes() {
        let r: Reglages = serde_json::from_str(r#"{"ambiance":"x","ambiance_perso":"suivre-icue","luminosite":255,"palier_dpi":99}"#).unwrap();
        let c = Coeur::demo(r);
        assert_eq!(c.reglages().ambiance, SUIVRE_ICUE);
        assert_eq!(c.reglages().ambiance_perso, "violet");
        assert_eq!((c.reglages().luminosite, c.reglages().palier_dpi), (100, 1));
    }
}
