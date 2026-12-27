//! Les appareils d'iCUE, en direct : leurs couleurs, et ce que CinnaSync peint par-dessus.
//!
//! Un seul fil parle à iCUE : si iCUE se fige, l'interface et la souris continuent. Il ne
//! lit les couleurs que si quelqu'un les regarde, et se reconnecte tout seul.

use crate::appareil::{Genre, Source, Suivi};
use crate::commandes::Commande;
use crate::couleur::Rgb;
use crate::icue::{Appareil as AppareilIcue, Controle, Erreur, Icue};
use crate::reglages_appareil::{ReglagesAppareil, Son};
use crate::touches_g::{self, Message};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const RYTHME: Duration = Duration::from_millis(50);
const REPOS: Duration = Duration::from_millis(250);
/// Sans demande depuis ce temps, plus personne ne regarde.
const REGARDE: Duration = Duration::from_secs(1);
const NOUVELLE_LISTE: Duration = Duration::from_secs(5);
const NOUVEL_ESSAI: Duration = Duration::from_secs(4);

/// Vérifie qu'iCUE montre bien ce qu'on lui a envoyé.
const CONTROLE_VISUEL: Duration = Duration::from_secs(2);
/// Contrôles ratés de suite avant de le dire : iCUE peut avoir un instant de retard.
const RATES: u32 = 3;

type Peinture = Vec<Option<Rgb>>;

struct Partage {
    resultat: Result<Vec<Suivi>, String>,
    demande: Instant,
    voulu: HashMap<String, Peinture>,
    sons: Vec<(String, Son, i32)>,
}

pub struct Direct {
    partage: Arc<Mutex<Partage>>,
    touches: Sender<Message>,
    /// Se ferme quand le fil a fini.
    fini: Receiver<()>,
}

impl Direct {
    /// `dossier` : là où se trouve la DLL de Corsair. `commandes` : ce que demandent les touches G.
    /// `journal` : ce qu'iCUE répond, pour comprendre un appareil qui ne suit pas.
    pub fn demarrer(dossier: PathBuf, commandes: Sender<Commande>, journal: PathBuf) -> Direct {
        let partage = Arc::new(Mutex::new(Partage {
            resultat: Err("Connexion à iCUE…".into()),
            demande: Instant::now(),
            voulu: HashMap::new(),
            sons: Vec::new(),
        }));
        let faible = Arc::downgrade(&partage);
        let touches = touches_g::demarrer(commandes);
        let vers_touches = touches.clone();
        let (en_cours, fini) = channel();
        let fil = std::thread::Builder::new().name("icue".into()).spawn(move || {
            let _en_cours: Sender<()> = en_cours;
            let mut journal = Journal::nouveau(&journal);
            while faible.strong_count() > 0 {
                let r = suivre(&dossier, &faible, &vers_touches, &mut journal);
                let _ = vers_touches.send(Message::ToutRelacher);
                if let Err(e) = r {
                    journal.noter("iCUE", e.to_string());
                    publier(&faible, Err(e.to_string()));
                    std::thread::sleep(NOUVEL_ESSAI);
                }
            }
        });
        if let Err(e) = fil {
            partage.lock().unwrap().resultat = Err(format!("Lecture d'iCUE impossible : {e}"));
        }
        Direct { partage, touches, fini }
    }
}

impl Drop for Direct {
    /// Laisse au fil le temps de se déconnecter d'iCUE, qui reprend alors ses couleurs.
    fn drop(&mut self) {
        self.partage = Arc::new(Mutex::new(Partage { resultat: Ok(Vec::new()), demande: Instant::now(), voulu: HashMap::new(), sons: Vec::new() }));
        let _ = self.fini.recv_timeout(Duration::from_millis(800));
    }
}

impl Source for Direct {
    fn appareils(&mut self, regarder: bool) -> Result<Vec<Suivi>, String> {
        let mut p = self.partage.lock().unwrap();
        if regarder {
            p.demande = Instant::now();
        }
        p.resultat.clone()
    }
    fn peindre(&mut self, id: &str, leds: Peinture) {
        self.partage.lock().unwrap().voulu.insert(id.into(), leds);
    }
    fn regler_son(&mut self, id: &str, son: Son, valeur: i32) -> Result<(), String> {
        self.partage.lock().unwrap().sons.push((id.into(), son, valeur));
        Ok(())
    }
    fn definir_reglages(&mut self, reglages: &BTreeMap<String, ReglagesAppareil>) {
        let _ = self.touches.send(Message::Actions(touches_g::actions(reglages)));
    }
}

