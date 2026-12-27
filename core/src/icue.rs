//! SDK iCUE v4 (`iCUESDK.x64_2019.dll`).
//!
//! [`Icue`] ne fait que lire. [`Controle`], demandé à part, peint par-dessus iCUE, règle le
//! son d'un casque et suit les touches G. Tout passe par iCUE, en mode partagé : CinnaSync ne
//! prend jamais le contrôle exclusif, et ses couleurs disparaissent dès qu'il se déconnecte,
//! même s'il plante. Lecture reprise d'icue-evga-sync (MIT, brents-org).
//!
//! La DLL appartient à Corsair et n'est pas dans le dépôt : elle est chargée depuis le
//! dossier de l'exe, et son absence est une situation normale, pas un plantage.

use crate::couleur::Rgb;
use crate::reglages_appareil::{Son, VueSon, MAX_TOUCHES_G};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_MOD_NOT_FOUND, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
};

pub const NOM_DLL: &str = "iCUESDK.x64_2019.dll";

const TAILLE_M: usize = 128;
const MAX_APPAREILS: usize = 64;
const MAX_LED: usize = 512;
const TOUS: c_int = -1; // CDT_All = 0xFFFFFFFF

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct Version {
    majeur: c_int,
    mineur: c_int,
    correctif: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DetailsSession {
    client: Version,
    serveur: Version,
    icue: Version,
}

#[repr(C)]
struct ChangementEtat {
    etat: c_int,
    details: DetailsSession,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct InfoAppareil {
    genre: c_int,
    id: [c_char; TAILLE_M],
    serie: [c_char; TAILLE_M],
    modele: [c_char; TAILLE_M],
    nb_led: c_int,
    nb_canaux: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PositionLed {
    id: u32,
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CouleurLed {
    id: u32,
    r: u8,
    v: u8,
    b: u8,
    a: u8,
}

type FnRappel = extern "C" fn(*mut c_void, *const ChangementEtat);
type FnConnect = unsafe extern "C" fn(FnRappel, *mut c_void) -> c_int;
type FnDetails = unsafe extern "C" fn(*mut DetailsSession) -> c_int;
type FnDisconnect = unsafe extern "C" fn() -> c_int;
type FnAppareils = unsafe extern "C" fn(*const c_int, c_int, *mut InfoAppareil, *mut c_int) -> c_int;
type FnPositions = unsafe extern "C" fn(*const c_char, c_int, *mut PositionLed, *mut c_int) -> c_int;
type FnCouleurs = unsafe extern "C" fn(*const c_char, c_int, *mut CouleurLed) -> c_int;

/// Les seules fonctions de la DLL que CinnaSync connaît.
const FONCTIONS: [&CStr; 6] =
    [c"CorsairConnect", c"CorsairGetSessionDetails", c"CorsairDisconnect", c"CorsairGetDevices", c"CorsairGetLedPositions", c"CorsairGetLedColors"];

/// État de la session, mis à jour par un fil d'exécution de la DLL.
static ETAT: AtomicI32 = AtomicI32::new(0);

extern "C" fn sur_changement(_: *mut c_void, e: *const ChangementEtat) {
    if let Some(e) = unsafe { e.as_ref() } {
        ETAT.store(e.etat, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Erreur {
    DllAbsente,
    DllInutilisable(String),
    /// La DLL de Corsair a besoin du runtime Visual C++, absent de ce PC.
    RuntimeAbsent,
    /// iCUE est fermé, ou ne répond pas.
    PasDeReponse,
    /// iCUE est ouvert mais le SDK est désactivé dans ses réglages.
    Refuse,
    Appel(&'static str, i32),
}

impl std::fmt::Display for Erreur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Erreur::DllAbsente => write!(f, "Le fichier {NOM_DLL} n'est pas à côté de l'exe : remets les deux fichiers dans le même dossier."),
            Erreur::DllInutilisable(e) => write!(f, "Le fichier {NOM_DLL} ne se charge pas ({e})."),
            Erreur::RuntimeAbsent => write!(
                f,
                "Il manque un composant Microsoft (Visual C++). Installe-le avec cette commande dans PowerShell, puis recommence : \
                 winget install Microsoft.VCRedist.2015+.x64"
            ),
            Erreur::PasDeReponse => write!(f, "iCUE ne répond pas : ouvre iCUE, puis vérifie que le SDK est activé (Réglages > Général)."),
            Erreur::Refuse => write!(f, "iCUE refuse la connexion : active le SDK dans iCUE (Réglages > Général), puis recommence."),
            Erreur::Appel(quoi, code) => write!(f, "{quoi} a échoué : {} (code {code}).", nom_erreur(*code)),
        }
    }
}

fn nom_erreur(code: i32) -> &'static str {
    match code {
        0 => "réussi",
        1 => "pas connecté à iCUE",
        2 => "un autre logiciel a pris le contrôle",
        3 => "version d'iCUE incompatible",
        4 => "demande invalide",
        5 => "opération impossible pour le moment",
        6 => "appareil introuvable",
        7 => "interdit par les réglages d'iCUE",
        _ => "erreur inconnue",
    }
}

#[derive(Debug, Clone)]
pub struct Appareil {
    id: [c_char; TAILLE_M],
    pub modele: String,
    pub genre: i32,
    pub nb_led: usize,
    pub nb_canaux: usize,
}

impl Appareil {
    pub fn identifiant(&self) -> String {
        texte(&self.id)
    }
}

pub fn nom_genre(genre: i32) -> &'static str {
    match genre {
        0x0001 => "clavier",
        0x0002 => "souris",
        0x0004 => "tapis de souris",
        0x0008 => "casque",
        0x0010 => "support de casque",
        0x0020 => "contrôleur de ventilateurs",
        0x0040 => "contrôleur de LED",
        0x0080 => "mémoire (RAM)",
        0x0100 => "refroidissement",
        0x0200 => "carte mère",
        0x0400 => "carte graphique",
        0x0800 => "barre tactile",
        0x1000 => "manette",
        _ => "type inconnu",
    }
}

pub struct Icue {
    dll: HMODULE,
    details: FnDetails,
    deconnecter: FnDisconnect,
    appareils: FnAppareils,
    positions: FnPositions,
    couleurs: FnCouleurs,
}

impl Icue {
    /// Charge la DLL depuis `dossier` et attend la réponse d'iCUE au plus `attente`.
    pub fn connecter(dossier: &Path, attente: Duration) -> Result<Icue, Erreur> {
        let dll = dossier.join(NOM_DLL);
        if !dll.is_file() {
            return Err(Erreur::DllAbsente);
        }
        // Chemin complet et dossiers de recherche limités : aucune autre DLL ne peut s'y glisser.
        let chemin: Vec<u16> = dll.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let m = LoadLibraryExW(chemin.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
            if m.is_null() {
                return Err(match GetLastError() {
                    ERROR_MOD_NOT_FOUND => Erreur::RuntimeAbsent,
                    e => Erreur::DllInutilisable(format!("erreur Windows {e}")),
                });
            }
            let a: Vec<*const c_void> = FONCTIONS.iter().map(|n| adresse(m, n)).collect::<Result<_, _>>()?;
            let connect: FnConnect = std::mem::transmute(a[0]);
            let icue = Icue {
                dll: m,
                details: std::mem::transmute::<*const c_void, FnDetails>(a[1]),
                deconnecter: std::mem::transmute::<*const c_void, FnDisconnect>(a[2]),
                appareils: std::mem::transmute::<*const c_void, FnAppareils>(a[3]),
                positions: std::mem::transmute::<*const c_void, FnPositions>(a[4]),
                couleurs: std::mem::transmute::<*const c_void, FnCouleurs>(a[5]),
            };
            ETAT.store(0, Ordering::SeqCst);
            verifier("CorsairConnect", connect(sur_changement, std::ptr::null_mut()))?;
            let debut = Instant::now();
            // À partir d'ici, `icue` se déconnecte tout seul s'il est abandonné.
            loop {
                match ETAT.load(Ordering::SeqCst) {
                    6 => return Ok(icue),
                    4 => return Err(Erreur::Refuse),
                    _ if debut.elapsed() >= attente => return Err(Erreur::PasDeReponse),
                    _ => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        }
    }

    /// Faux dès qu'iCUE se ferme.
    pub fn connecte(&self) -> bool {
        ETAT.load(Ordering::SeqCst) == 6
    }

    /// De quoi agir sur les appareils, et plus seulement les lire.
    pub fn controle(&self) -> Result<Controle, Erreur> {
        unsafe {
            let a: Vec<*const c_void> = CONTROLE.iter().map(|n| adresse(self.dll, n)).collect::<Result<_, _>>()?;
            Ok(Controle {
                peindre: std::mem::transmute::<*const c_void, FnPeindre>(a[0]),
                info: std::mem::transmute::<*const c_void, FnInfoPropriete>(a[1]),
                lire: std::mem::transmute::<*const c_void, FnLirePropriete>(a[2]),
                ecrire: std::mem::transmute::<*const c_void, FnEcrirePropriete>(a[3]),
                liberer: std::mem::transmute::<*const c_void, FnLiberer>(a[4]),
                abonner: std::mem::transmute::<*const c_void, FnAbonner>(a[5]),
            })
        }
    }

    pub fn versions(&self) -> String {
        let mut d = DetailsSession::default();
        if unsafe { (self.details)(&mut d) } != 0 {
            return "inconnues".into();
        }
        let v = |v: Version| format!("{}.{}.{}", v.majeur, v.mineur, v.correctif);
        format!("iCUE {}, SDK {} (côté iCUE : {})", v(d.icue), v(d.client), v(d.serveur))
    }

    pub fn appareils(&self) -> Result<Vec<Appareil>, Erreur> {
        let mut infos: Vec<InfoAppareil> = vec![unsafe { std::mem::zeroed() }; MAX_APPAREILS];
        let mut n: c_int = 0;
        verifier("CorsairGetDevices", unsafe { (self.appareils)(&TOUS, MAX_APPAREILS as c_int, infos.as_mut_ptr(), &mut n) })?;
        Ok(infos[..(n.max(0) as usize).min(MAX_APPAREILS)]
            .iter()
            .map(|i| Appareil {
                id: i.id,
                modele: texte(&i.modele),
                genre: i.genre,
                nb_led: i.nb_led.max(0) as usize,
                nb_canaux: i.nb_canaux.max(0) as usize,
            })
            .collect())
    }

    /// Identifiants des LED d'un appareil. À lire une fois, puis à garder.
    pub fn leds(&self, a: &Appareil) -> Result<Vec<u32>, Erreur> {
        Ok(self.positions(a)?.into_iter().map(|p| p.0).collect())
    }

    /// Identifiant et place de chaque LED (en millimètres pour un clavier).
    pub fn positions(&self, a: &Appareil) -> Result<Vec<(u32, f64, f64)>, Erreur> {
        let mut p = vec![PositionLed::default(); MAX_LED];
        let mut n: c_int = 0;
        verifier("CorsairGetLedPositions", unsafe { (self.positions)(a.id.as_ptr(), MAX_LED as c_int, p.as_mut_ptr(), &mut n) })?;
        Ok(p[..(n.max(0) as usize).min(MAX_LED)].iter().map(|p| (p.id, p.x, p.y)).collect())
    }

    /// Couleurs affichées en ce moment, effets d'iCUE compris.
    pub fn couleurs(&self, a: &Appareil, leds: &[u32]) -> Result<Vec<[u8; 3]>, Erreur> {
        let mut c: Vec<CouleurLed> = leds.iter().map(|id| CouleurLed { id: *id, ..CouleurLed::default() }).collect();
        verifier("CorsairGetLedColors", unsafe { (self.couleurs)(a.id.as_ptr(), c.len() as c_int, c.as_mut_ptr()) })?;
        Ok(c.iter().map(|c| [c.r, c.v, c.b]).collect())
    }
}

// ------------------------------------------------------------------ agir

#[repr(C)]
#[derive(Clone, Copy)]
struct Tableau {
    elements: *mut c_void,
    nombre: u32,
}

#[repr(C)]
union Valeur {
    booleen: u8,
    entier: c_int,
    tableau: Tableau,
}

#[repr(C)]
struct Propriete {
    /// 0 booléen, 1 entier, 17 tableau d'entiers.
    genre: c_int,
    valeur: Valeur,
}

#[repr(C)]
struct ToucheBrute {
    appareil: [c_char; TAILLE_M],
    touche: c_int,
    appuyee: u8,
}

#[repr(C)]
struct EvenementBrut {
    /// 2 = touche G, M ou S.
    quoi: c_int,
    touche: *const ToucheBrute,
}

type FnPeindre = unsafe extern "C" fn(*const c_char, c_int, *const CouleurLed) -> c_int;
type FnInfoPropriete = unsafe extern "C" fn(*const c_char, c_int, u32, *mut c_int, *mut u32) -> c_int;
type FnLirePropriete = unsafe extern "C" fn(*const c_char, c_int, u32, *mut Propriete) -> c_int;
type FnEcrirePropriete = unsafe extern "C" fn(*const c_char, c_int, u32, *const Propriete) -> c_int;
type FnLiberer = unsafe extern "C" fn(*mut Propriete) -> c_int;
type FnAbonner = unsafe extern "C" fn(extern "C" fn(*mut c_void, *const EvenementBrut), *mut c_void) -> c_int;

/// Jamais de contrôle exclusif, ni de changement de priorité.
const CONTROLE: [&CStr; 6] = [
    c"CorsairSetLedColors", c"CorsairGetDevicePropertyInfo", c"CorsairReadDeviceProperty", c"CorsairWriteDeviceProperty", c"CorsairFreeProperty",
    c"CorsairSubscribeForEvents",
];

const TOUCHES_G: c_int = 8;
const BATTERIE: c_int = 9;

/// Une touche G : identifiant de l'appareil, numéro, appuyée.
pub type Touche = (String, u8, bool);
static AUX_TOUCHES: Mutex<Option<Sender<Touche>>> = Mutex::new(None);

extern "C" fn sur_evenement(_: *mut c_void, e: *const EvenementBrut) {
    let Some(e) = (unsafe { e.as_ref() }).filter(|e| e.quoi == 2) else { return };
    let Some(t) = (unsafe { e.touche.as_ref() }) else { return };
    if let (Ok(tx), Ok(n)) = (AUX_TOUCHES.lock(), u8::try_from(t.touche)) {
        if let Some(tx) = &*tx {
            let _ = tx.send((texte(&t.appareil), n, t.appuyee != 0));
        }
    }
}

pub struct Controle {
    peindre: FnPeindre,
    info: FnInfoPropriete,
    lire: FnLirePropriete,
    ecrire: FnEcrirePropriete,
    liberer: FnLiberer,
    abonner: FnAbonner,
}

impl Controle {
    /// `None` rend la LED à iCUE.
    pub fn peindre(&self, a: &Appareil, ids: &[u32], couleurs: &[Option<Rgb>]) -> Result<(), Erreur> {
        let c: Vec<CouleurLed> = ids
            .iter()
            .zip(couleurs)
            .map(|(id, c)| c.map_or(CouleurLed { id: *id, ..Default::default() }, |c| CouleurLed { id: *id, r: c.0, v: c.1, b: c.2, a: 255 }))
            .collect();
        verifier("CorsairSetLedColors", unsafe { (self.peindre)(a.id.as_ptr(), c.len() as c_int, c.as_ptr()) })
    }

    /// Lit une propriété, si l'appareil l'a. `f` reçoit la valeur avant qu'elle soit libérée.
    fn propriete<T>(&self, a: &Appareil, quoi: c_int, f: impl FnOnce(&Propriete) -> Option<T>) -> Option<(T, bool)> {
        const LISIBLE: u32 = 1;
        const MODIFIABLE: u32 = 2;
        unsafe {
            let (mut genre, mut drapeaux) = (0, 0);
            if (self.info)(a.id.as_ptr(), quoi, 0, &mut genre, &mut drapeaux) != 0 || drapeaux & LISIBLE == 0 {
                return None;
            }
            let mut p = Propriete { genre: 0, valeur: Valeur { tableau: Tableau { elements: std::ptr::null_mut(), nombre: 0 } } };
            if (self.lire)(a.id.as_ptr(), quoi, 0, &mut p) != 0 {
                return None;
            }
            let v = f(&p);
            (self.liberer)(&mut p);
            v.map(|v| (v, drapeaux & MODIFIABLE != 0))
        }
    }

    fn nombre(&self, a: &Appareil, quoi: c_int) -> Option<(i32, bool)> {
        self.propriete(a, quoi, |p| match p.genre {
            0 => Some(unsafe { p.valeur.booleen != 0 } as i32),
            1 => Some(unsafe { p.valeur.entier }),
            _ => None,
        })
    }

    pub fn batterie(&self, a: &Appareil) -> Option<u8> {
        self.nombre(a, BATTERIE).map(|(v, _)| v.clamp(0, 100) as u8)
    }

    pub fn sons(&self, a: &Appareil) -> Vec<VueSon> {
        Son::TOUS.iter().filter_map(|s| self.nombre(a, *s as c_int).map(|(valeur, reglable)| VueSon { son: *s, valeur, reglable })).collect()
    }

    pub fn regler_son(&self, a: &Appareil, son: Son, valeur: i32) -> Result<(), Erreur> {
        let p = match son {
            Son::Egaliseur => Propriete { genre: 1, valeur: Valeur { entier: valeur } },
            _ => Propriete { genre: 0, valeur: Valeur { entier: (valeur != 0) as c_int } },
        };
        verifier("CorsairWriteDeviceProperty", unsafe { (self.ecrire)(a.id.as_ptr(), son as c_int, 0, &p) })
    }

    pub fn touches_g(&self, a: &Appareil) -> Vec<u8> {
        self.propriete(a, TOUCHES_G, |p| {
            let t = (p.genre == 17).then_some(unsafe { p.valeur.tableau }).filter(|t| !t.elements.is_null())?;
            let v = unsafe { std::slice::from_raw_parts(t.elements as *const c_int, t.nombre.min(32) as usize) };
            Some(v.iter().filter_map(|n| u8::try_from(*n).ok()).filter(|n| (1..=MAX_TOUCHES_G).contains(n)).collect())
        })
        .map_or(Vec::new(), |(v, _)| v)
    }

    /// Reçoit les appuis jusqu'à la déconnexion. iCUE continue de les recevoir aussi.
    pub fn suivre_touches(&self, vers: Sender<Touche>) -> Result<(), Erreur> {
        *AUX_TOUCHES.lock().unwrap() = Some(vers);
        verifier("CorsairSubscribeForEvents", unsafe { (self.abonner)(sur_evenement, std::ptr::null_mut()) })
    }
}

impl Drop for Icue {
    fn drop(&mut self) {
        // La DLL reste chargée : ses fils d'exécution peuvent encore se terminer.
        unsafe { (self.deconnecter)() };
    }
}

unsafe fn adresse(m: HMODULE, nom: &CStr) -> Result<*const c_void, Erreur> {
    match GetProcAddress(m, nom.as_ptr().cast()) {
        Some(f) => Ok(f as *const c_void),
        None => Err(Erreur::DllInutilisable(format!("fonction {} absente", nom.to_string_lossy()))),
    }
}

fn verifier(quoi: &'static str, code: c_int) -> Result<(), Erreur> {
    match code {
        0 => Ok(()),
        1 => Err(Erreur::PasDeReponse),
        c => Err(Erreur::Appel(quoi, c)),
    }
}

fn texte(b: &[c_char]) -> String {
    let octets: Vec<u8> = b.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&octets).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    /// Tailles et positions de `iCUESDK.h` 4.0.84, compilé en x64.
    #[test]
    fn structures_identiques_au_sdk() {
        assert_eq!(size_of::<InfoAppareil>(), 396);
        assert_eq!(offset_of!(InfoAppareil, modele), 260);
        assert_eq!(offset_of!(InfoAppareil, nb_led), 388);
        assert_eq!(size_of::<PositionLed>(), 24);
        assert_eq!(size_of::<CouleurLed>(), 8);
        assert_eq!(size_of::<DetailsSession>(), 36);
        assert_eq!((size_of::<Propriete>(), offset_of!(Propriete, valeur)), (24, 8));
        assert_eq!((size_of::<ToucheBrute>(), offset_of!(ToucheBrute, appuyee)), (136, 132));
        assert_eq!(offset_of!(EvenementBrut, touche), 8);
    }

    /// Garde-fou : aucune fonction qui écrit, prend le contrôle ou change une priorité.
    #[test]
    fn que_des_fonctions_de_lecture() {
        for f in FONCTIONS {
            let f = f.to_str().unwrap();
            for interdit in ["Set", "Write", "Request", "Release", "Configure"] {
                assert!(!f.contains(interdit), "{f} n'est pas une lecture");
            }
        }
    }

    #[test]
    fn jamais_de_controle_exclusif() {
        for f in CONTROLE {
            let f = f.to_str().unwrap();
            assert!(!["Request", "Release", "Configure", "Priority"].iter().any(|i| f.contains(i)), "{f}");
        }
    }

    #[test]
    fn dll_absente_sans_plantage() {
        let r = Icue::connecter(Path::new(r"C:\dossier-qui-n-existe-pas"), Duration::from_millis(1));
        assert_eq!(r.err(), Some(Erreur::DllAbsente));
    }
}
