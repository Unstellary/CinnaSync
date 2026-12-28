//! Le fil qui parle au Stream Deck.
//!
//! Rien n'est ouvert ni envoyé tant que l'utilisateur n'a pas choisi de le confier à CinnaSync, ni
//! tant que l'appli d'Elgato tourne. Un seul fil lit et écrit : entre deux lectures, il renvoie
//! les touches dont le dessin a changé.

use crate::actions::{Boutons, Sortie, Windows};
use crate::commandes::{Commande, Resume};
use crate::reglages_souris::{Aller, Clic, Media};
use crate::couleur::Rgb;
use crate::dessin::{self, Horloge, Peintre};
use crate::hid::{self, Interface};
use crate::lien::{Hid, Panne};
use crate::natif::programme_ouvert;
use crate::streamdeck::{self, Lieu, Modele, ReglagesDeck, MAX_TOUCHES, MODELES};
use serde::Serialize;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NOUVEL_ESSAI: Duration = Duration::from_secs(3);
/// Temps d'écoute entre deux regards sur les dessins, en ms.
const ECOUTE: u32 = 40;
const APPLI_ELGATO: &str = "StreamDeck.exe";

/// Remplaçable par un faux dans les tests.
pub trait Tuyau: Send {
    fn lire(&mut self, delai: u32) -> Result<Vec<u8>, Panne>;
    fn image(&mut self, morceau: &[u8]) -> Result<(), Panne>;
    fn regler(&mut self, rapport: &[u8]) -> Result<(), Panne>;
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Situation {
    /// Rien de branché, ou un modèle inconnu.
    Absent,
    /// Branché, mais l'utilisateur ne l'a pas confié à CinnaSync.
    Pret,
    Connecte,
    /// `message` dit quoi faire.
    Probleme,
}

/// Ce que la page montre.
#[derive(Debug, Clone, Serialize)]
pub struct VueDeck {
    pub situation: Situation,
    pub message: String,
    pub nom: &'static str,
    pub colonnes: u8,
    pub lignes: u8,
    /// Le dessin de chaque touche, en SVG.
    pub dessins: Vec<String>,
    /// Un bit par touche appuyée.
    pub appuis: u64,
    pub lieu: Lieu,
    /// Le dessin du petit écran, en SVG. Vide si ce modèle n'en a pas.
    pub ecran: String,
    /// La lumière des capteurs du Neo, à cet instant.
    pub capteurs: Vec<Rgb>,
}

struct Partage {
    situation: Situation,
    message: String,
    modele: Option<&'static Modele>,
    dessins: Vec<String>,
    appuis: u64,
    reglages: ReglagesDeck,
    lieu: Lieu,
    ecran: String,
    capteurs: Vec<Rgb>,
}

enum Ordre {
    /// Rend la main ; `true` = jusqu'au réveil du PC, `false` = pour de bon.
    Rendre(bool, Sender<()>),
    Reveil,
}

pub struct Deck {
    partage: Arc<Mutex<Partage>>,
    /// Absent en démo.
    ordres: Option<Sender<Ordre>>,
}

/// Le Stream Deck en main, pour lui rendre son logo même après un plantage.
static URGENCE: Mutex<Option<Interface>> = Mutex::new(None);

pub fn rendre_en_urgence() {
    let i = URGENCE.try_lock().ok().and_then(|mut u| u.take());
    if let Some(mut h) = i.and_then(|i| Hid::ouvrir(&i, true).ok()) {
        let _ = h.regler(&streamdeck::logo());
    }
}

fn partage(situation: Situation, modele: Option<&'static Modele>) -> Arc<Mutex<Partage>> {
    Arc::new(Mutex::new(Partage { situation, message: String::new(), modele, dessins: Vec::new(), appuis: 0, reglages: ReglagesDeck::default(), lieu: Lieu::default(), ecran: String::new(), capteurs: Vec::new() }))
}

impl Deck {
    /// Un faux Neo, le modèle de Luc, qui se règle comme un vrai.
    pub fn demo() -> Deck {
        Deck { partage: partage(Situation::Pret, Some(&MODELES[2])), ordres: None }
    }

