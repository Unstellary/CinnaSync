//! Les vraies couleurs d'iCUE, en direct et en lecture seule.
//!
//! Un seul fil parle à iCUE : si iCUE se fige, l'interface et la souris continuent. Il ne
//! lit les couleurs que si quelqu'un les regarde, et se reconnecte tout seul.

use crate::appareil::{Appareil, Genre, Source, Suivi};
use crate::couleur::Rgb;
use crate::icue::{Appareil as AppareilIcue, Erreur, Icue};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const RYTHME: Duration = Duration::from_millis(80);
const REPOS: Duration = Duration::from_millis(250);
/// Sans demande depuis ce temps, plus personne ne regarde.
const REGARDE: Duration = Duration::from_secs(1);
const NOUVELLE_LISTE: Duration = Duration::from_secs(5);
const NOUVEL_ESSAI: Duration = Duration::from_secs(4);

struct Partage {
    resultat: Result<Vec<Suivi>, String>,
    demande: Instant,
}

pub struct Direct(Arc<Mutex<Partage>>);

impl Direct {
    /// `dossier` : là où se trouve la DLL de Corsair.
    pub fn demarrer(dossier: PathBuf) -> Direct {
        let partage = Arc::new(Mutex::new(Partage { resultat: Err("Connexion à iCUE…".into()), demande: Instant::now() }));
        let faible = Arc::downgrade(&partage);
        let fil = std::thread::Builder::new().name("icue".into()).spawn(move || {
            while faible.strong_count() > 0 {
                if let Err(e) = suivre(&dossier, &faible) {
                    publier(&faible, Err(e.to_string()));
                    std::thread::sleep(NOUVEL_ESSAI);
                }
            }
        });
        if let Err(e) = fil {
            partage.lock().unwrap().resultat = Err(format!("Lecture d'iCUE impossible : {e}"));
        }
        Direct(partage)
    }
}

impl Source for Direct {
    fn appareils(&mut self) -> Result<Vec<Suivi>, String> {
        let mut p = self.0.lock().unwrap();
        p.demande = Instant::now();
        p.resultat.clone()
    }
}

/// Rend `false` quand plus personne n'attend de couleurs : l'appli se ferme.
fn publier(faible: &Weak<Mutex<Partage>>, r: Result<Vec<Suivi>, String>) -> bool {
    let Some(p) = faible.upgrade() else { return false };
    p.lock().unwrap().resultat = r;
    true
}

/// Lit iCUE jusqu'à la fermeture de l'appli (`Ok`) ou jusqu'à une erreur.
fn suivre(dossier: &std::path::Path, faible: &Weak<Mutex<Partage>>) -> Result<(), Erreur> {
    let icue = Icue::connecter(dossier, Duration::from_secs(7))?;
    let mut liste: Vec<(AppareilIcue, Vec<u32>, Suivi)> = Vec::new();
    let mut liste_le: Option<Instant> = None;
    loop {
        let Some(p) = faible.upgrade() else { return Ok(()) };
        let regarde = p.lock().unwrap().demande.elapsed() < REGARDE;
        drop(p);
        if !regarde && liste_le.is_some() {
            std::thread::sleep(REPOS);
            continue;
        }
        if liste_le.is_none_or(|t| t.elapsed() >= NOUVELLE_LISTE) {
            liste.clear();
            for a in icue.appareils()?.into_iter().filter(|a| a.nb_led > 0) {
                // Un appareil débranché entre-temps ne doit pas cacher les autres.
                let Ok(p) = icue.positions(&a) else { continue };
                let suivi = Suivi {
                    id: a.identifiant(),
                    nom: a.modele.clone(),
                    genre: Genre::d_icue(a.genre),
                    positions: normaliser(&p.iter().map(|p| (p.1, p.2)).collect::<Vec<_>>()),
                    leds: vec![Rgb::NOIR; p.len()],
                };
                liste.push((a, p.iter().map(|p| p.0).collect(), suivi));
            }
            liste_le = Some(Instant::now());
        }
        for (a, ids, suivi) in &mut liste {
            match icue.couleurs(a, ids) {
                Ok(c) => suivi.leds = c.into_iter().map(|[r, v, b]| Rgb(r, v, b)).collect(),
                Err(Erreur::PasDeReponse) => return Err(Erreur::PasDeReponse),
                Err(_) => {}
            }
        }
        if !publier(faible, Ok(liste.iter().map(|l| l.2.clone()).collect())) {
            return Ok(());
        }
        std::thread::sleep(RYTHME);
    }
}

/// Ramène des positions quelconques entre 0 et 1, du coin haut gauche au coin bas droit.
fn normaliser(p: &[(f64, f64)]) -> Vec<[f32; 2]> {
    let bornes = |f: fn(&(f64, f64)) -> f64| {
        let (min, max) = p.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        (min, if max > min { max - min } else { 1.0 })
    };
    let ((x0, l), (y0, h)) = (bornes(|p| p.0), bornes(|p| p.1));
    p.iter().map(|(x, y)| [((x - x0) / l) as f32, ((y - y0) / h) as f32]).collect()
}

/// La souris, tant que CinnaSync ne la pilote pas : montre la couleur qu'elle prendrait.
pub struct SourisApercu;

impl Appareil for SourisApercu {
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
        crate::souris::NB_LED
    }
    fn etat(&self) -> String {
        "Aperçu, pas encore pilotée".into()
    }
    fn afficher(&mut self, _leds: &[Rgb]) -> Result<(), String> {
        Ok(())
    }
    fn rendre_la_main(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn regler_dpi(&mut self, _dpi: u16) -> Result<(), String> {
        Err("CinnaSync ne règle pas encore la vitesse de ta souris.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_entre_0_et_1() {
        assert_eq!(normaliser(&[(10.0, -5.0), (30.0, 5.0), (20.0, 0.0)]), vec![[0.0, 0.0], [1.0, 1.0], [0.5, 0.5]]);
        // Une seule rangée, ou rien : pas de division par zéro.
        assert_eq!(normaliser(&[(0.0, 3.0), (4.0, 3.0)]), vec![[0.0, 0.0], [1.0, 0.0]]);
        assert!(normaliser(&[]).is_empty());
    }

    #[test]
    fn sans_dll_un_message_et_pas_de_plantage() {
        let mut d = Direct::demarrer(PathBuf::from(r"C:\dossier-qui-n-existe-pas"));
        let debut = Instant::now();
        loop {
            let e = d.appareils().unwrap_err();
            if e.contains("DLL") || e.contains(".dll") {
                break;
            }
            assert!(debut.elapsed() < Duration::from_secs(3), "{e}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
