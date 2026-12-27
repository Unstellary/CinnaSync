//! Le pilote de la Nightsword v2, à travers sa clé.
//!
//! Rien n'est ouvert ni envoyé tant que l'utilisateur n'a pas demandé à connecter sa souris
//! (`ReglagesSouris::pilotee`). Ensuite, dans l'ordre d'OpenLinkHub : la clé passe en mode
//! logiciel, donne sa liste, et si la Nightsword v2 (2B1C) n'y est pas, la clé est rendue
//! aussitôt et plus rien n'est envoyé.
//!
//! Un fil parle à la clé, un autre écoute les boutons. L'interface ne les attend jamais.

use crate::actions::{Boutons, Windows};
use crate::appareil::{Appareil, Genre, Pilotage};
use crate::commandes::Commande;
use crate::couleur::Rgb;
use crate::hid::PID_NIGHTSWORD;
use crate::lien::{trouver_cle, Hid, Lien, Panne};
use crate::reglages_souris::ReglagesSouris;
use crate::souris::{self, Cible, Evenement, Fin, Trame, NB_LED};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BATTEMENT: Duration = Duration::from_secs(10);
/// 20 écritures de couleur par seconde au plus.
const RYTHME: Duration = Duration::from_millis(50);
/// Entre deux appels à une souris endormie.
const APPEL: Duration = Duration::from_secs(2);
const NOUVEL_ESSAI: Duration = Duration::from_secs(4);
/// OpenLinkHub attend 10 s après un réveil. On répond plus tôt, puis on redit tout à ce moment.
const CONFIRMER: Duration = Duration::from_secs(10);
/// La clé redémarre après un changement de fréquence.
const REDEMARRAGE: Duration = Duration::from_secs(3);
/// Pause d'OpenLinkHub entre la souris et la clé quand il rend la main.
const PAUSE_FIN: Duration = Duration::from_millis(500);
const ESSAIS_LISTE: u8 = 3;
const LIGNES_JOURNAL: usize = 2000;

type Image = [Rgb; NB_LED];

// ------------------------------------------------------------------ conversation

#[derive(Debug, Clone, PartialEq)]
enum Arret {
    /// À retenter plus tard.
    Panne(String),
    /// La liste de la clé n'a pas pu être lue.
    Illisible(String),
    /// Ce n'est pas la bonne souris : ne plus rien envoyer.
    MauvaiseSouris(String),
}

impl From<Panne> for Arret {
    fn from(p: Panne) -> Arret {
        match p {
            Panne::Muet => Arret::Panne("La clé ne répond pas. Débranche-la et rebranche-la.".into()),
            Panne::Perdu(e) => Arret::Panne(e),
        }
    }
}

/// Demande à la clé où est la Nightsword v2. À la moindre erreur, la clé est rendue.
fn chercher_souris(l: &mut dyn Lien, jeton: [u8; 4]) -> Result<u8, Arret> {
    let r = lire_liste(l, jeton).and_then(|liste| match liste.iter().find(|a| a.pid == PID_NIGHTSWORD) {
        Some(a) => Ok(a.place),
        None => {
            let vus: Vec<String> = liste.iter().map(|a| format!("{:04X}", a.pid)).collect();
            let vus = if vus.is_empty() { "aucun appareil".into() } else { vus.join(", ") };
            Err(Arret::MauvaiseSouris(format!("Je ne trouve pas la Nightsword v2 dans la clé ({vus}). Je n'ai rien changé.")))
        }
    });
    if r.is_err() {
        let _ = l.echanger(&souris::mode_materiel(Cible::Cle));
    }
    r
}

fn lire_liste(l: &mut dyn Lien, jeton: [u8; 4]) -> Result<Vec<souris::Appaire>, Arret> {
    l.echanger(&souris::identification(Cible::Cle, jeton))?;
    l.echanger(&souris::mode_logiciel(Cible::Cle))?;
    let mut blocs = Vec::new();
    for t in souris::demander_appareils() {
        blocs = vec![l.echanger(&t)?];
    }
    for _ in 1..souris::blocs_attendus(&blocs[0]) {
        blocs.push(l.echanger(&souris::appareils_bloc_suivant())?);
    }
    l.echanger(&souris::fermer_appareils())?;
    souris::lire_appareils(&souris::assembler(&blocs)).map_err(Arret::Illisible)
}

/// Ce que l'utilisateur veut, à l'instant.
#[derive(Debug, Clone, PartialEq)]
struct Voulu {
    souris: ReglagesSouris,
    palier: usize,
    precision: bool,
}

impl Voulu {
    fn dpi(&self) -> u16 {
        if self.precision {
            self.souris.precision
        } else {
            self.souris.paliers[self.palier.min(self.souris.paliers.len() - 1)].dpi
        }
    }
    fn normaux(&self) -> [bool; souris::NB_BOUTONS] {
        std::array::from_fn(|i| self.souris.boutons[i] == crate::reglages_souris::Action::Normal)
    }
    fn fins(&self) -> [(Fin, Option<u8>); 5] {
        let s = &self.souris;
        [
            (Fin::Hauteur, s.hauteur),
            (Fin::LignesDroites, s.lignes_droites.map(u8::from)),
            (Fin::Surface, s.surface),
            (Fin::AntiOndulation, s.anti_ondulation.map(u8::from)),
            (Fin::SynchroMouvement, s.synchro_mouvement.map(u8::from)),
        ]
    }
}