    /// Celui qui n'existe qu'à l'écran (voir `virtuel`) : pas de fil, pas d'appareil.
    pub(crate) fn a_l_ecran() -> Deck {
        Deck { partage: partage(Situation::Connecte, None), ordres: None }
    }

    pub(crate) fn changer_modele(&self, m: &'static Modele) {
        self.partage.lock().unwrap().modele = Some(m);
    }

    pub(crate) fn aller_a(&self, lieu: Lieu) {
        self.partage.lock().unwrap().lieu = lieu;
    }

    pub(crate) fn appuyer(&self, masque: u64) {
        self.partage.lock().unwrap().appuis = masque;
    }

    pub(crate) fn actions(&self) -> Vec<crate::reglages_souris::Action> {
        let p = self.partage.lock().unwrap();
        p.reglages.actions(&p.lieu, MAX_TOUCHES)
    }

    pub(crate) fn boutons(&self, commandes: Sender<Commande>) -> Boutons {
        boutons(commandes, &self.partage)
    }

    pub fn demarrer(commandes: Sender<Commande>) -> Deck {
        let partage = partage(Situation::Absent, None);
        let (ordres, rx) = channel();
        let fil = Fil { partage: partage.clone(), commandes, ouvert: None, peintre: None, prochain_essai: Instant::now(), pc_endormi: false };
        let _ = std::thread::Builder::new().name("deck".into()).spawn(move || fil.boucle(rx));
        Deck { partage, ordres: Some(ordres) }
    }

    /// Les réglages et l'état du moment. Ne fait que des textes : peut s'appeler souvent.
    pub fn montrer(&self, r: &ReglagesDeck, resume: &Resume) {
        let mut p = self.partage.lock().unwrap();
        if p.reglages != *r {
            p.reglages = r.clone();
            p.lieu.corriger(r);
        }
        if self.ordres.is_none() {
            p.situation = if r.pilote { Situation::Connecte } else { Situation::Pret };
        }
        let vide = streamdeck::Touche { action: crate::reglages_souris::Action::Normal, titre: String::new(), style: Default::default() };
        // Rien à dessiner tant qu'il n'est pas à nous.
        let n = p.modele.filter(|_| r.pilote).map_or(0, Modele::touches);
        p.dessins = (0..n).map(|i| dessin::touche(r.touche(&p.lieu, i as u8).unwrap_or(&vide), resume, i, r, &p.lieu)).collect();
        p.ecran = if r.pilote && p.modele.is_some_and(|m| m.ecran.is_some()) { dessin::ecran(r, &p.lieu, resume, Horloge::maintenant()) } else { String::new() };
    }

    /// Combien de capteurs à éclairer : 0 si l'appareil n'en a pas ou n'est pas à nous.
    pub fn capteurs(&self) -> usize {
        let p = self.partage.lock().unwrap();
        p.modele.filter(|_| p.reglages.pilote).map_or(0, |m| m.capteurs as usize)
    }

    pub fn eclairer(&self, couleurs: Vec<Rgb>) {
        self.partage.lock().unwrap().capteurs = couleurs;
    }

    pub fn naviguer(&self, aller: Aller, r: &ReglagesDeck) {
        self.partage.lock().unwrap().lieu.aller(aller, r);
    }

    pub fn vue(&self) -> VueDeck {
        let p = self.partage.lock().unwrap();
        VueDeck {
            situation: p.situation,
            message: p.message.clone(),
            nom: p.modele.map_or("", |m| m.nom),
            colonnes: p.modele.map_or(0, |m| m.colonnes),
            lignes: p.modele.map_or(0, |m| m.lignes),
            dessins: p.dessins.clone(),
            appuis: p.appuis,
            lieu: p.lieu.clone(),
            ecran: p.ecran.clone(),
            capteurs: p.capteurs.clone(),
        }
    }

    pub fn veille_du_pc(&self, dort: bool) {
        if dort {
            self.rendre(true);
        } else if let Some(o) = &self.ordres {
            let _ = o.send(Ordre::Reveil);
        }
    }

