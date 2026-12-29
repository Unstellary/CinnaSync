//! La RAM sans iCUE : installe le pilote PawnIO, cherche les barrettes, puis les allume.
//!
//! Le pilote demande les droits administrateur. L'appli ne les prend pas : elle lance une copie
//! d'elle-même avec `--ram`, et Windows demande l'accord. Rien ne se lance sans un clic.
//!
//! Les deux se parlent par un canal nommé, ouvert à l'utilisateur courant seulement. La copie dit
//! d'abord ce qu'elle a trouvé, une ligne JSON. Ensuite l'appli envoie des images, toujours de la
//! même taille (rouge, vert, bleu de chaque LED), et la copie répond un octet par image : 0 si
//! tout est passé. Elle ne sait rien faire d'autre, et se ferme avec le canal.
//!
//! « L'allumer toute seule » range une copie de l'appli dans Program Files, hors de portée des
//! programmes sans droits, et pose une tâche planifiée qui la lance (voir `tache`). La copie ne
//! suit pas les mises à jour : une appli sans droits ne doit pas pouvoir la changer. Un clic sur
//! « Allumer ma RAM », avec l'accord de Windows, la remet à jour au passage.

use crate::{canal, config, tache};
use cinnasync_core::natif::icue_ouvert;
use cinnasync_core::couleur::Rgb;
use cinnasync_core::pawnio::{Echec, Pilote};
use cinnasync_core::ram::{self, Allumees, Barrette, Groupe, Reponse, ALLUMEES, SANS_ICUE};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_CANCELLED, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, FILE_FLAG_FIRST_PIPE_INSTANCE, MOVEFILE_DELAY_UNTIL_REBOOT, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, SetNamedPipeHandleState, PIPE_NOWAIT, PIPE_REJECT_REMOTE_CLIENTS, PIPE_WAIT};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, GetProcessId, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath, ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

/// Livrés sans modification, voir `outils/pawnio/LISEZ-MOI.md`.
static INSTALLEUR: &[u8] = include_bytes!("../outils/pawnio/PawnIO_setup.exe");
static MODULES: [(&str, &[u8]); 2] = [("Intel", include_bytes!("../outils/pawnio/SmbusI801.bin")), ("AMD", include_bytes!("../outils/pawnio/SmbusPIIX4.bin"))];
/// À augmenter si ce que les deux se disent change : la copie de Program Files peut être vieille.
/// 2 : sait allumer deux modèles mélangés.
const PROTOCOLE: u32 = 2;
pub const POSER: &str = "--ram-poser";
pub const RETIRER: &str = "--ram-retirer";
const COPIE: &str = "CinnaSync-RAM.exe";
const FICHIER: &str = "ram.json";
/// À part : `ram.json` garde la dernière recherche avec un seul modèle, qui aide à démêler les autres.
const FICHIER_MELANGE: &str = "ram-melange.json";
const FERMER_ICUE: &str = "Ferme d'abord iCUE : un seul programme à la fois peut parler à la RAM.";
const PAS_SANS_ICUE: &str = "Choisis d'abord « Me passer d'iCUE » dans Réglages.";
const COUPEE: &str = "La RAM ne reçoit plus ses couleurs. Clique sur « Allumer ma RAM » pour la reprendre.";
/// Quinze images par seconde au plus : le bus est lent, et partagé.
const RYTHME: Duration = Duration::from_millis(66);
const REGARDER_ICUE: Duration = Duration::from_secs(4);
/// Images refusées de suite avant de le dire.
const REFUS: u32 = 10;
const VIEILLE: &str = "La copie qui allume ta RAM au démarrage est trop vieille. Clique sur Réessayer et dis oui à Windows : elle sera remise à jour, et ta RAM s'allumera toute seule ensuite.";
/// Allumages automatiques ratés de suite avant d'attendre un clic : environ dix minutes, car au
/// démarrage du PC le pilote ou un autre logiciel de lumières peut occuper le bus un moment.
const ESSAIS: u32 = 12;
/// La tâche n'a pas été trouvée : le planificateur de Windows n'était peut-être pas prêt.
const CHERCHER_TACHE: Duration = Duration::from_secs(20);
const CHERCHER_JUSQU_A: Duration = Duration::from_secs(180);

/// Ce que la recherche a donné. Gardé sur le PC, pour s'y retrouver en cas de souci.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Rapport {
    protocole: u32,
    version: String,
    barrettes: Vec<Barrette>,
    pilote_installe: bool,
    carte_mere: String,
    reponses: Vec<Reponse>,
    /// Ce qui a empêché d'aller au bout.
    erreur: String,
    /// La copie du démarrage a été remise à jour : `ok`, ou l'erreur.
    #[serde(skip_serializing_if = "String::is_empty")]
    copie: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Etape {
    AFaire,
    EnCours,
    Allumee,
    Erreur,
}

