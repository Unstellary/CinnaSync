//! Ce que joue Spotify, et de quoi le commander. Tout vient de Windows : la même source que ses
//! propres boutons de lecture. Ni compte, ni réseau. Les playlists et les titres likés, eux,
//! demanderaient les deux. Si Windows ne reconnaît pas Spotify, sa fenêtre prend le relais.
//!
//! Un seul fil, lancé au premier besoin, qui dort quand rien ne montre de musique.

use crate::dessin::miniature;
use crate::fenetre_spotify::{self as fenetre, Fenetre};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Lecture,
};
use windows::Foundation::TypedEventHandler;
use windows::Media::MediaPlaybackAutoRepeatMode as Repetition;
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};

const REGARD: Duration = Duration::from_millis(600);
/// La pochette arrive souvent après le titre : on la relit pendant ce temps.
const POCHETTE_EN_RETARD: Duration = Duration::from_secs(4);
const POCHETTE_MAX: u64 = 8 * 1024 * 1024;
/// Au-delà, Windows ne répondra pas : on redemandera au prochain regard.
const PATIENCE: Duration = Duration::from_secs(3);
const LIGNES_JOURNAL: usize = 2000;
const PAR_LA_FENETRE: &str = "Spotify, par sa fenêtre";

/// La liste des lecteurs se garde : la redemander à chaque regard créait un fil dans Windows.
const LISTE_NEUVE: Duration = Duration::from_secs(600);
/// Windows prévient quand le morceau change ; on relit quand même de temps en temps.
const RELIRE: Duration = Duration::from_secs(60);
/// Une demande restée sans réponse garde un fil et des poignées dans notre programme, même
/// annulée. On n'en refait donc pas une autre avant ce temps…
const SANS_REPONSE: Duration = Duration::from_secs(600);
/// … et on n'en abandonne jamais plus que ça : 25 000 fils perdus en 22 h chez Luc (30/12/2026).
const ABANDONS_MAX: usize = 20;

/// Au-delà, on ne demande plus rien à Windows jusqu'au prochain lancement : même une demande qui
/// répond peut laisser un fil derrière elle. La fenêtre de Spotify suffit pour le titre.
const FILS_MAX: usize = 400;
const COMPTER: Duration = Duration::from_secs(30);

/// Combien de fils a notre programme en ce moment. Zéro si Windows ne le dit pas.
fn fils() -> usize {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32};
    unsafe {
        let photo = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if photo == INVALID_HANDLE_VALUE {
            return 0;
        }
        let mut t: THREADENTRY32 = std::mem::zeroed();
        t.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let (mut n, mut encore) = (0, Thread32First(photo, &mut t));
        while encore != 0 {
            n += (t.th32OwnerProcessID == std::process::id()) as usize;
            encore = Thread32Next(photo, &mut t);
        }
        CloseHandle(photo);
        n
    }
}

/// Une fois tiré, il le reste.
#[derive(Default)]
struct Frein {
    tire: bool,
    compte: Option<Instant>,
}

impl Frein {
    fn verifier(&mut self, compter: impl Fn() -> usize) -> bool {
        if !self.tire && self.compte.is_none_or(|t| t.elapsed() >= COMPTER) {
            self.compte = Some(Instant::now());
            self.tire = compter() > FILS_MAX;
        }
        self.tire
    }
}

/// Une demande dont on attend encore la réponse.
struct Suspens {
    depuis: Instant,
    finie: Box<dyn Fn() -> bool + Send>,
}

static ABANDONS: AtomicUsize = AtomicUsize::new(0);

/// Peut-on refaire cette demande ? Non tant que la précédente est sans réponse.
fn libre(suspens: &Mutex<Option<Suspens>>, abandons: &AtomicUsize) -> bool {
    let mut s = suspens.lock().unwrap();
    if let Some(x) = &*s {
        if !(x.finie)() {
            if x.depuis.elapsed() < SANS_REPONSE || abandons.load(Ordering::SeqCst) >= ABANDONS_MAX {
                return false;
            }
            abandons.fetch_add(1, Ordering::SeqCst);
        }
    }
    *s = None;
    true
}