    fn rendre(&self, jusqu_au_reveil: bool) {
        let (tx, fait) = channel();
        if self.ordres.as_ref().is_some_and(|o| o.send(Ordre::Rendre(jusqu_au_reveil, tx)).is_ok()) {
            let _ = fait.recv_timeout(Duration::from_secs(2));
        }
    }
}

impl Drop for Deck {
    fn drop(&mut self) {
        self.rendre(false);
    }
}

/// Windows, sauf pour changer de page : ça se fait tout de suite, sans attendre le coeur. Une
/// touche pressée juste après est déjà celle de la nouvelle page.
struct SortieDeck {
    windows: Windows,
    partage: Arc<Mutex<Partage>>,
}

impl Sortie for SortieDeck {
    fn touches(&self, noms: &[String], appuyer: bool) {
        self.windows.touches(noms, appuyer);
    }
    fn clic(&self, c: Clic, appuyer: bool) {
        self.windows.clic(c, appuyer);
    }
    fn media(&self, m: Media) {
        self.windows.media(m);
    }
    fn texte(&self, t: &str) {
        self.windows.texte(t);
    }
    fn ouvrir(&self, cible: &str) {
        self.windows.ouvrir(cible);
    }
    fn commande(&self, c: Commande) {
        match c {
            Commande::NaviguerStreamDeck { aller } => {
                let p = &mut *self.partage.lock().unwrap();
                p.lieu.aller(aller, &p.reglages);
            }
            c => self.windows.commande(c),
        }
    }
    fn precision(&self, active: bool) {
        self.windows.precision(active);
    }
}

fn boutons(commandes: Sender<Commande>, partage: &Arc<Mutex<Partage>>) -> Boutons {
    let precision = commandes.clone();
    let windows = Windows { commandes, precision: Box::new(move |active| drop(precision.send(Commande::Precision { active }))) };
    Boutons::nouveaux(Arc::new(SortieDeck { windows, partage: partage.clone() }), MAX_TOUCHES, false)
}

// ------------------------------------------------------------------ le fil

struct Ouvert {
    tuyau: Box<dyn Tuyau>,
    modele: &'static Modele,
    boutons: Boutons,
    /// Ce que l'appareil montre déjà.
    montre: Vec<Option<String>>,
    ecran_montre: String,
    /// Les capteurs touchés, un bit chacun.
    capteurs: u64,
    /// Leur couleur, telle qu'envoyée.
    lueurs: Vec<Rgb>,
    luminosite: Option<u8>,
    /// Les réglages et l'endroit dont les actions sont en place.
    en_place: Option<(ReglagesDeck, Lieu)>,
}

struct Fil {
    partage: Arc<Mutex<Partage>>,
    commandes: Sender<Commande>,
    ouvert: Option<Ouvert>,
    /// Créé au premier besoin : la police pèse un méga-octet.
    peintre: Option<Peintre>,
    prochain_essai: Instant,
    pc_endormi: bool,
}

impl Fil {
    fn boucle(mut self, ordres: Receiver<Ordre>) {
        loop {
            // Appareil ouvert : c'est sa lecture qui donne le rythme.
            let attente = if self.ouvert.is_some() { Duration::ZERO } else { Duration::from_millis(250) };
            match ordres.recv_timeout(attente) {
                Ok(Ordre::Rendre(jusqu_au_reveil, fait)) => {
                    self.rendre();
                    self.pc_endormi = true;
                    let _ = fait.send(());
                    if !jusqu_au_reveil {
                        return;
                    }
                }
                Ok(Ordre::Reveil) => self.pc_endormi = false,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return self.rendre(),
            }
            if !self.pc_endormi {
                self.tour();
            }
        }
    }