/// Réglages que la souris garde elle-même : on ne les envoie que s'ils changent.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Memoire {
    frequence: Option<u8>,
    veille: Option<u8>,
}

#[derive(Debug, PartialEq)]
enum Tour {
    /// Revenir au plus tard à cet instant.
    Attendre(Instant),
    /// La clé redémarre : tout refermer et recommencer.
    Reconnecter,
}

/// Une clé ouverte, et la souris derrière elle.
struct Conversation<L: Lien> {
    lien: L,
    cible: Cible,
    eveillee: bool,
    applique: Option<Voulu>,
    peinte: Option<Image>,
    batterie: Option<u8>,
    muets: u8,
    prochain_battement: Instant,
    prochain_appel: Instant,
    prochaine_couleur: Instant,
    confirmer: Option<Instant>,
}

impl<L: Lien> Conversation<L> {
    fn nouvelle(lien: L, place: u8, t: Instant) -> Self {
        Conversation {
            lien,
            cible: Cible::SourisParCle(place),
            eveillee: false,
            applique: None,
            peinte: None,
            batterie: None,
            muets: 0,
            prochain_battement: t + BATTEMENT,
            prochain_appel: t,
            prochaine_couleur: t,
            confirmer: None,
        }
    }

    /// Envoie à la souris. Un silence isolé n'est pas grave, deux de suite et elle dort.
    fn dire(&mut self, t: Result<Trame, String>) -> Result<Option<Vec<u8>>, Panne> {
        let t = t.map_err(Panne::Perdu)?;
        match self.lien.echanger(&t) {
            Ok(r) => {
                self.muets = 0;
                Ok(Some(r))
            }
            Err(Panne::Muet) => {
                self.muets += 1;
                if self.muets >= 2 {
                    self.endormir();
                }
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    fn endormir(&mut self) {
        self.eveillee = false;
        self.applique = None;
        self.peinte = None;
        self.muets = 0;
        self.confirmer = None;
    }

    fn presence(&mut self, la: bool, t: Instant) {
        if !la {
            self.endormir();
        }
        self.prochain_appel = t;
        self.confirmer = la.then(|| t + CONFIRMER);
    }

    /// Tout ce qui est à faire maintenant.
    fn tour(&mut self, voulu: &Voulu, image: Image, memoire: &mut Memoire, t: Instant) -> Result<Tour, Panne> {
        if t >= self.prochain_battement {
            self.prochain_battement = t + BATTEMENT;
            match self.lien.echanger(&souris::battement(Cible::Cle)) {
                Err(Panne::Perdu(e)) => return Err(Panne::Perdu(e)),
                _ if self.eveillee => {
                    self.dire(Ok(souris::battement(self.cible)))?;
                    self.lire_batterie()?;
                }
                _ => {}
            }
        }
        if !self.eveillee {
            if t < self.prochain_appel {
                return Ok(Tour::Attendre(self.prochain_appel.min(self.prochain_battement)));
            }
            self.prochain_appel = t + APPEL;
            match self.lien.echanger(&souris::battement(self.cible)) {
                Ok(_) => self.saluer()?,
                Err(Panne::Muet) => return Ok(Tour::Attendre(self.prochain_appel.min(self.prochain_battement))),
                Err(e) => return Err(e),
            }
        }
        if self.confirmer.is_some_and(|c| t >= c) {
            self.confirmer = None;
            self.applique = None;
            self.peinte = None;
            self.saluer()?;
        }
        if self.eveillee && self.applique.as_ref() != Some(voulu) && self.appliquer(voulu, memoire)? {
            return Ok(Tour::Reconnecter);
        }
        if self.eveillee && self.peinte != Some(image) && t >= self.prochaine_couleur {
            self.prochaine_couleur = t + RYTHME;
            if self.dire(souris::couleurs(self.cible, image))?.is_some() {
                self.peinte = Some(image);
            }
        }
        let mut suite = self.prochain_battement;
        if !self.eveillee {
            suite = suite.min(self.prochain_appel);
        } else if self.peinte != Some(image) {
            suite = suite.min(self.prochaine_couleur);
        }
        Ok(Tour::Attendre(self.confirmer.map_or(suite, |c| suite.min(c))))
    }

    /// `Connect()` d'OpenLinkHub, jusqu'aux LED.
    fn saluer(&mut self) -> Result<(), Panne> {
        self.eveillee = true;
        self.muets = 0;
        self.dire(Ok(souris::identification(self.cible, rand::random())))?;
        self.dire(Ok(souris::demander_firmware(self.cible)))?;
        self.dire(Ok(souris::mode_logiciel(self.cible)))?;
        self.lire_batterie()?;
        self.dire(souris::ouvrir_led(self.cible))?;
        Ok(())
    }

    fn lire_batterie(&mut self) -> Result<(), Panne> {
        if let Some(b) = self.dire(souris::demander_batterie(self.cible))?.and_then(|r| souris::lire_batterie(&r)) {
            self.batterie = Some(b);
        }
        Ok(())
    }

    /// N'envoie que ce qui a changé. Rend `true` si la clé va redémarrer.
    fn appliquer(&mut self, voulu: &Voulu, memoire: &mut Memoire) -> Result<bool, Panne> {
        let avant = self.applique.take();
        let c = self.cible;
        let mut trames = Vec::new();
        for (i, (quoi, valeur)) in voulu.fins().into_iter().enumerate() {
            if let Some(v) = valeur.filter(|_| avant.as_ref().is_none_or(|a| a.fins()[i].1 != valeur)) {
                trames.push(souris::regler_fin(c, quoi, v).map_err(Panne::Perdu)?);
            }
        }
        if avant.as_ref().is_none_or(|a| a.dpi() != voulu.dpi()) {
            trames.push(souris::regler_dpi(c, voulu.dpi()).map_err(Panne::Perdu)?);
        }
        if avant.as_ref().is_none_or(|a| a.normaux() != voulu.normaux()) {
            trames.extend(souris::boutons(c, voulu.normaux()).map_err(Panne::Perdu)?);
        }
        let veille = voulu.souris.veille.filter(|_| voulu.souris.veille != memoire.veille);
        if let Some(v) = veille {
            trames.extend(souris::regler_veille(c, v).map_err(Panne::Perdu)?);
        }
        for t in trames {
            // Une trame perdue : on recommencera tout au prochain tour.
            if self.dire(Ok(t))?.is_none() {
                return Ok(false);
            }
        }
        memoire.veille = veille.or(memoire.veille);
        if let Some(f) = voulu.souris.frequence.filter(|_| voulu.souris.frequence != memoire.frequence) {
            memoire.frequence = Some(f);
            self.dire(souris::regler_frequence(c, f))?;
            let _ = self.lien.echanger(&souris::regler_frequence(Cible::Cle, f).map_err(Panne::Perdu)?);
            return Ok(true);
        }
        self.applique = Some(voulu.clone());
        Ok(false)
    }

    /// Remet la souris puis la clé sur leurs réglages internes.
    fn rendre(&mut self, pause: Duration) {
        // Même si elle semble dormir : elle vient peut-être de se réveiller.
        if self.lien.echanger(&souris::mode_materiel(self.cible)).is_ok() {
            std::thread::sleep(pause);
        }
        let _ = self.lien.echanger(&souris::mode_materiel(Cible::Cle));
        self.endormir();
    }
}

// ------------------------------------------------------------------ journal

/// Les échanges avec la clé, pour comprendre à distance ce qui ne va pas. Reste sur le PC.
struct Journal(Option<File>, usize);

impl Journal {
    fn ouvrir(fichier: &Path) -> Journal {
        let _ = std::fs::rename(fichier, fichier.with_extension("ancien.log"));
        Journal(File::create(fichier).ok(), 0)
    }
    fn ecrire(&mut self, s: &str) {
        if self.1 < LIGNES_JOURNAL {
            self.1 += 1;
            if let Some(f) = &mut self.0 {
                let _ = writeln!(f, "{s}");
            }
        }
    }
}

type JournalPartage = Arc<Mutex<Journal>>;

struct Suivi<L: Lien> {
    lien: L,
    journal: JournalPartage,
}

impl<L: Lien> Lien for Suivi<L> {
    fn echanger(&mut self, t: &Trame) -> Result<Vec<u8>, Panne> {
        let r = self.lien.echanger(t);
        // Les couleurs partent vingt fois par seconde : seulement leurs erreurs.
        if r.is_err() || t.octets().get(4..6) != Some(&[0x06, 0x00]) {
            let hexa = |o: &[u8]| {
                let fin = o.iter().rposition(|x| *x != 0).map_or(0, |i| i + 1);
                o[..fin].iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ")
            };
            let reponse = r.as_ref().map_or_else(|e| format!("{e:?}"), |r| hexa(r));
            self.journal.lock().unwrap().ecrire(&format!("> {}\n< {reponse}", hexa(&t.octets()[1..])));
        }
        r
    }
}

// ------------------------------------------------------------------ fils

enum Ordre {
    Regler(Box<ReglagesSouris>, usize),
    Peindre,
    Precision(bool),
    Presence(bool),
    EcouteFinie,
    /// Rend la main ; `true` = jusqu'au réveil du PC, `false` = pour de bon.
    Rendre(bool, Sender<()>),
    Reveil,
}

struct Vue {
    pilotage: Pilotage,
    etat: String,
    batterie: Option<u8>,
}

struct Partage {
    vue: Mutex<Vue>,
    image: Mutex<Image>,
    /// Vrai si un `Ordre::Peindre` attend déjà.
    a_peindre: AtomicBool,
    boutons_vus: AtomicU16,
}

impl Partage {
    fn dire(&self, pilotage: Pilotage, etat: &str) {
        let mut v = self.vue.lock().unwrap();
        v.pilotage = pilotage;
        if v.etat != etat {
            v.etat = etat.into();
        }
        // Endormie, elle garde sa batterie : la dernière valeur lue reste bonne à montrer.
        if matches!(pilotage, Pilotage::Non | Pilotage::Erreur) {
            v.batterie = None;
        }
    }
}

/// Une connexion ouverte : la clé et le fil d'écoute.
struct Ouverte {
    c: Conversation<Suivi<Hid>>,
    fin_ecoute: Arc<AtomicBool>,
}

impl Drop for Ouverte {
    fn drop(&mut self) {
        self.fin_ecoute.store(true, Ordering::SeqCst);
        *URGENCE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// De quoi rendre la main si l'appli plante.
static URGENCE: Mutex<Option<(crate::hid::Interface, u8)>> = Mutex::new(None);

/// À appeler quand l'appli plante : remet la souris et la clé sur leurs réglages internes.
pub fn rendre_en_urgence() {
    // `try_lock` : le fil qui plante tient peut-être déjà ce verrou.
    let Ok(Some((cle, place))) = URGENCE.try_lock().map(|mut u| u.take()) else { return };
    if let Ok(mut h) = Hid::ouvrir(&cle, true) {
        let _ = h.echanger(&souris::mode_materiel(Cible::SourisParCle(place)));
        let _ = h.echanger(&souris::mode_materiel(Cible::Cle));
    }
}

struct Fil {
    partage: Arc<Partage>,
    ordres: Sender<Ordre>,
    boutons: Arc<Mutex<Boutons>>,
    journal: JournalPartage,
    voulu: Voulu,
    memoire: Memoire,
    ouverte: Option<Ouverte>,
    /// Pas de nouvel essai avant cet instant. `None` = attendre que l'utilisateur redemande.
    prochain_essai: Option<Instant>,
    illisibles: u8,
    pc_endormi: bool,
}

impl Fil {
    fn boucle(mut self, rx: Receiver<Ordre>) {
        loop {
            let suite = self.avancer();
            let ordre = match suite {
                Some(t) => rx.recv_timeout(t.saturating_duration_since(Instant::now())),
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match ordre {
                Ok(Ordre::Rendre(jusqu_au_reveil, fait)) => {
                    self.fermer(PAUSE_FIN);
                    self.pc_endormi = jusqu_au_reveil;
                    let _ = fait.send(());
                    if !jusqu_au_reveil {
                        return;
                    }
                }
                Ok(o) => self.recevoir(o),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return self.fermer(PAUSE_FIN),
            }
        }
    }

    fn recevoir(&mut self, o: Ordre) {
        match o {
            Ordre::Regler(souris, palier) => {
                self.boutons.lock().unwrap().definir(&souris.boutons);
                if souris.pilotee && !self.voulu.souris.pilotee {
                    self.prochain_essai = Some(Instant::now());
                    self.illisibles = 0;
                }
                self.voulu.souris = *souris;
                self.voulu.palier = palier;
            }
            Ordre::Peindre => self.partage.a_peindre.store(false, Ordering::SeqCst),
            Ordre::Precision(p) => self.voulu.precision = p,
            Ordre::Presence(la) => {
                if !la {
                    self.boutons.lock().unwrap().tout_relacher();
                }
                if let Some(o) = &mut self.ouverte {
                    o.c.presence(la, Instant::now());
                }
            }
            Ordre::EcouteFinie => self.perdre("La clé USB de la souris a été débranchée.", NOUVEL_ESSAI),
            Ordre::Reveil => {
                self.pc_endormi = false;
                self.prochain_essai = self.prochain_essai.map(|_| Instant::now() + NOUVEL_ESSAI);
            }
            Ordre::Rendre(..) => {}
        }
    }

    /// Fait ce qu'il y a à faire et dit quand revenir. `None` = seulement sur un ordre.
    fn avancer(&mut self) -> Option<Instant> {
        if !self.voulu.souris.pilotee || self.pc_endormi {
            if self.ouverte.is_some() {
                self.fermer(PAUSE_FIN);
            }
            if !self.voulu.souris.pilotee {
                self.partage.dire(Pilotage::Non, "Pas encore connectée à CinnaSync");
            }
            return None;
        }
        if self.ouverte.is_none() {
            let quand = self.prochain_essai?;
            if Instant::now() < quand {
                return Some(quand);
            }
            match self.ouvrir() {
                Ok(o) => {
                    self.illisibles = 0;
                    self.ouverte = Some(o);
                }
                Err(e) => {
                    let (message, encore) = match e {
                        Arret::Panne(m) => (m, true),
                        Arret::Illisible(m) => {
                            self.illisibles += 1;
                            (format!("La clé répond mal : {m}."), self.illisibles < ESSAIS_LISTE)
                        }
                        Arret::MauvaiseSouris(m) => (m, false),
                    };
                    if self.partage.vue.lock().unwrap().etat != message {
                        self.journal.lock().unwrap().ecrire(&message);
                    }
                    self.partage.dire(Pilotage::Erreur, &message);
                    self.prochain_essai = encore.then(|| Instant::now() + NOUVEL_ESSAI);
                    return self.prochain_essai;
                }
            }
        }
        let image = *self.partage.image.lock().unwrap();
        let o = self.ouverte.as_mut()?;
        match o.c.tour(&self.voulu, image, &mut self.memoire, Instant::now()) {
            Ok(Tour::Attendre(t)) => {
                if o.c.eveillee {
                    let batterie = o.c.batterie;
                    self.partage.dire(Pilotage::Ok, "Connectée");
                    // Juste réveillée, elle ne la connaît pas toujours : on garde l'ancienne.
                    let mut v = self.partage.vue.lock().unwrap();
                    v.batterie = batterie.or(v.batterie);
                } else {
                    self.partage.dire(Pilotage::Attente, "Endormie ou éteinte : bouge la souris");
                }
                Some(t)
            }
            Ok(Tour::Reconnecter) => {
                self.partage.dire(Pilotage::Attente, "La souris change de fréquence…");
                self.lacher();
                self.prochain_essai = Some(Instant::now() + REDEMARRAGE);
                self.prochain_essai
            }
            Err(Panne::Perdu(e)) => {
                self.perdre(&e, NOUVEL_ESSAI);
                self.prochain_essai
            }
            Err(Panne::Muet) => Some(Instant::now() + APPEL),
        }
    }

    fn ouvrir(&mut self) -> Result<Ouverte, Arret> {
        let (cle, ecoute) = trouver_cle().map_err(Arret::Panne)?;
        let lien = Hid::ouvrir(&cle, true).map_err(Arret::Panne)?;
        let ecoute = Hid::ouvrir(&ecoute, false).map_err(Arret::Panne)?;
        let mut lien = Suivi { lien, journal: self.journal.clone() };
        let place = chercher_souris(&mut lien, rand::random())?;
        *URGENCE.lock().unwrap_or_else(|e| e.into_inner()) = Some((cle, place));
        let fin_ecoute = Arc::new(AtomicBool::new(false));
        let o = Ouverte { c: Conversation::nouvelle(lien, place, Instant::now()), fin_ecoute: fin_ecoute.clone() };
        let (ordres, boutons, journal, partage) = (self.ordres.clone(), self.boutons.clone(), self.journal.clone(), self.partage.clone());
        std::thread::Builder::new()
            .name("boutons".into())
            .spawn(move || ecouter(ecoute, &fin_ecoute, &ordres, &boutons, &journal, &partage.boutons_vus))
            .map_err(|e| Arret::Panne(format!("Écoute des boutons impossible : {e}")))?;
        Ok(o)
    }

    fn lacher(&mut self) {
        self.ouverte = None;
        self.boutons.lock().unwrap().tout_relacher();
        self.voulu.precision = false;
    }

    fn perdre(&mut self, pourquoi: &str, delai: Duration) {
        if self.ouverte.is_none() {
            return; // l'écoute d'une connexion déjà refermée
        }
        self.lacher();
        self.journal.lock().unwrap().ecrire(pourquoi);
        self.partage.dire(Pilotage::Erreur, pourquoi);
        self.prochain_essai = Some(Instant::now() + delai);
    }

    fn fermer(&mut self, pause: Duration) {
        if let Some(o) = &mut self.ouverte {
            o.c.rendre(pause);
        }
        self.lacher();
    }
}

fn ecouter(mut h: Hid, fin: &AtomicBool, ordres: &Sender<Ordre>, boutons: &Mutex<Boutons>, journal: &JournalPartage, vus: &AtomicU16) {
    while !fin.load(Ordering::SeqCst) {
        match h.lire(200) {
            Ok(d) => match souris::lire_evenement(&d) {
                Some(Evenement::Boutons(masque)) => {
                    vus.fetch_or(masque, Ordering::SeqCst);
                    boutons.lock().unwrap().changer(masque.into());
                }
                Some(Evenement::Presence(la)) => {
                    journal.lock().unwrap().ecrire(if la { "! la souris arrive" } else { "! la souris s'en va" });
                    let _ = ordres.send(Ordre::Presence(la));
                }
                None => journal.lock().unwrap().ecrire(&format!("? {:02x?}", &d[..d.len().min(16)])),
            },
            Err(Panne::Muet) => {}
            Err(Panne::Perdu(_)) => {
                if !fin.load(Ordering::SeqCst) {
                    let _ = ordres.send(Ordre::EcouteFinie);
                }
                return;
            }
        }
    }
}

// ------------------------------------------------------------------ appareil

/// La souris, vue du coeur.
pub struct PiloteSouris {
    partage: Arc<Partage>,
    ordres: Sender<Ordre>,
}

impl PiloteSouris {
    /// `commandes` : où envoyer ce que demandent les boutons. `journal` : fichier des échanges.
    pub fn demarrer(depart: &ReglagesSouris, palier: usize, commandes: Sender<Commande>, journal: PathBuf) -> PiloteSouris {
        let partage = Arc::new(Partage {
            vue: Mutex::new(Vue { pilotage: Pilotage::Attente, etat: "Connexion…".into(), batterie: None }),
            image: Mutex::new([Rgb::NOIR; NB_LED]),
            a_peindre: AtomicBool::new(false),
            boutons_vus: AtomicU16::new(0),
        });
        let (ordres, rx) = channel();
        let vers_fil = ordres.clone();
        let sortie = Windows { commandes, precision: Box::new(move |p| drop(vers_fil.send(Ordre::Precision(p)))) };
        let mut boutons = Boutons::nouveaux(Arc::new(sortie), souris::NB_BOUTONS, true);
        boutons.definir(&depart.boutons);
        let fil = Fil {
            partage: partage.clone(),
            ordres: ordres.clone(),
            boutons: Arc::new(Mutex::new(boutons)),
            journal: Arc::new(Mutex::new(Journal::ouvrir(&journal))),
            voulu: Voulu { souris: depart.clone(), palier, precision: false },
            memoire: Memoire { frequence: depart.frequence, veille: depart.veille },
            ouverte: None,
            prochain_essai: Some(Instant::now()),
            illisibles: 0,
            pc_endormi: false,
        };
        if let Err(e) = std::thread::Builder::new().name("souris".into()).spawn(move || fil.boucle(rx)) {
            partage.dire(Pilotage::Erreur, &format!("Pilote de la souris impossible à lancer : {e}"));
        }
        PiloteSouris { partage, ordres }
    }

    fn rendre(&self, jusqu_au_reveil: bool) {
        let (tx, fait) = channel();
        if self.ordres.send(Ordre::Rendre(jusqu_au_reveil, tx)).is_ok() {
            let _ = fait.recv_timeout(Duration::from_secs(3));
        }
    }
}

impl Appareil for PiloteSouris {
    fn id(&self) -> &str {
        "souris"
    }
    fn nom(&self) -> &str {
        "NIGHTSWORD v2 WIRELESS SD"
    }
    fn genre(&self) -> Genre {
        Genre::Souris
    }
    fn nb_led(&self) -> usize {
        NB_LED
    }
    fn etat(&self) -> String {
        self.partage.vue.lock().unwrap().etat.clone()
    }
    fn pilotage(&self) -> Option<Pilotage> {
        Some(self.partage.vue.lock().unwrap().pilotage)
    }
    fn batterie(&self) -> Option<u8> {
        self.partage.vue.lock().unwrap().batterie
    }
    fn boutons_vus(&mut self) -> u16 {
        self.partage.boutons_vus.swap(0, Ordering::SeqCst)
    }
    fn afficher(&mut self, leds: &[Rgb]) -> Result<(), String> {
        let image: Image = leds.try_into().map_err(|_| "La souris a trois lumières.")?;
        let mut i = self.partage.image.lock().unwrap();
        if *i != image {
            *i = image;
            if !self.partage.a_peindre.swap(true, Ordering::SeqCst) {
                let _ = self.ordres.send(Ordre::Peindre);
            }
        }
        Ok(())
    }
    fn regler_souris(&mut self, r: &ReglagesSouris, palier: usize) -> Result<(), String> {
        self.ordres.send(Ordre::Regler(Box::new(r.clone()), palier)).map_err(|_| "Le pilote de la souris s'est arrêté. Relance CinnaSync.".into())
    }
    fn precision(&mut self, active: bool) {
        let _ = self.ordres.send(Ordre::Precision(active));
    }
    fn veille_du_pc(&mut self, dort: bool) {
        if dort {
            self.rendre(true);
        } else {
            let _ = self.ordres.send(Ordre::Reveil);
        }
    }
    fn rendre_la_main(&mut self) -> Result<(), String> {
        self.rendre(false);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reglages_souris::Action;

    /// Une fausse clé : répond à la liste, note tout ce qu'elle reçoit.
    struct FausseCle {
        pid: u16,
        souris_eveillee: bool,
        debranchee: bool,
        recu: Vec<Vec<u8>>,
    }

    impl FausseCle {
        fn nouvelle(pid: u16) -> FausseCle {
            FausseCle { pid, souris_eveillee: true, debranchee: false, recu: Vec::new() }
        }
        /// Les commandes reçues : cible, base, puis les octets utiles.
        fn lu(&mut self) -> Vec<Vec<u8>> {
            std::mem::take(&mut self.recu)
        }
    }

    impl Lien for FausseCle {
        fn echanger(&mut self, t: &Trame) -> Result<Vec<u8>, Panne> {
            if self.debranchee {
                return Err(Panne::Perdu("débranchée".into()));
            }
            let o = t.octets();
            self.recu.push([&[o[1], o[3]], &o[4..]].concat());
            if o[3] == 1 && o[1] != 0 && !self.souris_eveillee {
                return Err(Panne::Muet);
            }
            let mut r = vec![0u8; 64];
            if o[1] == 0 && o[4..] == [0x08, 0x00, 0x24] {
                r[5] = 1;
                r[7] = 1;
                r[8..16].copy_from_slice(&[0x1c, 0x1b, 0, 0, self.pid as u8, (self.pid >> 8) as u8, 1, 4]);
            }
            if o[4..] == [0x02, 0x0f] {
                r[5..7].copy_from_slice(&770u16.to_le_bytes());
            }
            Ok(r)
        }
    }

    fn voulu() -> Voulu {
        Voulu { souris: ReglagesSouris::default(), palier: 1, precision: false }
    }

    const ROUGE: Image = [Rgb(255, 0, 0); 3];
    const MATERIEL_CLE: [u8; 6] = [0, 2, 1, 3, 0, 1];

    #[test]
    fn mauvaise_souris_rien_ne_lui_est_envoye_et_la_cle_est_rendue() {
        let mut l = FausseCle::nouvelle(0x2b43);
        let e = chercher_souris(&mut l, [1, 2, 3, 4]).unwrap_err();
        assert!(matches!(&e, Arret::MauvaiseSouris(m) if m.contains("2B43")), "{e:?}");
        let lu = l.lu();
        assert!(lu.iter().all(|t| t[0] == 0), "rien ne doit partir vers la souris : {lu:02x?}");
        assert_eq!(lu.last().unwrap(), &MATERIEL_CLE);
    }

    #[test]
    fn bonne_souris_trouvee_dans_l_ordre_d_openlinkhub() {
        let mut l = FausseCle::nouvelle(PID_NIGHTSWORD);
        assert_eq!(chercher_souris(&mut l, [1, 2, 3, 4]), Ok(1));
        assert_eq!(
            l.lu(),
            [
                &[0, 1, 0x1b, 1, 1, 2, 3, 4][..],
                &[0, 2, 1, 3, 0, 2],
                &[0, 2, 5, 1, 0x24],
                &[0, 2, 0x0d, 0, 0x24],
                &[0, 2, 9, 0, 0x24],
                &[0, 2, 8, 0, 0x24],
                &[0, 2, 5, 1],
            ]
        );
    }

    #[test]
    fn endormie_la_souris_garde_sa_batterie() {
        let p = Partage { vue: Mutex::new(Vue { pilotage: Pilotage::Ok, etat: String::new(), batterie: Some(84) }), image: Mutex::new([Rgb::NOIR; NB_LED]), a_peindre: AtomicBool::new(false), boutons_vus: AtomicU16::new(0) };
        let lue = || p.vue.lock().unwrap().batterie;
        p.dire(Pilotage::Attente, "Endormie");
        assert_eq!(lue(), Some(84));
        p.dire(Pilotage::Erreur, "Débranchée");
        assert_eq!(lue(), None);
    }

    #[test]
    fn premiere_connexion_puis_seulement_ce_qui_change() {
        let t = Instant::now();
        let mut m = Memoire::default();
        let mut c = Conversation::nouvelle(FausseCle::nouvelle(PID_NIGHTSWORD), 1, t);
        let mut v = voulu();
        c.tour(&v, ROUGE, &mut m, t).unwrap();
        let lu = c.lien.lu();
        assert!(c.eveillee && c.batterie == Some(77));
        assert_eq!(lu[0], [1, 1, 0x12]);
        assert_eq!((&lu[1][..4], &lu[2][..], &lu[3][..]), (&[1, 1, 0x1b, 1][..], &[1, 1, 2, 0x13][..], &[1, 1, 1, 3, 0, 2][..]));
        assert_eq!(lu[4..6], [vec![1, 1, 2, 0x0f], vec![1, 1, 0x0d, 0, 1]]);
        // Sans choix de l'utilisateur, aucun réglage de capteur, de veille ou de fréquence.
        assert_eq!(lu[6], [1, 1, 1, 0x20, 0, 0x20, 3]);
        assert_eq!(lu[7..10].iter().map(|t| t[2]).collect::<Vec<_>>(), [0x0d, 6, 5]);
        assert_eq!(lu[10][2..4], [6, 0]);
        assert_eq!(lu.len(), 11);

        c.tour(&v, ROUGE, &mut m, t).unwrap();
        assert!(c.lien.lu().is_empty());
        v.precision = true;
        v.souris.hauteur = Some(2);
        v.souris.veille = Some(5);
        c.tour(&v, ROUGE, &mut m, t).unwrap();
        let lu = c.lien.lu();
        assert_eq!(lu[..2], [vec![1, 1, 1, 6, 0, 2], vec![1, 1, 1, 0x20, 0, 0x90, 1]]);
        assert_eq!((lu.len(), m.veille), (5, Some(5)));
        v.souris.boutons[5] = Action::Rien;
        c.tour(&v, ROUGE, &mut m, t).unwrap();
        assert_eq!(c.lien.lu()[1], [1, 1, 6, 1, 11, 0, 0, 0, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1]);
    }

    #[test]
    fn couleurs_vingt_fois_par_seconde_au_plus() {
        let t = Instant::now();
        let mut m = Memoire::default();
        let mut c = Conversation::nouvelle(FausseCle::nouvelle(PID_NIGHTSWORD), 1, t);
        c.tour(&voulu(), ROUGE, &mut m, t).unwrap();
        c.lien.lu();
        for ms in 1..=1000u64 {
            let image = [Rgb((ms % 256) as u8, 1, 1); 3];
            c.tour(&voulu(), image, &mut m, t + Duration::from_millis(ms)).unwrap();
        }
        let n = c.lien.lu().len();
        assert!((19..=20).contains(&n), "{n} écritures");
    }

    #[test]
    fn frequence_envoyee_une_fois_aux_deux_puis_reconnexion() {
        let t = Instant::now();
        let mut m = Memoire { frequence: Some(4), veille: None };
        let mut c = Conversation::nouvelle(FausseCle::nouvelle(PID_NIGHTSWORD), 1, t);
        let mut v = voulu();
        v.souris.frequence = Some(4); // déjà dans la souris
        assert!(matches!(c.tour(&v, ROUGE, &mut m, t), Ok(Tour::Attendre(_))));
        c.lien.lu();
        v.souris.frequence = Some(5);
        assert_eq!(c.tour(&v, ROUGE, &mut m, t), Ok(Tour::Reconnecter));
        assert_eq!(c.lien.lu(), [[1, 1, 1, 1, 0, 5], [0, 2, 1, 1, 0, 5]]);
        assert_eq!(m.frequence, Some(5));
    }

    #[test]
    fn souris_endormie_on_l_appelle_doucement_puis_on_redit_tout() {
        let t = Instant::now();
        let mut m = Memoire::default();
        let mut c = Conversation::nouvelle(FausseCle::nouvelle(PID_NIGHTSWORD), 1, t);
        c.lien.souris_eveillee = false;
        for s in 0..6 {
            c.tour(&voulu(), ROUGE, &mut m, t + Duration::from_secs(s)).unwrap();
        }
        assert_eq!(c.lien.lu(), vec![[1, 1, 0x12]; 3]);
        c.lien.souris_eveillee = true;
        c.tour(&voulu(), ROUGE, &mut m, t + Duration::from_secs(6)).unwrap();
        assert!(c.eveillee && c.lien.lu().len() == 11);
        // Elle s'endort : deux silences suffisent, puis tout repart au réveil.
        c.lien.souris_eveillee = false;
        c.tour(&voulu(), ROUGE, &mut m, t + Duration::from_secs(10)).unwrap();
        assert!(!c.eveillee && c.applique.is_none());
        c.lien.souris_eveillee = true;
        c.lien.lu();
        c.presence(true, t + Duration::from_secs(11));
        c.tour(&voulu(), ROUGE, &mut m, t + Duration::from_secs(11)).unwrap();
        assert_eq!(c.lien.lu().len(), 11);
        c.tour(&voulu(), ROUGE, &mut m, t + Duration::from_secs(21)).unwrap();
        assert!(c.lien.lu().iter().any(|t| *t == [1, 1, 1, 3, 0, 2]), "tout est redit dix secondes après");
    }

    #[test]
    fn rendre_la_main_a_la_souris_puis_a_la_cle() {
        let t = Instant::now();
        let mut c = Conversation::nouvelle(FausseCle::nouvelle(PID_NIGHTSWORD), 1, t);
        c.tour(&voulu(), ROUGE, &mut Memoire::default(), t).unwrap();
        c.lien.lu();
        c.rendre(Duration::ZERO);
        assert_eq!(c.lien.lu(), [[1, 1, 1, 3, 0, 1], MATERIEL_CLE]);
    }

    #[test]
    fn cle_debranchee() {
        let t = Instant::now();
        let mut c = Conversation::nouvelle(FausseCle::nouvelle(PID_NIGHTSWORD), 1, t);
        c.lien.debranchee = true;
        assert!(matches!(c.tour(&voulu(), ROUGE, &mut Memoire::default(), t), Err(Panne::Perdu(_))));
    }

    /// Les vrais fils, sur un PC sans clé : un message clair, et un arrêt rapide.
    #[test]
    fn sans_cle_un_message_et_un_arret_propre() {
        if trouver_cle().is_ok() {
            return; // ne jamais toucher à une vraie souris depuis un test
        }
        let journal = std::env::temp_dir().join(format!("cinnasync-essai-{}.log", std::process::id()));
        let (tx, _rx) = channel();
        let mut p = PiloteSouris::demarrer(&ReglagesSouris::default(), 1, tx, journal.clone());
        let attendre = |p: &PiloteSouris, voulu| {
            let debut = Instant::now();
            while p.pilotage() != Some(voulu) {
                assert!(debut.elapsed() < Duration::from_secs(3), "{}", p.etat());
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        attendre(&p, Pilotage::Non);
        p.regler_souris(&ReglagesSouris { pilotee: true, ..Default::default() }, 1).unwrap();
        attendre(&p, Pilotage::Erreur);
        assert!(p.etat().contains("pas branchée"));
        p.veille_du_pc(true);
        p.veille_du_pc(false);
        let debut = Instant::now();
        p.rendre_la_main().unwrap();
        assert!(debut.elapsed() < Duration::from_secs(1));
        let _ = std::fs::remove_file(journal);
    }
}
