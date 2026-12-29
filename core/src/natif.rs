//! Les claviers et le VIRTUOSO MAX pilotés sans iCUE.
//!
//! Rien n'est ouvert ni envoyé tant que l'utilisateur n'a pas choisi de se passer d'iCUE, ni
//! tant qu'iCUE tourne : un seul programme à la fois pilote un appareil. Chaque appareil a un
//! fil qui lui parle et un fil qui l'écoute ; l'interface ne les attend jamais.

use crate::appareil::{Genre, Source, Suivi};
use crate::casque::{self, Cible};
use crate::claviers;
use crate::commandes::Commande;
use crate::couleur::Rgb;
use crate::hid::{self, Interface};
use crate::k100;
use crate::lien::{insister, Hid, Lien, Panne};
use crate::{journaux, securite};
use crate::ram;
use crate::reglages_appareil::{ReglagesAppareil, Son};
use crate::reglages_souris::{Action, Media};
use crate::souris::Trame;
use crate::touches_g::{self, Message};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RYTHME: Duration = Duration::from_millis(50);
const NOUVEL_ESSAI: Duration = Duration::from_secs(4);
/// Entre deux appels à un casque éteint.
const APPEL: Duration = Duration::from_secs(2);
/// Silences de suite avant de croire l'appareil éteint.
const SILENCES: u8 = 3;
const LIGNES_JOURNAL: usize = 3000;
pub const FERMER_ICUE: &str = "iCUE est encore ouvert : clic droit sur son icône près de l'horloge, puis Quitter.";

/// Ce qu'une famille d'appareils sait dire. Les trames viennent de `k100`, `claviers` et `casque`.
trait Engin: Send + 'static {
    /// Le même appareil peut porter plusieurs numéros, selon ses interrupteurs ou sa couleur.
    fn pids(&self) -> &'static [u16];
    fn modele(&self) -> &'static str;
    fn genre(&self) -> Genre;
    fn battement(&self) -> Duration;
    /// Une fois, à l'ouverture : la clé, avant l'appareil qui est derrière.
    fn ouvrir(&mut self, _l: &mut dyn Lien) -> Result<(), Panne> {
        Ok(())
    }
    /// Rend `false` s'il est éteint.
    fn saluer(&mut self, l: &mut dyn Lien) -> Result<bool, Panne>;
    /// Rend la batterie, si l'appareil en a une.
    fn entretenir(&mut self, l: &mut dyn Lien) -> Result<Option<u8>, Panne>;
    fn couleurs(&self, leds: &[Rgb]) -> Vec<Trame>;
    /// Ce qui a changé depuis `avant`. `None` : tout est à redire.
    fn regler(&self, avant: Option<&ReglagesAppareil>, r: &ReglagesAppareil) -> Vec<Trame>;
    fn rendre(&self) -> Vec<Trame>;
    fn entendre(&mut self) -> Box<dyn FnMut(&[u8], &Sorties) + Send>;
}

/// Là où part ce que dit un appareil.
struct Sorties {
    touches: Sender<Message>,
    ordres: Sender<Ordre>,
}

enum Ordre {
    Trames(Vec<Trame>),
    Batterie(u8),
    Note(&'static str),
    Presence(bool),
    EcouteFinie,
    /// Rend la main ; `true` = jusqu'au réveil du PC, `false` = pour de bon.
    Rendre(bool, Sender<()>),
    Reveil,
}

// ------------------------------------------------------------------ clavier

struct Clavier(Vec<k100::Led>);

impl Engin for Clavier {
    fn pids(&self) -> &'static [u16] {
        &k100::PIDS
    }
    fn modele(&self) -> &'static str {
        k100::MODELE
    }
    fn genre(&self) -> Genre {
        Genre::Clavier
    }
    fn battement(&self) -> Duration {
        Duration::from_secs(20)
    }
    fn saluer(&mut self, l: &mut dyn Lien) -> Result<bool, Panne> {
        l.echanger(&k100::mode_logiciel())?;
        l.echanger(&k100::ouvrir_led())?;
        std::thread::sleep(Duration::from_millis(500));
        l.echanger(&k100::demander_firmware())?;
        for t in k100::pleine_luminosite().iter().chain(&k100::verrou(false)) {
            l.echanger(t)?;
        }
        Ok(true)
    }
    fn entretenir(&mut self, l: &mut dyn Lien) -> Result<Option<u8>, Panne> {
        l.echanger(&k100::battement()).map(|_| None)
    }
    fn couleurs(&self, leds: &[Rgb]) -> Vec<Trame> {
        vec![k100::couleurs(&self.0, leds)]
    }
    fn regler(&self, avant: Option<&ReglagesAppareil>, r: &ReglagesAppareil) -> Vec<Trame> {
        let prises = |r: &ReglagesAppareil| r.touches_g.iter().filter(|(_, a)| **a != Action::Normal).map(|(g, _)| *g).collect::<Vec<u8>>();
        let p = prises(r);
        if avant.is_some_and(|a| prises(a) == p) { Vec::new() } else { k100::roles(&p).into() }
    }
    fn rendre(&self) -> Vec<Trame> {
        securite::retour(k100::PIDS[0], 0)
    }
    fn entendre(&mut self) -> Box<dyn FnMut(&[u8], &Sorties) + Send> {
        ecouter_clavier(true)
    }
}

