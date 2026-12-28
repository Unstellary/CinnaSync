//! Ce que font les boutons de la souris quand ils ont été changés.
//!
//! Ce qu'un bouton a enfoncé est toujours relâché, même si on change son rôle entre-temps ou
//! si la souris disparaît : aucune touche ne reste coincée.

use crate::commandes::Commande;
use crate::musique::Faire;
use crate::reglages_souris::{Action, Aller, Clic, Etape, Media};
use crate::touches;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Duration;

/// Assez long pour qu'un jeu voie la touche.
const APPUI: Duration = Duration::from_millis(20);

/// Là où partent les actions. Remplacé par un carnet dans les tests.
pub trait Sortie: Send + Sync + 'static {
    fn touches(&self, noms: &[String], appuyer: bool);
    fn clic(&self, c: Clic, appuyer: bool);
    fn media(&self, m: Media);
    fn texte(&self, t: &str);
    fn ouvrir(&self, cible: &str);
    fn commande(&self, c: Commande);
    fn precision(&self, active: bool);
    fn spotify(&self, f: Faire) {
        crate::musique::faire(f);
    }
}

struct Tache {
    etapes: Vec<Etape>,
    /// Passe à faux quand il faut s'arrêter.
    continuer: Arc<AtomicBool>,
    /// Reste vrai tant que le bouton est tenu.
    tenu: Option<Arc<AtomicBool>>,
}

pub struct Boutons {
    sortie: Arc<dyn Sortie>,
    actions: Vec<Action>,
    /// Les boutons Profil et Vitesse de la souris ont un rôle par défaut dans CinnaSync.
    souris: bool,
    /// L'action en cours de chaque bouton enfoncé.
    enfonces: Vec<Option<Action>>,
    tenus: Vec<Arc<AtomicBool>>,
    continuer: Arc<AtomicBool>,
    macros: Sender<Tache>,
}

impl Boutons {
    pub fn nouveaux(sortie: Arc<dyn Sortie>, nombre: usize, souris: bool) -> Boutons {
        let (macros, a_faire) = channel::<Tache>();
        let s = sortie.clone();
        // Les macros ont leur fil : une pause ne bloque pas les autres boutons.
        let _ = std::thread::Builder::new().name("macros".into()).spawn(move || {
            for t in a_faire {
                jouer(&*s, &t);
            }
        });
        Boutons {
            sortie,
            actions: vec![Action::Normal; nombre],
            souris,
            enfonces: vec![None; nombre],
            tenus: (0..nombre).map(|_| Arc::default()).collect(),
            continuer: Arc::new(AtomicBool::new(true)),
            macros,
        }
    }

    /// Autant d'actions que de boutons.
    pub fn definir(&mut self, actions: &[Action]) {
        self.actions.clone_from_slice(actions);
    }

    /// `masque` : un bit par bouton enfoncé.
    pub fn changer(&mut self, masque: u64) {
        for i in 0..self.actions.len() {
            match (masque & (1 << i) != 0, self.enfonces[i].is_some()) {
                (true, false) => {
                    let a = self.actions[i].clone();
                    self.appuyer(i, &a);
                    self.enfonces[i] = Some(a);
                }
                (false, true) => self.relacher(i),
                _ => {}
            }
        }
    }

    /// Relâche tout et arrête les macros.
    pub fn tout_relacher(&mut self) {
        self.continuer.store(false, Ordering::SeqCst);
        self.continuer = Arc::new(AtomicBool::new(true));
        (0..self.actions.len()).for_each(|i| self.relacher(i));
    }

    fn appuyer(&mut self, i: usize, a: &Action) {
        let s = &self.sortie;
        match a {
            // Ces quatre boutons ne font rien d'eux-mêmes en mode logiciel.
            Action::Normal if !self.souris => {}
            Action::Normal => match i {
                7 => s.commande(Commande::AmbianceSuivante),
                8 => s.commande(Commande::PalierDpiEcart { ecart: 1 }),
                9 => s.commande(Commande::PalierDpiEcart { ecart: -1 }),
                10 => s.commande(Commande::BasculerDeckEcran { visible: None }),
                _ => {}
            },
            Action::Rien => {}
            Action::Touches { touches, .. } => s.touches(touches, true),
            Action::Media { media } => s.media(*media),
            Action::Clic { clic } => s.clic(*clic, true),
            Action::VitessePlus => s.commande(Commande::PalierDpiEcart { ecart: 1 }),
            Action::VitesseMoins => s.commande(Commande::PalierDpiEcart { ecart: -1 }),
            Action::VitesseSuivante => s.commande(Commande::PalierDpiSuivant),
            Action::Precision => s.precision(true),
            Action::AmbianceSuivante => s.commande(Commande::AmbianceSuivante),
            Action::Ambiance { id } => s.commande(Commande::Ambiance { id: id.clone() }),
            Action::Lumieres => s.commande(Commande::Lumieres { allumees: None }),
            Action::LuminositePlus => s.commande(Commande::LuminositeEcart { ecart: 10 }),
            Action::LuminositeMoins => s.commande(Commande::LuminositeEcart { ecart: -10 }),
            // Lancer un programme peut prendre du temps : sur son propre fil.
            Action::Ouvrir { cible } => {
                let (s, cible) = (s.clone(), cible.clone());
                let _ = std::thread::Builder::new().name("ouvrir".into()).spawn(move || s.ouvrir(&cible));
            }
            Action::Deck { aller: Aller::Numero } => {}
            Action::Deck { aller } => s.commande(Commande::NaviguerStreamDeck { aller: *aller }),
            Action::Spotify { faire } => s.spotify(*faire),
            Action::DeckEcran => s.commande(Commande::BasculerDeckEcran { visible: None }),
            Action::Texte { texte } => self.lancer(vec![Etape::Texte { texte: texte.clone() }], None),
            Action::Macro { etapes, repeter } => {
                // Un nouveau témoin par appui : relâcher puis réappuyer ne relance pas l'ancien.
                self.tenus[i] = Arc::new(AtomicBool::new(true));
                self.lancer(etapes.clone(), repeter.then(|| self.tenus[i].clone()));
            }
        }
    }

