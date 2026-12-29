//! Le pilote de la Nightsword v2, à travers sa clé.
//!
//! Rien n'est ouvert ni envoyé tant que l'utilisateur n'a pas demandé à connecter sa souris
//! (`ReglagesSouris::pilotee`). Ensuite, dans l'ordre d'OpenLinkHub : la clé passe en mode
//! logiciel, donne sa liste, et si la Nightsword v2 (2B1C) n'y est pas, la clé est rendue
//! aussitôt et plus rien n'est envoyé. Aux lancements suivants, elle est reprise toute seule, dix
//! secondes après que le curseur a bougé.
//!
//! Un fil parle à la clé, un autre écoute les boutons. L'interface ne les attend jamais.

use crate::actions::{Boutons, Windows};
use crate::appareil::{Appareil, Genre, Pilotage};
use crate::commandes::Commande;
use crate::couleur::Rgb;
use crate::hid::{PID_CLE, PID_NIGHTSWORD};
use crate::journaux;
use crate::lien::{insister, trouver_cle, Hid, Lien, Panne};
use crate::reglages_souris::ReglagesSouris;
use crate::securite;
use crate::souris::{self, Cible, Evenement, Fin, Trame, NB_LED};
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

const BATTEMENT: Duration = Duration::from_secs(10);
/// 5 écritures de couleur par seconde au plus : elles passent par la même liaison sans fil que les
/// mouvements et les clics.
const RYTHME: Duration = Duration::from_millis(200);
/// Entre deux appels à une souris endormie.
const APPEL: Duration = Duration::from_secs(2);
const NOUVEL_ESSAI: Duration = Duration::from_secs(4);
/// Après ce nombre d'appels sans réponse, on attend que la clé annonce la souris.
const APPELS: u8 = 10;
/// `connectDelay` d'OpenLinkHub : une souris qui se rallume ou se réveille ne reçoit rien avant.
/// Lui parler plus tôt est le premier suspect du blocage du 28/12/2026.
const REVEIL: Duration = Duration::from_secs(10);
/// Un réglage resté sans réponse n'est pas redit avant.
const REPRISE: Duration = Duration::from_secs(2);
/// Trop de silences en une minute : quelque chose ne va pas, on rend la main et on n'insiste pas.
const SILENCES: usize = 8;
const UNE_MINUTE: Duration = Duration::from_secs(60);
/// Personne au clavier ni à la souris depuis ce temps : on rend la main. Le 28/12/2026, les couleurs
/// ont tenu la souris éveillée trois heures, puis elle a perdu sa clé, restée en mode logiciel.
const ABANDON: Duration = Duration::from_secs(5 * 60);
/// La souris ne répond plus depuis ce temps : la clé aussi retrouve ses réglages.
const ABSENCE: Duration = Duration::from_secs(5);
/// Ce que l'utilisateur doit faire quand elle bouge encore mais n'obéit plus.
const BLOQUEE: &str = "Bloquée : éteins-la puis rallume-la, elle revient en une minute au plus";
/// Au repos, on regarde le curseur à ce rythme. Rien n'est envoyé.
const REGARD: Duration = Duration::from_millis(500);
/// La clé redémarre après un changement de fréquence.
const REDEMARRAGE: Duration = Duration::from_secs(3);
/// Pause d'OpenLinkHub entre la souris et la clé quand il rend la main.
const PAUSE_FIN: Duration = Duration::from_millis(500);
const ESSAIS_LISTE: u8 = 3;
const LIGNES_JOURNAL: usize = 20_000;
/// D'habitude, la souris répond en 5 à 40 ms.
const LENTEUR: Duration = Duration::from_millis(100);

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
        let _ = insister(l, &souris::mode_materiel(Cible::Cle));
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
    /// `None` : on attend que la clé annonce la souris.
    prochain_appel: Option<Instant>,
    appels: u8,
    /// Elle s'est tue : quand elle répond à nouveau, elle vient peut-être de se rallumer.
    muette: bool,
    /// Partie ou sans réponse, depuis quand.
    absente: Option<Instant>,
    prochain_reglage: Instant,
    prochaine_couleur: Instant,
    /// Les silences de la dernière minute.
    silences: Vec<Instant>,
    /// L'heure du tour en cours.
    maintenant: Instant,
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
            prochain_appel: Some(t),
            appels: 0,
            muette: false,
            absente: None,
            prochain_reglage: t,
            prochaine_couleur: t,
            silences: Vec::new(),
            maintenant: t,
        }
    }

    /// Envoie à la souris. Un silence isolé n'est pas grave, deux de suite et elle dort. Rend
    /// `Err(Muet)` quand il y en a trop : il faut lui rendre la main.
    fn dire(&mut self, t: Result<Trame, String>) -> Result<Option<Vec<u8>>, Panne> {
        let t = t.map_err(Panne::Perdu)?;
        match self.lien.echanger(&t) {
            Ok(r) => {
                self.muets = 0;
                Ok(Some(r))
            }
            Err(Panne::Muet) => {
                self.muets += 1;
                let t = self.maintenant;
                self.silences.retain(|s| t.duration_since(*s) < UNE_MINUTE);
                self.silences.push(t);
                if self.silences.len() >= SILENCES {
                    return Err(Panne::Muet);
                }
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
        self.appels = 0;
        self.muette = true;
        self.absente.get_or_insert(self.maintenant);
        self.prochain_appel = Some(self.maintenant + APPEL);
    }

    fn presence(&mut self, la: bool, t: Instant) {
        // Même si elle semblait là : elle a pu s'éteindre et se rallumer entre-temps.
        self.maintenant = t;
        self.endormir();
        self.muette = false;
        self.prochain_appel = la.then(|| t + REVEIL);
        if la {
            self.absente = None;
        }
    }

    /// Tout ce qui est à faire maintenant.
    fn tour(&mut self, voulu: &Voulu, image: Image, memoire: &mut Memoire, t: Instant) -> Result<Tour, Panne> {
        self.maintenant = t;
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
            let attendre = |c: &Self| Ok(Tour::Attendre(c.prochain_appel.map_or(c.prochain_battement, |a| a.min(c.prochain_battement))));
            if self.prochain_appel.is_none_or(|a| t < a) {
                return attendre(self);
            }
            self.appels += 1;
            self.prochain_appel = (self.appels < APPELS).then(|| t + APPEL);
            match self.lien.echanger(&souris::battement(self.cible)) {
                // La clé n'a rien annoncé, mais elle revient de loin : dix secondes de calme aussi.
                Ok(_) if self.muette => {
                    (self.muette, self.appels, self.absente) = (false, 0, None);
                    self.prochain_appel = Some(t + REVEIL);
                    return attendre(self);
                }
                Ok(_) => self.saluer()?,
                Err(Panne::Muet) => {
                    self.muette = true;
                    self.absente.get_or_insert(t);
                    return attendre(self);
                }
                Err(e) => return Err(e),
            }
        }
        if self.eveillee && self.applique.as_ref() != Some(voulu) && t >= self.prochain_reglage && self.appliquer(voulu, memoire)? {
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
            suite = self.prochain_appel.map_or(suite, |a| suite.min(a));
        } else {
            if self.peinte != Some(image) {
                suite = suite.min(self.prochaine_couleur);
            }
            if self.applique.as_ref() != Some(voulu) {
                suite = suite.min(self.prochain_reglage);
            }
        }
        Ok(Tour::Attendre(suite))
    }

    /// `Connect()` d'OpenLinkHub, jusqu'aux LED.
    fn saluer(&mut self) -> Result<(), Panne> {
        self.eveillee = true;
        self.muets = 0;
        self.absente = None;
        let c = self.cible;
        let trames = [Ok(souris::identification(c, rand::random())), Ok(souris::demander_firmware(c)), Ok(souris::mode_logiciel(c)), souris::demander_batterie(c), souris::ouvrir_led(c)];
        for (i, t) in trames.into_iter().enumerate() {
            match self.dire(t)? {
                Some(r) if i == 3 => self.batterie = souris::lire_batterie(&r).or(self.batterie),
                Some(_) => {}
                // Une étape manque : on ne continue pas à moitié, on la rappellera.
                None => return Ok(self.endormir()),
            }
        }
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
            // Une trame perdue : on recommencera tout, mais pas tout de suite.
            if self.dire(Ok(t))?.is_none() {
                self.prochain_reglage = self.maintenant + REPRISE;
                return Ok(false);
            }
        }
        memoire.veille = veille.or(memoire.veille);
        if let Some(f) = voulu.souris.frequence.filter(|_| voulu.souris.frequence != memoire.frequence) {
            // Jamais la clé sans la souris : à deux fréquences différentes, elles ne s'entendraient plus.
            if self.dire(souris::regler_frequence(c, f))?.is_none() {
                self.prochain_reglage = self.maintenant + REPRISE;
                return Ok(false);
            }
            memoire.frequence = Some(f);
            insister(&mut self.lien, &souris::regler_frequence(Cible::Cle, f).map_err(Panne::Perdu)?)?;
            return Ok(true);
        }
        self.applique = Some(voulu.clone());
        Ok(false)
    }

    /// Remet la souris puis la clé sur leurs réglages internes. Rend `false` si l'une des deux n'a
    /// pas répondu.
    fn rendre(&mut self, pause: Duration) -> bool {
        // Même si elle semble dormir : elle vient peut-être de se réveiller.
        let souris = insister(&mut self.lien, &souris::mode_materiel(self.cible)).is_ok();
        if souris {
            std::thread::sleep(pause);
        }
        let cle = insister(&mut self.lien, &souris::mode_materiel(Cible::Cle)).is_ok();
        self.endormir();
        souris && cle
    }
}