/// Touches G du K100, cadenas et molette. Les cousins n'ont pas les premières.
fn ecouter_clavier(touches_g: bool) -> Box<dyn FnMut(&[u8], &Sorties) + Send> {
    let (mut g_avant, mut verrou_avant, mut verrouille) = (0u8, false, false);
    Box::new(move |d, s| match k100::lire_evenement(d) {
        Some(k100::Evenement::Touches { g, verrou }) => {
            for n in (0..k100::NB_G).filter(|n| touches_g && (g ^ g_avant) >> n & 1 == 1) {
                let _ = s.touches.send(Message::Touche(k100::MODELE.into(), n + 1, g >> n & 1 == 1));
            }
            if verrou && !verrou_avant {
                verrouille = !verrouille;
                let _ = s.ordres.send(Ordre::Note(if verrouille { "! cadenas : touche Windows coupée" } else { "! cadenas : touche Windows rendue" }));
                let _ = s.ordres.send(Ordre::Trames(k100::verrou(verrouille).into()));
            }
            (g_avant, verrou_avant) = (g, verrou);
        }
        Some(k100::Evenement::Molette { droite }) => crate::touches::media(if droite { Media::VolumePlus } else { Media::VolumeMoins }),
        None => {}
    })
}

/// Un cousin du K100 : le même langage, réglé par sa ligne dans `claviers::MODELES`.
struct Cousin(&'static claviers::Modele, Vec<k100::Led>);

impl Engin for Cousin {
    fn pids(&self) -> &'static [u16] {
        self.0.pids
    }
    fn modele(&self) -> &'static str {
        self.0.nom
    }
    fn genre(&self) -> Genre {
        Genre::Clavier
    }
    fn battement(&self) -> Duration {
        Duration::from_secs(20)
    }
    fn saluer(&mut self, l: &mut dyn Lien) -> Result<bool, Panne> {
        l.echanger(&k100::mode_logiciel())?;
        l.echanger(&self.0.ouvrir_led())?;
        std::thread::sleep(Duration::from_millis(500));
        l.echanger(&k100::demander_firmware())?;
        for t in self.0.pleine_luminosite().iter().chain(&k100::verrou(false)) {
            l.echanger(t)?;
        }
        Ok(true)
    }
    fn entretenir(&mut self, l: &mut dyn Lien) -> Result<Option<u8>, Panne> {
        if self.0.battement {
            l.echanger(&k100::battement())?;
        }
        Ok(None)
    }
    fn couleurs(&self, leds: &[Rgb]) -> Vec<Trame> {
        self.0.couleurs(&self.1, leds)
    }
    fn regler(&self, _avant: Option<&ReglagesAppareil>, _r: &ReglagesAppareil) -> Vec<Trame> {
        Vec::new()
    }
    fn rendre(&self) -> Vec<Trame> {
        securite::retour(k100::PIDS[0], 0)
    }
    fn entendre(&mut self) -> Box<dyn FnMut(&[u8], &Sorties) + Send> {
        ecouter_clavier(false)
    }
}

// ------------------------------------------------------------------ casque

struct Casque;

impl Engin for Casque {
    fn pids(&self) -> &'static [u16] {
        &[casque::PID]
    }
    fn modele(&self) -> &'static str {
        casque::MODELE
    }
    fn genre(&self) -> Genre {
        Genre::Casque
    }
    fn battement(&self) -> Duration {
        Duration::from_secs(10)
    }
    fn ouvrir(&mut self, l: &mut dyn Lien) -> Result<(), Panne> {
        l.echanger(&casque::demander_firmware(Cible::Cle))?;
        l.echanger(&casque::mode_logiciel(Cible::Cle)).map(|_| ())
    }
    fn saluer(&mut self, l: &mut dyn Lien) -> Result<bool, Panne> {
        match l.echanger(&casque::battement(Cible::Casque)) {
            Err(Panne::Muet) => return Ok(false),
            r => r?,
        };
        // OpenLinkHub laisse une seconde au casque pour se réveiller.
        std::thread::sleep(Duration::from_secs(1));
        l.echanger(&casque::demander_firmware(Cible::Casque))?;
        l.echanger(&casque::mode_logiciel(Cible::Casque))?;
        l.echanger(&casque::ouvrir_led())?;
        for t in casque::depart() {
            l.echanger(&t)?;
        }
        Ok(true)
    }
    fn entretenir(&mut self, l: &mut dyn Lien) -> Result<Option<u8>, Panne> {
        l.echanger(&casque::battement(Cible::Cle))?;
        l.echanger(&casque::battement(Cible::Casque))?;
        l.echanger(&casque::demander_batterie()).map(|r| casque::lire_batterie(&r))
    }
    fn couleurs(&self, leds: &[Rgb]) -> Vec<Trame> {
        vec![casque::couleurs(leds)]
    }
    fn regler(&self, avant: Option<&ReglagesAppareil>, r: &ReglagesAppareil) -> Vec<Trame> {
        crate::micro::regler_son(r.son.son_micro);
        if avant.is_some_and(|a| a.son.son_micro != r.son.son_micro) {
            // Pour l'entendre en le choisissant.
            crate::micro::jouer(false);
        }
        if avant.is_some_and(|a| a.son == r.son) { Vec::new() } else { casque::regler(&r.son) }
    }
    fn rendre(&self) -> Vec<Trame> {
        securite::retour(casque::PID, 0)
    }
    fn entendre(&mut self) -> Box<dyn FnMut(&[u8], &Sorties) + Send> {
        Box::new(|d, s| match casque::lire_evenement(d) {
            Some(casque::Evenement::Batterie(b)) => drop(s.ordres.send(Ordre::Batterie(b))),
            Some(casque::Evenement::Presence(la)) => drop(s.ordres.send(Ordre::Presence(la))),
            Some(casque::Evenement::Micro) => crate::micro::appuyer(),
            None => {}
        })
    }
}