    fn tour(&mut self) {
        let pilote = self.partage.lock().unwrap().reglages.pilote;
        if self.ouvert.is_some() && !pilote {
            self.rendre();
        }
        if Instant::now() >= self.prochain_essai {
            self.prochain_essai = Instant::now() + NOUVEL_ESSAI;
            if self.ouvert.is_none() {
                self.chercher(pilote);
            } else if programme_ouvert(APPLI_ELGATO) {
                // L'appli d'Elgato vient de s'ouvrir : on lui laisse la place, sans logo.
                self.lacher();
                self.elgato_ouvert();
            }
        }
        if let Some(o) = &mut self.ouvert {
            let peintre = self.peintre.get_or_insert_with(Peintre::nouveau);
            if let Err(e) = o.vivre(&self.partage, peintre) {
                self.lacher();
                let message = match e { Panne::Perdu(m) => m, Panne::Muet => "Le Stream Deck ne répond plus.".into() };
                self.dire(Situation::Probleme, &message);
            }
        }
    }

    fn dire(&self, situation: Situation, message: &str) {
        let mut p = self.partage.lock().unwrap();
        (p.situation, p.message) = (situation, message.into());
    }

    fn elgato_ouvert(&self) {
        self.dire(Situation::Probleme, "L'appli Stream Deck d'Elgato est ouverte : clic droit sur son icône près de l'horloge, puis Quitter.");
    }

    fn chercher(&mut self, pilote: bool) {
        let tous = match hid::elgato() {
            Ok(v) => v,
            Err(e) => return self.dire(Situation::Probleme, &e),
        };
        let trouve = tous.iter().find_map(|i| Some((i, streamdeck::modele(i.vid, i.pid)?)));
        self.partage.lock().unwrap().modele = trouve.map(|(_, m)| m);
        match trouve {
            None if tous.is_empty() => self.dire(Situation::Absent, ""),
            None => self.dire(Situation::Absent, &format!("CinnaSync ne connaît pas encore ce modèle d'Elgato (numéro {:04X}).", tous[0].pid)),
            Some(_) if !pilote => self.dire(Situation::Pret, ""),
            Some(_) if programme_ouvert(APPLI_ELGATO) => self.elgato_ouvert(),
            Some((i, modele)) => {
                let r = i.rapports.clone().unwrap_or_default();
                if r.sortie as usize != streamdeck::SORTIE {
                    return self.dire(Situation::Probleme, &format!("Ce Stream Deck annonce des messages de {} octets, CinnaSync en attendait {}.", r.sortie, streamdeck::SORTIE));
                }
                match Hid::ouvrir(i, true) {
                    Ok(h) => {
                        *URGENCE.lock().unwrap_or_else(|e| e.into_inner()) = Some(i.clone());
                        self.prendre(Box::new(h), modele);
                    }
                    Err(e) => self.dire(Situation::Probleme, &e),
                }
            }
        }
    }

    fn prendre(&mut self, tuyau: Box<dyn Tuyau>, modele: &'static Modele) {
        self.ouvert = Some(Ouvert {
            tuyau,
            modele,
            boutons: boutons(self.commandes.clone(), &self.partage),
            montre: vec![None; modele.touches()],
            ecran_montre: String::new(),
            capteurs: 0,
            lueurs: Vec::new(),
            luminosite: None,
            en_place: None,
        });
        self.dire(Situation::Connecte, "");
    }

    /// Oublie l'appareil. Ce qui était enfoncé est relâché.
    fn lacher(&mut self) {
        self.ouvert = None;
        *URGENCE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.partage.lock().unwrap().appuis = 0;
    }