#[derive(Debug, Serialize)]
pub struct Vue {
    etape: Etape,
    message: String,
    barrettes: Vec<Barrette>,
    /// Elle s'allume toute seule.
    auto: bool,
    auto_en_cours: bool,
    auto_message: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Action {
    Etat,
    /// Installe le pilote s'il manque, cherche les barrettes et les allume. Windows demande l'accord.
    Allumer,
    /// Pose ou retire la tâche planifiée. Windows demande l'accord.
    Auto { actif: bool },
}

struct Suivi {
    demo: bool,
    en_cours: bool,
    barrettes: Vec<Barrette>,
    erreur: Option<String>,
    /// L'allumage en cours passe par la tâche, sans question de Windows.
    par_tache: bool,
    auto: bool,
    auto_en_cours: bool,
    auto_message: String,
}

static SUIVI: Mutex<Suivi> = Mutex::new(Suivi { demo: false, en_cours: false, barrettes: Vec::new(), erreur: None, par_tache: false, auto: false, auto_en_cours: false, auto_message: String::new() });

pub fn demarrer(demo: bool) {
    let mut s = SUIVI.lock().unwrap();
    s.demo = demo;
    if demo {
        let b = |emplacement: &str, reference: &str, modele: &str, leds| Barrette { emplacement: emplacement.into(), reference: reference.into(), modele: modele.into(), ddr: 4, go: 16, leds };
        s.barrettes = vec![b("DIMM_A2", "CMT32GX4M2Z3600C18", "DOMINATOR PLATINUM RGB", 12), b("DIMM_B2", "CMT32GX4M2Z3600C18", "DOMINATOR PLATINUM RGB", 12)];
    } else {
        s.barrettes = ram::barrettes();
        if s.barrettes.iter().any(|b| b.leds > 0) {
            crate::serveur::fil("ram auto", veiller);
        }
    }
}

/// Allume la RAM toute seule, si c'est demandé, dès que CinnaSync se passe d'iCUE.
fn veiller() {
    SUIVI.lock().unwrap().auto = tache::existe();
    log::info!("RAM toute seule : {}", SUIVI.lock().unwrap().auto);
    let (mut essais, mut prochain) = (0, Instant::now());
    let (debut, mut cherche) = (Instant::now(), Instant::now());
    loop {
        std::thread::sleep(Duration::from_secs(2));
        if debut.elapsed() < CHERCHER_JUSQU_A && cherche.elapsed() > CHERCHER_TACHE {
            cherche = Instant::now();
            let occupe = |s: &Suivi| s.auto || s.auto_en_cours;
            if !occupe(&SUIVI.lock().unwrap()) && tache::existe() {
                let mut s = SUIVI.lock().unwrap();
                s.auto = !s.auto_en_cours || s.auto;
            }
        }
        if !ALLUMEES.lock().unwrap().is_empty() {
            essais = 0;
        }
        let libre = |s: &Suivi| s.auto && !s.auto_en_cours && !s.en_cours && s.erreur.as_deref() != Some(VIEILLE);
        if Instant::now() < prochain || essais >= ESSAIS || !libre(&SUIVI.lock().unwrap()) || !SANS_ICUE.load(Ordering::SeqCst) || icue_ouvert() {
            continue;
        }
        let mut s = SUIVI.lock().unwrap();
        if libre(&s) {
            (essais, prochain) = (essais + 1, Instant::now() + entre_essais(essais));
            if let Err(e) = commencer(&mut s, true) {
                s.erreur = Some(e);
            }
        }
    }
}

/// 15 secondes les premières fois, puis une minute.
fn entre_essais(rates: u32) -> Duration {
    Duration::from_secs(if rates < 3 { 15 } else { 60 })
}

/// Lance le fil qui allume la RAM.
fn commencer(s: &mut Suivi, par_tache: bool) -> Result<(), String> {
    std::thread::Builder::new()
        .name("ram".into())
        .spawn(move || {
            let erreur = allumer(par_tache).err();
            log::info!("RAM : {}", erreur.as_deref().unwrap_or("rendue"));
            ALLUMEES.lock().unwrap().clear();
            let mut s = SUIVI.lock().unwrap();
            (s.erreur, s.en_cours) = (erreur, false);
        })
        .map_err(|e| e.to_string())?;
    (s.en_cours, s.erreur, s.par_tache) = (true, None, par_tache);
    Ok(())
}

/// Pose ou retire la tâche, avec l'accord de Windows.
fn changer_auto(actif: bool) -> Result<(), String> {
    let copie = lancer(if actif { POSER } else { RETIRER })?;
    let mut code = 1u32;
    unsafe {
        if WaitForSingleObject(copie.as_raw_handle(), 60_000) != WAIT_OBJECT_0 || GetExitCodeProcess(copie.as_raw_handle(), &mut code) == 0 {
            return Err("Windows n'a pas fini à temps. Réessaie.".into());
        }
    }
    if code == 0 { Ok(()) } else { Err(format!("Ça n'a pas marché (erreur {code:#x}).")) }
}

pub fn agir(a: Action) -> Result<Vue, String> {
    let mut s = SUIVI.lock().unwrap();
    let allumee = !ALLUMEES.lock().unwrap().is_empty();
    if matches!(a, Action::Allumer) && !s.en_cours && !allumee {
        if !SANS_ICUE.load(Ordering::SeqCst) {
            return Err(PAS_SANS_ICUE.into());
        }
        if s.demo {
            *ALLUMEES.lock().unwrap() = eteintes(compter(&s.barrettes)?);
        } else {
            if icue_ouvert() {
                return Err(FERMER_ICUE.into());
            }
            // Après un échec, on repasse par Windows : lui seul peut réinstaller le pilote.
            let par_tache = s.auto && s.erreur.is_none();
            commencer(&mut s, par_tache)?;
        }
    }
    if let (Action::Auto { actif }, false) = (&a, s.auto_en_cours) {
        let actif = *actif;
        s.auto_message.clear();
        if s.demo {
            s.auto = actif;
        } else {
            s.auto_en_cours = true;
            crate::serveur::fil("ram tache", move || {
                let r = changer_auto(actif);
                let auto = tache::existe();
                log::info!("RAM toute seule : {auto}{}", r.as_ref().err().map(|e| format!(", {e}")).unwrap_or_default());
                let mut s = SUIVI.lock().unwrap();
                (s.auto, s.auto_en_cours, s.auto_message) = (auto, false, r.err().unwrap_or_default());
            });
        }
    }
    let allumee = !ALLUMEES.lock().unwrap().is_empty();
    let (etape, message) = match (&s.erreur, s.en_cours) {
        _ if allumee => (Etape::Allumee, String::new()),
        (_, true) if s.par_tache => (Etape::EnCours, "Tes barrettes s'allument…".into()),
        (_, true) => (Etape::EnCours, "Dis oui à la question de Windows, puis attends quelques secondes…".into()),
        (Some(e), _) => (Etape::Erreur, e.clone()),
        (None, _) => (Etape::AFaire, String::new()),
    };
    Ok(Vue { etape, message, barrettes: s.barrettes.clone(), auto: s.auto, auto_en_cours: s.auto_en_cours, auto_message: s.auto_message.clone() })
}

/// Les barrettes lumineuses, un groupe par modèle. Au moins un.
fn compter(barrettes: &[Barrette]) -> Result<Vec<Groupe>, String> {
    let v = ram::groupes(barrettes);
    if v.is_empty() { Err("Windows ne voit aucune barrette Corsair lumineuse sur ce PC.".into()) } else { Ok(v) }
}

fn eteintes(groupes: Vec<Groupe>) -> Vec<Allumees> {
    groupes.into_iter().map(|g| Allumees { modele: g.modele, barrettes: g.barrettes, leds: g.leds, ..Default::default() }).collect()
}

/// La dernière recherche réussie avec un seul modèle, sur la même carte mère.
fn ancien(carte_mere: &str) -> Option<Rapport> {
    let r: Rapport = serde_json::from_slice(&fs::read(config::path(FICHIER)).ok()?).ok()?;
    (r.erreur.is_empty() && r.carte_mere == carte_mere && ram::groupes(&r.barrettes).len() == 1).then_some(r)
}

/// Où écrire, et combien de LED : seulement si le compte est bon. Dans l'ordre des groupes.
fn adresses(r: &Rapport, ancien: Option<&Rapport>) -> Result<Vec<(u8, usize)>, String> {
    let groupes = compter(&r.barrettes)?;
    let attendues: usize = groupes.iter().map(|g| g.barrettes).sum();
    let corsair = |r: &Rapport| -> Vec<u8> { r.reponses.iter().filter(|r| r.corsair()).map(|r| r.adresse).collect() };
    let v = corsair(r);
    match v.len() {
        0 => Err("Le pilote marche, mais aucune barrette lumineuse n'a répondu.".into()),
        n if n == attendues && groupes.len() == 1 => Ok(v.into_iter().map(|a| (a, groupes[0].leds)).collect()),
        n if n == attendues => {
            let avant = ancien.map(|a| (a.barrettes.as_slice(), corsair(a)));
            let places = ram::demeler(&r.barrettes, &v, avant.as_ref().map(|(b, a)| (*b, a.as_slice())))
                .ok_or("Tes barrettes répondent, mais CinnaSync n'arrive pas à savoir quel modèle est à quelle place. Il préfère ne rien leur envoyer.")?;
            Ok(groupes.iter().flat_map(|g| places.iter().filter(|(_, m)| *m == g.modele).map(|(a, _)| (*a, g.leds))).collect())
        }
        n => Err(format!("{n} barrette{} sur {attendues} répond{}. Il en manque ou il y en a trop.", if n > 1 { "s" } else { "" }, if n > 1 { "ent" } else { "" })),
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn nom_du_canal(numero: u64) -> String {
    format!(r"\\.\pipe\CinnaSync.ram.{numero}")
}

/// Lance la copie qui a les droits et lui envoie les couleurs. Revient quand la RAM est rendue.
fn allumer(par_tache: bool) -> Result<(), String> {
    // La copie dirait non : autant le savoir sans déranger Windows.
    compter(&ram::barrettes())?;
    let heure = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let numero = heure ^ ((std::process::id() as u64) << 32);
    let tuyau = creer_canal(&nom_du_canal(numero))?;
    if par_tache {
        tache::lancer(numero).map_err(|e| format!("La tâche de la RAM ne démarre pas (erreur {:#x}).", e.code().0))?;
        attendre(&tuyau, None)?;
    } else {
        attendre(&tuyau, Some(&lancer(&format!("--ram {numero}"))?))?;
    }
    let r = lire_rapport(&tuyau)?;
    let melange = ram::groupes(&r.barrettes).len() > 1;
    // La première version suffit tant qu'il n'y a qu'un modèle.
    if r.protocole > PROTOCOLE || r.protocole < if melange { PROTOCOLE } else { 1 } {
        return Err(VIEILLE.into());
    }
    let ancien = ancien(&r.carte_mere);
    // Gardé sur le PC, pour s'y retrouver en cas de souci.
    if let Ok(t) = serde_json::to_vec_pretty(&r) {
        let _ = fs::write(config::path(if melange { FICHIER_MELANGE } else { FICHIER }), t);
    }
    if !r.copie.is_empty() {
        log::info!("RAM : copie du démarrage remise à jour : {}", r.copie);
    }
    if !r.erreur.is_empty() {
        return Err(r.erreur);
    }
    adresses(&r, ancien.as_ref())?;
    *ALLUMEES.lock().unwrap() = eteintes(compter(&r.barrettes)?);
    envoyer(tuyau)
}

fn creer_canal(nom: &str) -> Result<File, String> {
    let securite = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: canal::pour_moi_seul().ok_or("utilisateur Windows inconnu")?,
        bInheritHandle: 0,
    };
    // Sans attente au début, pour voir si la copie s'arrête avant d'avoir répondu.
    let h = unsafe { CreateNamedPipeW(wide(nom).as_ptr(), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 4096, 4096, 0, &securite) };
    if h == INVALID_HANDLE_VALUE {
        return Err(format!("Le canal de la RAM ne s'ouvre pas (erreur {}).", unsafe { GetLastError() }));
    }
    Ok(unsafe { File::from_raw_handle(h) })
}

/// Une copie avec les droits administrateur : Windows demande l'accord.
fn lancer(option: &str) -> Result<OwnedHandle, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (verbe, exe, option) = (wide("runas"), wide(&exe.display().to_string()), wide(option));
    unsafe {
        let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
        i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        i.fMask = SEE_MASK_NOCLOSEPROCESS;
        (i.lpVerb, i.lpFile, i.lpParameters) = (verbe.as_ptr(), exe.as_ptr(), option.as_ptr());
        if ShellExecuteExW(&mut i) == 0 || i.hProcess.is_null() {
            return Err(match GetLastError() {
                ERROR_CANCELLED => "Tu as répondu non à Windows : rien n'a changé.".into(),
                e => format!("Windows n'a pas voulu lancer la copie (erreur {e})."),
            });
        }
        Ok(OwnedHandle::from_raw_handle(i.hProcess))
    }
}

/// Attend la copie sur le canal, et refuse tout autre programme. Lancée par la tâche, on ne sait
/// pas qui elle est : sans risque, celui qui répond ne reçoit que des couleurs.
fn attendre(tuyau: &File, copie: Option<&OwnedHandle>) -> Result<(), String> {
    let h = tuyau.as_raw_handle();
    let (debut, mut finie) = (Instant::now(), false);
    // Déjà repartie après avoir parlé (`ERROR_NO_DATA`) : ce qu'elle a dit reste à lire.
    let branchee = || unsafe { ConnectNamedPipe(h, null_mut()) != 0 || matches!(GetLastError(), ERROR_PIPE_CONNECTED | ERROR_NO_DATA) };
    unsafe {
        while !branchee() {
            if finie {
                return Err("La copie qui parle à la RAM n'a pas répondu. Un antivirus la bloque peut-être.".into());
            }
            finie = match copie {
                Some(c) => WaitForSingleObject(c.as_raw_handle(), 50) != WAIT_TIMEOUT,
                None => {
                    std::thread::sleep(Duration::from_millis(50));
                    debut.elapsed() > Duration::from_secs(20)
                }
            };
        }
        let mut client = 0u32;
        if copie.is_some_and(|c| GetNamedPipeClientProcessId(h, &mut client) == 0 || client != GetProcessId(c.as_raw_handle())) {
            return Err("Un autre programme a répondu à la place de CinnaSync.".into());
        }
        if SetNamedPipeHandleState(h, &PIPE_WAIT, null(), null()) == 0 {
            return Err(format!("Le canal de la RAM ne répond pas (erreur {}).", GetLastError()));
        }
    }
    Ok(())
}

/// La première ligne. Peut prendre du temps : le pilote s'installe d'abord.
fn lire_rapport(mut tuyau: &File) -> Result<Rapport, String> {
    let (mut texte, mut o) = (Vec::new(), [0u8]);
    loop {
        tuyau.read_exact(&mut o).map_err(|_| "La recherche s'est arrêtée sans donner de résultat.")?;
        match o[0] {
            b'\n' => return serde_json::from_slice(&texte).map_err(|e| format!("Résultat illisible : {e}")),
            _ if texte.len() > 65536 => return Err("Résultat illisible.".into()),
            c => texte.push(c),
        }
    }
}

/// Envoie les couleurs quand elles changent, jusqu'à ce qu'on revienne à iCUE.
fn envoyer(mut tuyau: File) -> Result<(), String> {
    let (mut avant, mut refus): (Option<Vec<u8>>, u32) = (None, 0);
    let (mut icue, mut regarde) = (icue_ouvert(), Instant::now());
    while SANS_ICUE.load(Ordering::SeqCst) {
        std::thread::sleep(if refus < REFUS { RYTHME } else { Duration::from_secs(1) });
        if regarde.elapsed() > REGARDER_ICUE {
            (icue, regarde) = (icue_ouvert(), Instant::now());
        }
        let image = {
            let mut v = ALLUMEES.lock().unwrap();
            if v.is_empty() {
                return Ok(());
            }
            for r in v.iter_mut() {
                r.probleme = match (icue, refus < REFUS) {
                    (true, _) => Some(cinnasync_core::natif::FERMER_ICUE.into()),
                    (_, true) => None,
                    _ => Some("Les barrettes ne répondent plus. CinnaSync réessaie…".into()),
                };
            }
            if icue || v.iter().any(|r| r.pc_endormi) || v.iter().all(|r| r.couleurs.is_empty()) {
                // À redire en entier quand ça reprendra.
                avant = None;
                continue;
            }
            let image: Vec<u8> = v.iter().flat_map(en_octets).collect();
            if avant.as_ref() == Some(&image) {
                continue;
            }
            image
        };
        let mut reponse = [1u8];
        tuyau.write_all(&image).and_then(|_| tuyau.read_exact(&mut reponse)).map_err(|_| COUPEE)?;
        (avant, refus) = if reponse[0] == 0 { (Some(image), 0) } else { (None, refus.saturating_add(1)) };
    }
    Ok(())
}

/// Chaque barrette à la suite, dans l'ordre de ses LED. Toujours la même taille : noir tant que
/// ce modèle n'a pas de couleur.
fn en_octets(r: &Allumees) -> Vec<u8> {
    let mut leds = r.couleurs.clone();
    leds.resize(r.barrettes * r.leds, Rgb::NOIR);
    if ram::a_l_envers(&r.modele) {
        leds.chunks_mut(r.leds.max(1)).for_each(|b| b.reverse());
    }
    leds.iter().flat_map(|c| [c.0, c.1, c.2]).collect()
}

// ---------------------------------------------------------------- la copie qui a les droits

/// `CinnaSync.exe --ram <numéro>`. `installer` : peut installer le pilote s'il manque.
pub fn travailler(numero: Option<&str>, installer: bool) {
    let Some(numero) = numero.and_then(|n| n.parse::<u64>().ok()) else { return };
    // Celui qui tient l'autre bout ne peut pas se servir de nos droits.
    let Ok(mut tuyau) = File::options().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(nom_du_canal(numero)) else { return };
    let mut r = Rapport { protocole: PROTOCOLE, version: env!("CARGO_PKG_VERSION").into(), barrettes: ram::barrettes(), ..Default::default() };
    let pilote = remplir(&mut r, installer);
    if let Err(e) = &pilote {
        r.erreur = e.clone();
    }
    // L'utilisateur vient de cliquer et Windows a eu son accord : la copie du démarrage, si elle
    // existe, redevient la même que l'appli. Jamais depuis la tâche elle-même.
    if installer && a_remettre() {
        r.copie = match poser() {
            0 => "ok".into(),
            e => format!("erreur {e:#x}"),
        };
    }
    let Ok(mut ligne) = serde_json::to_vec(&r) else { return };
    ligne.push(b'\n');
    if tuyau.write_all(&ligne).is_err() {
        return;
    }
    if let (Ok(pilote), Ok(adresses)) = (pilote, adresses(&r, ancien(&r.carte_mere).as_ref())) {
        servir(tuyau, adresses.iter().map(|a| a.1).sum(), |image| {
            let Ok(mut bus) = pilote.prendre() else { return false };
            let mut reste = image;
            // Une barrette muette n'empêche pas les autres de s'allumer.
            adresses.iter().fold(true, |ok, (adresse, leds)| {
                let (barrette, suite) = reste.split_at(*leds);
                reste = suite;
                ram::peindre(&mut bus, *adresse, barrette) && ok
            })
        });
    }
}

/// Des images de `n` LED, jusqu'à ce que l'appli ferme le canal.
fn servir(mut tuyau: File, n: usize, mut peindre: impl FnMut(&[Rgb]) -> bool) {
    let mut octets = vec![0u8; n * 3];
    while tuyau.read_exact(&mut octets).is_ok() {
        let image: Vec<Rgb> = octets.chunks(3).map(|c| Rgb(c[0], c[1], c[2])).collect();
        if tuyau.write_all(&[!peindre(&image) as u8]).is_err() {
            return;
        }
    }
}

fn remplir(r: &mut Rapport, peut_installer: bool) -> Result<Pilote, String> {
    compter(&r.barrettes)?;
    let ddr = r.barrettes.iter().find(|b| b.leds > 0).map_or(4, |b| b.ddr);
    if icue_ouvert() {
        return Err(FERMER_ICUE.into());
    }
    let (carte_mere, pilote) = match ouvrir() {
        Err(Echec::Absent) => {
            if peut_installer {
                installer()?;
                r.pilote_installe = true;
            }
            // Windows met parfois un instant à démarrer le pilote : tout neuf, ou au démarrage du PC.
            let mut essai = ouvrir();
            for _ in 0..20 {
                if !matches!(essai, Err(Echec::Absent)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
                essai = ouvrir();
            }
            essai
        }
        autre => autre,
    }
    .map_err(en_clair)?;
    r.carte_mere = carte_mere.into();
    r.reponses = ram::chercher(&mut pilote.prendre().map_err(en_clair)?, ddr);
    Ok(pilote)
}

fn en_clair(e: Echec) -> String {
    match e {
        Echec::Absent => "Le pilote est installé mais pas démarré. Redémarre le PC, puis recommence.".to_string(),
        Echec::Module(e) => format!("Le pilote ne reconnaît pas le bus de cette carte mère (erreur {e})."),
        Echec::Occupe => "Un autre programme parle déjà à la RAM. Ferme les autres logiciels de lumières, puis recommence.".into(),
        Echec::Windows(e) => format!("Windows refuse l'accès au pilote (erreur {e})."),
    }
}

/// Chaque module vérifie lui-même qu'il est sur la bonne carte mère : on prend celui qui accepte.
fn ouvrir() -> Result<(&'static str, Pilote), Echec> {
    let mut dernier = Echec::Absent;
    for (nom, module) in MODULES {
        match Pilote::ouvrir(module) {
            Ok(p) => return Ok((nom, p)),
            Err(Echec::Module(e)) => dernier = Echec::Module(e),
            Err(e) => return Err(e),
        }
    }
    Err(dernier)
}

fn chemin_copie() -> Option<PathBuf> {
    Some(programmes()?.join("CinnaSync").join(COPIE))
}

/// La tâche est posée, mais sa copie n'est pas cette version-ci.
fn a_remettre() -> bool {
    tache::existe() && matches!((chemin_copie(), std::env::current_exe()), (Some(copie), Ok(exe)) if differents(&copie, &exe))
}

/// Une copie absente est différente ; un original illisible ne change rien.
fn differents(copie: &Path, exe: &Path) -> bool {
    fs::read(exe).is_ok_and(|e| fs::read(copie).map_or(true, |c| c != e))
}

/// `CinnaSync.exe --ram-poser` : la copie dans Program Files, puis la tâche. Rend 0, ou l'erreur.
pub fn poser() -> i32 {
    let essai = || -> Result<(), i32> {
        let code = |e: std::io::Error| e.raw_os_error().unwrap_or(1);
        let copie = chemin_copie().ok_or(1)?;
        fs::create_dir_all(copie.parent().ok_or(1)?).map_err(code)?;
        effacer(&copie);
        fs::copy(std::env::current_exe().map_err(code)?, &copie).map_err(code)?;
        let sid = canal::mon_sid().ok_or(1)?;
        tache::poser(&copie, &sid).map_err(|e| {
            effacer(&copie);
            e.code().0
        })
    };
    essai().err().unwrap_or(0)
}

/// `CinnaSync.exe --ram-retirer`
pub fn retirer() -> i32 {
    if let Err(e) = tache::retirer() {
        return e.code().0;
    }
    if let Some(d) = programmes().map(|p| p.join("CinnaSync")) {
        effacer(&d.join(COPIE));
        // Seulement s'il est vide.
        let _ = fs::remove_dir(d);
    }
    0
}

/// Une copie qui tourne ne s'efface pas : on la met de côté, et Windows l'efface en redémarrant.
fn effacer(copie: &Path) {
    let vieille = copie.with_extension("ancien");
    let _ = fs::remove_file(&vieille);
    if copie.exists() && fs::remove_file(copie).is_err() && fs::rename(copie, &vieille).is_ok() {
        unsafe { MoveFileExW(wide(&vieille.display().to_string()).as_ptr(), null(), MOVEFILE_DELAY_UNTIL_REBOOT) };
    }
}

/// L'installeur passe par un dossier que seul un administrateur peut modifier : personne ne
/// peut le remplacer entre l'écriture et le lancement.
fn installer() -> Result<(), String> {
    let dossier = programmes().ok_or("Le dossier des programmes est introuvable.")?.join("CinnaSync");
    let fichier = dossier.join("PawnIO_setup.exe");
    fs::create_dir_all(&dossier).and_then(|_| fs::write(&fichier, INSTALLEUR)).map_err(|e| format!("Le pilote n'a pas pu être préparé : {e}"))?;
    let etat = std::process::Command::new(&fichier).args(["-install", "-silent"]).status();
    let _ = fs::remove_file(&fichier);
    let _ = fs::remove_dir(&dossier);
    match etat {
        Ok(e) if e.success() || e.code() == Some(3010) => Ok(()),
        Ok(e) => Err(format!("Le pilote ne s'est pas installé (code {:#x}). Un antivirus ou un anti-triche le bloque peut-être.", e.code().unwrap_or(-1))),
        Err(e) => Err(format!("Le pilote ne s'est pas installé : {e}")),
    }
}

/// Demandé à Windows : la variable `ProgramFiles`, elle, peut être changée sans droits.
fn programmes() -> Option<PathBuf> {
    unsafe {
        let mut p = null_mut();
        let ok = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, null_mut(), &mut p) == 0 && p as *const u16 != null();
        let chemin = ok.then(|| {
            let n = (0..).take_while(|i| *p.add(*i) != 0).count();
            PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)))
        });
        CoTaskMemFree(p as _);
        chemin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rapport(adresses: &[u8]) -> Rapport {
        Rapport { reponses: adresses.iter().map(|a| Reponse { adresse: *a, signature: [Some(0x1A), Some(4)] }).collect(), ..Default::default() }
    }

    fn barrette(modele: &str) -> Barrette {
        Barrette { emplacement: "A".into(), reference: "CMT".into(), modele: modele.into(), ddr: 4, go: 8, leds: 12 }
    }

    #[test]
    fn n_ecrit_que_si_le_compte_est_bon() {
        let deux = |a: &[u8]| adresses(&Rapport { barrettes: vec![barrette("X"), barrette("X")], ..rapport(a) }, None);
        assert_eq!(deux(&[0x59, 0x5B]), Ok(vec![(0x59, 12), (0x5B, 12)]));
        assert!(deux(&[0x59]).is_err() && deux(&[]).is_err() && deux(&[0x58, 0x59, 0x5B]).is_err());
        assert!(adresses(&Rapport { barrettes: vec![barrette("X"), barrette("Y")], ..rapport(&[0x59, 0x5B]) }, None).is_err());
        // Le PC de Luc : la VENGEANCE a moins de LED, et une place à elle.
        let ou = |modele: &str, emplacement: &str, leds| Barrette { emplacement: emplacement.into(), leds, ..barrette(modele) };
        let avant = Rapport { barrettes: vec![ou("D", "DIMM 1", 12), ou("D", "DIMM 1", 12)], ..rapport(&[0x5A, 0x5B]) };
        let trois = Rapport { barrettes: vec![ou("V", "DIMM 0", 10), ou("D", "DIMM 1", 12), ou("D", "DIMM 1", 12)], ..rapport(&[0x59, 0x5A, 0x5B]) };
        assert_eq!(adresses(&trois, Some(&avant)), Ok(vec![(0x59, 10), (0x5A, 12), (0x5B, 12)]));
        assert!(adresses(&trois, None).is_err());
    }

    #[test]
    fn une_dominator_est_montee_a_l_envers() {
        let leds: Vec<Rgb> = (0..4).map(|i| Rgb(i, 0, 0)).collect();
        let r = |modele: &str| en_octets(&Allumees { modele: modele.into(), barrettes: 2, leds: 2, couleurs: leds.clone(), ..Default::default() });
        assert_eq!(r("DOMINATOR PLATINUM RGB").iter().step_by(3).copied().collect::<Vec<_>>(), [1, 0, 3, 2]);
        assert_eq!(r("VENGEANCE RGB PRO").iter().step_by(3).copied().collect::<Vec<_>>(), [0, 1, 2, 3]);
    }

    /// Les deux bouts du canal, sans droits ni pilote : rapport, images, refus, puis fermeture.
    #[test]
    fn les_images_arrivent_par_le_canal() {
        use windows_sys::Win32::System::Threading::OpenProcess;
        let _seul = crate::serveur::SEUL.lock().unwrap();
        let numero = std::process::id() as u64;
        let tuyau = creer_canal(&nom_du_canal(numero)).unwrap();
        assert!(creer_canal(&nom_du_canal(numero)).is_err(), "le nom est déjà pris");
        let vues = std::sync::Arc::new(Mutex::new(Vec::new()));
        let v = vues.clone();
        let copie = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            let mut t = File::options().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(nom_du_canal(numero)).unwrap();
            t.write_all(b"{\"carte_mere\":\"Intel\"}\n").unwrap();
            servir(t, 2, |image| {
                v.lock().unwrap().push(image.to_vec());
                v.lock().unwrap().len() != 1 // la première image est refusée
            });
        });
        let moi = unsafe { OwnedHandle::from_raw_handle(OpenProcess(0x0010_1000, 0, std::process::id())) };
        attendre(&tuyau, Some(&moi)).unwrap();
        assert_eq!(lire_rapport(&tuyau).unwrap().carte_mere, "Intel");
        SANS_ICUE.store(true, Ordering::SeqCst);
        *ALLUMEES.lock().unwrap() = vec![Allumees { modele: "VENGEANCE RGB PRO".into(), barrettes: 1, leds: 2, ..Default::default() }];
        let appli = std::thread::spawn(move || envoyer(tuyau));
        let attendre_images = |n: usize| {
            let debut = Instant::now();
            while vues.lock().unwrap().len() < n {
                assert!(debut.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        std::thread::sleep(Duration::from_millis(200));
        assert!(vues.lock().unwrap().is_empty(), "rien ne part avant d'avoir une couleur");
        let changer = |c: Rgb| ALLUMEES.lock().unwrap()[0].couleurs = vec![c; 2];
        changer(Rgb(1, 2, 3));
        attendre_images(2);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(*vues.lock().unwrap(), vec![vec![Rgb(1, 2, 3); 2]; 2], "refusée, redite, puis plus rien tant que rien ne change");
        changer(Rgb(9, 9, 9));
        attendre_images(3);
        SANS_ICUE.store(false, Ordering::SeqCst);
        appli.join().unwrap().unwrap();
        copie.join().unwrap();
        ALLUMEES.lock().unwrap().clear();
    }

    /// Une copie qui dit pourquoi elle refuse et s'en va aussitôt est entendue quand même.
    #[test]
    fn un_refus_rapide_est_entendu() {
        use windows_sys::Win32::System::Threading::OpenProcess;
        let moi = unsafe { OwnedHandle::from_raw_handle(OpenProcess(0x0010_1000, 0, std::process::id())) };
        for (n, copie) in [(1, None), (2, Some(&moi))] {
            let nom = nom_du_canal(((std::process::id() as u64) << 8) + n);
            let tuyau = creer_canal(&nom).unwrap();
            // Le canal écoute, puis la copie passe entre deux regards.
            assert_eq!(unsafe { ConnectNamedPipe(tuyau.as_raw_handle(), null_mut()) }, 0);
            File::options().read(true).write(true).open(&nom).unwrap().write_all(b"{\"erreur\":\"non\"}\n").unwrap();
            attendre(&tuyau, copie).unwrap();
            assert_eq!(lire_rapport(&tuyau).unwrap().erreur, "non");
        }
    }

    #[test]
    fn la_copie_du_demarrage_suit_un_clic() {
        let d = std::env::temp_dir().join(format!("cinnasync-copie-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let (exe, copie) = (d.join("a.exe"), d.join("b.exe"));
        assert!(!differents(&copie, &exe), "sans original, on ne touche à rien");
        fs::write(&exe, b"neuve").unwrap();
        assert!(differents(&copie, &exe));
        fs::write(&copie, b"vieux").unwrap();
        assert!(differents(&copie, &exe));
        fs::write(&copie, b"neuve").unwrap();
        assert!(!differents(&copie, &exe));
        fs::remove_dir_all(&d).unwrap();
        // Une vieille copie ne connaît pas ce champ.
        assert!(serde_json::from_str::<Rapport>("{\"protocole\":1}").unwrap().copie.is_empty());
        let total: Duration = (0..ESSAIS).map(entre_essais).sum();
        assert!((480..720).contains(&total.as_secs()));
    }

    #[test]
    fn trouve_le_dossier_des_programmes() {
        assert!(programmes().unwrap().is_dir());
    }
}
