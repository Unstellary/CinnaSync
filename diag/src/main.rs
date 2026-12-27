//! CinnaSync-diag : regarde le matériel Corsair du PC et écrit un rapport texte.
//!
//! Lecture seule. Aucun rapport HID n'est lu ni écrit, le hub iCUE LINK n'est pas ouvert,
//! et iCUE n'est interrogé que par ses fonctions de lecture. Le rapport ne contient ni
//! numéro de série, ni nom d'utilisateur, ni nom de PC.
//!
//! `--sans-pause` : ne pas attendre Entrée à la fin.

use cinnasync_core::hid::{self, Interface, Inventaire, PID_CLE, PID_NIGHTSWORD};
use cinnasync_core::icue::{self, Icue};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, SYSTEMTIME};
use windows_sys::Win32::System::Console::{SetConsoleOutputCP, SetConsoleTitleW};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, OSVERSIONINFOW};

/// Logiciels qui peuvent déjà parler au matériel ou à ses lumières.
const LOGICIELS: &[(&str, &str)] = &[
    ("icue.exe", "iCUE"),
    ("corsair.service.exe", "Service Corsair"),
    ("openlinkhub.exe", "OpenLinkHub"),
    ("openrgb.exe", "OpenRGB"),
    ("signalrgb.exe", "SignalRGB"),
    ("signalrgblauncher.exe", "SignalRGB"),
    ("streamdeck.exe", "Stream Deck (Elgato)"),
    ("chrome.exe", "Chrome (un onglet Web Hub peut utiliser la souris)"),
    ("msedge.exe", "Edge (un onglet Web Hub peut utiliser la souris)"),
    ("brave.exe", "Brave (un onglet Web Hub peut utiliser la souris)"),
    ("opera.exe", "Opera (un onglet Web Hub peut utiliser la souris)"),
];