// ------------------------------------------------------------------ journal

/// Les échanges avec la clé, pour comprendre à distance ce qui ne va pas. Reste sur le PC.
struct Journal {
    chemin: PathBuf,
    fichier: Option<File>,
    lignes: usize,
}

impl Journal {
    fn ouvrir(chemin: PathBuf) -> Journal {
        journaux::tourner(&chemin);
        Journal { fichier: File::create(&chemin).ok(), chemin, lignes: 0 }
    }
    fn ecrire(&mut self, s: &str) {
        // Plein, il laisse la place à un neuf : la fin compte plus que le début.
        if self.lignes >= LIGNES_JOURNAL {
            *self = Journal::ouvrir(std::mem::take(&mut self.chemin));
        }
        self.lignes += 1;
        if let Some(f) = &mut self.fichier {
            let _ = writeln!(f, "{} {s}", journaux::heure());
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
        let debut = Instant::now();
        let r = self.lien.echanger(t);
        // Couleurs, battements et batterie reviennent sans cesse : seulement les erreurs et les lenteurs.
        let courante = matches!(t.octets().get(4..), Some([0x06, 0x00, ..] | [0x12, ..] | [0x02, 0xe1 | 0x0f, ..]));
        if r.is_err() || !courante || debut.elapsed() >= LENTEUR {
            let hexa = |o: &[u8]| {
                let fin = o.iter().rposition(|x| *x != 0).map_or(0, |i| i + 1);
                o[..fin].iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ")
            };
            let reponse = r.as_ref().map_or_else(|e| format!("{e:?}"), |r| hexa(r));
            self.journal.lock().unwrap().ecrire(&format!("> {}  < {reponse}  ({} ms)", hexa(&t.octets()[1..]), debut.elapsed().as_millis()));
        }
        r
    }
}

// ------------------------------------------------------------------ repos

/// Où est le curseur. `None` sur l'écran de verrouillage.
fn curseur() -> Option<(i32, i32)> {
    let mut p = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x, p.y))
}

