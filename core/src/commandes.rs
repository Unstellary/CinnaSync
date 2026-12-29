//! **La** commande interne unique. L'interface, l'icône près de l'horloge et, plus tard, le
//! plugin Stream Deck passent tous par [`Coeur::executer`], et par rien d'autre.
//!
//! En JSON, une commande s'écrit `{"commande":"luminosite","valeur":60}`. La réponse est
//! toujours l'état complet, pour que chacun affiche la réalité.

use crate::ambiances::{self, etaler, Ambiance, Animation, COULEUR_FIXE, SUIVRE_ICUE, TRANCHES};
use crate::appareil::{Appareil, Genre, Pilotage, Source, Suivi};
use crate::boitier::{self, ReglagesBoitier};
use crate::couleur::{moyenne, repartir, Rgb};
use crate::deck::{Deck, VueDeck};
use crate::discord;
use crate::musique::{self, Morceau};
use crate::securite;
use crate::presets::{self, Preset, MAX_PRESETS};
use crate::reglages_appareil::{Lumiere, ReglagesAppareil, Son, VueSon};
use crate::reglages_souris::{Aller, Palier, ReglagesSouris, Zone, NOMS_BOUTONS};
use crate::streamdeck::ReglagesDeck;
use crate::virtuel::{Forme, Panneau, Virtuel};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::mem::{discriminant, Discriminant};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

const SANS_ICUE: &str = "CinnaSync se passe d'iCUE : choisis une autre ambiance.";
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
    /// Ne plus rien envoyer aux appareils. « Annuler » n'y touche pas.
    SansEchec { actif: bool },
    /// Tous les réglages de la souris d'un coup. `pilotee` n'est pas pris en compte ici.
    ReglerSouris { souris: Box<ReglagesSouris> },
    /// Vitesse lente de la souris, le temps d'un appui. N'est pas gardé.
    Precision { active: bool },
    /// Lumières et touches G d'un appareil géré par iCUE.
    ReglerAppareil { id: String, reglages: Box<ReglagesAppareil> },
    /// Son d'un casque. 0 ou 1, et 1 à 5 pour l'égaliseur. C'est iCUE qui le garde.
    ReglerSon { id: String, son: Son, valeur: i32 },
    /// `true` : CinnaSync parle lui-même au clavier et au casque. iCUE doit être fermé.
    SansIcue { actif: bool },
    /// `true` : CinnaSync s'occupe du Stream Deck. L'appli d'Elgato doit être fermée.
    PiloterStreamDeck { actif: bool },
    /// Toutes ses touches d'un coup. `pilote` n'est pas pris en compte ici.
    ReglerStreamDeck { reglages: Box<ReglagesDeck> },
    /// Crée un preset (sans numéro) ou change celui qui porte ce numéro, et le met en place.
    EnregistrerPreset { preset: Preset },
    SupprimerPreset { id: String },
    /// Change la page ou le dossier affiché. Rien n'est enregistré.
    NaviguerStreamDeck { aller: Aller },
    /// Le Stream Deck à l'écran. Sans valeur : le contraire de maintenant.
    BasculerDeckEcran { visible: Option<bool> },
    AppuyerDeckEcran { touche: u8, enfoncee: bool },
    /// On vient de le poser là.
    PlacerDeckEcran { x: i32, y: i32 },
    ReglerDeckEcran { reglages: ReglagesDeck },
    FormerDeckEcran { forme: Forme },
    NaviguerDeckEcran { aller: Aller },
    /// Le boîtier du PC et la place des ventilos. Un dessin : rien ne part vers eux.
    ReglerBoitier { boitier: ReglagesBoitier },
    /// Thème clair ou sombre. « Annuler » n'y touche pas.
    Theme { clair: bool },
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
    pub sans_icue: bool,
    /// Aucun appareil n'est piloté, rien n'est simulé.
    pub sans_echec: bool,
    pub clair: bool,
    /// Par modèle : iCUE peut changer l'identifiant d'un appareil.
    pub appareils: BTreeMap<String, ReglagesAppareil>,
    pub stream_deck: ReglagesDeck,
    /// Celui à l'écran : ses propres pages. `pilote` y est toujours vrai.
    pub deck_ecran: ReglagesDeck,
    pub forme_ecran: Forme,
    pub presets: Vec<Preset>,
    pub boitier: ReglagesBoitier,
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
            sans_icue: false,
            sans_echec: false,
            clair: false,
            appareils: BTreeMap::new(),
            stream_deck: ReglagesDeck::default(),
            deck_ecran: ReglagesDeck { pilote: true, ..Default::default() },
            forme_ecran: Forme::default(),
            presets: Vec::new(),
            boitier: ReglagesBoitier::default(),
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
    /// Numéro de chaque LED, pour les peindre une par une. Vide si on ne peut pas.
    pub ids: Vec<u32>,
    pub touches_g: Vec<u8>,
    pub sons: Vec<VueSon>,
    /// Géré par iCUE, et CinnaSync peut changer ses lumières.
    pub reglable: bool,
    /// `etat` dit ce qui ne va pas.
    pub probleme: bool,
    /// Piloté sans iCUE.
    pub natif: bool,
}

#[derive(Debug, Serialize)]
pub struct VueSource {
    pub id: String,
    pub nom: String,
}

/// L'essentiel, pour les touches du Stream Deck.
#[derive(Debug, Serialize)]
pub struct Resume {
    pub ambiance: String,
    pub ambiances: Vec<Ambiance>,
    pub couleur: Rgb,
    pub luminosite: u8,
    pub allumees: bool,
    pub palier_dpi: usize,
    pub paliers: Vec<Palier>,
    /// CinnaSync pilote la souris : la vitesse affichée est la vraie.
    pub souris: bool,
    pub batterie: Option<u8>,
    /// Pourquoi la souris ne répond pas, en un mot ou deux. Vide si tout va bien.
    #[serde(skip)]
    pub souris_mot: &'static str,
    #[serde(skip)]
    pub discord: discord::Vue,
    #[serde(skip)]
    pub musique: Option<std::sync::Arc<Morceau>>,
}