/// Attend une réponse de Windows, mais jamais pour toujours : `join()` bloquerait le fil, et les
/// touches Spotify avec lui. Chaque endroit qui s'en sert a au plus une demande en suspens.
macro_rules! attendre {
    ($demande:expr) => {{
        static SUSPENS: Mutex<Option<Suspens>> = Mutex::new(None);
        if !libre(&SUSPENS, &ABANDONS) {
            return Err(trop_long());
        }
        let d = $demande;
        let fin = Instant::now() + PATIENCE;
        while d.Status()?.0 == 0 {
            if Instant::now() >= fin {
                // Pas de `Cancel` : elle aurait l'air finie alors que son fil attend toujours.
                *SUSPENS.lock().unwrap() = Some(Suspens { depuis: Instant::now(), finie: Box::new(move || d.Status().map_or(true, |s| s.0 != 0)) });
                return Err(trop_long());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        d.GetResults()
    }};
}

const TROP_LONG: windows::core::HRESULT = windows::core::HRESULT(0x8007_05B4_u32 as i32);

fn trop_long() -> windows::core::Error {
    // ERROR_TIMEOUT
    windows::core::Error::from_hresult(TROP_LONG)
}

/// La liste gardée ne vaut plus rien, par exemple si le service de Windows a redémarré. Ni « rien
/// ne joue » (code 0) ni une réponse en retard : la redemander n'y changerait rien.
fn liste_perdue(e: &windows::core::Error) -> bool {
    e.code().0 != 0 && e.code() != TROP_LONG
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Faire {
    /// Montre la pochette et le titre ; l'appui met en pause ou relance.
    EnCours,
    LecturePause,
    Suivant,
    Precedent,
    Aleatoire,
    Repeter,
    /// Ouvre Spotify, ou le ramène devant.
    Ouvrir,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Morceau {
    pub titre: String,
    pub artiste: String,
    pub joue: bool,
    pub aleatoire: bool,
    pub repete: bool,
    /// Faux : un autre programme, comme le navigateur.
    pub spotify: bool,
    /// Un petit JPEG, en adresse `data:`. Vide s'il n'y en a pas.
    pub pochette: String,
}

enum Ordre {
    Vouloir(bool),
    Faire(Faire),
}

static MORCEAU: Mutex<Option<Arc<Morceau>>> = Mutex::new(None);
static ORDRES: Mutex<Option<(bool, Sender<Ordre>)>> = Mutex::new(None);
static JOURNAL: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Où noter ce que Windows répond, sans jamais le titre ni l'artiste.
pub fn journal(chemin: PathBuf) {
    crate::journaux::tourner(&chemin);
    *JOURNAL.lock().unwrap() = Some(chemin);
}

/// Une ligne seulement quand la réponse change.
#[derive(Default)]
struct Carnet {
    derniere: String,
    lignes: usize,
}

impl Carnet {
    fn noter(&mut self, ligne: String) {
        if ligne == self.derniere || self.lignes >= LIGNES_JOURNAL {
            return;
        }
        if let Some(mut f) = JOURNAL.lock().unwrap().as_ref().and_then(|c| std::fs::OpenOptions::new().create(true).append(true).open(c).ok()) {
            let _ = writeln!(f, "{} {ligne}", crate::journaux::heure());
        }
        self.lignes += 1;
        self.derniere = ligne;
    }
}

thread_local! {
    /// Une seule liste, gardée par le fil de la musique.
    static LISTE: RefCell<Option<(Sessions, Instant)>> = const { RefCell::new(None) };
    static FREIN: RefCell<Frein> = RefCell::default();
}

fn liste() -> windows::core::Result<Sessions> {
    if FREIN.with_borrow_mut(|f| f.verifier(fils)) {
        LISTE.set(None);
        return Err(trop_long());
    }
    if let Some(l) = LISTE.with_borrow(|l| l.as_ref().filter(|(_, quand)| quand.elapsed() < LISTE_NEUVE).map(|(l, _)| l.clone())) {
        return Ok(l);
    }
    let neuve = attendre!(Sessions::RequestAsync()?)?;
    LISTE.set(Some((neuve.clone(), Instant::now())));
    Ok(neuve)
}

/// Les programmes qui montrent de la musique à Windows.
fn programmes() -> windows::core::Result<String> {
    let toutes = liste()?.GetSessions()?;
    let noms: Vec<String> = toutes.into_iter().map(|s| s.SourceAppUserModelId().map_or_else(|e| e.to_string(), |n| n.to_string())).collect();
    Ok(if noms.is_empty() { "aucun".into() } else { noms.join(", ") })
}

pub fn en_cours() -> Option<Arc<Morceau>> {
    MORCEAU.lock().unwrap().clone()
}

/// Dit si quelque chose montre la musique. Peut s'appeler souvent.
pub fn vouloir(oui: bool) {
    let mut o = ORDRES.lock().unwrap();
    if o.as_ref().map_or(!oui, |(deja, _)| *deja == oui) {
        return;
    }
    let (voulu, tx) = o.get_or_insert_with(|| (false, demarrer()));
    *voulu = oui;
    let _ = tx.send(Ordre::Vouloir(oui));
}

pub fn faire(f: Faire) {
    let mut o = ORDRES.lock().unwrap();
    let (_, tx) = o.get_or_insert_with(|| (false, demarrer()));
    let _ = tx.send(Ordre::Faire(f));
}

fn demarrer() -> Sender<Ordre> {
    crate::com::garder();
    let (tx, rx) = channel();
    let _ = std::thread::Builder::new().name("musique".into()).spawn(move || boucle(rx));
    tx
}

/// Le morceau dont on a déjà la pochette, et depuis quand on le connaît.
struct Connu {
    titre: String,
    artiste: String,
    depuis: Instant,
    pochette: String,
    suivi: Option<Suivi>,
}

/// Un lecteur dont Windows nous annonce les changements de morceau.
struct Suivi {
    programme: String,
    session: Session,
    jeton: i64,
    change: Arc<AtomicBool>,
    lu: Instant,
}

impl Suivi {
    fn nouveau(session: &Session, programme: String) -> Option<Suivi> {
        let change = Arc::new(AtomicBool::new(false));
        let c = change.clone();
        let jeton = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            c.store(true, Ordering::SeqCst);
            Ok(())
        }));
        Some(Suivi { programme, session: session.clone(), jeton: jeton.ok()?, change, lu: Instant::now() })
    }
}

impl Drop for Suivi {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.jeton);
    }
}