    /// Remet le logo d'Elgato, puis oublie l'appareil.
    fn rendre(&mut self) {
        if let Some(o) = &mut self.ouvert {
            let _ = o.tuyau.regler(&streamdeck::logo());
            self.lacher();
            self.dire(Situation::Pret, "");
        }
    }
}

impl Ouvert {
    /// Écoute un instant, puis met à jour ce qui a changé.
    fn vivre(&mut self, partage: &Mutex<Partage>, peintre: &Peintre) -> Result<(), Panne> {
        match self.tuyau.lire(ECOUTE) {
            Ok(d) => {
                if let Some(masque) = streamdeck::appuis(&d, self.modele.touches() + self.modele.capteurs as usize) {
                    self.boutons.changer(masque & ((1 << self.modele.touches()) - 1));
                    let capteurs = masque >> self.modele.touches();
                    self.toucher(capteurs & !self.capteurs, partage);
                    self.capteurs = capteurs;
                    partage.lock().unwrap().appuis = masque;
                }
            }
            Err(Panne::Muet) => {}
            Err(e) => return Err(e),
        }
        let ecran = Some(partage.lock().unwrap().ecran.clone()).filter(|e| *e != self.ecran_montre);
        let (dessins, nouveau) = {
            let p = partage.lock().unwrap();
            let memes = p.dessins.len() == self.montre.len() && p.dessins.iter().zip(&self.montre).all(|(a, b)| Some(a) == b.as_ref());
            (if memes { Vec::new() } else { p.dessins.clone() }, self.en_place.as_ref().is_none_or(|(r, l)| *r != p.reglages || *l != p.lieu).then(|| (p.reglages.clone(), p.lieu.clone())))
        };
        if let Some((r, lieu)) = nouveau {
            self.boutons.definir(&r.actions(&lieu, MAX_TOUCHES));
            if self.luminosite != Some(r.luminosite) {
                self.tuyau.regler(&streamdeck::luminosite(r.luminosite))?;
                self.luminosite = Some(r.luminosite);
            }
            self.en_place = Some((r, lieu));
        }
        let lueurs = partage.lock().unwrap().capteurs.clone();
        for (i, c) in lueurs.iter().enumerate().take(self.modele.capteurs as usize) {
            if self.lueurs.get(i) != Some(c) {
                self.tuyau.regler(&streamdeck::couleur_capteur(self.modele, i, *c))?;
            }
        }
        self.lueurs = lueurs;
        for (i, (d, m)) in dessins.into_iter().zip(&mut self.montre).enumerate() {
            if m.as_ref() == Some(&d) {
                continue;
            }
            if let Some(jpeg) = peintre.jpeg(&d, self.modele) {
                for morceau in streamdeck::image(i as u8, &jpeg) {
                    self.tuyau.image(&morceau)?;
                }
            }
            *m = Some(d);
        }
        if let (Some(e), Some(taille)) = (ecran, self.modele.ecran) {
            for morceau in peintre.jpeg_ecran(&e, taille).iter().flat_map(|j| streamdeck::image_ecran(j)) {
                self.tuyau.image(&morceau)?;
            }
            self.ecran_montre = e;
        }
        Ok(())
    }