impl Reglages {
    /// Tout ce que font les boutons et les touches.
    fn actions(&self) -> impl Iterator<Item = &crate::reglages_souris::Action> {
        self.souris.boutons.iter().chain(self.appareils.values().flat_map(|a| a.touches_g.values())).chain(self.stream_deck.toutes()).chain(self.deck_ecran.toutes())
    }

    /// Les touches du Stream Deck à l'écran : les siennes, ou celles du bureau.
    fn touches_ecran(&self) -> &ReglagesDeck {
        if self.forme_ecran.comme_bureau { &self.stream_deck } else { &self.deck_ecran }
    }
}

/// Tout ce que la page montre.
#[derive(Debug, Serialize)]
pub struct Etat {
    pub demo: bool,
    pub reglages: Reglages,
    pub peut_annuler: bool,
    pub ambiances: Vec<Ambiance>,
    pub sources: Vec<VueSource>,
    pub noms_boutons: &'static [&'static str],
    /// Les icônes à poser sur une touche : nom et tracé.
    pub symboles: &'static [(&'static str, &'static str)],
    pub appareils: Vec<VueAppareil>,
    pub stream_deck: VueDeck,
    pub deck_ecran: VueDeck,
    pub deck_ecran_visible: bool,
    pub catalogue: boitier::Catalogue,
    /// Un hub iCUE LINK est branché : vu par Windows, jamais ouvert.
    pub hub_link: bool,
    /// Branchés, mais pas encore gérés.
    pub inconnus: Vec<String>,
    /// Les sites qui n'ont pas donné leur icône.
    pub sites_sans_icone: Vec<String>,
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
    deck: Deck,
    virtuel: Virtuel,
}

impl Coeur {
    pub fn nouveau(demo: bool, reglages: Reglages, appareils: Vec<Box<dyn Appareil>>, mut source: Box<dyn Source>, deck: Deck, virtuel: Virtuel) -> Coeur {
        let reglages = assainir(reglages);
        let mut appareils = appareils;
        for a in &mut appareils {
            let _ = a.regler_souris(&reglages.souris, reglages.palier_dpi);
        }
        source.sans_icue(reglages.sans_icue);
        source.definir_reglages(&reglages.appareils);
        Coeur {
            demo,
            reglages,
            avant: Vec::new(),
            dernier_glissement: None,
            palier_montre: None,
            appareils,
            source,
            animation: Animation::nouvelle(),
            deck,
            virtuel,
        }
    }

    pub fn demo(reglages: Reglages) -> Coeur {
        Coeur::nouveau(true, reglages, vec![crate::demo::souris()], Box::new(crate::demo::FauxIcue::nouveau()), Deck::demo(), Virtuel::nouveau(None))
    }

    /// Le vrai matériel : iCUE en lecture seule, depuis la DLL de `dossier`, et la souris.
    /// Ce que demandent ses boutons arrive dans `commandes`, à repasser à [`Coeur::executer`].
    pub fn direct(reglages: Reglages, dossier: PathBuf, commandes: Sender<Commande>, journal: PathBuf) -> Coeur {
        let reglages = assainir(reglages);
        // Avant tout : les fils des appareils démarrent juste après.
        securite::mettre_sans_echec(reglages.sans_echec);
        let source = Mixte { dossier, commandes: commandes.clone(), journaux: journal.with_file_name(""), source: None, natif: false };
        let deck = Deck::demarrer(commandes.clone());
        let virtuel = Virtuel::nouveau(Some(commandes.clone()));
        let souris = crate::pilote::PiloteSouris::demarrer(&reglages.souris, reglages.palier_dpi, commandes, journal);
        let mut c = Coeur::nouveau(false, reglages, vec![Box::new(souris)], Box::new(source), deck, virtuel);
        if c.reglages.sans_echec {
            c.sans_echec(true);
        }
        c
    }

    pub fn reglages(&self) -> &Reglages {
        &self.reglages
    }