/// Rend `false` quand plus personne n'attend de couleurs : l'appli se ferme.
fn publier(faible: &Weak<Mutex<Partage>>, r: Result<Vec<Suivi>, String>) -> bool {
    let Some(p) = faible.upgrade() else { return false };
    p.lock().unwrap().resultat = r;
    true
}

fn relayer(faible: Weak<Mutex<Partage>>, vers: Sender<Message>) -> Sender<crate::icue::Touche> {
    let (tx, rx) = channel::<crate::icue::Touche>();
    let _ = std::thread::Builder::new().name("touches-icue".into()).spawn(move || {
        for (id, n, appuyee) in rx {
            let Some(p) = faible.upgrade() else { return };
            let nom = p.lock().unwrap().resultat.as_ref().ok().and_then(|l| l.iter().find(|s| s.id == id).map(|s| s.nom.clone()));
            if let Some(nom) = nom {
                let _ = vers.send(Message::Touche(nom, n, appuyee));
            }
        }
    });
    tx
}

/// Une ligne par nouveauté, jamais deux fois la même de suite pour un appareil.
struct Journal {
    fichier: Option<std::fs::File>,
    dernier: HashMap<String, String>,
    debut: Instant,
}

impl Journal {
    fn nouveau(chemin: &std::path::Path) -> Journal {
        Journal { fichier: std::fs::File::create(chemin).ok(), dernier: HashMap::new(), debut: Instant::now() }
    }

    fn noter(&mut self, qui: &str, quoi: String) {
        if self.dernier.get(qui) == Some(&quoi) {
            return;
        }
        if let Some(f) = &mut self.fichier {
            let _ = writeln!(f, "{:>7.1} s  {qui} : {quoi}", self.debut.elapsed().as_secs_f32());
        }
        self.dernier.insert(qui.into(), quoi);
    }
}

/// Ce que donnent les relectures d'un appareil peint.
struct Verdict {
    quand: Instant,
    rates: u32,
}

struct Ligne {
    appareil: AppareilIcue,
    suivi: Suivi,
}