// ------------------------------------------------------------------ journal

/// Les échanges, pour comprendre à distance ce qui ne va pas. Reste sur le PC.
#[derive(Clone)]
struct Journal(Arc<Mutex<Carnet>>);

#[derive(Default)]
struct Carnet {
    fichier: Option<File>,
    lignes: usize,
    /// Une même ligne répétée ne s'écrit qu'une fois.
    derniere: String,
}

impl Journal {
    fn ecrire(&self, qui: &str, quoi: &str) {
        let mut j = self.0.lock().unwrap();
        let ligne = format!("{qui} {quoi}");
        if j.lignes < LIGNES_JOURNAL && j.derniere != ligne {
            j.lignes += 1;
            if let Some(f) = &mut j.fichier {
                let _ = writeln!(f, "{}  {ligne}", journaux::heure());
            }
            j.derniere = ligne;
        }
    }
}

fn hexa(o: &[u8]) -> String {
    let fin = o.iter().rposition(|x| *x != 0).map_or(0, |i| i + 1);
    o[..fin.min(48)].iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ")
}

struct Suivie<'a> {
    lien: &'a mut dyn Lien,
    journal: &'a Journal,
    qui: &'a str,
}

impl Lien for Suivie<'_> {
    fn echanger(&mut self, t: &Trame) -> Result<Vec<u8>, Panne> {
        let r = self.lien.echanger(t);
        // Battements et batterie reviennent sans cesse, et remplissaient le journal en quelques heures.
        if r.is_ok() && matches!(t.octets().get(2..), Some([0x12, ..] | [0x02, 0x0f, ..])) {
            return r;
        }
        let reponse = r.as_ref().map_or_else(|e| format!("{e:?}"), |r| hexa(r));
        self.journal.ecrire(self.qui, &format!("> {}\n                < {reponse}", hexa(t.octets())));
        r
    }
}

// ------------------------------------------------------------------ fil d'un appareil

/// Ce que l'interface voit et demande.
struct Etat {
    /// Branché, donc à montrer.
    branche: bool,
    pret: bool,
    message: String,
    batterie: Option<u8>,
    leds: Vec<Rgb>,
    reglages: ReglagesAppareil,
}

struct Poste {
    modele: &'static str,
    genre: Genre,
    ids: Vec<u32>,
    positions: Vec<[f32; 2]>,
    touches_g: u8,
    etat: Arc<Mutex<Etat>>,
    ordres: Sender<Ordre>,
}

/// De quoi rendre la main si l'appli plante.
static URGENCE: Mutex<Vec<Interface>> = Mutex::new(Vec::new());

/// À appeler quand l'appli plante.
pub fn rendre_en_urgence() {
    // `try_lock` : le fil qui plante tient peut-être déjà ce verrou.
    let Ok(ouverts) = URGENCE.try_lock().map(|mut u| std::mem::take(&mut *u)) else { return };
    for i in ouverts {
        if securite::rendre(&i, 0).is_ok() {
            securite::rendue(i.pid);
        }
    }
}

struct Ouvert {
    lien: Box<dyn Lien + Send>,
    fin_ecoute: Arc<AtomicBool>,
    cle_prete: bool,
    eveille: bool,
    silences: u8,
    peint: Option<Vec<Rgb>>,
    regle: Option<ReglagesAppareil>,
    prochain_battement: Instant,
    prochain_appel: Instant,
}

struct Fil<E: Engin> {
    engin: E,
    etat: Arc<Mutex<Etat>>,
    touches: Sender<Message>,
    vers_moi: Sender<Ordre>,
    journal: Journal,
    ouvert: Option<Ouvert>,
    prochain_essai: Instant,
    pc_endormi: bool,
}