    /// Les capteurs du Neo : page d'avant à gauche, page d'après à droite. Dans un dossier, celui
    /// de gauche en sort.
    fn toucher(&self, nouveaux: u64, partage: &Mutex<Partage>) {
        let p = &mut *partage.lock().unwrap();
        if nouveaux & 1 != 0 {
            let vers = if p.lieu.chemin.is_empty() { Aller::PagePrecedente } else { Aller::Retour };
            p.lieu.aller(vers, &p.reglages);
        }
        if nouveaux & 2 != 0 {
            p.lieu.aller(Aller::PageSuivante, &p.reglages);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commandes::{Coeur, Reglages};
    use crate::reglages_souris::Action;

    #[derive(Default)]
    struct Carnet {
        entrees: Vec<Vec<u8>>,
        /// Numéro de touche de chaque image finie.
        images: Vec<u8>,
        ecrans: usize,
        reglages: Vec<Vec<u8>>,
        panne: bool,
    }
    struct Faux(Arc<Mutex<Carnet>>);
    impl Tuyau for Faux {
        fn lire(&mut self, _: u32) -> Result<Vec<u8>, Panne> {
            let mut c = self.0.lock().unwrap();
            if c.panne {
                return Err(Panne::Perdu("débranché".into()));
            }
            if c.entrees.is_empty() { Err(Panne::Muet) } else { Ok(c.entrees.remove(0)) }
        }
        fn image(&mut self, m: &[u8]) -> Result<(), Panne> {
            assert!(m.len() == 1024 && m[0] == 2 && [0x07, 0x0b].contains(&m[1]));
            if m[3] == 1 && m[1] == 0x0b {
                self.0.lock().unwrap().ecrans += 1;
            } else if m[3] == 1 {
                self.0.lock().unwrap().images.push(m[2]);
            }
            Ok(())
        }
        fn regler(&mut self, r: &[u8]) -> Result<(), Panne> {
            self.0.lock().unwrap().reglages.push(r[..3].to_vec());
            Ok(())
        }
    }

    fn appui(touches: &[usize]) -> Vec<u8> {
        let mut d = vec![0u8; 511];
        d[1] = 15;
        touches.iter().for_each(|t| d[3 + t] = 1);
        d
    }

    /// Un fil, son faux appareil, ce que demandent ses touches, et de quoi le régler.
    fn essai() -> (Fil, Arc<Mutex<Carnet>>, Receiver<Commande>, Deck) {
        essai_avec(&MODELES[0])
    }
    fn essai_avec(modele: &'static Modele) -> (Fil, Arc<Mutex<Carnet>>, Receiver<Commande>, Deck) {
        let (tx, rx) = channel();
        let partage = partage(Situation::Pret, Some(modele));
        let mut fil = Fil { partage: partage.clone(), commandes: tx, ouvert: None, peintre: None, prochain_essai: Instant::now() + Duration::from_secs(600), pc_endormi: false };
        let carnet = Arc::new(Mutex::new(Carnet::default()));
        fil.prendre(Box::new(Faux(carnet.clone())), modele);
        (fil, carnet, rx, Deck { partage, ordres: Some(channel().0) })
    }

    #[test]
    fn dessine_une_fois_puis_seulement_ce_qui_change() {
        let (mut fil, carnet, _rx, deck) = essai();
        let r = ReglagesDeck { pilote: true, ..Default::default() };
        let mut resume = Coeur::demo(Reglages::default()).resumer();
        deck.montrer(&r, &resume);
        fil.tour();
        fil.tour();
        assert_eq!(carnet.lock().unwrap().images, (0..15).collect::<Vec<u8>>());
        assert_eq!(carnet.lock().unwrap().reglages, [[3, 8, 70]]);
        carnet.lock().unwrap().images.clear();
        resume.luminosite = 40;
        deck.montrer(&r, &resume);
        fil.tour();
        assert_eq!(carnet.lock().unwrap().images, [2, 3]); // les deux touches de luminosité
    }

    #[test]
    fn une_touche_agit_a_l_appui_puis_se_relache() {
        let (mut fil, carnet, rx, deck) = essai();
        let mut r = ReglagesDeck { pilote: true, ..Default::default() };
        r.pages[0].touches.insert(14, streamdeck::Touche { action: Action::Precision, titre: String::new(), style: Default::default() });
        deck.montrer(&r, &Coeur::demo(Reglages::default()).resumer());
        fil.tour();
        carnet.lock().unwrap().entrees = vec![appui(&[0]), appui(&[0]), appui(&[14]), appui(&[])];
        fil.tour();
        assert_eq!(deck.vue().appuis, 1);
        (0..3).for_each(|_| fil.tour());
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Commande::Lumieres { allumees: None }, Commande::Precision { active: true }, Commande::Precision { active: false }]);
    }

    #[test]
    fn debranche_pendant_un_appui_tout_est_relache() {
        let (mut fil, carnet, rx, deck) = essai();
        let r = ReglagesDeck { pilote: true, epinglees: [(12, streamdeck::Touche { action: Action::Precision, titre: String::new(), style: Default::default() })].into(), ..Default::default() };
        deck.montrer(&r, &Coeur::demo(Reglages::default()).resumer());
        fil.tour();
        carnet.lock().unwrap().entrees = vec![appui(&[12])];
        fil.tour();
        carnet.lock().unwrap().panne = true;
        fil.tour();
        assert_eq!(rx.try_iter().last(), Some(Commande::Precision { active: false }));
        assert_eq!((deck.vue().situation, deck.vue().appuis), (Situation::Probleme, 0));
    }