fn main() {
    let titre: Vec<u16> = "CinnaSync - diagnostic\0".encode_utf16().collect();
    unsafe {
        SetConsoleOutputCP(65001);
        SetConsoleTitleW(titre.as_ptr());
    }
    println!("CinnaSync - diagnostic (lecture seule, rien n'est changé sur ton matériel)\n");
    println!("Analyse en cours, une dizaine de secondes...\n");

    let dossier = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
    let inventaire = hid::inventaire();
    let (probleme_icue, texte_icue) = section_icue(&dossier);
    let resume = resume(&inventaire, probleme_icue.as_deref());

    let mut r = String::new();
    let _ = writeln!(r, "Rapport CinnaSync-diag {}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(r, "Date : {}", horodatage("{a}-{m}-{j} {h}:{n}"));
    let _ = writeln!(r, "Windows : {}", version_windows());
    let _ = writeln!(r, "\n== Résumé ==\n{resume}");
    let _ = writeln!(r, "== Interfaces HID Corsair ==\n{}", section_hid(&inventaire));
    let _ = writeln!(r, "== iCUE ==\n{texte_icue}");
    let _ = writeln!(r, "== Logiciels ouverts ==\n{}", section_logiciels());

    println!("{resume}");
    match enregistrer(&dossier, &r) {
        Ok(f) => println!("Rapport écrit ici :\n  {}\n\nEnvoie ce fichier à Claude.", f.display()),
        Err(e) => println!("Impossible d'écrire le fichier ({e}). Voici le rapport à copier :\n\n{r}"),
    }
    if !std::env::args().any(|a| a == "--sans-pause") {
        println!("\nAppuie sur Entrée pour fermer.");
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}

fn resume(inv: &Result<Inventaire, String>, probleme_icue: Option<&str>) -> String {
    let mut r = String::new();
    match inv {
        Err(e) => {
            let _ = writeln!(r, "- Matériel : lecture impossible, {e}.");
        }
        Ok(i) if i.corsair.is_empty() => {
            let _ = writeln!(r, "- Matériel : aucun appareil Corsair branché ({} interfaces HID regardées).", i.total);
        }
        Ok(i) => {
            let vu = |pid| i.corsair.iter().any(|c| c.pid == pid);
            let oui = |b| if b { "trouvée" } else { "pas trouvée" };
            let _ = writeln!(r, "- Clé sans fil SLIPSTREAM v2 (2B1B) : {}", oui(vu(PID_CLE)));
            let _ = writeln!(r, "- Nightsword v2 en câble (2B1C) : {}", oui(vu(PID_NIGHTSWORD)));
            let mut autres: Vec<u16> = i.corsair.iter().map(|c| c.pid).filter(|p| *p != PID_CLE && *p != PID_NIGHTSWORD).collect();
            autres.dedup();
            for pid in autres {
                let nom = i.corsair.iter().filter(|c| c.pid == pid).map(|c| c.produit.as_str()).find(|n| !n.is_empty()).unwrap_or("sans nom");
                let _ = writeln!(r, "- Autre appareil Corsair ({pid:04X}) : {nom}");
            }
        }
    }
    let _ = writeln!(r, "- iCUE : {}", probleme_icue.unwrap_or("connecté, couleurs lisibles."));
    r
}

// ------------------------------------------------------------------ matériel

fn section_hid(inv: &Result<Inventaire, String>) -> String {
    let inv = match inv {
        Ok(i) => i,
        Err(e) => return format!("Lecture impossible : {e}.\n"),
    };
    let mut r = format!("{} interfaces HID regardées, dont {} Corsair.\n", inv.total, inv.corsair.len());
    if inv.corsair.is_empty() {
        r.push_str("Aucun appareil Corsair branché.\n");
    }
    for i in &inv.corsair {
        r.push_str(&decrire(i));
    }
    r
}

fn decrire(i: &Interface) -> String {
    let num = |n: Option<u8>| n.map_or("-".to_string(), |n| n.to_string());
    let mut r = format!("\n[{:04X}:{:04X}] interface {}, collection {}\n", i.vid, i.pid, num(i.interface), num(i.collection));
    let nom = format!("{} {}", i.fabricant, i.produit);
    let _ = writeln!(r, "  nom : {}", if nom.trim().is_empty() { "(vide)" } else { nom.trim() });
    match (&i.rapports, i.usage_pnp) {
        (Some(c), _) => {
            let _ = writeln!(r, "  usage page {:04X}, usage {:04X}{}", c.usage_page, c.usage, commentaire(c.usage_page, c.usage));
            let _ = writeln!(r, "  tailles en octets : entrée {}, sortie {}, fonction {}", c.entree, c.sortie, c.fonction);
            let _ = writeln!(r, "  numéros de rapport : entrée {:?}, sortie {:?}", c.ids_entree, c.ids_sortie);
        }
        (None, Some((page, usage))) => {
            let _ = writeln!(r, "  usage page {page:04X}, usage {usage:04X}{} (d'après Windows)", commentaire(page, usage));
        }
        (None, None) => {}
    }
    if let Some(m) = &i.remarque {
        let _ = writeln!(r, "  remarque : {m}");
    }
    r
}

fn commentaire(page: u16, usage: u16) -> &'static str {
    match (page, usage) {
        (0x01, 0x02) => " (souris Windows)",
        (0x01, 0x06) => " (clavier Windows)",
        (0x0c, _) => " (touches multimédia)",
        (0xff00.., _) => " (constructeur)",
        _ => "",
    }
}

// ------------------------------------------------------------------ iCUE

/// Renvoie le problème rencontré, s'il y en a un, et le texte du rapport.
fn section_icue(dossier: &Path) -> (Option<String>, String) {
    let icue = match Icue::connecter(dossier, Duration::from_secs(6)) {
        Ok(i) => i,
        Err(e) => return (Some(e.to_string()), format!("{e}\n")),
    };
    let mut r = format!("Connecté. {}\n", icue.versions());
    let appareils = match icue.appareils() {
        Ok(a) => a,
        Err(e) => return (Some(e.to_string()), format!("{r}{e}\n")),
    };
    if appareils.is_empty() {
        r.push_str("iCUE ne montre aucun appareil.\n");
    }
    let mut lisible = false;
    for a in &appareils {
        let _ = writeln!(r, "\n{} ({}) : {} LED, {} canal/canaux", a.modele, icue::nom_genre(a.genre), a.nb_led, a.nb_canaux);
        match mesurer(&icue, a) {
            Ok(m) => {
                lisible |= a.nb_led > 0;
                let _ = writeln!(r, "  {m}");
            }
            Err(e) => {
                let _ = writeln!(r, "  {e}");
            }
        }
    }
    let probleme = (!lisible).then(|| "connecté, mais aucune couleur lisible (détail dans le rapport).".to_string());
    (probleme, r)
}

/// Lit les couleurs pendant une seconde, 20 fois par seconde, comme le fera le pont.
fn mesurer(icue: &Icue, a: &icue::Appareil) -> Result<String, icue::Erreur> {
    let leds = icue.leds(a)?;
    if leds.is_empty() {
        return Ok("aucune LED lisible".into());
    }
    let (mut max, mut changements) = (Duration::ZERO, 0);
    let mut derniere: Option<Vec<[u8; 3]>> = None;
    for _ in 0..20 {
        let debut = Instant::now();
        let c = icue.couleurs(a, &leds)?;
        let duree = debut.elapsed();
        max = max.max(duree);
        if derniere.as_ref().is_some_and(|d| *d != c) {
            changements += 1;
        }
        derniere = Some(c);
        std::thread::sleep(Duration::from_millis(50).saturating_sub(duree));
    }
    let c = derniere.unwrap_or_default();
    let hex = |c: &[u8; 3]| format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
    let premieres: Vec<String> = c.iter().take(6).map(hex).collect();
    Ok(format!(
        "{} LED lues, premières couleurs : {} ; {} changements sur 20 lectures ; lecture la plus lente : {:.1} ms",
        leds.len(),
        premieres.join(" "),
        changements,
        max.as_secs_f64() * 1000.0
    ))
}

// ------------------------------------------------------------------ système

fn section_logiciels() -> String {
    let ouverts = processus();
    let mut r = String::new();
    let mut deja = Vec::new();
    for (exe, nom) in LOGICIELS {
        if ouverts.iter().any(|p| p == exe) && !deja.contains(nom) {
            let _ = writeln!(r, "- {nom}");
            deja.push(nom);
        }
    }
    if deja.is_empty() {
        r.push_str("Aucun logiciel de lumières ni navigateur connu.\n");
    }
    r
}

fn processus() -> Vec<String> {
    let mut noms = Vec::new();
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if s == INVALID_HANDLE_VALUE {
            return noms;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut encore = Process32FirstW(s, &mut e);
        while encore != 0 {
            let fin = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            noms.push(String::from_utf16_lossy(&e.szExeFile[..fin]).to_lowercase());
            encore = Process32NextW(s, &mut e);
        }
        CloseHandle(s);
    }
    noms
}

fn version_windows() -> String {
    let mut v: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    v.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
    unsafe { RtlGetVersion(&mut v) };
    format!("{}.{}.{}", v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber)
}

fn horodatage(modele: &str) -> String {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    let deux = |n: u16| format!("{n:02}");
    modele
        .replace("{a}", &t.wYear.to_string())
        .replace("{m}", &deux(t.wMonth))
        .replace("{j}", &deux(t.wDay))
        .replace("{h}", &deux(t.wHour))
        .replace("{n}", &deux(t.wMinute))
}

/// À côté de l'exe, sinon dans le dossier temporaire (exe lancé depuis un zip ou un
/// dossier protégé).
fn enregistrer(dossier: &Path, texte: &str) -> std::io::Result<PathBuf> {
    let nom = horodatage("CinnaSync-rapport-{a}-{m}-{j}-{h}{n}.txt");
    // Marque UTF-8 et fins de ligne Windows, pour que le Bloc-notes affiche bien les accents.
    let contenu = format!("\u{feff}{}", texte.replace('\n', "\r\n"));
    let voulu = dossier.join(&nom);
    if std::fs::write(&voulu, &contenu).is_ok() {
        return Ok(voulu);
    }
    let secours = std::env::temp_dir().join(nom);
    std::fs::write(&secours, contenu)?;
    Ok(secours)
}
