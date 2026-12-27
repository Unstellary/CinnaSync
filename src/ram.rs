//! Prépare la RAM sans iCUE : installe le pilote PawnIO, puis cherche les barrettes.
//!
//! Le pilote demande les droits administrateur. L'appli ne les prend pas : elle lance une copie
//! d'elle-même avec `--ram`, Windows demande l'accord, cette copie fait son travail, écrit
//! `ram.json` et se ferme. Rien ne se lance sans un clic.

use crate::config;
use cinnasync_core::natif::icue_ouvert;
use cinnasync_core::pawnio::{Echec, Pilote};
use cinnasync_core::ram::{self, Barrette, Reponse};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED, WAIT_OBJECT_0};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Threading::WaitForSingleObject;
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath, ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

/// Livrés sans modification, voir `outils/pawnio/LISEZ-MOI.md`.
static INSTALLEUR: &[u8] = include_bytes!("../outils/pawnio/PawnIO_setup.exe");
static MODULES: [(&str, &[u8]); 2] = [("Intel", include_bytes!("../outils/pawnio/SmbusI801.bin")), ("AMD", include_bytes!("../outils/pawnio/SmbusPIIX4.bin"))];
const FICHIER: &str = "ram.json";
const FERMER_ICUE: &str = "Ferme d'abord iCUE : un seul programme à la fois peut parler à la RAM.";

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
    Trouvee,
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
    /// Installe le pilote s'il manque, puis cherche les barrettes. Windows demande l'accord.
    Chercher,
}

struct Suivi {
    demo: bool,
    en_cours: bool,
    barrettes: Vec<Barrette>,
    rapport: Option<Rapport>,
}

static SUIVI: Mutex<Suivi> = Mutex::new(Suivi { demo: false, en_cours: false, barrettes: Vec::new(), rapport: None });

pub fn demarrer(demo: bool) {
    let mut s = SUIVI.lock().unwrap();
    s.demo = demo;
    if demo {
        let b = |emplacement: &str, reference: &str, modele: &str, leds| Barrette { emplacement: emplacement.into(), reference: reference.into(), modele: modele.into(), ddr: 4, go: 16, leds };
        s.barrettes = vec![b("DIMM_A2", "CMT32GX4M2Z3600C18", "DOMINATOR PLATINUM RGB", 12), b("DIMM_B2", "CMT32GX4M2Z3600C18", "DOMINATOR PLATINUM RGB", 12)];
    } else {
        s.barrettes = ram::barrettes();
        s.rapport = fs::read(config::path(FICHIER)).ok().and_then(|t| serde_json::from_slice(&t).ok());
    }
}

pub fn agir(a: Action) -> Result<Vue, String> {
    let mut s = SUIVI.lock().unwrap();
    if let (Action::Chercher, false) = (a, s.en_cours) {
        if s.demo {
            s.rapport = Some(Rapport { barrettes: s.barrettes.clone(), reponses: [0x59, 0x5B].map(|adresse| Reponse { adresse, signature: [Some(0x1A), Some(4)] }).into(), ..Default::default() });
        } else {
            if icue_ouvert() {
                return Err(FERMER_ICUE.into());
            }
            s.en_cours = true;
            std::thread::Builder::new()
                .name("ram".into())
                .spawn(|| {
                    let r = deleguer().unwrap_or_else(|erreur| Rapport { erreur, ..Default::default() });
                    log::info!("RAM : {} adresses, {}", r.reponses.len(), if r.erreur.is_empty() { "fini" } else { &r.erreur });
                    let mut s = SUIVI.lock().unwrap();
                    (s.rapport, s.en_cours) = (Some(r), false);
                })
                .map_err(|e| {
                    s.en_cours = false;
                    e.to_string()
                })?;
        }
    }
    let (etape, message) = match (&s.rapport, s.en_cours) {
        (_, true) => (Etape::EnCours, "Dis oui à la question de Windows, puis attends quelques secondes…".into()),
        (Some(r), _) => conclure(r, &s.barrettes),
        (None, _) => (Etape::AFaire, String::new()),
    };
    Ok(Vue { etape, message, barrettes: s.barrettes.clone() })
}