/// Suit iCUE jusqu'à la fermeture de l'appli (`Ok`) ou jusqu'à une erreur.
fn suivre(dossier: &std::path::Path, faible: &Weak<Mutex<Partage>>, touches: &Sender<Message>, journal: &mut Journal) -> Result<(), Erreur> {
    let icue = Icue::connecter(dossier, Duration::from_secs(7))?;
    journal.noter("iCUE", format!("connecté, {}", icue.versions()));
    let controle = icue.controle()?;
    let mut verdicts: HashMap<String, Verdict> = HashMap::new();
    // Sans les touches G, le reste marche quand même.
    let sans_touches = controle.suivre_touches(relayer(faible.clone(), touches.clone())).err();
    let mut liste: Vec<Ligne> = Vec::new();
    let mut liste_le: Option<Instant> = None;
    let mut applique: HashMap<String, Peinture> = HashMap::new();
    // Ce que CinnaSync a déjà peint au moins une fois, donc qu'il faut savoir rendre.
    let mut peints: HashSet<String> = HashSet::new();
    loop {
        let Some(p) = faible.upgrade() else { return Ok(()) };
        let (regarde, voulu, sons) = {
            let mut p = p.lock().unwrap();
            (p.demande.elapsed() < REGARDE, p.voulu.clone(), std::mem::take(&mut p.sons))
        };
        drop(p);
        if !icue.connecte() {
            return Err(Erreur::PasDeReponse);
        }
        for (id, son, valeur) in sons {
            if let Some(l) = liste.iter_mut().find(|l| l.suivi.id == id) {
                l.suivi.probleme = controle.regler_son(&l.appareil, son, valeur).err().map(|e| e.to_string());
                l.suivi.sons = controle.sons(&l.appareil);
            }
        }
        if liste_le.is_none_or(|t| t.elapsed() >= NOUVELLE_LISTE) {
            liste = lister(&icue, &controle, &liste)?;
            if let Some(e) = &sans_touches {
                liste.iter_mut().filter(|l| !l.suivi.touches_g.is_empty()).for_each(|l| l.suivi.probleme = Some(format!("Touches G : {e}")));
            }
            for l in &liste {
                let (a, s) = (&l.appareil, &l.suivi);
                let sons: Vec<_> = s.sons.iter().map(|x| format!("{:?} {}{}", x.son, x.valeur, if x.reglable { "" } else { " (lecture seule)" })).collect();
                // Numéros des LED par groupe du SDK, pour vérifier le dessin du clavier.
                let numeros: Vec<_> = s.ids.iter().map(|i| format!("{}:{}", i >> 16, i & 0xffff)).collect();
                journal.noter(&format!("{} (numéros)", s.nom), numeros.join(" "));
                journal.noter(
                    &format!("{} (fiche)", s.nom),
                    format!("{}, {} LED annoncées, {} placées, sons : {}", crate::icue::nom_genre(a.genre), a.nb_led, s.ids.len(), sons.join(", ")),
                );
            }
            liste_le = Some(Instant::now());
            // Un appareil rebranché a perdu ses couleurs : on les redit.
            applique.clear();
        }
        for l in &mut liste {
            peindre(&controle, l, voulu.get(&l.suivi.id), &mut applique, &mut peints)?;
            relire(&icue, l, applique.get(&l.suivi.id), &mut verdicts, journal)?;
            if regarde {
                lire(&icue, l, voulu.get(&l.suivi.id))?;
            }
        }
        if !publier(faible, Ok(liste.iter().map(|l| l.suivi.clone()).collect())) {
            return Ok(());
        }
        let actif = regarde || voulu.values().flatten().any(|c| c.is_some());
        std::thread::sleep(if actif { RYTHME } else { REPOS });
    }
}

fn lister(icue: &Icue, controle: &Controle, avant: &[Ligne]) -> Result<Vec<Ligne>, Erreur> {
    let mut liste = Vec::new();
    for a in icue.appareils()?.into_iter().filter(|a| a.nb_led > 0) {
        // Un appareil débranché entre-temps ne doit pas cacher les autres.
        let Ok(p) = icue.positions(&a) else { continue };
        let id = a.identifiant();
        let ids: Vec<u32> = p.iter().map(|p| p.0).collect();
        let ancien = avant.iter().find(|l| l.suivi.id == id && l.suivi.ids == ids).map(|l| l.suivi.clone());
        let suivi = Suivi {
            id,
            nom: a.modele.clone(),
            genre: Genre::d_icue(a.genre),
            positions: normaliser(&p.iter().map(|p| (p.1, p.2)).collect::<Vec<_>>()),
            leds: ancien.as_ref().map_or_else(|| vec![Rgb::NOIR; p.len()], |s| s.leds.clone()),
            ids,
            batterie: controle.batterie(&a),
            sons: controle.sons(&a),
            touches_g: controle.touches_g(&a),
            probleme: ancien.and_then(|s| s.probleme),
            natif: false,
        };
        liste.push(Ligne { appareil: a, suivi });
    }
    Ok(liste)
}

fn peindre(c: &Controle, l: &mut Ligne, voulu: Option<&Peinture>, applique: &mut HashMap<String, Peinture>, peints: &mut HashSet<String>) -> Result<(), Erreur> {
    let s = &mut l.suivi;
    let Some(v) = voulu.filter(|v| v.len() == s.ids.len() && !s.genre.laisse_a_icue()) else { return Ok(()) };
    if applique.get(&s.id) == Some(v) || (!peints.contains(&s.id) && v.iter().all(|c| c.is_none())) {
        return Ok(());
    }
    match c.peindre(&l.appareil, &s.ids, v) {
        Err(Erreur::PasDeReponse) => return Err(Erreur::PasDeReponse),
        r => s.probleme = r.err().map(|e| e.to_string()),
    }
    peints.insert(s.id.clone());
    applique.insert(s.id.clone(), v.clone());
    Ok(())
}