    /// Le seul point d'entrée. En cas d'erreur, rien n'a changé.
    pub fn executer(&mut self, commande: Commande) -> Result<Etat, String> {
        let mut r = self.reglages.clone();
        // Une touche ou une page changée s'annule toute seule ; la luminosité, d'un geste entier.
        let glissement = (matches!(
            commande,
            Commande::Luminosite { .. } | Commande::LuminositeEcart { .. } | Commande::CouleurFixe { .. } | Commande::ReglerSouris { .. } | Commande::ReglerAppareil { .. } | Commande::FormerDeckEcran { .. }
        ) || matches!(&commande, Commande::EnregistrerPreset { preset } if !preset.id.is_empty())
            || matches!(&commande, Commande::ReglerStreamDeck { reglages } if reglages.memes_touches(&r.stream_deck)))
        .then(|| discriminant(&commande));
        match commande {
            Commande::Etat => return Ok(self.etat()),
            Commande::Theme { clair } => {
                self.reglages.clair = clair;
                return Ok(self.etat());
            }
            Commande::SansEchec { actif } => {
                self.sans_echec(actif);
                return Ok(self.etat());
            }
            Commande::NaviguerStreamDeck { aller } => {
                self.deck.naviguer(aller, &self.reglages.stream_deck);
                return Ok(self.etat());
            }
            Commande::NaviguerDeckEcran { aller } => {
                self.virtuel.naviguer(aller, self.reglages.touches_ecran());
                return Ok(self.etat());
            }
            Commande::BasculerDeckEcran { visible } => {
                self.virtuel.basculer(visible);
                return Ok(self.etat());
            }
            Commande::AppuyerDeckEcran { touche, enfoncee } => {
                self.virtuel.appuyer(touche, enfoncee, self.reglages.touches_ecran(), &self.reglages.forme_ecran);
                return Ok(self.etat());
            }
            Commande::PlacerDeckEcran { x, y } => {
                self.reglages.forme_ecran.place = Some((x, y));
                return Ok(self.etat());
            }
            Commande::Precision { active } => {
                self.appareils.iter_mut().for_each(|a| a.precision(active));
                return Ok(self.etat());
            }
            Commande::ReglerSon { id, son, valeur } => {
                let suivis = self.source.appareils(true)?;
                let connu = suivis.iter().find(|s| s.id == id).and_then(|s| s.sons.iter().find(|x| x.son == son));
                if !connu.is_some_and(|x| x.reglable) || !son.accepte(valeur) {
                    return Err("Ce réglage de son n'est pas possible sur cet appareil.".into());
                }
                self.source.regler_son(&id, son, valeur)?;
                return Ok(self.etat());
            }
            Commande::Annuler => {
                let Some(mut ancien) = self.avant.pop() else { return Err("Il n'y a rien à annuler.".into()) };
                self.dernier_glissement = None;
                ancien.clair = self.reglages.clair;
                // Revenir en arrière ne reprend jamais un appareil en main.
                ancien.sans_echec = self.reglages.sans_echec;
                ancien.souris.pilotee &= self.reglages.souris.pilotee;
                ancien.forme_ecran.place = self.reglages.forme_ecran.place;
                self.appliquer(ancien)?;
                return Ok(self.etat());
            }
            Commande::Ambiance { id } if id == SUIVRE_ICUE && r.sans_icue => return Err(SANS_ICUE.into()),
            Commande::SuivreIcue { actif: true } if r.sans_icue => return Err(SANS_ICUE.into()),
            Commande::Ambiance { id } => choisir(&mut r, &id)?,
            Commande::AmbianceSuivante => {
                let toutes: Vec<_> = ambiances::toutes(&r.presets).into_iter().filter(|a| !r.sans_icue || a.id != SUIVRE_ICUE).collect();
                let i = toutes.iter().position(|a| a.id == r.ambiance).map_or(0, |i| (i + 1) % toutes.len());
                choisir(&mut r, &toutes[i].id)?;
            }
            Commande::EnregistrerPreset { mut preset } => {
                let place = r.presets.iter().position(|p| p.id == preset.id);
                if preset.id.is_empty() {
                    preset.id = presets::nouvel_id(&r.presets);
                } else if place.is_none() {
                    return Err("Ce preset n'existe plus.".into());
                }
                preset.verifier()?;
                let id = preset.id.clone();
                match place {
                    Some(i) => r.presets[i] = preset,
                    None if r.presets.len() >= MAX_PRESETS => return Err(format!("Il y a déjà {MAX_PRESETS} presets : supprimes-en un d'abord.")),
                    None => r.presets.push(preset),
                }
                choisir(&mut r, &id)?;
            }
            Commande::SupprimerPreset { id } => {
                r.presets.retain(|p| p.id != id);
                let depart = Reglages::default().ambiance_perso;
                if r.ambiance_perso == id {
                    r.ambiance_perso = depart.clone();
                }
                if r.ambiance == id {
                    choisir(&mut r, &depart)?;
                }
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
                if !self.source.appareils(true)?.iter().any(|s| s.id == id) {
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
            Commande::SansIcue { actif } => {
                r.sans_icue = actif;
                if actif && r.ambiance == SUIVRE_ICUE {
                    let perso = r.ambiance_perso.clone();
                    choisir(&mut r, &perso)?;
                }
            }
            Commande::PiloterSouris { actif: true } if r.sans_echec => return Err(securite::SANS_ECHEC.into()),
            Commande::PiloterSouris { actif } => r.souris.pilotee = actif,
            Commande::PiloterStreamDeck { actif } => r.stream_deck.pilote = actif,
            Commande::ReglerStreamDeck { reglages } => {
                reglages.verifier()?;
                r.stream_deck = ReglagesDeck { pilote: r.stream_deck.pilote, ..reglages.rangees() };
            }
            Commande::ReglerDeckEcran { reglages } => {
                reglages.verifier()?;
                if r.forme_ecran.comme_bureau {
                    r.stream_deck = ReglagesDeck { pilote: r.stream_deck.pilote, ..reglages.rangees() };
                } else {
                    r.deck_ecran = ReglagesDeck { pilote: true, ..reglages.rangees() };
                }
            }
            Commande::FormerDeckEcran { forme } => {
                forme.verifier()?;
                r.forme_ecran = Forme { place: r.forme_ecran.place, ..forme };
            }
            Commande::ReglerBoitier { boitier } => {
                boitier.verifier()?;
                r.boitier = boitier;
            }
            Commande::ReglerSouris { souris } => {
                souris.verifier()?;
                r.souris = ReglagesSouris { pilotee: r.souris.pilotee, ..*souris };
                r.palier_dpi = r.palier_dpi.min(r.souris.paliers.len() - 1);
            }
            Commande::ReglerAppareil { id, reglages } => {
                reglages.verifier()?;
                let suivis = self.source.appareils(true)?;
                let s = suivis.iter().find(|s| s.id == id).ok_or("Cet appareil n'est plus connecté.")?;
                if s.genre.laisse_a_icue() {
                    return Err("Les ventilos et la pompe restent à iCUE pour l'instant.".into());
                }
                if *reglages == ReglagesAppareil::default() {
                    r.appareils.remove(&s.nom);
                } else {
                    r.appareils.insert(s.nom.clone(), *reglages);
                }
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
        if nouveaux.sans_icue != self.reglages.sans_icue {
            self.source.sans_icue(nouveaux.sans_icue);
            self.source.definir_reglages(&nouveaux.appareils);
        }
        if nouveaux.appareils != self.reglages.appareils {
            self.source.definir_reglages(&nouveaux.appareils);
        }
        if nouveaux.ambiance != self.reglages.ambiance {
            self.animation = Animation::nouvelle();
        }
        self.reglages = nouveaux;
        // La démo n'y touche pas : les essais partagent ces bascules.
        if !self.demo {
            crate::bascules::garder(|a| self.reglages.actions().any(|b| b == a));
        }
        Ok(())
    }

    /// À appeler en boucle, fenêtre ouverte ou non : garde les appareils en couleurs. Rend le
    /// temps à attendre avant la prochaine fois, plus long s'il n'y a rien à faire.
    pub fn battre(&mut self) -> Duration {
        let souris = self.appareils.iter().any(|a| pilote(&**a));
        // Les couleurs d'iCUE ne sont lues en arrière-plan que si la souris les suit.
        let mut suivis = self.source.appareils(souris && self.reglages.ambiance == SUIVRE_ICUE).unwrap_or_default();
        let peint = self.peindre(&mut suivis);
        if !self.demo {
            let r = &self.reglages;
            musique::vouloir((r.stream_deck.pilote && r.stream_deck.montre_la_musique()) || (self.virtuel.visible() && r.touches_ecran().montre_la_musique()));
        }
        // Une pochette qui change se voit aussi sur le panneau ouvert.
        if self.virtuel.visible() {
            let resume = self.resumer();
            self.montrer_ecran(&resume);
        }
        // La batterie ou la souris ont pu changer depuis la dernière commande.
        self.deck.montrer(&self.reglages.stream_deck, &self.resumer());
        let lueurs = self.eclairer_capteurs();
        for i in (0..self.appareils.len()).filter(|i| pilote(&*self.appareils[*i])).collect::<Vec<_>>() {
            let leds = self.image(i, &suivis);
            let _ = self.appareils[i].afficher(&leds);
        }
        Duration::from_millis(if souris || peint || lueurs { 50 } else { 500 })
    }

    /// Donne leurs couleurs aux appareils d'iCUE, et les reporte dans `suivis`. Rend `true` si
    /// au moins une LED est à CinnaSync.
    fn peindre(&mut self, suivis: &mut [Suivi]) -> bool {
        let mut peint = false;
        for (k, s) in suivis.iter_mut().enumerate().filter(|(_, s)| !s.genre.laisse_a_icue()) {
            let voulu = self.voulu(self.appareils.len() + k, s);
            for (led, c) in s.leds.iter_mut().zip(&voulu) {
                *led = c.unwrap_or(*led);
            }
            peint |= voulu.iter().any(|c| c.is_some());
            self.source.peindre(&s.id, voulu);
        }
        peint
    }

    /// Une couleur par LED, ou `None` là où iCUE garde la sienne.
    fn voulu(&mut self, rang: usize, s: &Suivi) -> Vec<Option<Rgb>> {
        let (n, r) = (s.leds.len(), &self.reglages);
        if !r.allumees {
            return vec![Some(Rgb::NOIR); n];
        }
        let propre = r.appareils.get(&s.nom);
        let mut v = match propre.map_or(Lumiere::Ambiance, |p| p.lumiere) {
            Lumiere::Icue if !r.sans_icue => vec![None; n],
            Lumiere::Couleur { couleur } => vec![Some(couleur); n],
            Lumiere::Eteinte => vec![Some(Rgb::NOIR); n],
            Lumiere::Ambiance if r.ambiance == SUIVRE_ICUE => vec![None; n],
            Lumiere::Ambiance | Lumiere::Icue => {
                let ambiance = ambiances::trouver(&r.ambiance, &r.presets).unwrap_or_else(|| ambiances::toutes(&[]).remove(0));
                self.animation.image(&ambiance, r.couleur, rang, n, &s.positions).unwrap_or_default().into_iter().map(Some).collect()
            }
        };
        if let Some(p) = propre.filter(|p| !p.leds.is_empty()) {
            for (c, id) in v.iter_mut().zip(&s.ids) {
                *c = p.leds.get(id).copied().or(*c);
            }
        }
        v.iter_mut().flatten().for_each(|c| *c = c.attenuer(r.luminosite));
        v
    }

    /// Le PC s'endort ou se réveille.
    /// Tout s'arrête comme pour la veille du PC, puis plus rien ne s'ouvre en écriture.
    fn sans_echec(&mut self, actif: bool) {
        self.reglages.sans_echec = actif;
        if actif {
            // La souris attendra un nouveau clic, même après la sortie de ce mode.
            self.reglages.souris.pilotee = false;
            self.virtuel.basculer(Some(false));
            self.endormir(true);
            crate::touches::tout_relacher(false);
        }
        if !self.demo {
            securite::mettre_sans_echec(actif);
        }
        if !actif {
            self.endormir(false);
        }
        let (souris, palier) = (self.reglages.souris.clone(), self.reglages.palier_dpi);
        for a in &mut self.appareils {
            let _ = a.regler_souris(&souris, palier);
        }
    }

    pub fn veille_du_pc(&mut self, dort: bool) {
        // En mode sans échec, le réveil du PC ne reprend rien en main.
        if dort || !self.reglages.sans_echec {
            self.endormir(dort);
        }
    }

    fn endormir(&mut self, dort: bool) {
        if !self.demo {
            crate::bascules::tout_arreter();
        }
        self.appareils.iter_mut().for_each(|a| a.veille_du_pc(dort));
        self.source.veille_du_pc(dort);
        self.deck.veille_du_pc(dort);
    }

    /// La lumière des capteurs du Neo. Rend `true` si elle suit une ambiance qui bouge.
    fn eclairer_capteurs(&mut self) -> bool {
        let n = self.deck.capteurs();
        if n == 0 {
            return false;
        }
        let r = &self.reglages;
        let zones = r.stream_deck.capteurs;
        let suit = zones.contains(&Zone::Ambiance);
        // Un rang à eux, loin de ceux des appareils : ils gardent leur place dans l'animation.
        let vives = suit.then(|| ambiances::trouver(&r.ambiance, &r.presets)).flatten().and_then(|a| self.animation.image(&a, r.couleur, 60, n, &[]));
        let couleurs = zones.iter().take(n).enumerate().map(|(i, z)| match z {
            Zone::Ambiance => vives.as_ref().map_or(r.couleur, |v| v[i]),
            Zone::Couleur { couleur } => *couleur,
            Zone::Eteinte => Rgb::NOIR,
        });
        self.deck.eclairer(couleurs.map(|c| c.attenuer(if r.allumees { r.luminosite } else { 0 })).collect());
        suit && r.allumees
    }

    /// Les couleurs d'un appareil à cet instant.
    fn image(&mut self, i: usize, suivis: &[Suivi]) -> Vec<Rgb> {
        let (a, r) = (&self.appareils[i], &self.reglages);
        let positions = a.positions();
        let ambiance = ambiances::trouver(&r.ambiance, &r.presets).unwrap_or_else(|| ambiances::toutes(&[]).remove(0));
        let suivie = || suivis.iter().find(|s| s.id == r.source).or(suivis.first()).map(|s| s.leds.as_slice()).unwrap_or_default();
        let mut leds = self.animation.image(&ambiance, r.couleur, i, a.nb_led(), positions).unwrap_or_else(|| {
            let n = if positions.is_empty() { a.nb_led() } else { TRANCHES };
            etaler(&repartir(suivie(), n), positions)
        });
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
    /// L'essentiel, sans rien lire sur les appareils : peut se demander souvent.
    pub fn resumer(&self) -> Resume {
        let r = &self.reglages;
        let souris = self.appareils.iter().find(|a| a.genre() == Genre::Souris);
        Resume {
            ambiance: r.ambiance.clone(),
            ambiances: ambiances::toutes(&r.presets),
            couleur: r.couleur,
            luminosite: r.luminosite,
            allumees: r.allumees,
            palier_dpi: r.palier_dpi,
            paliers: r.souris.paliers.clone(),
            souris: souris.is_some_and(|a| a.pilotage() == Some(Pilotage::Ok)),
            batterie: souris.and_then(|a| a.batterie()),
            souris_mot: match souris.and_then(|a| a.pilotage()) {
                Some(Pilotage::Ok) => "",
                Some(Pilotage::Non) => "À connecter",
                Some(Pilotage::Attente) => "Endormie",
                Some(Pilotage::Erreur) | None => "Introuvable",
            },
            discord: if self.demo { discord::exemple() } else { discord::vue() },
            musique: if self.demo { Some(musique::exemple()) } else { musique::en_cours() },
        }
    }

    /// Ce que la fenêtre du Stream Deck à l'écran doit montrer ; `None` : rien. À jour après chaque
    /// commande.
    pub fn panneau(&self) -> Option<Panneau> {
        self.virtuel.panneau(&self.reglages.forme_ecran)
    }

    fn montrer_ecran(&mut self, resume: &Resume) {
        let (r, bureau) = (&self.reglages, self.deck.vue());
        self.virtuel.accompagner(r.forme_ecran.comme_bureau.then_some(bureau.lieu));
        self.virtuel.montrer(r.touches_ecran(), &r.forme_ecran.suivre(bureau.colonnes, bureau.lignes), resume);
    }

    fn etat(&mut self) -> Etat {
        let resume = self.resumer();
        self.deck.montrer(&self.reglages.stream_deck, &resume);
        self.eclairer_capteurs();
        self.montrer_ecran(&resume);
        let mut message = None;
        let mut suivis = self.source.appareils(true).unwrap_or_else(|e| {
            message = Some(e);
            Vec::new()
        });
        // Premier lancement, ou appareil débranché : on suit le premier de la liste.
        if let Some(premier) = suivis.first().filter(|_| !suivis.iter().any(|s| s.id == self.reglages.source)) {
            self.reglages.source = premier.id.clone();
        }
        self.peindre(&mut suivis);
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
                ids: Vec::new(),
                touches_g: Vec::new(),
                sons: Vec::new(),
                reglable: false,
                probleme: false,
                natif: false,
            });
        }
        let sources = suivis.iter().map(|s| VueSource { id: s.id.clone(), nom: s.nom.clone() }).collect();
        appareils.extend(suivis.into_iter().map(|s| vue_directe(s, &self.reglages)));
        Etat {
            demo: self.demo,
            peut_annuler: !self.avant.is_empty(),
            ambiances: ambiances::toutes(&self.reglages.presets),
            sources,
            noms_boutons: &NOMS_BOUTONS,
            symboles: crate::symboles::SYMBOLES,
            appareils,
            stream_deck: self.deck.vue(),
            deck_ecran: self.virtuel.vue(),
            deck_ecran_visible: self.virtuel.visible(),
            catalogue: boitier::CATALOGUE,
            hub_link: self.demo || boitier::hub_branche(),
            inconnus: self.source.inconnus(),
            sites_sans_icone: crate::sites::sans_icone(),
            message,
            reglages: self.reglages.clone(),
        }
    }
}

/// Les vrais appareils : à travers iCUE, ou sans lui. Jamais les deux à la fois.
struct Mixte {
    dossier: PathBuf,
    commandes: Sender<Commande>,
    journaux: PathBuf,
    source: Option<Box<dyn Source>>,
    natif: bool,
}

impl Mixte {
    fn source(&mut self) -> &mut Box<dyn Source> {
        self.source.get_or_insert_with(|| {
            if self.natif {
                Box::new(crate::natif::Natif::demarrer(self.commandes.clone(), &self.journaux.join("sans-icue.log")))
            } else {
                Box::new(crate::direct::Direct::demarrer(self.dossier.clone(), self.commandes.clone(), self.journaux.join("icue.log")))
            }
        })
    }
}

impl Source for Mixte {
    fn appareils(&mut self, regarder: bool) -> Result<Vec<Suivi>, String> {
        self.source().appareils(regarder)
    }
    fn peindre(&mut self, id: &str, leds: Vec<Option<Rgb>>) {
        self.source().peindre(id, leds);
    }
    fn regler_son(&mut self, id: &str, son: Son, valeur: i32) -> Result<(), String> {
        self.source().regler_son(id, son, valeur)
    }
    fn definir_reglages(&mut self, reglages: &BTreeMap<String, ReglagesAppareil>) {
        self.source().definir_reglages(reglages);
    }
    fn inconnus(&self) -> Vec<String> {
        self.source.as_ref().map_or_else(Vec::new, |s| s.inconnus())
    }
    fn sans_icue(&mut self, actif: bool) {
        if actif != self.natif {
            // L'ancien rend la main avant que le nouveau ne commence.
            self.source = None;
            self.natif = actif;
        }
    }
    fn veille_du_pc(&mut self, dort: bool) {
        self.source().veille_du_pc(dort);
    }
}

fn pilote(a: &dyn Appareil) -> bool {
    a.pilotage() == Some(Pilotage::Ok)
}

fn vue_directe(s: Suivi, r: &Reglages) -> VueAppareil {
    let reglable = !s.genre.laisse_a_icue();
    let lumiere = r.appareils.get(&s.nom).map_or(Lumiere::Ambiance, |p| p.lumiere);
    let a_icue = !s.natif && (lumiere == Lumiere::Icue || (lumiere == Lumiere::Ambiance && r.ambiance == SUIVRE_ICUE));
    let probleme = s.probleme.is_some();
    let etat = match s.probleme {
        Some(p) => p,
        None if !reglable || (a_icue && r.allumees) => "Couleurs d'iCUE".into(),
        None => "Couleurs de CinnaSync".into(),
    };
    VueAppareil {
        couleur: moyenne(&s.leds),
        id: s.id,
        nom: s.nom,
        genre: s.genre,
        etat,
        pilotage: None,
        boutons: 0,
        batterie: s.batterie,
        leds: s.leds,
        positions: s.positions,
        ids: s.ids,
        touches_g: s.touches_g,
        sons: s.sons,
        reglable,
        probleme,
        natif: s.natif,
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
    let a = ambiances::trouver(id, &r.presets).ok_or_else(|| format!("L'ambiance « {id} » n'existe pas."))?;
    r.ambiance = a.id.clone();
    if a.id != SUIVRE_ICUE {
        r.ambiance_perso = a.id;
    }
    Ok(())
}

/// Un fichier de réglages abîmé ou d'une autre version ne doit jamais bloquer l'appli.
fn assainir(mut r: Reglages) -> Reglages {
    let defaut = Reglages::default();
    let mut vus = std::collections::BTreeSet::new();
    r.presets.retain(|p| p.verifier().is_ok() && vus.insert(p.id.clone()));
    r.presets.truncate(MAX_PRESETS);
    if ambiances::trouver(&r.ambiance, &r.presets).is_none() {
        r.ambiance = defaut.ambiance;
    }
    if ambiances::trouver(&r.ambiance_perso, &r.presets).is_none() || r.ambiance_perso == SUIVRE_ICUE {
        r.ambiance_perso = defaut.ambiance_perso;
    }
    r.luminosite = r.luminosite.min(100);
    // Le mode sans échec passe avant la reprise de la souris au lancement.
    r.souris.pilotee &= !r.sans_echec;
    if r.souris.verifier().is_err() {
        r.souris = ReglagesSouris { pilotee: r.souris.pilotee, ..defaut.souris };
    }
    r.appareils.retain(|_, a| a.verifier().is_ok());
    if r.stream_deck.verifier().is_err() {
        r.stream_deck = ReglagesDeck { pilote: r.stream_deck.pilote, ..Default::default() };
    }
    r.deck_ecran.pilote = true;
    if r.deck_ecran.verifier().is_err() {
        r.deck_ecran = defaut.deck_ecran;
    }
    if r.forme_ecran.verifier().is_err() {
        r.forme_ecran = defaut.forme_ecran;
    }
    if r.boitier.verifier().is_err() {
        r.boitier = defaut.boitier;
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

    #[test]
    fn le_boitier_se_garde_et_s_annule() {
        let mut c = coeur();
        let pose = r#"{"commande":"regler-boitier","boitier":{"modele":"4000d","faces":{"avant":{"taille":120,"ventilos":[{"modele":"rx-rgb","nom":"Bas"}]}}}}"#;
        let e = json(&mut c, pose).unwrap();
        assert_eq!(e.reglages.boitier.modele, "4000d");
        let relu: Reglages = serde_json::from_str(&serde_json::to_string(&e.reglages).unwrap()).unwrap();
        assert_eq!(relu, e.reglages);
        assert!(json(&mut c, r#"{"commande":"regler-boitier","boitier":{"modele":"inconnu"}}"#).is_err());
        assert_eq!(json(&mut c, r#"{"commande":"annuler"}"#).unwrap().reglages.boitier, ReglagesBoitier::default());
        // Un boîtier illisible ne fait pas perdre le reste.
        let r = Reglages { luminosite: 40, boitier: ReglagesBoitier { modele: "inconnu".into(), ..Default::default() }, ..Default::default() };
        assert_eq!(Coeur::demo(r).reglages(), &Reglages { luminosite: 40, ..Default::default() });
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
            r#"{"commande":"piloter-stream-deck","actif":true}"#,
            r##"{"commande":"enregistrer-preset","preset":{"nom":"Nuit","mouvement":"defile","couleurs":["#ff0000","#0000ff"],"vitesse":5}}"##,
            r#"{"commande":"supprimer-preset","id":"preset-1"}"#,
            r#"{"commande":"basculer-deck-ecran","visible":null}"#,
            r#"{"commande":"appuyer-deck-ecran","touche":3,"enfoncee":true}"#,
            r#"{"commande":"former-deck-ecran","forme":{"grille":"5x3","taille":72,"fixe":true,"se_ferme":false}}"#,
            r#"{"commande":"naviguer-stream-deck","aller":{"vers":"page","numero":2}}"#,
            r#"{"commande":"regler-stream-deck","reglages":{"pages":[{"nom":"Jeux","touches":{"3":{"action":{"type":"deck","aller":{"vers":"dossier","id":7}}}}}],"dossiers":[{"id":7,"nom":"","touches":{}}],"epinglees":{"0":{"action":{"type":"lumieres"}}}}}"#,
            r#"{"commande":"regler-stream-deck","reglages":{"luminosite":40,"touches":{"3":{"action":{"type":"ambiance","id":"violet"},"titre":"Nuit"}}}}"#,
            r#"{"commande":"lumieres"}"#,
            r#"{"commande":"luminosite","valeur":60}"#,
            r#"{"commande":"luminosite-ecart","ecart":-10}"#,
            r#"{"commande":"palier-dpi","palier":3}"#,
            r#"{"commande":"palier-dpi-suivant"}"#,
            r#"{"commande":"palier-dpi-ecart","ecart":1}"#,
            r#"{"commande":"ambiance-suivante"}"#,
            r#"{"commande":"regler-souris","souris":{"hauteur":2}}"#,
            r#"{"commande":"piloter-souris","actif":true}"#,
            r#"{"commande":"precision","active":true}"#,
            r##"{"commande":"regler-appareil","id":"clavier","reglages":{"lumiere":{"mode":"couleur","couleur":"#ff0000"},"leds":{"3":"#00ff00"},"touches_g":{"1":{"type":"lumieres"}}}}"##,
            r#"{"commande":"regler-son","id":"casque","son":"egaliseur","valeur":3}"#,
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
            r#"{"commande":"regler-appareil","id":"pompe","reglages":{"lumiere":{"mode":"eteinte"}}}"#,
            r#"{"commande":"regler-appareil","id":"clavier","reglages":{"touches_g":{"21":{"type":"rien"}}}}"#,
            r#"{"commande":"regler-son","id":"casque","son":"egaliseur","valeur":6}"#,
            r#"{"commande":"regler-son","id":"clavier","son":"micro","valeur":1}"#,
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
        fn appareils(&mut self, _regarder: bool) -> Result<Vec<Suivi>, String> {
            self.0.clone()
        }
        fn peindre(&mut self, _id: &str, _leds: Vec<Option<Rgb>>) {}
        fn regler_son(&mut self, _id: &str, _son: Son, _valeur: i32) -> Result<(), String> {
            Ok(())
        }
        fn definir_reglages(&mut self, _reglages: &BTreeMap<String, ReglagesAppareil>) {}
    }

    fn suivi(id: &str, c: Rgb) -> Suivi {
        Suivi { id: id.into(), nom: id.to_uppercase(), genre: Genre::Clavier, positions: vec![[0.0, 0.0], [1.0, 1.0]], leds: vec![c; 2], ids: vec![7, 9], batterie: None, sons: vec![], touches_g: vec![], probleme: None, natif: false }
    }

    #[test]
    fn en_suivant_icue_ses_appareils_gardent_leurs_couleurs() {
        let _seul = crate::bascules::seul();
        let source = SourceEssai(Ok(vec![suivi("clavier", Rgb(255, 0, 0)), suivi("ram", Rgb(0, 0, 255))]));
        let mut c = Coeur::nouveau(false, Reglages::default(), vec![Box::new(SourisEssai)], Box::new(source), Deck::demo(), Virtuel::nouveau(None));
        let e = c.executer(Commande::Etat).unwrap();
        assert_eq!(e.appareils.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["souris", "clavier", "ram"]);
        assert_eq!((e.reglages.source.as_str(), e.appareils[0].couleur), ("clavier", Rgb(255, 0, 0)));
        c.executer(Commande::SourceIcue { id: "ram".into() }).unwrap();
        assert_eq!(c.executer(Commande::Etat).unwrap().appareils[0].couleur, Rgb(0, 0, 255));
        let e = c.executer(Commande::Lumieres { allumees: Some(false) }).unwrap();
        assert_eq!((e.appareils[0].couleur, e.appareils[1].couleur), (Rgb::NOIR, Rgb::NOIR));
    }

    #[test]
    fn icue_ferme_garde_la_source_et_dit_quoi_faire() {
        let _seul = crate::bascules::seul();
        let r = Reglages { source: "ram".into(), ..Reglages::default() };
        let mut c = Coeur::nouveau(false, r, vec![Box::new(SourisEssai)], Box::new(SourceEssai(Err("ouvre iCUE".into()))), Deck::demo(), Virtuel::nouveau(None));
        let e = c.executer(Commande::Etat).unwrap();
        assert_eq!((e.message.as_deref(), e.reglages.source.as_str(), e.appareils.len()), (Some("ouvre iCUE"), "ram", 1));
    }

    #[test]
    fn eteindre_garde_l_ambiance() {
        let mut c = coeur();
        c.executer(Commande::Ambiance { id: "violet".into() }).unwrap();
        let e = c.executer(Commande::Lumieres { allumees: None }).unwrap();
        // La pompe et les ventilos restent à iCUE, même éteints.
        assert!(e.appareils.iter().all(|a| (a.couleur == Rgb::NOIR) != a.genre.laisse_a_icue()));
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
    fn le_clavier_suit_l_ambiance_et_garde_ses_touches_peintes() {
        let mut c = coeur();
        let clavier = |e: &Etat| e.appareils.iter().find(|a| a.id == "clavier").unwrap().leds.clone();
        assert!(c.battre() > Duration::from_millis(100), "rien à peindre en suivant iCUE");
        let e = c.executer(Commande::Ambiance { id: "violet".into() }).unwrap();
        let violet = Rgb(0x7c, 0x3a, 0xed);
        assert!(clavier(&e).iter().all(|l| *l == violet));
        assert_ne!(e.appareils.iter().find(|a| a.id == "pompe").unwrap().couleur, violet);
        assert_eq!(c.battre(), Duration::from_millis(50));
        let mut reglages = Box::new(ReglagesAppareil { leds: [(1, Rgb(255, 0, 0))].into(), ..Default::default() });
        let e = c.executer(Commande::ReglerAppareil { id: "clavier".into(), reglages: reglages.clone() }).unwrap();
        assert_eq!(clavier(&e)[..2], [Rgb(255, 0, 0), violet]);
        // « Toujours iCUE » : seule la touche peinte reste à nous, et la luminosité ne la quitte pas.
        reglages.lumiere = Lumiere::Icue;
        c.executer(Commande::Luminosite { valeur: 50 }).unwrap();
        let e = c.executer(Commande::ReglerAppareil { id: "clavier".into(), reglages }).unwrap();
        assert_eq!(clavier(&e)[0], Rgb(128, 0, 0));
        assert_ne!(clavier(&e)[1], violet.attenuer(50));
        // Revenir au départ n'encombre pas les réglages.
        let e = c.executer(Commande::ReglerAppareil { id: "clavier".into(), reglages: Box::default() }).unwrap();
        assert!(e.reglages.appareils.is_empty());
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

    #[test]
    fn mode_sans_echec_rend_la_souris_et_refuse_de_la_reprendre() {
        let mut c = Coeur::demo(Reglages::default());
        c.executer(Commande::PiloterSouris { actif: true }).unwrap();
        let r = c.executer(Commande::SansEchec { actif: true }).unwrap().reglages;
        assert!(r.sans_echec && !r.souris.pilotee);
        assert!(c.executer(Commande::PiloterSouris { actif: true }).is_err());
        // « Annuler » ne reprend ni la souris, ni ne sort de ce mode.
        let _ = c.executer(Commande::Annuler);
        assert!(c.reglages().sans_echec && !c.reglages().souris.pilotee);
        // En sortir ne la reprend pas non plus.
        let r = c.executer(Commande::SansEchec { actif: false }).unwrap().reglages;
        assert!(!r.sans_echec && !r.souris.pilotee);
        let mut r = c.executer(Commande::PiloterSouris { actif: true }).unwrap().reglages;
        // Au lancement suivant : reprise, sauf dans ce mode.
        assert!(assainir(r.clone()).souris.pilotee);
        r.sans_echec = true;
        assert!(!assainir(r).souris.pilotee);
    }

    #[test]
    fn sans_icue_on_ne_peut_plus_le_suivre() {
        let mut c = Coeur::demo(Reglages::default());
        let e = c.executer(Commande::SansIcue { actif: true }).unwrap();
        assert_ne!(e.reglages.ambiance, SUIVRE_ICUE);
        assert!(e.appareils.iter().filter(|a| a.id != "souris").all(|a| a.natif && a.reglable));
        assert!(c.executer(Commande::SuivreIcue { actif: true }).is_err());
        for _ in 0..ambiances::toutes(&[]).len() {
            assert_ne!(c.executer(Commande::AmbianceSuivante).unwrap().reglages.ambiance, SUIVRE_ICUE);
        }
        let e = c.executer(Commande::SansIcue { actif: false }).unwrap();
        assert!(e.appareils.iter().all(|a| !a.natif));
    }

    #[test]
    fn un_preset_se_cree_se_change_et_se_supprime() {
        let mut c = Coeur::demo(Reglages::default());
        let preset = |id: &str, nom: &str| Commande::EnregistrerPreset { preset: Preset { id: id.into(), nom: nom.into(), mouvement: presets::Mouvement::Fixe, couleurs: vec![Rgb(255, 0, 0)], vitesse: 5 } };
        let e = c.executer(preset("", "Rouge")).unwrap();
        assert_eq!((e.reglages.ambiance.as_str(), e.ambiances.last().unwrap().nom.as_str()), ("preset-1", "Rouge"));
        assert_eq!(c.executer(preset("preset-1", "Sang")).unwrap().reglages.presets.len(), 1);
        assert!(c.executer(preset("preset-9", "x")).is_err() && c.executer(preset("", "")).is_err());
        let garde: Reglages = serde_json::from_str(&serde_json::to_string(c.reglages()).unwrap()).unwrap();
        assert_eq!(Coeur::demo(garde).reglages().ambiance, "preset-1");
        let e = c.executer(Commande::SupprimerPreset { id: "preset-1".into() }).unwrap();
        assert_eq!((e.reglages.ambiance.as_str(), e.reglages.ambiance_perso.as_str(), e.reglages.presets.len()), ("violet", "violet", 0));
        assert_eq!(c.executer(Commande::Annuler).unwrap().reglages.ambiance, "preset-1");
    }
}