fn conclure(r: &Rapport, barrettes: &[Barrette]) -> (Etape, String) {
    if !r.erreur.is_empty() {
        return (Etape::Erreur, r.erreur.clone());
    }
    let attendues = barrettes.iter().filter(|b| b.leds > 0).count();
    let vues = r.reponses.iter().filter(|r| r.corsair()).count();
    match vues {
        0 => (Etape::Erreur, "Le pilote marche, mais aucune barrette lumineuse n'a répondu.".into()),
        n if n == attendues => (Etape::Trouvee, format!("Trouvé : {n} barrette{} sur {attendues}. Leurs couleurs arrivent dans une prochaine version.", if n > 1 { "s" } else { "" })),
        n => (Etape::Erreur, format!("{n} barrette{} sur {attendues} répond{}. Il en manque ou il y en a trop.", if n > 1 { "s" } else { "" }, if n > 1 { "ent" } else { "" })),
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Lance la copie qui a les droits, attend qu'elle ait fini et lit son rapport.
fn deleguer() -> Result<Rapport, String> {
    let fichier = config::path(FICHIER);
    let _ = fs::remove_file(&fichier);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (verbe, exe, option) = (wide("runas"), wide(&exe.display().to_string()), wide("--ram"));
    unsafe {
        let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
        i.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        i.fMask = SEE_MASK_NOCLOSEPROCESS;
        (i.lpVerb, i.lpFile, i.lpParameters) = (verbe.as_ptr(), exe.as_ptr(), option.as_ptr());
        if ShellExecuteExW(&mut i) == 0 {
            return Err(match GetLastError() {
                ERROR_CANCELLED => "Tu as répondu non à Windows : rien n'a été installé.".into(),
                e => format!("Windows n'a pas voulu lancer la recherche (erreur {e})."),
            });
        }
        let fini = !i.hProcess.is_null() && WaitForSingleObject(i.hProcess, 180_000) == WAIT_OBJECT_0;
        CloseHandle(i.hProcess);
        if !fini {
            return Err("La recherche n'a pas répondu en trois minutes.".into());
        }
    }
    let texte = fs::read(fichier).map_err(|_| "La recherche s'est arrêtée sans donner de résultat.")?;
    serde_json::from_slice(&texte).map_err(|e| format!("Résultat illisible : {e}"))
}

// ---------------------------------------------------------------- la copie qui a les droits

/// `CinnaSync.exe --ram`
pub fn travailler() {
    let mut r = Rapport { version: env!("CARGO_PKG_VERSION").into(), barrettes: ram::barrettes(), ..Default::default() };
    if let Err(e) = remplir(&mut r) {
        r.erreur = e;
    }
    if let Ok(t) = serde_json::to_vec_pretty(&r) {
        let _ = fs::write(config::path(FICHIER), t);
    }
}

fn remplir(r: &mut Rapport) -> Result<(), String> {
    let ddr = r.barrettes.iter().find(|b| b.leds > 0).ok_or("Windows ne voit aucune barrette Corsair lumineuse sur ce PC.")?.ddr;
    if icue_ouvert() {
        return Err(FERMER_ICUE.into());
    }
    let (carte_mere, mut pilote) = match ouvrir() {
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
    .map_err(|e| match e {
        Echec::Absent => "Le pilote est installé mais pas démarré. Redémarre le PC, puis recommence.".to_string(),
        Echec::Module(e) => format!("Le pilote ne reconnaît pas le bus de cette carte mère (erreur {e})."),
        Echec::Occupe => "Un autre programme parle déjà à la RAM. Ferme les autres logiciels de lumières, puis recommence.".into(),
        Echec::Windows(e) => format!("Windows refuse l'accès au pilote (erreur {e})."),
    })?;
    r.carte_mere = carte_mere.into();
    r.reponses = ram::chercher(&mut pilote, ddr);
    Ok(())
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

    #[test]
    fn conclut_seulement_si_le_compte_est_bon() {
        let b = Barrette { emplacement: "A".into(), reference: "CMT".into(), modele: "X".into(), ddr: 4, go: 8, leds: 12 };
        let deux = [b.clone(), b];
        assert_eq!(conclure(&rapport(&[0x59, 0x5B]), &deux).0, Etape::Trouvee);
        assert_eq!(conclure(&rapport(&[0x59]), &deux).0, Etape::Erreur);
        assert_eq!(conclure(&rapport(&[]), &deux).0, Etape::Erreur);
        assert_eq!(conclure(&Rapport { erreur: "non".into(), ..rapport(&[0x59, 0x5B]) }, &deux), (Etape::Erreur, "non".into()));
    }

    #[test]
    fn trouve_le_dossier_des_programmes() {
        assert!(programmes().unwrap().is_dir());
    }
}
