//! Ce que joue Spotify, et de quoi le commander. Tout vient de Windows : la même source que ses
//! propres boutons de lecture. Ni compte, ni réseau. Les playlists et les titres likés, eux,
//! demanderaient les deux.
//!
//! Un seul fil, lancé au premier besoin, qui dort quand rien ne montre de musique.

use crate::dessin::miniature;
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Lecture,
};
use windows::Media::MediaPlaybackAutoRepeatMode as Repetition;
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};

const REGARD: Duration = Duration::from_millis(600);
/// La pochette arrive souvent après le titre : on la relit pendant ce temps.
const POCHETTE_EN_RETARD: Duration = Duration::from_secs(4);
const POCHETTE_MAX: u64 = 8 * 1024 * 1024;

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
}

fn boucle(rx: Receiver<Ordre>) {
    let (mut voulu, mut connu) = (false, None);
    let mut attente = REGARD;
    loop {
        let ordre = if voulu { rx.recv_timeout(attente) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        attente = REGARD;
        match ordre {
            Ok(Ordre::Vouloir(oui)) => voulu = oui,
            Ok(Ordre::Faire(f)) => {
                if agir(f).is_err() {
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
        let m = if voulu { lire(&mut connu).ok().map(Arc::new) } else { None };
        *MORCEAU.lock().unwrap() = m;
    }
}

fn est_spotify(s: &Session) -> bool {
    s.SourceAppUserModelId().is_ok_and(|n| n.to_string().to_ascii_lowercase().contains("spotify"))
}

/// Celle de Spotify, sinon celle que Windows met en avant.
fn session(spotify_seulement: bool) -> windows::core::Result<Session> {
    let toutes = Sessions::RequestAsync()?.join()?;
    match toutes.GetSessions()?.into_iter().find(est_spotify) {
        Some(s) => Ok(s),
        None if spotify_seulement => Err(windows::core::Error::empty()),
        None => toutes.GetCurrentSession(),
    }
}

fn agir(f: Faire) -> windows::core::Result<()> {
    if f == Faire::Ouvrir {
        return Err(windows::core::Error::empty());
    }
    agir_sur(&session(true)?, f)
}

fn agir_sur(s: &Session, f: Faire) -> windows::core::Result<()> {
    let etat = || s.GetPlaybackInfo();
    match f {
        Faire::EnCours | Faire::LecturePause => s.TryTogglePlayPauseAsync()?,
        Faire::Suivant => s.TrySkipNextAsync()?,
        Faire::Precedent => s.TrySkipPreviousAsync()?,
        Faire::Aleatoire => s.TryChangeShuffleActiveAsync(!etat()?.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false))?,
        Faire::Repeter => {
            let coupe = etat()?.AutoRepeatMode().and_then(|v| v.Value()).unwrap_or(Repetition::None) == Repetition::None;
            s.TryChangeAutoRepeatModeAsync(if coupe { Repetition::List } else { Repetition::None })?
        }
        Faire::Ouvrir => return Ok(()),
    }
    .join()?;
    Ok(())
}

fn lire(connu: &mut Option<Connu>) -> windows::core::Result<Morceau> {
    let s = session(false)?;
    let (infos, etat) = (s.TryGetMediaPropertiesAsync()?.join()?, s.GetPlaybackInfo()?);
    let (titre, artiste) = (infos.Title()?.to_string(), infos.Artist()?.to_string());
    if titre.is_empty() {
        return Err(windows::core::Error::empty());
    }
    if connu.as_ref().is_none_or(|c| c.titre != titre || c.artiste != artiste) {
        *connu = Some(Connu { titre: titre.clone(), artiste: artiste.clone(), depuis: Instant::now(), pochette: String::new() });
    }
    let c = connu.as_mut().expect("vient d'être mis");
    if c.pochette.is_empty() || c.depuis.elapsed() < POCHETTE_EN_RETARD {
        if let Some(p) = infos.Thumbnail().and_then(|t| octets(&t)).ok().and_then(|o| miniature(&o)) {
            c.pochette = p;
        }
    }
    Ok(Morceau {
        titre,
        artiste,
        joue: etat.PlaybackStatus()? == Lecture::Playing,
        aleatoire: etat.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false),
        repete: etat.AutoRepeatMode().and_then(|v| v.Value()).is_ok_and(|m| m != Repetition::None),
        spotify: est_spotify(&s),
        pochette: c.pochette.clone(),
    })
}

fn octets(image: &IRandomAccessStreamReference) -> windows::core::Result<Vec<u8>> {
    let f = image.OpenReadAsync()?.join()?;
    let n = f.Size()?;
    if n == 0 || n > POCHETTE_MAX {
        return Err(windows::core::Error::empty());
    }
    let lecteur = DataReader::CreateDataReader(&f)?;
    let lus = lecteur.LoadAsync(n as u32)?.join()?;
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

    /// À lancer à la main, pendant qu'un programme joue un titre avec une pochette.
    #[test]
    #[ignore]
    fn un_vrai_morceau() {
        let mut connu = None;
        let m = lire(&mut connu).unwrap();
        println!("{} / {} / joue {} / pochette {} octets", m.titre, m.artiste, m.joue, m.pochette.len());
        assert!(!m.pochette.is_empty());
        for _ in 0..2 {
            let avant = lire(&mut connu).unwrap().joue;
            agir_sur(&session(false).unwrap(), Faire::LecturePause).unwrap();
            std::thread::sleep(Duration::from_millis(700));
            assert_ne!(avant, lire(&mut connu).unwrap().joue);
        }
        agir_sur(&session(false).unwrap(), Faire::Suivant).unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        println!("ensuite : {}", lire(&mut connu).unwrap().titre);
    }

    /// Demande vraiment à Windows. Sans rien qui joue, il répond quand même.
    #[test]
    fn windows_repond_meme_sans_musique() {
        vouloir(true);
        std::thread::sleep(Duration::from_millis(900));
        let _ = en_cours();
        assert!(Sessions::RequestAsync().is_ok());
        vouloir(false);
        std::thread::sleep(Duration::from_millis(900));
        assert!(en_cours().is_none());
    }
}