impl<E: Engin> Fil<E> {
    fn boucle(mut self, rx: Receiver<Ordre>) {
        loop {
            let attente = self.avancer();
            match rx.recv_timeout(attente) {
                Ok(Ordre::Rendre(jusqu_au_reveil, fait)) => {
                    self.rendre();
                    self.pc_endormi = jusqu_au_reveil;
                    let _ = fait.send(());
                    if !jusqu_au_reveil {
                        return;
                    }
                }
                Ok(Ordre::Reveil) => {
                    self.pc_endormi = false;
                    self.prochain_essai = Instant::now() + NOUVEL_ESSAI;
                }
                Ok(Ordre::EcouteFinie) => self.lacher("débranché"),
                Ok(Ordre::Note(n)) => self.journal.ecrire(self.engin.modele(), n),
                Ok(Ordre::Batterie(b)) => self.etat.lock().unwrap().batterie = Some(b),
                Ok(Ordre::Presence(la)) => {
                    self.journal.ecrire(self.engin.modele(), if la { "! allumé" } else { "! éteint" });
                    if let Some(o) = &mut self.ouvert {
                        // Même s'il semblait allumé : il a pu redémarrer entre-temps.
                        o.endormir();
                    }
                }
                Ok(Ordre::Trames(t)) => {
                    for t in t {
                        self.dire(&t);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return self.rendre(),
            }
        }
    }

    /// Fait ce qu'il y a à faire et dit combien de temps attendre.
    fn avancer(&mut self) -> Duration {
        if self.pc_endormi {
            return NOUVEL_ESSAI;
        }
        let t = Instant::now();
        if t >= self.prochain_essai {
            self.prochain_essai = t + NOUVEL_ESSAI;
            if icue_ouvert() {
                // iCUE reprend l'appareil : on se retire sans rien lui envoyer.
                self.lacher(FERMER_ICUE);
                self.engin.pids().iter().for_each(|p| securite::rendue(*p));
            } else if self.ouvert.is_none() {
                match self.ouvrir() {
                    Ok(Some(o)) => self.ouvert = Some(o),
                    Ok(None) => self.lacher("débranché"),
                    Err(e) => self.montrer(true, false, &e),
                }
            }
        }
        let Some(o) = &mut self.ouvert else { return Duration::from_millis(500) };
        let mut lien = Suivie { lien: &mut *o.lien, journal: &self.journal, qui: self.engin.modele() };
        if !o.eveille {
            if t < o.prochain_appel {
                return RYTHME.max(o.prochain_appel - t).min(Duration::from_millis(500));
            }
            o.prochain_appel = t + APPEL;
            let ouvert = if o.cle_prete { Ok(()) } else { self.engin.ouvrir(&mut lien) };
            o.cle_prete = ouvert.is_ok();
            match ouvert.and_then(|_| self.engin.saluer(&mut lien)) {
                Ok(true) => {
                    o.eveille = true;
                    o.prochain_battement = Instant::now();
                    self.montrer(true, true, "Piloté par CinnaSync");
                }
                Ok(false) | Err(Panne::Muet) => self.montrer(true, false, "Éteint ou endormi"),
                Err(Panne::Perdu(e)) => self.lacher(&e),
            }
            return RYTHME;
        }
        if t >= o.prochain_battement {
            o.prochain_battement = t + self.engin.battement();
            let r = self.engin.entretenir(&mut lien);
            if let Ok(Some(b)) = r {
                self.etat.lock().unwrap().batterie = Some(b);
            }
            self.juger(r.map(|_| ()));
        }
        let (leds, reglages) = {
            let e = self.etat.lock().unwrap();
            (e.leds.clone(), e.reglages.clone())
        };
        let Some(o) = &self.ouvert else { return RYTHME };
        if o.eveille && o.regle.as_ref() != Some(&reglages) {
            let trames = self.engin.regler(o.regle.as_ref(), &reglages);
            let tout_dit = trames.iter().all(|t| self.dire(t));
            if let Some(o) = self.ouvert.as_mut().filter(|_| tout_dit) {
                o.regle = Some(reglages);
            }
        }
        if let Some(o) = self.ouvert.as_mut().filter(|o| o.eveille && !leds.is_empty() && o.peint.as_ref() != Some(&leds)) {
            // Vingt fois par seconde : sans passer par le journal.
            let trames = self.engin.couleurs(&leds);
            let r = trames.iter().try_for_each(|t| o.lien.echanger(t).map(|_| ()));
            if r.is_ok() {
                if o.peint.is_none() {
                    self.journal.ecrire(self.engin.modele(), &format!("> {} (premières couleurs)", hexa(trames[0].octets())));
                }
                o.peint = Some(leds);
            } else {
                self.journal.ecrire(self.engin.modele(), &format!("couleurs : {r:?}"));
            }
            self.juger(r);
        }
        RYTHME
    }

    /// Un silence isolé n'est pas grave, plusieurs de suite et l'appareil dort.
    fn juger(&mut self, r: Result<(), Panne>) {
        let Some(o) = &mut self.ouvert else { return };
        match r {
            Ok(()) => o.silences = 0,
            Err(Panne::Muet) => {
                o.silences += 1;
                if o.silences >= SILENCES {
                    o.endormir();
                    self.montrer(true, false, "Éteint ou endormi");
                }
            }
            Err(Panne::Perdu(e)) => self.lacher(&e),
        }
    }

    /// Rend `false` si la trame n'est pas passée.
    fn dire(&mut self, t: &Trame) -> bool {
        let Some(o) = self.ouvert.as_mut().filter(|o| o.eveille) else { return false };
        let r = Suivie { lien: &mut *o.lien, journal: &self.journal, qui: self.engin.modele() }.echanger(t).map(|_| ());
        let bien = r.is_ok();
        self.juger(r);
        bien
    }

    fn montrer(&self, branche: bool, pret: bool, message: &str) {
        let mut e = self.etat.lock().unwrap();
        if e.message != message {
            self.journal.ecrire(self.engin.modele(), message);
            e.message = message.into();
        }
        (e.branche, e.pret) = (branche, pret);
        if !pret {
            e.batterie = None;
        }
    }

    /// `None` : l'appareil n'est pas branché.
    fn ouvrir(&mut self) -> Result<Option<Ouvert>, String> {
        let inventaire = hid::inventaire()?;
        let chercher = |usage: u16| {
            inventaire.corsair.iter().find(|i| self.engin.pids().contains(&i.pid) && i.rapports.as_ref().is_some_and(|r| (r.usage_page, r.usage) == (0xff42, usage))).cloned()
        };
        let (Some(commandes), Some(ecoute)) = (chercher(1), chercher(2)) else {
            let la = inventaire.corsair.iter().any(|i| self.engin.pids().contains(&i.pid));
            return if la { Err("Branché, mais Windows ne le montre pas en entier : rebranche-le.".into()) } else { Ok(None) };
        };
        let lien = Hid::ouvrir(&commandes, true)?;
        let mut oreille = Hid::ouvrir(&ecoute, false)?;
        securite::prise(commandes.pid, 0);
        URGENCE.lock().unwrap_or_else(|e| e.into_inner()).push(commandes);
        let fin_ecoute = Arc::new(AtomicBool::new(false));
        let (fin, journal, qui) = (fin_ecoute.clone(), self.journal.clone(), self.engin.modele());
        let sorties = Sorties { touches: self.touches.clone(), ordres: self.vers_moi.clone() };
        let mut entendre = self.engin.entendre();
        std::thread::Builder::new()
            .name("ecoute".into())
            .spawn(move || {
                let mut genres = std::collections::HashSet::new();
                while !fin.load(Ordering::SeqCst) {
                    match oreille.lire(200) {
                        Ok(d) => {
                            // Un exemple de chaque sorte d'annonce suffit, et pas les touches : ce
                            // journal ne doit pas dire ce que l'utilisateur tape.
                            if d.get(1) != Some(&2) && genres.insert(d.get(..4).map(<[u8]>::to_vec)) {
                                journal.ecrire(qui, &format!("? {}", hexa(&d)));
                            }
                            entendre(&d, &sorties);
                        }
                        Err(Panne::Muet) => {}
                        Err(Panne::Perdu(_)) => {
                            if !fin.load(Ordering::SeqCst) {
                                let _ = sorties.ordres.send(Ordre::EcouteFinie);
                            }
                            return;
                        }
                    }
                }
            })
            .map_err(|e| format!("Écoute impossible : {e}"))?;
        let t = Instant::now();
        Ok(Some(Ouvert { lien: Box::new(lien), fin_ecoute, cle_prete: false, eveille: false, silences: 0, peint: None, regle: None, prochain_battement: t, prochain_appel: t }))
    }

    fn lacher(&mut self, pourquoi: &str) {
        if self.ouvert.take().is_some() {
            let pids = self.engin.pids();
            URGENCE.lock().unwrap_or_else(|e| e.into_inner()).retain(|i| !pids.contains(&i.pid));
            let _ = self.touches.send(Message::ToutRelacher);
        }
        self.montrer(pourquoi != "débranché", false, pourquoi);
    }

    fn rendre(&mut self) {
        if let Some(o) = &mut self.ouvert {
            let mut lien = Suivie { lien: &mut *o.lien, journal: &self.journal, qui: self.engin.modele() };
            let mut bien = true;
            for t in self.engin.rendre() {
                bien &= insister(&mut lien, &t).is_ok();
            }
            if bien {
                self.engin.pids().iter().for_each(|p| securite::rendue(*p));
            }
            self.lacher("Rendu à ses réglages internes");
        }
    }
}

impl Ouvert {
    fn endormir(&mut self) {
        (self.eveille, self.silences, self.peint, self.regle) = (false, 0, None, None);
        self.prochain_appel = Instant::now();
    }
}

impl Drop for Ouvert {
    fn drop(&mut self) {
        self.fin_ecoute.store(true, Ordering::SeqCst);
    }
}

pub fn icue_ouvert() -> bool {
    programme_ouvert("icue.exe")
}

pub fn programme_ouvert(nom: &str) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut p: PROCESSENTRY32W = std::mem::zeroed();
        p.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut encore = Process32FirstW(h, &mut p) != 0;
        let mut vu = false;
        while encore && !vu {
            let fin = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            vu = String::from_utf16_lossy(&p.szExeFile[..fin]).eq_ignore_ascii_case(nom);
            encore = Process32NextW(h, &mut p) != 0;
        }
        CloseHandle(h);
        vu
    }
}