/// Depuis quand personne n'a touché au clavier ni à une souris. Windows le dit à qui le demande :
/// ce n'est pas un hook.
fn inactif() -> Duration {
    let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if unsafe { GetLastInputInfo(&mut i) } == 0 {
        return Duration::ZERO;
    }
    Duration::from_millis(unsafe { GetTickCount() }.wrapping_sub(i.dwTime).into())
}

/// Pourquoi rendre la main maintenant, s'il le faut.
fn repos(inactif: Duration, absente: Option<Instant>, t: Instant) -> Option<&'static str> {
    if absente.is_some_and(|a| t.saturating_duration_since(a) >= ABSENCE) {
        Some("! la souris a perdu sa clé : repos")
    } else {
        (inactif >= ABANDON).then_some("! personne depuis cinq minutes : repos")
    }
}

/// Combien attendre après que le curseur a bougé. Le 29/12/2026 à 2h26, la souris bougeait encore mais
/// n'obéissait plus, et la clé changeait de mode toutes les 17 s : on la laisse de plus en plus tranquille.
fn patience(ratees: u8) -> Duration {
    match ratees {
        0 | 1 => REVEIL,
        2 => REVEIL * 3,
        _ => REVEIL * 6,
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
    if securite::rendre(&cle, place).is_ok() {
        securite::rendue(PID_CLE);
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
    /// Après une coupure ou un changement de fréquence : dix secondes de calme avant de parler à la
    /// souris.
    calme: bool,
    /// La main est rendue jusqu'à ce que le curseur quitte cet endroit : la souris marche, c'est sûr.
    repos: Option<(i32, i32)>,
    /// Fois de suite où la souris s'est tue sans revenir.
    ratees: u8,
}

impl Fil {
    /// Bouger ne suffit plus à la réveiller : deux fois de suite, elle est bloquée.
    fn dire_attente(&self, sinon: &str) {
        self.partage.dire(Pilotage::Attente, if self.ratees >= 2 { BLOQUEE } else { sinon });
    }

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
                    self.repos = None;
                    self.ratees = 0;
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
                if self.voulu.souris.pilotee && self.prochain_essai.is_some() {
                    self.repos = Some(curseur().unwrap_or_default());
                }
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
        if let Some(ici) = self.repos {
            if curseur().is_none_or(|c| c == ici) {
                self.dire_attente("Au repos : elle revient dix secondes après que tu l'as bougée");
                return Some(Instant::now() + REGARD);
            }
            let attente = patience(self.ratees);
            self.journal.lock().unwrap().ecrire(&format!("! le curseur bouge : reprise dans {} secondes", attente.as_secs()));
            self.repos = None;
            self.prochain_essai = Some(Instant::now() + attente);
        }
        let absente = self.ouverte.as_ref().map(|o| o.c.absente);
        if let Some(pourquoi) = absente.and_then(|a| repos(inactif(), a, Instant::now())) {
            self.journal.lock().unwrap().ecrire(pourquoi);
            if absente.flatten().is_some() {
                self.ratees = self.ratees.saturating_add(1);
            }
            self.fermer(PAUSE_FIN);
            self.repos = Some(curseur().unwrap_or_default());
            return Some(Instant::now());
        }
        if self.ouverte.is_none() {
            let quand = self.prochain_essai?;
            if Instant::now() < quand {
                return Some(quand);
            }
            match self.ouvrir() {
                Ok(mut o) => {
                    self.illisibles = 0;
                    if std::mem::take(&mut self.calme) {
                        o.c.prochain_appel = Some(Instant::now() + REVEIL);
                    }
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
        let eveillee = o.c.eveillee;
        let tour = o.c.tour(&self.voulu, image, &mut self.memoire, Instant::now());
        if eveillee != o.c.eveillee {
            self.journal.lock().unwrap().ecrire(if o.c.eveillee { "! la souris répond" } else { "! la souris ne répond plus" });
            if !o.c.eveillee {
                // Un bouton enfoncé à cet instant ne dira jamais qu'il est relâché.
                self.boutons.lock().unwrap().tout_relacher();
                self.voulu.precision = false;
            }
        }
        match tour {
            Ok(Tour::Attendre(t)) => {
                if o.c.eveillee {
                    self.ratees = 0;
                    let batterie = o.c.batterie;
                    self.partage.dire(Pilotage::Ok, "Connectée");
                    // Juste réveillée, elle ne la connaît pas toujours : on garde l'ancienne.
                    let mut v = self.partage.vue.lock().unwrap();
                    v.batterie = batterie.or(v.batterie);
                } else {
                    self.dire_attente("Endormie ou éteinte : bouge la souris");
                }
                Some(t)
            }
            Ok(Tour::Reconnecter) => {
                self.partage.dire(Pilotage::Attente, "La souris change de fréquence…");
                self.lacher();
                self.calme = true;
                self.prochain_essai = Some(Instant::now() + REDEMARRAGE);
                self.prochain_essai
            }
            Err(Panne::Perdu(e)) => {
                self.perdre(&e, NOUVEL_ESSAI);
                self.prochain_essai
            }
            Err(Panne::Muet) => {
                const MESSAGE: &str = "La souris répond mal. CinnaSync lui a rendu la main et n'y touche plus.";
                self.journal.lock().unwrap().ecrire(MESSAGE);
                self.fermer(PAUSE_FIN);
                self.partage.dire(Pilotage::Erreur, MESSAGE);
                self.prochain_essai = None;
                None
            }
        }
    }

    fn ouvrir(&mut self) -> Result<Ouverte, Arret> {
        let (cle, ecoute) = trouver_cle().map_err(Arret::Panne)?;
        let lien = Hid::ouvrir(&cle, true).map_err(Arret::Panne)?;
        let ecoute = Hid::ouvrir(&ecoute, false).map_err(Arret::Panne)?;
        let mut lien = Suivi { lien, journal: self.journal.clone() };
        securite::prise(PID_CLE, 0);
        let place = chercher_souris(&mut lien, rand::random()).inspect_err(|_| securite::rendue(PID_CLE))?;
        securite::prise(PID_CLE, place);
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
        let ouverte = URGENCE.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.lacher();
        self.journal.lock().unwrap().ecrire(pourquoi);
        // L'accès est perdu, mais la souris est peut-être encore en mode logiciel.
        if let Some((cle, place)) = ouverte {
            let r = securite::rendre(&cle, place);
            if r.is_ok() {
                securite::rendue(PID_CLE);
            }
            self.journal.lock().unwrap().ecrire(&format!("! main rendue après la coupure : {r:?}"));
        }
        self.partage.dire(Pilotage::Erreur, pourquoi);
        self.calme = true;
        self.prochain_essai = Some(Instant::now() + delai);
    }

    fn fermer(&mut self, pause: Duration) {
        if let Some(o) = &mut self.ouverte {
            let bien = o.c.rendre(pause);
            self.journal.lock().unwrap().ecrire(if bien { "! main rendue à la souris et à la clé" } else { "! main rendue, mais sans réponse de la souris ou de la clé" });
            if bien {
                securite::rendue(PID_CLE);
            }
        }
        self.lacher();
    }
}

fn ecouter(mut h: Hid, fin: &AtomicBool, ordres: &Sender<Ordre>, boutons: &Mutex<Boutons>, journal: &JournalPartage, vus: &AtomicU16) {
    let mut avant = 0;
    while !fin.load(Ordering::SeqCst) {
        match h.lire(200) {
            Ok(d) => match souris::lire_evenement(&d) {
                Some(Evenement::Boutons(masque)) => {
                    if masque != avant {
                        journal.lock().unwrap().ecrire(&format!("! boutons {masque:03x}"));
                        avant = masque;
                    }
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
            journal: Arc::new(Mutex::new(Journal::ouvrir(journal))),
            voulu: Voulu { souris: depart.clone(), palier, precision: false },
            memoire: Memoire { frequence: depart.frequence, veille: depart.veille },
            ouverte: None,
            prochain_essai: Some(Instant::now()),
            illisibles: 0,
            pc_endormi: false,
            calme: false,
            // Déjà connectée la dernière fois : on la reprend, mais une fois sûr qu'elle marche.
            repos: depart.pilotee.then(|| curseur().unwrap_or_default()),
            ratees: 0,
        };
        if let Err(e) = std::thread::Builder::new().name("souris".into()).spawn(move || fil.boucle(rx)) {
            partage.dire(Pilotage::Erreur, &format!("Pilote de la souris impossible à lancer : {e}"));
        }
        PiloteSouris { partage, ordres }
    }

    fn rendre(&self, jusqu_au_reveil: bool) {
        let (tx, fait) = channel();
        if self.ordres.send(Ordre::Rendre(jusqu_au_reveil, tx)).is_ok() {
            let _ = fait.recv_timeout(Duration::from_secs(5));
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
        /// Ne répond pas au réglage de la vitesse, mais à tout le reste.
        sourde_aux_reglages: bool,
        recu: Vec<Vec<u8>>,
    }

    impl FausseCle {
        fn nouvelle(pid: u16) -> FausseCle {
            FausseCle { pid, souris_eveillee: true, debranchee: false, sourde_aux_reglages: false, recu: Vec::new() }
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
            if o[3] == 1 && o[1] != 0 && (!self.souris_eveillee || (self.sourde_aux_reglages && o.get(4..6) == Some(&[1, 0x20][..]))) {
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
    fn couleurs_cinq_fois_par_seconde_au_plus() {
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
        assert!((4..=5).contains(&n), "{n} écritures");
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
        assert!(!c.eveillee && c.lien.lu() == [[1, 1, 0x12]], "elle répond : dix secondes de calme d'abord");
        c.tour(&voulu(), ROUGE, &mut m, t + Duration::from_secs(9)).unwrap();
        assert!(!c.lien.lu().iter().any(|t| t[0] == 1));
        c.tour(&voulu(), ROUGE, &mut m, t + Duration::from_secs(16)).unwrap();
        assert!(c.eveillee && c.lien.lu().iter().filter(|t| t[0] == 1).count() == 11);
        // Elle s'endort : deux silences suffisent, puis tout repart au réveil.
        c.lien.souris_eveillee = false;
        c.tour(&voulu(), ROUGE, &mut m, t + Duration::from_secs(30)).unwrap();
        assert!(!c.eveillee && c.applique.is_none());
        c.lien.souris_eveillee = true;
        c.lien.lu();
        c.presence(false, t + Duration::from_secs(31));
        c.presence(true, t + Duration::from_secs(32));
        c.tour(&voulu(), ROUGE, &mut m, t + Duration::from_secs(42)).unwrap();
        assert_eq!(c.lien.lu().iter().filter(|t| t[0] == 1).count(), 11);
    }

    /// Blocage du 28/12/2026 : la souris rallumée recevait tout de suite le mode logiciel.
    #[test]
    fn rallumee_ou_eteinte_la_souris_ne_recoit_rien() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let mut m = Memoire::default();
        let mut c = Conversation::nouvelle(FausseCle::nouvelle(PID_NIGHTSWORD), 1, t);
        c.tour(&voulu(), ROUGE, &mut m, t).unwrap();
        c.lien.lu();
        let mut vers_souris = |c: &mut Conversation<FausseCle>, de: u64, a: u64| {
            for ms in (de * 1000..a * 1000).step_by(50) {
                // Une ambiance animée, comme chez Luc.
                c.tour(&voulu(), [Rgb((ms / 50 % 256) as u8, 0, 0); 3], &mut m, t + Duration::from_millis(ms)).unwrap();
            }
            c.lien.lu().iter().filter(|t| t[0] == 1).count()
        };
        c.presence(false, t + s(1));
        assert_eq!(vers_souris(&mut c, 1, 60), 0, "éteinte : on ne l'appelle pas");
        c.presence(true, t + s(60));
        assert_eq!(vers_souris(&mut c, 60, 70), 0, "rallumée : dix secondes de calme");
        assert!(vers_souris(&mut c, 70, 71) > 10 && c.eveillee && c.absente.is_none());
        // Éteinte puis rallumée sans que la clé ait dit qu'elle partait.
        c.presence(true, t + s(80));
        assert_eq!(vers_souris(&mut c, 80, 90), 0);
    }

    /// La nuit du 28/12/2026 : dernier clic à 5 h 13, liaison perdue à 8 h 06, retour à 14 h 33.
    #[test]
    fn personne_ou_liaison_perdue_la_main_est_rendue() {
        let t = Instant::now();
        let s = Duration::from_secs;
        assert_eq!(repos(s(299), None, t), None);
        assert!(repos(s(300), None, t).is_some());
        assert_eq!(repos(s(0), Some(t), t + s(4)), None, "une coupure d'une seconde ne compte pas");
        assert!(repos(s(0), Some(t), t + s(5)).is_some());

        let mut m = Memoire::default();
        let mut c = Conversation::nouvelle(FausseCle::nouvelle(PID_NIGHTSWORD), 1, t);
        c.tour(&voulu(), ROUGE, &mut m, t).unwrap();
        assert_eq!(c.absente, None);
        // Deux couleurs sans réponse, puis la clé dit qu'elle est partie.
        c.lien.souris_eveillee = false;
        c.tour(&voulu(), [Rgb(1, 0, 0); 3], &mut m, t + s(20)).unwrap();
        assert_eq!(c.absente, Some(t + s(20)));
        c.presence(false, t + s(21));
        assert_eq!(c.absente, Some(t + s(20)));
        c.presence(true, t + s(22));
        assert_eq!(c.absente, None);
    }

    /// Le vrai fil, sans clé : au repos il n'ouvre rien, et attend dix secondes après un mouvement.
    #[test]
    fn au_repos_rien_avant_que_le_curseur_bouge() {
        let Some(ici) = curseur() else { return };
        let (ordres, _rx) = channel();
        let (commandes, _c) = channel();
        let sortie = Windows { commandes, precision: Box::new(|_| {}) };
        let mut f = Fil {
            partage: Arc::new(Partage { vue: Mutex::new(Vue { pilotage: Pilotage::Ok, etat: String::new(), batterie: Some(75) }), image: Mutex::new([Rgb::NOIR; NB_LED]), a_peindre: AtomicBool::new(false), boutons_vus: AtomicU16::new(0) }),
            ordres,
            boutons: Arc::new(Mutex::new(Boutons::nouveaux(Arc::new(sortie), souris::NB_BOUTONS, true))),
            journal: Arc::new(Mutex::new(Journal { chemin: PathBuf::new(), fichier: None, lignes: 0 })),
            voulu: Voulu { souris: ReglagesSouris { pilotee: true, ..Default::default() }, palier: 1, precision: false },
            memoire: Memoire::default(),
            ouverte: None,
            prochain_essai: Some(Instant::now()),
            illisibles: 0,
            pc_endormi: false,
            calme: false,
            repos: Some(ici),
            ratees: 0,
        };
        f.avancer();
        if curseur() != Some(ici) {
            return; // quelqu'un se sert du PC pendant l'essai
        }
        assert!(f.repos.is_some() && f.ouverte.is_none());
        {
            let v = f.partage.vue.lock().unwrap();
            assert_eq!((v.pilotage, v.batterie), (Pilotage::Attente, Some(75)));
        }
        f.repos = Some((ici.0 + 50, ici.1));
        let quand = f.avancer().unwrap();
        assert!(f.repos.is_none() && quand > Instant::now() + Duration::from_secs(9));
        // Le PC se réveille : on attend aussi que la souris bouge.
        f.recevoir(Ordre::Reveil);
        assert!(f.repos.is_some());
        // Tue deux fois de suite (29/12/2026, 2h26) : on dit quoi faire, et on la laisse plus tranquille.
        f.ratees = 2;
        f.repos = curseur();
        f.avancer();
        if f.repos.is_some() {
            assert_eq!(f.partage.vue.lock().unwrap().etat, BLOQUEE);
        }
        f.repos = Some((ici.0 + 50, ici.1 + 50));
        assert!(f.avancer().unwrap() > Instant::now() + Duration::from_secs(29));
        assert_eq!(patience(9), Duration::from_secs(60));
    }

    /// Une souris qui ne répond qu'à une partie des trames n'est pas inondée, puis est rendue.
    #[test]
    fn une_souris_qui_repond_mal_est_laissee_tranquille() {
        let t = Instant::now();
        let mut c = Conversation::nouvelle(FausseCle::nouvelle(PID_NIGHTSWORD), 1, t);
        c.lien.sourde_aux_reglages = true;
        let mut m = Memoire::default();
        let mut fin = None;
        for ms in (0..60_000).step_by(50) {
            if let Err(e) = c.tour(&voulu(), [Rgb((ms / 50 % 256) as u8, 0, 0); 3], &mut m, t + Duration::from_millis(ms)) {
                fin = Some((ms, e));
                break;
            }
        }
        let (ms, e) = fin.expect("on finit par arrêter");
        assert_eq!(e, Panne::Muet);
        let vitesses = c.lien.lu().iter().filter(|t| t.get(2..4) == Some(&[1, 0x20][..])).count();
        assert_eq!(vitesses, SILENCES, "un essai toutes les deux secondes, pas vingt par seconde");
        assert!(ms >= 14_000, "{ms}");
    }

    #[test]
    fn la_cle_ne_change_pas_de_frequence_sans_la_souris() {
        let t = Instant::now();
        let mut m = Memoire { frequence: Some(4), veille: None };
        let mut c = Conversation::nouvelle(FausseCle::nouvelle(PID_NIGHTSWORD), 1, t);
        c.tour(&voulu(), ROUGE, &mut m, t).unwrap();
        c.lien.lu();
        c.lien.souris_eveillee = false;
        let mut v = voulu();
        v.souris.frequence = Some(7);
        c.tour(&v, ROUGE, &mut m, t).unwrap();
        assert!(c.lien.lu().iter().all(|t| t[0] == 1), "rien pour la clé");
        assert_eq!(m.frequence, Some(4));
    }

    #[test]
    fn rendre_insiste_et_dit_si_personne_ne_repond() {
        let mut c = Conversation::nouvelle(FausseCle::nouvelle(PID_NIGHTSWORD), 1, Instant::now());
        c.lien.souris_eveillee = false;
        assert!(!c.rendre(Duration::ZERO));
        assert_eq!(c.lien.lu(), [vec![1, 1, 1, 3, 0, 1], vec![1, 1, 1, 3, 0, 1], vec![1, 1, 1, 3, 0, 1], MATERIEL_CLE.to_vec()]);
        c.lien.souris_eveillee = true;
        assert!(c.rendre(Duration::ZERO));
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
        let _ = std::fs::remove_file(&journal);
        // Connectée la dernière fois : au lancement, elle attend que le curseur bouge.
        let (tx, _rx) = channel();
        let mut p = PiloteSouris::demarrer(&ReglagesSouris { pilotee: true, ..Default::default() }, 1, tx, journal.clone());
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(p.pilotage(), Some(Pilotage::Attente), "{}", p.etat());
        p.rendre_la_main().unwrap();
        let _ = std::fs::remove_file(journal);
    }
}
