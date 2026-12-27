//! La RAM sans iCUE : installe le pilote PawnIO, cherche les barrettes, puis les allume.
//!
//! Le pilote demande les droits administrateur. L'appli ne les prend pas : elle lance une copie
//! d'elle-même avec `--ram`, et Windows demande l'accord. Rien ne se lance sans un clic.
//!
//! Les deux se parlent par un canal nommé, ouvert à l'utilisateur courant seulement. La copie dit
//! d'abord ce qu'elle a trouvé, une ligne JSON. Ensuite l'appli envoie des images, toujours de la
//! même taille (rouge, vert, bleu de chaque LED), et la copie répond un octet par image : 0 si
//! tout est passé. Elle ne sait rien faire d'autre, et se ferme avec le canal.

use crate::{canal, config};
use cinnasync_core::natif::icue_ouvert;
use cinnasync_core::couleur::Rgb;
use cinnasync_core::pawnio::{Echec, Pilote};
use cinnasync_core::ram::{self, Allumees, Barrette, Reponse, ALLUMEES, SANS_ICUE};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_CANCELLED, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE, WAIT_TIMEOUT};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, SetNamedPipeHandleState, PIPE_NOWAIT, PIPE_REJECT_REMOTE_CLIENTS, PIPE_WAIT};
use windows_sys::Win32::System::Threading::{GetProcessId, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath, ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

/// Livrés sans modification, voir `outils/pawnio/LISEZ-MOI.md`.
static INSTALLEUR: &[u8] = include_bytes!("../outils/pawnio/PawnIO_setup.exe");
static MODULES: [(&str, &[u8]); 2] = [("Intel", include_bytes!("../outils/pawnio/SmbusI801.bin")), ("AMD", include_bytes!("../outils/pawnio/SmbusPIIX4.bin"))];
const FICHIER: &str = "ram.json";
const FERMER_ICUE: &str = "Ferme d'abord iCUE : un seul programme à la fois peut parler à la RAM.";
const PAS_SANS_ICUE: &str = "Choisis d'abord « Me passer d'iCUE » dans Réglages.";
const COUPEE: &str = "La RAM ne reçoit plus ses couleurs. Clique sur « Allumer ma RAM » pour la reprendre.";
/// Quinze images par seconde au plus : le bus est lent, et partagé.
const RYTHME: Duration = Duration::from_millis(66);
const REGARDER_ICUE: Duration = Duration::from_secs(4);
/// Images refusées de suite avant de le dire.
const REFUS: u32 = 10;

/// Ce que la recherche a donné. Gardé sur le PC, pour s'y retrouver en cas de souci.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Rapport {
    version: String,
    barrettes: Vec<Barrette>,
    pilote_installe: bool,
    carte_mere: String,
    reponses: Vec<Reponse>,
    /// Ce qui a empêché d'aller au bout.
    erreur: String,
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
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Action {
    Etat,
    /// Installe le pilote s'il manque, cherche les barrettes et les allume. Windows demande l'accord.
    Allumer,
}

struct Suivi {
    demo: bool,
    en_cours: bool,
    barrettes: Vec<Barrette>,
    erreur: Option<String>,
}

static SUIVI: Mutex<Suivi> = Mutex::new(Suivi { demo: false, en_cours: false, barrettes: Vec::new(), erreur: None });

pub fn demarrer(demo: bool) {
    let mut s = SUIVI.lock().unwrap();
    s.demo = demo;
    if demo {
        let b = |emplacement: &str, reference: &str, modele: &str, leds| Barrette { emplacement: emplacement.into(), reference: reference.into(), modele: modele.into(), ddr: 4, go: 16, leds };
        s.barrettes = vec![b("DIMM_A2", "CMT32GX4M2Z3600C18", "DOMINATOR PLATINUM RGB", 12), b("DIMM_B2", "CMT32GX4M2Z3600C18", "DOMINATOR PLATINUM RGB", 12)];
    } else {
        s.barrettes = ram::barrettes();
    }
}

pub fn agir(a: Action) -> Result<Vue, String> {
    let mut s = SUIVI.lock().unwrap();
    let allumee = ALLUMEES.lock().unwrap().is_some();
    if matches!(a, Action::Allumer) && !s.en_cours && !allumee {
        if !SANS_ICUE.load(Ordering::SeqCst) {
            return Err(PAS_SANS_ICUE.into());
        }
        if s.demo {
            let (modele, barrettes, leds) = compter(&s.barrettes)?;
            *ALLUMEES.lock().unwrap() = Some(Allumees { modele, barrettes, leds, ..Default::default() });
        } else {
            if icue_ouvert() {
                return Err(FERMER_ICUE.into());
            }
            (s.en_cours, s.erreur) = (true, None);
            std::thread::Builder::new()
                .name("ram".into())
                .spawn(|| {
                    let erreur = allumer().err();
                    log::info!("RAM : {}", erreur.as_deref().unwrap_or("rendue"));
                    *ALLUMEES.lock().unwrap() = None;
                    let mut s = SUIVI.lock().unwrap();
                    (s.erreur, s.en_cours) = (erreur, false);
                })
                .map_err(|e| {
                    s.en_cours = false;
                    e.to_string()
                })?;
        }
    }
    let allumee = ALLUMEES.lock().unwrap().is_some();
    let (etape, message) = match (&s.erreur, s.en_cours) {
        _ if allumee => (Etape::Allumee, String::new()),
        (_, true) => (Etape::EnCours, "Dis oui à la question de Windows, puis attends quelques secondes…".into()),
        (Some(e), _) => (Etape::Erreur, e.clone()),
        (None, _) => (Etape::AFaire, String::new()),
    };
    Ok(Vue { etape, message, barrettes: s.barrettes.clone() })
}

/// Modèle, nombre de barrettes lumineuses et LED par barrette. Deux modèles mélangés sont
/// refusés : rien ne dit encore lequel est à quelle adresse.
fn compter(barrettes: &[Barrette]) -> Result<(String, usize, usize), String> {
    let v: Vec<&Barrette> = barrettes.iter().filter(|b| b.leds > 0).collect();
    let premiere = v.first().ok_or("Windows ne voit aucune barrette Corsair lumineuse sur ce PC.")?;
    if v.iter().any(|b| (&b.modele, b.ddr, b.leds) != (&premiere.modele, premiere.ddr, premiere.leds)) {
        return Err("Tu as deux modèles de RAM différents : CinnaSync ne sait pas encore les distinguer.".into());
    }
    Ok((premiere.modele.clone(), v.len(), premiere.leds as usize))
}

/// Les adresses où écrire, seulement si le compte est bon.
fn adresses(r: &Rapport) -> Result<Vec<u8>, String> {
    let (_, attendues, _) = compter(&r.barrettes)?;
    let v: Vec<u8> = r.reponses.iter().filter(|r| r.corsair()).map(|r| r.adresse).collect();
    match v.len() {
        0 => Err("Le pilote marche, mais aucune barrette lumineuse n'a répondu.".into()),
        n if n == attendues => Ok(v),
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
fn allumer() -> Result<(), String> {
    let heure = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let numero = heure ^ ((std::process::id() as u64) << 32);
    let tuyau = creer_canal(&nom_du_canal(numero))?;
    let copie = lancer(numero)?;
    attendre(&tuyau, &copie)?;
    let r = lire_rapport(&tuyau)?;
    // Gardé sur le PC, pour s'y retrouver en cas de souci.
    if let Ok(t) = serde_json::to_vec_pretty(&r) {
        let _ = fs::write(config::path(FICHIER), t);
    }
    if !r.erreur.is_empty() {
        return Err(r.erreur);
    }
    let (modele, barrettes, leds) = compter(&r.barrettes)?;
    adresses(&r)?;
    *ALLUMEES.lock().unwrap() = Some(Allumees { modele, barrettes, leds, ..Default::default() });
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

fn lancer(numero: u64) -> Result<OwnedHandle, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (verbe, exe, option) = (wide("runas"), wide(&exe.display().to_string()), wide(&format!("--ram {numero}")));
    unsafe {
        let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
        i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        i.fMask = SEE_MASK_NOCLOSEPROCESS;
        (i.lpVerb, i.lpFile, i.lpParameters) = (verbe.as_ptr(), exe.as_ptr(), option.as_ptr());
        if ShellExecuteExW(&mut i) == 0 || i.hProcess.is_null() {
            return Err(match GetLastError() {
                ERROR_CANCELLED => "Tu as répondu non à Windows : rien n'a changé.".into(),
                e => format!("Windows n'a pas voulu lancer la RAM (erreur {e})."),
            });
        }
        Ok(OwnedHandle::from_raw_handle(i.hProcess))
    }
}

/// Attend la copie sur le canal, et refuse tout autre programme.
fn attendre(tuyau: &File, copie: &OwnedHandle) -> Result<(), String> {
    let (h, p) = (tuyau.as_raw_handle(), copie.as_raw_handle());
    unsafe {
        while ConnectNamedPipe(h, null_mut()) == 0 && GetLastError() != ERROR_PIPE_CONNECTED {
            if WaitForSingleObject(p, 50) != WAIT_TIMEOUT {
                return Err("La copie qui parle à la RAM s'est arrêtée tout de suite. Un antivirus la bloque peut-être.".into());
            }
        }
        let mut client = 0u32;
        if GetNamedPipeClientProcessId(h, &mut client) == 0 || client != GetProcessId(p) {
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
    let (mut avant, mut refus): (Option<Vec<Rgb>>, u32) = (None, 0);
    let (mut icue, mut regarde) = (icue_ouvert(), Instant::now());
    while SANS_ICUE.load(Ordering::SeqCst) {
        std::thread::sleep(if refus < REFUS { RYTHME } else { Duration::from_secs(1) });
        if regarde.elapsed() > REGARDER_ICUE {
            (icue, regarde) = (icue_ouvert(), Instant::now());
        }
        let image = {
            let mut verrou = ALLUMEES.lock().unwrap();
            let Some(r) = verrou.as_mut() else { return Ok(()) };
            r.probleme = match (icue, refus < REFUS) {
                (true, _) => Some(cinnasync_core::natif::FERMER_ICUE.into()),
                (_, true) => None,
                _ => Some("Les barrettes ne répondent plus. CinnaSync réessaie…".into()),
            };
            if icue || r.pc_endormi || r.couleurs.is_empty() {
                // À redire en entier quand ça reprendra.
                avant = None;
                continue;
            }
            if avant.as_ref() == Some(&r.couleurs) {
                continue;
            }
            Image { octets: en_octets(r), couleurs: r.couleurs.clone() }
        };
        let mut reponse = [1u8];
        tuyau.write_all(&image.octets).and_then(|_| tuyau.read_exact(&mut reponse)).map_err(|_| COUPEE)?;
        (avant, refus) = if reponse[0] == 0 { (Some(image.couleurs), 0) } else { (None, refus.saturating_add(1)) };
    }
    Ok(())
}

struct Image {
    octets: Vec<u8>,
    couleurs: Vec<Rgb>,
}

/// Chaque barrette à la suite, dans l'ordre de ses LED.
fn en_octets(r: &Allumees) -> Vec<u8> {
    let mut leds = r.couleurs.clone();
    if ram::a_l_envers(&r.modele) {
        leds.chunks_mut(r.leds.max(1)).for_each(|b| b.reverse());
    }
    leds.iter().flat_map(|c| [c.0, c.1, c.2]).collect()
}

// ---------------------------------------------------------------- la copie qui a les droits

/// `CinnaSync.exe --ram <numéro>`
pub fn travailler(numero: Option<&str>) {
    let Some(numero) = numero.and_then(|n| n.parse::<u64>().ok()) else { return };
    // Celui qui tient l'autre bout ne peut pas se servir de nos droits.
    let Ok(mut tuyau) = File::options().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(nom_du_canal(numero)) else { return };
    let mut r = Rapport { version: env!("CARGO_PKG_VERSION").into(), barrettes: ram::barrettes(), ..Default::default() };
    let pilote = remplir(&mut r);
    if let Err(e) = &pilote {
        r.erreur = e.clone();
    }
    let Ok(mut ligne) = serde_json::to_vec(&r) else { return };
    ligne.push(b'\n');
    if tuyau.write_all(&ligne).is_err() {
        return;
    }
    if let (Ok(pilote), Ok(adresses), Ok((_, _, leds))) = (pilote, adresses(&r), compter(&r.barrettes)) {
        servir(tuyau, adresses.len() * leds, |image| {
            let Ok(mut bus) = pilote.prendre() else { return false };
            // Une barrette muette n'empêche pas les autres de s'allumer.
            adresses.iter().zip(image.chunks(leds)).fold(true, |ok, (a, b)| ram::peindre(&mut bus, *a, b) && ok)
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

fn remplir(r: &mut Rapport) -> Result<Pilote, String> {
    compter(&r.barrettes)?;
    let ddr = r.barrettes.iter().find(|b| b.leds > 0).map_or(4, |b| b.ddr);
    if icue_ouvert() {
        return Err(FERMER_ICUE.into());
    }
    let (carte_mere, pilote) = match ouvrir() {
        Err(Echec::Absent) => {
            installer()?;
            r.pilote_installe = true;
            // Windows met parfois un instant à démarrer un pilote tout neuf.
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
        let deux = |a: &[u8]| adresses(&Rapport { barrettes: vec![barrette("X"), barrette("X")], ..rapport(a) });
        assert_eq!(deux(&[0x59, 0x5B]), Ok(vec![0x59, 0x5B]));
        assert!(deux(&[0x59]).is_err() && deux(&[]).is_err() && deux(&[0x58, 0x59, 0x5B]).is_err());
        assert!(adresses(&Rapport { barrettes: vec![barrette("X"), barrette("Y")], ..rapport(&[0x59, 0x5B]) }).is_err());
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
        attendre(&tuyau, &moi).unwrap();
        assert_eq!(lire_rapport(&tuyau).unwrap().carte_mere, "Intel");
        SANS_ICUE.store(true, Ordering::SeqCst);
        *ALLUMEES.lock().unwrap() = Some(Allumees { modele: "VENGEANCE RGB PRO".into(), barrettes: 1, leds: 2, ..Default::default() });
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
        let changer = |c: Rgb| ALLUMEES.lock().unwrap().as_mut().unwrap().couleurs = vec![c; 2];
        changer(Rgb(1, 2, 3));
        attendre_images(2);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(*vues.lock().unwrap(), vec![vec![Rgb(1, 2, 3); 2]; 2], "refusée, redite, puis plus rien tant que rien ne change");
        changer(Rgb(9, 9, 9));
        attendre_images(3);
        SANS_ICUE.store(false, Ordering::SeqCst);
        appli.join().unwrap().unwrap();
        copie.join().unwrap();
        *ALLUMEES.lock().unwrap() = None;
    }

    #[test]
    fn trouve_le_dossier_des_programmes() {
        assert!(programmes().unwrap().is_dir());
    }
}