// ------------------------------------------------------------------ source

pub struct Natif {
    postes: Vec<Poste>,
    touches: Sender<Message>,
    journal: Journal,
    reglages: BTreeMap<String, ReglagesAppareil>,
    prochain_tour: Instant,
    /// Ce qui était branché au dernier tour.
    branches: Vec<u16>,
    inconnus: Vec<String>,
}

impl Natif {
    pub fn demarrer(commandes: Sender<Commande>, journal: &Path) -> Natif {
        journaux::tourner(journal);
        let journal = Journal(Arc::new(Mutex::new(Carnet { fichier: File::create(journal).ok(), ..Carnet::default() })));
        let touches = touches_g::demarrer(commandes);
        let leds = k100::leds();
        let (ids, positions) = leds.iter().map(|l| (l.id, l.position)).unzip();
        let clavier = Poste { touches_g: k100::NB_G, ..lancer(Clavier(leds), ids, positions, &touches, &journal) };
        // Mêmes numéros que dans iCUE, pour garder les couleurs déjà peintes.
        let casque = lancer(Casque, (1..=casque::NB_LED as u32).map(|i| (6 << 16) + i).collect(), Vec::new(), &touches, &journal);
        ram::SANS_ICUE.store(true, Ordering::SeqCst);
        Natif { postes: vec![clavier, casque], touches, journal, reglages: BTreeMap::new(), prochain_tour: Instant::now(), branches: Vec::new(), inconnus: Vec::new() }
    }