    fn lancer(&self, etapes: Vec<Etape>, tenu: Option<Arc<AtomicBool>>) {
        let _ = self.macros.send(Tache { etapes, continuer: self.continuer.clone(), tenu });
    }

    fn relacher(&mut self, i: usize) {
        match self.enfonces[i].take() {
            Some(Action::Touches { touches, .. }) => self.sortie.touches(&touches, false),
            Some(Action::Clic { clic }) => self.sortie.clic(clic, false),
            Some(Action::Precision) => self.sortie.precision(false),
            Some(Action::Macro { .. }) => self.tenus[i].store(false, Ordering::SeqCst),
            _ => {}
        }
    }
}

impl Drop for Boutons {
    fn drop(&mut self) {
        self.tout_relacher();
    }
}

fn jouer(s: &dyn Sortie, t: &Tache) {
    let encore = || t.continuer.load(Ordering::SeqCst);
    loop {
        for e in &t.etapes {
            if !encore() {
                return;
            }
            match e {
                Etape::Touches { touches, .. } => {
                    s.touches(touches, true);
                    std::thread::sleep(APPUI);
                    s.touches(touches, false);
                }
                Etape::Pause { ms } => {
                    // Par petits bouts, pour s'arrêter vite.
                    let fin = std::time::Instant::now() + Duration::from_millis(*ms as u64);
                    while encore() {
                        let reste = fin.saturating_duration_since(std::time::Instant::now());
                        if reste.is_zero() {
                            break;
                        }
                        std::thread::sleep(reste.min(Duration::from_millis(50)));
                    }
                }
                Etape::Texte { texte } => s.texte(texte),
            }
        }
        if !t.tenu.as_ref().is_some_and(|t| t.load(Ordering::SeqCst)) {
            return;
        }
        std::thread::sleep(APPUI);
    }
}

/// Le vrai Windows. Les commandes partent dans un canal : ce fil n'attend jamais le coeur.
pub struct Windows {
    pub commandes: Sender<Commande>,
    pub precision: Box<dyn Fn(bool) + Send + Sync>,
}

impl Sortie for Windows {
    fn touches(&self, noms: &[String], appuyer: bool) {
        touches::touches(noms, appuyer);
    }
    fn clic(&self, c: Clic, appuyer: bool) {
        touches::clic(c, appuyer);
    }
    fn media(&self, m: Media) {
        touches::media(m);
    }
    fn texte(&self, t: &str) {
        touches::texte(t);
    }
    fn ouvrir(&self, cible: &str) {
        ouvrir(cible);
    }
    fn commande(&self, c: Commande) {
        let _ = self.commandes.send(c);
    }
    fn precision(&self, active: bool) {
        (self.precision)(active);
    }
}