fn boucle(rx: Receiver<Ordre>) {
    let (mut voulu, mut connu) = (false, None);
    let mut carnet = Carnet::default();
    let mut attente = REGARD;
    loop {
        let ordre = if voulu { rx.recv_timeout(attente) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        attente = REGARD;
        match ordre {
            Ok(Ordre::Vouloir(oui)) => voulu = oui,
            Ok(Ordre::Faire(f)) => {
                let r = agir(f);
                carnet.noter(format!("> {f:?} : {}", r.as_ref().map_or_else(|e| e.to_string(), |_| "fait".into())));
                if r.is_err() {
                    // Spotify est fermé : le bouton de lecture l'ouvre.
                    if matches!(f, Faire::EnCours | Faire::LecturePause | Faire::Ouvrir) {
                        crate::actions::ouvrir("spotify:");
                    }
                }
                // Le temps que Spotify réagisse.
                attente = Duration::from_millis(150);
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let m = if voulu {
            let r = lire(&mut connu);
            // La liste a fait son temps : on repart de zéro.
            if LISTE.with_borrow(|l| l.as_ref().is_none_or(|(_, quand)| quand.elapsed() >= LISTE_NEUVE)) {
                LISTE.set(None);
                if let Some(c) = &mut connu {
                    c.suivi = None;
                }
            }
            let freine = if FREIN.with_borrow(|f| f.tire) { "TROP DE FILS, demandes à Windows arrêtées. " } else { "" };
            carnet.noter(freine.to_string() + &match &r {
                Ok((m, voie)) => format!(
                    "{voie} : {}, {}{}",
                    if m.joue { "joue" } else { "en pause" },
                    if m.pochette.is_empty() { "sans pochette" } else { "avec pochette" },
                    // Par la fenêtre : quels programmes Windows connaît-il donc ?
                    if *voie == PAR_LA_FENETRE { format!(", programmes : {}", programmes().unwrap_or_else(|e| e.to_string())) } else { String::new() }
                ),
                Err(e) => format!("rien de lisible ({:08x}), programmes : {}", e.code().0, programmes().unwrap_or_else(|e| e.to_string())),
            });
            r.ok().map(|(m, _)| Arc::new(m))
        } else {
            None
        };
        *MORCEAU.lock().unwrap() = m;
    }
}

fn est_spotify(s: &Session) -> bool {
    s.SourceAppUserModelId().is_ok_and(|n| n.to_string().to_ascii_lowercase().contains("spotify"))
}

/// Celle de Spotify. Windows la donne parfois sans nom de programme : on la reconnaît alors au
/// titre, qui est aussi celui de la fenêtre.
fn session_spotify(f: impl Fn() -> Option<Fenetre>) -> windows::core::Result<Session> {
    let toutes: Vec<Session> = liste()?.GetSessions()?.into_iter().collect();
    if let Some(s) = toutes.iter().find(|s| est_spotify(s)) {
        return Ok(s.clone());
    }
    for s in toutes {
        if s.SourceAppUserModelId().is_ok_and(|n| n.is_empty()) && f().is_some_and(|f| meme_titre(&s, &f.titre).unwrap_or(false)) {
            return Ok(s);
        }
    }
    Err(windows::core::Error::empty())
}

fn meme_titre(s: &Session, fenetre: &str) -> windows::core::Result<bool> {
    let titre = attendre!(s.TryGetMediaPropertiesAsync()?)?.Title()?.to_string();
    Ok(match fenetre::chanson(fenetre) {
        Some((_, t)) => t == titre,
        // En pause, la fenêtre ne dit plus le titre.
        None => !titre.is_empty() && s.GetPlaybackInfo()?.PlaybackStatus()? != Lecture::Playing,
    })
}

/// Celle que Windows met en avant.
fn session_devant() -> windows::core::Result<Session> {
    liste()?.GetCurrentSession()
}

fn agir(f: Faire) -> windows::core::Result<()> {
    if f == Faire::Ouvrir {
        return Err(windows::core::Error::empty());
    }
    match session_spotify(fenetre::trouver) {
        Ok(s) => agir_sur(&s, f),
        Err(_) if fenetre::trouver().is_some_and(|w| w.faire(f)) => Ok(()),
        Err(e) => Err(e),
    }
}

fn agir_sur(s: &Session, f: Faire) -> windows::core::Result<()> {
    let etat = || s.GetPlaybackInfo();
    // Dans la macro : si le clic d'avant est encore sans réponse, celui-ci ne part pas.
    attendre!(match f {
        Faire::EnCours | Faire::LecturePause => s.TryTogglePlayPauseAsync()?,
        Faire::Suivant => s.TrySkipNextAsync()?,
        Faire::Precedent => s.TrySkipPreviousAsync()?,
        Faire::Aleatoire => s.TryChangeShuffleActiveAsync(!etat()?.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false))?,
        Faire::Repeter => {
            let coupe = etat()?.AutoRepeatMode().and_then(|v| v.Value()).unwrap_or(Repetition::None) == Repetition::None;
            s.TryChangeAutoRepeatModeAsync(if coupe { Repetition::List } else { Repetition::None })?
        }
        Faire::Ouvrir => return Ok(()),
    })?;
    Ok(())
}

/// Le morceau, et par où on l'a su.
fn lire(connu: &mut Option<Connu>) -> windows::core::Result<(Morceau, &'static str)> {
    match session_spotify(fenetre::trouver).and_then(|s| lire_session(&s, true, connu)) {
        Ok(m) => return Ok((m, "Spotify")),
        Err(e) if liste_perdue(&e) => LISTE.set(None),
        Err(_) => {}
    }
    let f = fenetre::trouver();
    if let Some((artiste, titre)) = f.as_ref().and_then(|f| fenetre::chanson(&f.titre)) {
        return Ok((par_la_fenetre(Some((artiste, titre)), connu), PAR_LA_FENETRE));
    }
    match session_devant().and_then(|s| lire_session(&s, false, connu)) {
        Ok(m) => Ok((m, "un autre programme")),
        Err(_) if f.is_some() => Ok((par_la_fenetre(None, connu), PAR_LA_FENETRE)),
        Err(e) => Err(e),
    }
}

/// Sans pochette. En pause, la fenêtre ne dit plus rien : on garde le dernier titre vu.
fn par_la_fenetre(chanson: Option<(&str, &str)>, connu: &mut Option<Connu>) -> Morceau {
    if let Some((artiste, titre)) = chanson {
        if connu.as_ref().is_none_or(|c| c.titre != titre || c.artiste != artiste) {
            *connu = Some(Connu { titre: titre.into(), artiste: artiste.into(), depuis: Instant::now(), pochette: String::new(), suivi: None });
        }
    }
    let (titre, artiste, pochette) = connu.as_ref().map_or_else(|| ("Spotify".into(), String::new(), String::new()), |c| (c.titre.clone(), c.artiste.clone(), c.pochette.clone()));
    Morceau { titre, artiste, pochette, joue: chanson.is_some(), spotify: true, ..Default::default() }
}

fn lire_session(s: &Session, spotify: bool, connu: &mut Option<Connu>) -> windows::core::Result<Morceau> {
    let (etat, programme) = (s.GetPlaybackInfo()?, s.SourceAppUserModelId()?.to_string());
    let a_jour = connu.as_ref().is_some_and(|c| {
        c.depuis.elapsed() >= POCHETTE_EN_RETARD && c.suivi.as_ref().is_some_and(|x| x.programme == programme && x.lu.elapsed() < RELIRE && !x.change.load(Ordering::SeqCst))
    });
    if !a_jour {
        // Avant la lecture : un changement pendant qu'on lit doit faire relire.
        let mut suivi = connu.as_mut().and_then(|c| c.suivi.take()).filter(|x| x.programme == programme).or_else(|| Suivi::nouveau(s, programme));
        if let Some(x) = &mut suivi {
            x.change.store(false, Ordering::SeqCst);
            x.lu = Instant::now();
        }
        let infos = attendre!(s.TryGetMediaPropertiesAsync()?)?;
        let (titre, artiste) = (infos.Title()?.to_string(), infos.Artist()?.to_string());
        if titre.is_empty() {
            return Err(windows::core::Error::empty());
        }
        if connu.as_ref().is_none_or(|c| c.titre != titre || c.artiste != artiste) {
            *connu = Some(Connu { titre, artiste, depuis: Instant::now(), pochette: String::new(), suivi: None });
        }
        let c = connu.as_mut().expect("vient d'être mis");
        c.suivi = suivi;
        if c.pochette.is_empty() || c.depuis.elapsed() < POCHETTE_EN_RETARD {
            if let Some(p) = infos.Thumbnail().and_then(|t| octets(&t)).ok().and_then(|o| miniature(&o)) {
                c.pochette = p;
            }
        }
    }
    let c = connu.as_ref().expect("lu à l'instant ou avant");
    Ok(Morceau {
        titre: c.titre.clone(),
        artiste: c.artiste.clone(),
        joue: etat.PlaybackStatus()? == Lecture::Playing,
        aleatoire: etat.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false),
        repete: etat.AutoRepeatMode().and_then(|v| v.Value()).is_ok_and(|m| m != Repetition::None),
        spotify,
        pochette: c.pochette.clone(),
    })
}

fn octets(image: &IRandomAccessStreamReference) -> windows::core::Result<Vec<u8>> {
    let f = attendre!(image.OpenReadAsync()?)?;
    let n = f.Size()?;
    if n == 0 || n > POCHETTE_MAX {
        return Err(windows::core::Error::empty());
    }
    let lecteur = DataReader::CreateDataReader(&f)?;
    let lus = attendre!(lecteur.LoadAsync(n as u32)?)?;
    let mut v = vec![0; lus as usize];
    lecteur.ReadBytes(&mut v)?;
    Ok(v)
}

/// Pour la démo et les tests.
pub fn exemple() -> Arc<Morceau> {
    static EXEMPLE: std::sync::OnceLock<Arc<Morceau>> = std::sync::OnceLock::new();
    EXEMPLE
        .get_or_init(|| {
            let dessin = r##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96"><defs><linearGradient id="a" x2="1" y2="1"><stop stop-color="#f59e0b"/><stop offset=".5" stop-color="#ec4899"/><stop offset="1" stop-color="#312e81"/></linearGradient></defs><rect width="96" height="96" fill="url(#a)"/><circle cx="60" cy="40" r="17" fill="#fff" fill-opacity=".85"/><path d="M0 70L30 48L52 66L70 54L96 74V96H0Z" fill="#1e1b4b"/></svg>"##;
            Arc::new(Morceau { titre: "Nuit violette".into(), artiste: "Morceau d'essai".into(), joue: true, spotify: true, pochette: crate::dessin::pochette(dessin).unwrap_or_default(), ..Default::default() })
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trop_de_fils_et_on_ne_demande_plus_rien() {
        let (tx, rx) = channel::<()>();
        let avant = fils();
        assert!(avant > 0);
        let rx = Arc::new(Mutex::new(rx));
        let f: Vec<_> = (0..60).map(|_| { let rx = rx.clone(); std::thread::spawn(move || drop(rx.lock().map(|r| r.recv()))) }).collect();
        assert!(fils() >= avant + 40, "les fils se comptent");
        drop(tx);
        f.into_iter().for_each(|f| f.join().unwrap());
        let mut frein = Frein::default();
        assert!(!frein.verifier(|| FILS_MAX));
        assert!(!frein.verifier(|| FILS_MAX + 1), "on ne recompte pas à chaque regard");
        frein.compte = None;
        assert!(frein.verifier(|| FILS_MAX + 1));
        frein.compte = None;
        assert!(frein.verifier(|| 1), "il reste tiré");
    }

    /// La fuite du 30/12/2026 : chaque demande sans réponse en faisait naître une autre.
    #[test]
    fn une_demande_sans_reponse_n_en_cree_pas_d_autres() {
        let abandons = AtomicUsize::new(0);
        let repond = Arc::new(AtomicBool::new(false));
        let en_suspens = |depuis: Instant| {
            let r = repond.clone();
            Some(Suspens { depuis, finie: Box::new(move || r.load(Ordering::SeqCst)) })
        };
        let s = Mutex::new(None);
        assert!(libre(&s, &abandons), "rien en attente");
        *s.lock().unwrap() = en_suspens(Instant::now());
        assert!((0..100_000).all(|_| !libre(&s, &abandons)));
        repond.store(true, Ordering::SeqCst);
        assert!(libre(&s, &abandons) && s.lock().unwrap().is_none(), "Windows a fini par répondre");
        repond.store(false, Ordering::SeqCst);
        // Même muet pendant des jours, on s'arrête à vingt.
        let Some(vieux) = Instant::now().checked_sub(SANS_REPONSE) else { return };
        let refaites = (0..1000)
            .filter(|_| {
                *s.lock().unwrap() = en_suspens(vieux);
                libre(&s, &abandons)
            })
            .count();
        assert_eq!(refaites, ABANDONS_MAX);
    }

    /// À lancer à la main, pendant qu'un programme joue un titre avec une pochette.
    #[test]
    #[ignore]
    fn un_vrai_morceau() {
        let mut connu = None;
        let (m, voie) = lire(&mut connu).unwrap();
        println!("{voie}");
        println!("{} / {} / joue {} / pochette {} octets", m.titre, m.artiste, m.joue, m.pochette.len());
        assert!(!m.pochette.is_empty());
        for _ in 0..2 {
            let avant = lire(&mut connu).unwrap().0.joue;
            agir_sur(&session_devant().unwrap(), Faire::LecturePause).unwrap();
            std::thread::sleep(Duration::from_millis(700));
            assert_ne!(avant, lire(&mut connu).unwrap().0.joue);
        }
        agir_sur(&session_devant().unwrap(), Faire::Suivant).unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        println!("ensuite : {}", lire(&mut connu).unwrap().0.titre);
    }

    /// À lancer à la main avec un faux Spotify.exe, qui n'a qu'une fenêtre (`outils/faux-spotify`).
    #[test]
    #[ignore]
    fn la_fenetre_prend_le_relais() {
        let mut connu = None;
        let attendre_que = |connu: &mut Option<Connu>, titre: &str, joue: bool| {
            std::thread::sleep(Duration::from_millis(300));
            let (m, voie) = lire(connu).unwrap();
            assert_eq!((voie, m.artiste.as_str(), m.titre.as_str(), m.joue, m.spotify), ("Spotify, par sa fenêtre", "Artiste", titre, joue, true));
        };
        attendre_que(&mut connu, "Titre 1 - Live", true);
        agir(Faire::LecturePause).unwrap();
        attendre_que(&mut connu, "Titre 1 - Live", false);
        agir(Faire::EnCours).unwrap();
        attendre_que(&mut connu, "Titre 1 - Live", true);
        agir(Faire::Suivant).unwrap();
        attendre_que(&mut connu, "Titre 2 - Live", true);
        agir(Faire::Precedent).unwrap();
        attendre_que(&mut connu, "Titre 1 - Live", true);
        assert!(agir(Faire::Aleatoire).is_err());
    }

    /// Demande vraiment à Windows. Sans rien qui joue, il répond quand même.
    #[test]
    fn windows_repond_meme_sans_musique() {
        vouloir(true);
        std::thread::sleep(Duration::from_millis(900));
        let _ = en_cours();
        println!("programmes : {}", programmes().unwrap());
        vouloir(false);
        std::thread::sleep(Duration::from_millis(900));
        assert!(en_cours().is_none());
    }
}