    /// Regarde ce qui est branché. Un clavier connu a son fil dès qu'on le voit la première fois.
    fn faire_le_tour(&mut self) {
        if Instant::now() < self.prochain_tour {
            return;
        }
        self.prochain_tour = Instant::now() + NOUVEL_ESSAI;
        let branches = hid::branches();
        if branches == self.branches {
            return;
        }
        for m in branches.iter().filter_map(|p| claviers::modele(*p)) {
            if self.postes.iter().all(|p| p.modele != m.nom) {
                let leds = m.leds();
                let (ids, positions) = leds.iter().map(|l| (l.id, l.position)).unzip();
                let poste = lancer(Cousin(m, leds), ids, positions, &self.touches, &self.journal);
                poste.etat.lock().unwrap().reglages = self.reglages.get(m.nom).cloned().unwrap_or_default();
                self.postes.push(poste);
            }
        }
        self.inconnus = inconnus(&branches, &hid::inventaire().unwrap_or_default().corsair);
        self.branches = branches;
    }

    fn ordonner(&self, ordre: impl Fn() -> Ordre) {
        self.postes.iter().for_each(|p| drop(p.ordres.send(ordre())));
    }

    fn rendre(&self, jusqu_au_reveil: bool) {
        let (tx, fait) = channel();
        self.ordonner(|| Ordre::Rendre(jusqu_au_reveil, tx.clone()));
        drop(tx);
        let fin = Instant::now() + Duration::from_secs(4);
        for _ in &self.postes {
            let _ = fait.recv_timeout(fin.saturating_duration_since(Instant::now()));
        }
    }
}

/// Les appareils Corsair branchés dont CinnaSync ne sait encore rien faire, avec leur numéro.
fn inconnus(branches: &[u16], vus: &[Interface]) -> Vec<String> {
    branches
        .iter()
        .filter(|p| !crate::lien::permis(**p) && hid::nom_protege(**p).is_none() && **p != hid::PID_NIGHTSWORD)
        .map(|p| {
            let nom = vus.iter().filter(|i| i.pid == *p).map(|i| i.produit.trim()).find(|n| !n.is_empty()).unwrap_or("Appareil Corsair");
            format!("{nom} (1B1C:{p:04X})")
        })
        .collect()
}

fn lancer<E: Engin>(engin: E, ids: Vec<u32>, positions: Vec<[f32; 2]>, touches: &Sender<Message>, journal: &Journal) -> Poste {
    let etat = Arc::new(Mutex::new(Etat {
        branche: false,
        pret: false,
        message: "Connexion…".into(),
        batterie: None,
        leds: Vec::new(),
        reglages: ReglagesAppareil::default(),
    }));
    let (ordres, rx) = channel();
    let (modele, genre) = (engin.modele(), engin.genre());
    let fil = Fil {
        engin,
        etat: etat.clone(),
        touches: touches.clone(),
        vers_moi: ordres.clone(),
        journal: journal.clone(),
        ouvert: None,
        prochain_essai: Instant::now(),
        pc_endormi: false,
    };
    let _ = std::thread::Builder::new().name(modele.into()).spawn(move || fil.boucle(rx));
    Poste { modele, genre, ids, positions, touches_g: 0, etat, ordres }
}

impl Drop for Natif {
    fn drop(&mut self) {
        // La RAM garde sa dernière couleur : aucune commande connue ne la rend à elle-même.
        ram::SANS_ICUE.store(false, Ordering::SeqCst);
        self.rendre(false);
    }
}

/// Toutes les barrettes d'un modèle en un seul appareil, comme dans iCUE.
fn suivi_ram(r: &ram::Allumees) -> Suivi {
    let n = r.barrettes * r.leds;
    // Même place de gauche à droite : l'ambiance descend le long de chaque barrette.
    let hauteur = |i: usize| (i % r.leds) as f32 / (r.leds.max(2) - 1) as f32;
    Suivi {
        id: r.modele.clone(),
        nom: r.modele.clone(),
        genre: Genre::Ram,
        positions: (0..n).map(|i| [0.5, hauteur(i)]).collect(),
        leds: if r.couleurs.len() == n { r.couleurs.clone() } else { vec![Rgb::NOIR; n] },
        // Groupe 8 : la mémoire, dans la numérotation d'iCUE.
        ids: (1..=n as u32).map(|i| (8 << 16) + i).collect(),
        batterie: None,
        sons: Vec::new(),
        touches_g: Vec::new(),
        probleme: r.probleme.clone(),
        natif: true,
    }
}