    /// Le Neo de Luc : ses capteurs changent de page, sans jamais compter comme des touches.
    #[test]
    fn les_capteurs_du_neo_tournent_les_pages() {
        let (mut fil, carnet, rx, deck) = essai_avec(&MODELES[2]);
        let vide = streamdeck::Page::default;
        let r = ReglagesDeck { pilote: true, pages: vec![vide(), vide(), vide()], ecran: [streamdeck::Contenu::Page, streamdeck::Contenu::Rien], epinglees: [(8, streamdeck::Touche { action: Action::Lumieres, titre: String::new(), style: Default::default() })].into(), ..Default::default() };
        let resume = Coeur::demo(Reglages::default()).resumer();
        deck.montrer(&r, &resume);
        fil.tour();
        fil.tour();
        let vu = || { let c = carnet.lock().unwrap(); (c.images.len(), c.ecrans) };
        assert_eq!(vu(), (8, 1));
        let touche = |fil: &mut Fil, n: &[usize]| {
            let mut d = appui(n);
            d[1] = 10;
            carnet.lock().unwrap().entrees = vec![d, appui(&[])];
            fil.tour();
            fil.tour();
            deck.vue().lieu.page
        };
        assert_eq!([touche(&mut fil, &[9]), touche(&mut fil, &[9]), touche(&mut fil, &[8]), touche(&mut fil, &[8]), touche(&mut fil, &[8])], [1, 2, 1, 0, 2]);
        assert_eq!(rx.try_iter().count(), 0);
        // Leur lumière n'est renvoyée que si elle change.
        carnet.lock().unwrap().reglages.clear();
        deck.eclairer(vec![Rgb(1, 2, 3), Rgb(4, 5, 6)]);
        fil.tour();
        deck.eclairer(vec![Rgb(1, 2, 3), Rgb(4, 5, 7)]);
        fil.tour();
        fil.tour();
        assert_eq!(carnet.lock().unwrap().reglages, [[3, 6, 8], [3, 6, 9], [3, 6, 9]]);
        deck.montrer(&r, &resume);
        fil.tour();
        assert_eq!(carnet.lock().unwrap().ecrans, 2);
    }

    /// Changer de page tout en gardant le doigt dessus : la touche d'en dessous ne part pas, et
    /// l'appui suivant est déjà celui de la nouvelle page, sans attendre les nouveaux dessins.
    #[test]
    fn la_page_change_sans_attendre_le_coeur() {
        let (mut fil, carnet, rx, deck) = essai();
        let t = |action| streamdeck::Touche { action, titre: String::new(), style: Default::default() };
        let page = |a: Action| streamdeck::Page { touches: [(4, t(a))].into(), ..Default::default() };
        let r = ReglagesDeck { pilote: true, pages: vec![page(Action::Deck { aller: Aller::PageSuivante }), page(Action::Lumieres)], ..Default::default() };
        let resume = Coeur::demo(Reglages::default()).resumer();
        deck.montrer(&r, &resume);
        fil.tour();
        carnet.lock().unwrap().entrees = vec![appui(&[4]), appui(&[4]), appui(&[]), appui(&[4])];
        (0..3).for_each(|_| fil.tour());
        assert_eq!((deck.vue().lieu.page, rx.try_iter().count()), (1, 0));
        fil.tour();
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Commande::Lumieres { allumees: None }]);
        carnet.lock().unwrap().images.clear();
        deck.montrer(&r, &resume);
        fil.tour();
        assert_eq!(carnet.lock().unwrap().images, [4]);
    }

    #[test]
    fn ne_plus_le_piloter_remet_le_logo() {
        let (mut fil, carnet, _rx, deck) = essai();
        let resume = Coeur::demo(Reglages::default()).resumer();
        deck.montrer(&ReglagesDeck { pilote: true, ..Default::default() }, &resume);
        fil.tour();
        deck.montrer(&ReglagesDeck::default(), &resume);
        fil.tour();
        assert_eq!(carnet.lock().unwrap().reglages.last().unwrap(), &[3, 2, 0]);
        assert!(fil.ouvert.is_none() && deck.vue().situation == Situation::Pret);
    }
}