/// Relit de temps en temps un appareil peint en entier : iCUE accepte parfois des couleurs sans
/// les montrer, et sans le dire.
fn relire(icue: &Icue, l: &mut Ligne, envoye: Option<&Peinture>, verdicts: &mut HashMap<String, Verdict>, journal: &mut Journal) -> Result<(), Erreur> {
    let s = &mut l.suivi;
    if let Some(p) = &s.probleme {
        journal.noter(&s.nom, p.clone());
    }
    let Some(envoye) = envoye.and_then(|v| v.iter().copied().collect::<Option<Vec<Rgb>>>()).filter(|v| !v.is_empty()) else {
        verdicts.remove(&s.id);
        return Ok(());
    };
    // Le premier contrôle attend un tour complet : iCUE a le temps d'appliquer.
    let v = verdicts.entry(s.id.clone()).or_insert(Verdict { quand: Instant::now(), rates: 0 });
    if s.probleme.is_none() && v.quand.elapsed() >= CONTROLE_VISUEL {
        v.quand = Instant::now();
        let lues: Vec<Rgb> = match icue.couleurs(&l.appareil, &s.ids) {
            Ok(c) => c.into_iter().map(|[r, v, b]| Rgb(r, v, b)).collect(),
            Err(Erreur::PasDeReponse) => return Err(Erreur::PasDeReponse),
            Err(e) => {
                journal.noter(&s.nom, format!("relecture impossible : {e}"));
                return Ok(());
            }
        };
        // Presque noir, tout se ressemble : ça ne prouve rien.
        let vives = envoye.iter().filter(|c| c.0.max(c.1).max(c.2) > 100).count();
        if vives * 2 < envoye.len() {
            return Ok(());
        }
        let bonnes = envoye.iter().zip(&lues).filter(|(a, b)| proches(**a, **b)).count();
        let suit = bonnes * 2 >= envoye.len();
        v.rates = if suit { 0 } else { v.rates + 1 };
        if suit {
            let c = envoye.iter().position(|c| c.0.max(c.1).max(c.2) > 100).unwrap_or(0);
            // La couleur n'est notée qu'au premier contrôle réussi : une animation remplirait le fichier.
            if journal.dernier.get(&s.nom).is_none_or(|d| !d.starts_with("iCUE dit")) {
                journal.noter(&s.nom, format!("iCUE dit montrer nos couleurs : envoyé {:?}, relu {:?}", envoye[c], lues[c]));
            }
        } else if v.rates == RATES {
            journal.noter(&s.nom, format!("iCUE accepte nos couleurs mais montre autre chose : {bonnes} LED bonnes sur {}, envoyé {:?}, relu {:?}", envoye.len(), envoye[0], lues[0]));
        }
    }
    if v.rates >= RATES && s.probleme.is_none() {
        s.probleme = Some("iCUE ne montre pas nos couleurs".into());
    }
    Ok(())
}

/// Assez semblables, avec de la marge pour une animation qui avance entre-temps.
fn proches(a: Rgb, b: Rgb) -> bool {
    a.0.abs_diff(b.0).max(a.1.abs_diff(b.1)).max(a.2.abs_diff(b.2)) <= 60
}

fn lire(icue: &Icue, l: &mut Ligne, voulu: Option<&Peinture>) -> Result<(), Erreur> {
    let s = &mut l.suivi;
    if voulu.is_some_and(|v| v.len() == s.ids.len() && v.iter().all(|c| c.is_some())) {
        return Ok(()); // tout est à nous : rien à apprendre d'iCUE
    }
    match icue.couleurs(&l.appareil, &s.ids) {
        Ok(c) => s.leds = c.into_iter().map(|[r, v, b]| Rgb(r, v, b)).collect(),
        Err(Erreur::PasDeReponse) => return Err(Erreur::PasDeReponse),
        Err(_) => {}
    }
    Ok(())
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
        let mut d = Direct::demarrer(PathBuf::from(r"C:\dossier-qui-n-existe-pas"), channel().0, std::env::temp_dir().join("cinnasync-essai-icue.log"));
        let debut = Instant::now();
        loop {
            let e = d.appareils(true).unwrap_err();
            if e.contains("DLL") || e.contains(".dll") {
                break;
            }
            assert!(debut.elapsed() < Duration::from_secs(3), "{e}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