impl Source for Natif {
    fn appareils(&mut self, _regarder: bool) -> Result<Vec<Suivi>, String> {
        self.faire_le_tour();
        let mut suivis: Vec<Suivi> = self
            .postes
            .iter()
            .filter_map(|p| {
                let e = p.etat.lock().unwrap();
                e.branche.then(|| Suivi {
                    id: p.modele.into(),
                    nom: p.modele.into(),
                    genre: p.genre,
                    positions: p.positions.clone(),
                    leds: if e.leds.is_empty() { vec![Rgb::NOIR; p.ids.len()] } else { e.leds.clone() },
                    ids: p.ids.clone(),
                    batterie: e.batterie,
                    sons: Vec::new(),
                    touches_g: (1..=p.touches_g).collect(),
                    probleme: (!e.pret).then(|| e.message.clone()),
                    natif: true,
                })
            })
            .collect();
        suivis.extend(ram::ALLUMEES.lock().unwrap().iter().map(suivi_ram));
        if suivis.is_empty() { Err("Je ne vois aucun clavier ni casque que je sais piloter.".into()) } else { Ok(suivis) }
    }
    fn peindre(&mut self, id: &str, leds: Vec<Option<Rgb>>) {
        if let Some(p) = self.postes.iter().find(|p| p.modele == id && p.ids.len() == leds.len()) {
            p.etat.lock().unwrap().leds = leds.into_iter().map(|c| c.unwrap_or(Rgb::NOIR)).collect();
        } else if let Some(r) = ram::ALLUMEES.lock().unwrap().iter_mut().find(|r| r.modele == id && r.barrettes * r.leds == leds.len()) {
            r.couleurs = leds.into_iter().map(|c| c.unwrap_or(Rgb::NOIR)).collect();
        }
    }
    fn regler_son(&mut self, _id: &str, _son: Son, _valeur: i32) -> Result<(), String> {
        Err("Ce réglage passe par iCUE.".into())
    }
    fn inconnus(&self) -> Vec<String> {
        self.inconnus.clone()
    }
    fn definir_reglages(&mut self, reglages: &BTreeMap<String, ReglagesAppareil>) {
        self.reglages = reglages.clone();
        for p in &self.postes {
            p.etat.lock().unwrap().reglages = reglages.get(p.modele).cloned().unwrap_or_default();
        }
        let _ = self.touches.send(Message::Actions(touches_g::actions(reglages)));
    }
    fn veille_du_pc(&mut self, dort: bool) {
        for r in ram::ALLUMEES.lock().unwrap().iter_mut() {
            r.pc_endormi = dort;
        }
        if dort { self.rendre(true) } else { self.ordonner(|| Ordre::Reveil) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Note tout ce qu'on lui envoie, et répond comme on lui dit.
    #[derive(Clone, Default)]
    struct Faux(Arc<Mutex<Vec<Vec<u8>>>>, Arc<Mutex<Option<Panne>>>);
    impl Lien for Faux {
        fn echanger(&mut self, t: &Trame) -> Result<Vec<u8>, Panne> {
            self.0.lock().unwrap().push(t.octets().to_vec());
            self.1.lock().unwrap().clone().map_or(Ok(vec![0, 0, 0, 0x8e, 3]), Err)
        }
    }

    fn fil<E: Engin>(engin: E, n: usize) -> (Fil<E>, Faux) {
        let faux = Faux::default();
        let t = Instant::now();
        let fil = Fil {
            engin,
            etat: Arc::new(Mutex::new(Etat { branche: false, pret: false, message: String::new(), batterie: None, leds: vec![Rgb(9, 8, 7); n], reglages: ReglagesAppareil::default() })),
            touches: channel().0,
            vers_moi: channel().0,
            journal: Journal(Arc::default()),
            ouvert: Some(Ouvert { lien: Box::new(faux.clone()), fin_ecoute: Arc::default(), cle_prete: false, eveille: false, silences: 0, peint: None, regle: None, prochain_battement: t, prochain_appel: t }),
            // Jamais de vrai appareil dans ce test.
            prochain_essai: t + Duration::from_secs(3600),
            pc_endormi: false,
        };
        (fil, faux)
    }

    #[test]
    fn le_casque_se_connecte_se_peint_et_se_rend() {
        let (mut f, faux) = fil(Casque, 6);
        f.avancer();
        f.avancer();
        assert_eq!(f.etat.lock().unwrap().batterie, Some(91));
        assert!(f.etat.lock().unwrap().pret);
        let envoye = std::mem::take(&mut *faux.0.lock().unwrap());
        assert_eq!(envoye[1], [2, 8, 1, 3, 0, 2], "la clé d'abord");
        assert_eq!(envoye.last().unwrap()[..13], [2, 9, 6, 0, 20, 0, 0, 0, 0x12, 0, 9, 8, 7]);
        // Rien n'a changé : rien ne part. Un réglage de son : lui seul.
        f.avancer();
        assert!(faux.0.lock().unwrap().is_empty());
        f.etat.lock().unwrap().reglages.son.bruit = Some(1);
        f.avancer();
        assert_eq!(std::mem::take(&mut *faux.0.lock().unwrap()), [vec![2, 9, 1, 0x46, 0, 1], vec![2, 9, 1, 0xd1, 0, 1]]);
        f.rendre();
        assert_eq!(*faux.0.lock().unwrap(), [vec![2, 9, 1, 3, 0, 1], vec![2, 8, 1, 3, 0, 1]]);
    }

    #[test]
    fn un_casque_eteint_attend_sans_etre_reveille_de_force() {
        let (mut f, faux) = fil(Casque, 6);
        f.ouvert.as_mut().unwrap().cle_prete = true;
        *faux.1.lock().unwrap() = Some(Panne::Muet);
        f.avancer();
        assert!(!f.etat.lock().unwrap().pret && f.ouvert.is_some());
        assert_eq!(faux.0.lock().unwrap().len(), 1);
        f.avancer();
        assert_eq!(faux.0.lock().unwrap().len(), 1, "pas de nouvel appel avant deux secondes");
    }

    #[test]
    fn le_clavier_garde_ses_touches_et_se_rend() {
        let (mut f, faux) = fil(Clavier(k100::leds()), 174);
        f.avancer();
        f.avancer();
        let envoye = std::mem::take(&mut *faux.0.lock().unwrap());
        assert_eq!(envoye[0], [0, 8, 1, 3, 0, 2]);
        let roles = envoye.iter().find(|t| t.get(2..4) == Some(&[6, 2][..])).unwrap();
        assert!(roles[8..].iter().all(|r| *r == 1), "sans réglage, aucune touche n'est prise");
        assert_eq!(envoye.last().unwrap()[..4], [0, 8, 6, 1]);
        f.rendre();
        assert_eq!(*faux.0.lock().unwrap(), [vec![0, 8, 1, 3, 0, 1]]);
    }

    #[test]
    fn un_cousin_se_connecte_se_peint_et_se_rend() {
        let m = claviers::modele(0x2b0a).unwrap();
        let (mut f, faux) = fil(Cousin(m, m.leds()), 105);
        f.avancer();
        f.avancer();
        let envoye = std::mem::take(&mut *faux.0.lock().unwrap());
        let debuts: Vec<&[u8]> = envoye.iter().map(|t| &t[2..t.len().min(5)]).collect();
        assert_eq!(debuts[..7], [&[1, 3, 0][..], &[0x0d, 1, 0x22], &[2, 0x13], &[1, 2, 0], &[1, 0x4a, 0], &[1, 0x45, 0], &[0x12]]);
        assert_eq!(envoye.len(), 7 + 7, "sept morceaux de couleurs, et aucun rôle de touche");
        f.rendre();
        assert_eq!(*faux.0.lock().unwrap(), [vec![0, 8, 1, 3, 0, 1]]);
    }

    #[test]
    fn nomme_ce_qui_n_est_pas_encore_gere() {
        let vu = Interface { pid: 0x1b33, produit: "K70 LUX RGB ".into(), ..Default::default() };
        assert_eq!(inconnus(&[0x0c3f, 0x1b33, 0x1b7c, 0x1bfd, 0x2b1b, 0x2b1c, 0x1c00], &[vu]), ["K70 LUX RGB (1B1C:1B33)", "Appareil Corsair (1B1C:1C00)"]);
    }

    #[test]
    fn les_touches_g_et_le_cadenas() {
        let ((touches, recues), (ordres, demandes)) = (channel(), channel());
        let s = Sorties { touches, ordres };
        let mut entendre = Clavier(Vec::new()).entendre();
        let touche = |n: usize| {
            let mut d = [0u8; 64];
            d[1] = 2;
            d[2 + n / 8] = 1 << (n % 8);
            d
        };
        for d in [touche(131), touche(131), touche(114), touche(0)] {
            entendre(&d, &s);
        }
        let g: Vec<_> = recues.try_iter().map(|m| if let Message::Touche(_, n, bas) = m { (n, bas) } else { panic!() }).collect();
        assert_eq!(g, [(1, true), (1, false)]);
        assert!(matches!(demandes.try_iter().collect::<Vec<_>>()[..], [Ordre::Note(_), Ordre::Trames(_)]));
    }

    #[test]
    fn regarde_les_programmes_ouverts() {
        icue_ouvert();
    }

    #[test]
    fn la_ram_est_un_seul_appareil_et_ses_barrettes_se_ressemblent() {
        let s = suivi_ram(&ram::Allumees { modele: "DOMINATOR PLATINUM RGB".into(), barrettes: 2, leds: 12, ..Default::default() });
        assert_eq!((s.leds.len(), s.ids.len(), s.positions.len()), (24, 24, 24));
        assert_eq!((s.positions[0], s.positions[11]), ([0.5, 0.0], [0.5, 1.0]));
        assert_eq!(s.positions[..12], s.positions[12..]);
    }
}