pub(crate) fn ouvrir(cible: &str) {
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let large = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (verbe, cible) = (large("open"), large(&adresse(cible)));
    unsafe {
        let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        ShellExecuteW(std::ptr::null_mut(), verbe.as_ptr(), cible.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
        if com {
            CoUninitialize();
        }
    }
}

/// `youtube.com` devient une adresse ; un programme ou un chemin reste tel quel.
fn adresse(cible: &str) -> String {
    let c = cible.trim().trim_matches('"');
    let programme = [".exe", ".lnk", ".bat", ".cmd", ".msc", ".cpl", ".url"].iter().any(|f| c.to_ascii_lowercase().ends_with(f));
    if c.contains([':', '\\']) || !c.contains('.') || programme {
        c.to_string()
    } else {
        format!("https://{c}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::souris::NB_BOUTONS;
    use std::sync::Mutex;
    use std::time::Instant;

    #[derive(Default)]
    struct Carnet(Mutex<Vec<String>>);
    impl Carnet {
        fn note(&self, s: String) {
            self.0.lock().unwrap().push(s);
        }
        fn lu(&self) -> Vec<String> {
            std::mem::take(&mut *self.0.lock().unwrap())
        }
    }
    impl Sortie for Carnet {
        fn touches(&self, noms: &[String], appuyer: bool) {
            self.note(format!("{}{}", if appuyer { '+' } else { '-' }, noms.join("+")));
        }
        fn clic(&self, c: Clic, appuyer: bool) {
            self.note(format!("{}{c:?}", if appuyer { '+' } else { '-' }));
        }
        fn media(&self, m: Media) {
            self.note(format!("{m:?}"));
        }
        fn texte(&self, t: &str) {
            self.note(format!("texte {t}"));
        }
        fn ouvrir(&self, cible: &str) {
            self.note(format!("ouvrir {cible}"));
        }
        fn commande(&self, c: Commande) {
            self.note(serde_json::to_string(&c).unwrap());
        }
        fn precision(&self, active: bool) {
            self.note(format!("precision {active}"));
        }
    }

    fn boutons(f: impl Fn(&mut [Action; NB_BOUTONS])) -> (Arc<Carnet>, Boutons) {
        let c = Arc::new(Carnet::default());
        let mut b = Boutons::nouveaux(c.clone(), NB_BOUTONS, true);
        let mut a: [Action; NB_BOUTONS] = std::array::from_fn(|_| Action::Normal);
        f(&mut a);
        b.definir(&a);
        (c, b)
    }

    fn touche(n: &str) -> Action {
        Action::Touches { touches: vec!["ControlLeft".into(), n.into()], nom: n.into() }
    }

    fn attendre(c: &Carnet, ok: impl Fn(&[String]) -> bool) {
        let debut = Instant::now();
        while !ok(&c.0.lock().unwrap()) {
            assert!(debut.elapsed() < Duration::from_secs(3), "{:?}", c.0.lock().unwrap());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn les_boutons_normaux_restent_a_la_souris_sauf_profil_et_vitesse() {
        let (c, mut b) = boutons(|_| {});
        b.changer(0b111_1111);
        b.changer(0);
        assert!(c.lu().is_empty());
        for (bit, attendu) in [(7, "ambiance-suivante"), (8, "\"ecart\":1"), (9, "\"ecart\":-1")] {
            b.changer(1 << bit);
            b.changer(0);
            let lu = c.lu();
            assert!(lu.len() == 1 && lu[0].contains(attendu), "{lu:?}");
        }
    }

    #[test]
    fn tient_puis_relache_meme_si_le_role_change() {
        let (c, mut b) = boutons(|a| a[5] = touche("KeyC"));
        b.changer(1 << 5);
        b.changer(1 << 5 | 1 << 6); // rien de plus pour le bouton 5
        b.definir(&vec![Action::Rien; NB_BOUTONS]);
        b.changer(0);
        assert_eq!(c.lu(), ["+ControlLeft+KeyC", "-ControlLeft+KeyC"]);
    }

    #[test]
    fn la_souris_disparait_et_rien_ne_reste_coince() {
        let (c, mut b) = boutons(|a| {
            a[3] = Action::Precision;
            a[4] = Action::Clic { clic: Clic::Milieu };
            a[5] = touche("KeyV");
        });
        b.changer(0b11_1000);
        c.lu();
        b.tout_relacher();
        assert_eq!(c.lu(), ["precision false", "-Milieu", "-ControlLeft+KeyV"]);
        b.tout_relacher();
        assert!(c.lu().is_empty());
    }

    #[test]
    fn macro_dans_l_ordre_et_repetee_tant_que_le_bouton_est_tenu() {
        let etape = |n: &str| Etape::Touches { touches: vec![n.into()], nom: n.into() };
        let (c, mut b) = boutons(|a| {
            a[5] = Action::Macro { etapes: vec![etape("KeyA"), Etape::Pause { ms: 5 }, Etape::Texte { texte: "gg".into() }], repeter: false };
            a[6] = Action::Macro { etapes: vec![etape("KeyB")], repeter: true };
        });
        b.changer(1 << 5);
        attendre(&c, |l| l.len() == 3);
        assert_eq!(c.lu(), ["+KeyA", "-KeyA", "texte gg"]);
        b.changer(1 << 6);
        attendre(&c, |l| l.len() >= 6);
        b.changer(0);
        std::thread::sleep(Duration::from_millis(500));
        let lu = c.lu();
        assert!(lu.len() % 2 == 0 && lu.last().unwrap() == "-KeyB", "{lu:?}");
        std::thread::sleep(Duration::from_millis(80));
        assert!(c.lu().is_empty());
    }

    #[test]
    fn site_ou_programme() {
        for (a, b) in [
            ("youtube.com/feed", "https://youtube.com/feed"), ("https://x.fr", "https://x.fr"), ("notepad.exe", "notepad.exe"), ("calc", "calc"),
            (r#" "C:\Jeux\a.b\jeu.exe" "#, r"C:\Jeux\a.b\jeu.exe"), ("steam://run/1", "steam://run/1"),
        ] {
            assert_eq!(adresse(a), b);
        }
    }
}
