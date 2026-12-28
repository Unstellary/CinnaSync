//! Mise à jour par GitHub : le **seul** accès réseau de CinnaSync.
//!
//! L'appli demande la dernière version à `api.github.com`, au lancement puis toutes les six
//! heures. Elle télécharge le nouvel exe en HTTPS, vérifie son empreinte SHA-256, puis le
//! met à la place de l'ancien. L'appli ouverte continue de tourner : la nouvelle version
//! sert au prochain lancement, ou tout de suite si l'utilisateur clique sur Redémarrer.
//!
//! Le dépôt est public : aucun code n'est demandé. S'il redevenait privé, il faudrait un code
//! d'accès GitHub en lecture seule. Il est chiffré par
//! Windows pour le compte de l'utilisateur, et n'est envoyé qu'à `api.github.com`.

use crate::config;
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::fs;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{Condvar, Mutex};
use std::time::Duration;
use windows_sys::Win32::Foundation::{GetLastError, LocalFree};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::{
    BCryptHash, CryptProtectData, CryptUnprotectData, BCRYPT_SHA256_ALG_HANDLE, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const API: &str = "api.github.com";
const DERNIERE: &str = "/repos/Unstellary/CinnaSync/releases/latest";
const FICHIER: &str = "CinnaSync.exe";
/// Page de GitHub déjà remplie : lecture du contenu, et rien d'autre.
const PAGE_CODE: &str = "https://github.com/settings/personal-access-tokens/new?name=CinnaSync&description=Mises+a+jour+de+CinnaSync&target_name=Unstellary&expires_in=365&contents=read";
const PERIODE: Duration = Duration::from_secs(6 * 3600);
const TAILLE_MAX: usize = 50 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Etape {
    Verification,
    AJour,
    /// La nouvelle version est en place, il reste à redémarrer.
    Prete,
    /// GitHub ne montre pas le dépôt : code absent, expiré ou refusé.
    Code,
    Erreur,
}

#[derive(Debug, Clone, Serialize)]
pub struct Vue {
    version: &'static str,
    etape: Etape,
    message: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Action {
    Etat,
    Verifier,
    Redemarrer,
    /// Ouvre la page de GitHub qui crée le code.
    CreerCode,
    Code { code: String },
    OublierCode,
}

struct Suivi {
    etape: Etape,
    message: String,
    demandee: bool,
}

static SUIVI: Mutex<Suivi> = Mutex::new(Suivi { etape: Etape::Verification, message: String::new(), demandee: false });
static REVEIL: Condvar = Condvar::new();

fn vue() -> Vue {
    let s = SUIVI.lock().unwrap();
    Vue { version: VERSION, etape: s.etape, message: s.message.clone() }
}

pub fn agir(action: Action) -> Result<Vue, String> {
    match action {
        Action::Etat => {}
        Action::Verifier => verifier_maintenant(),
        Action::Redemarrer => {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            // Le nouvel exe attend que celui-ci ait rendu la main au matériel.
            std::process::Command::new(exe).arg("--redemarrer").spawn().map_err(|e| format!("Redémarrage impossible : {e}"))?;
        }
        Action::CreerCode => ouvrir_page(PAGE_CODE),
        Action::Code { code } => {
            let code = code.trim();
            if code.len() < 20 || code.len() > 255 || !code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                return Err("Ce n'est pas un code GitHub : il commence par github_pat_.".into());
            }
            garder_code(code)?;
            verifier_maintenant();
        }
        Action::OublierCode => {
            let _ = fs::remove_file(config::path("github.bin"));
            verifier_maintenant();
        }
    }
    Ok(vue())
}

fn verifier_maintenant() {
    let mut s = SUIVI.lock().unwrap();
    // Une version déjà en place le reste : il n'y a plus qu'à redémarrer.
    if s.etape != Etape::Prete {
        s.etape = Etape::Verification;
        s.demandee = true;
        REVEIL.notify_all();
    }
}

pub fn demarrer() {
    if let Ok(exe) = std::env::current_exe() {
        // L'ancienne version peut mettre un instant à se fermer : le prochain lancement finira.
        let _ = fs::remove_file(exe.with_extension("ancien.exe"));
        let _ = fs::remove_file(exe.with_extension("nouveau.exe"));
    }
    let fil = std::thread::Builder::new().name("mises-a-jour".into()).spawn(|| loop {
        let (etape, message) = match chercher() {
            Ok(None) => (Etape::AJour, "CinnaSync est à jour.".to_string()),
            Ok(Some(v)) => (Etape::Prete, format!("La version {v} est prête.")),
            Err(Echec::Code(m)) => (Etape::Code, m),
            Err(Echec::Autre(m)) => (Etape::Erreur, m),
        };
        log::info!("Mise à jour : {message}");
        let mut s = SUIVI.lock().unwrap();
        (s.etape, s.message, s.demandee) = (etape, message, false);
        if etape == Etape::Prete {
            break;
        }
        drop(REVEIL.wait_timeout_while(s, PERIODE, |s| !s.demandee).unwrap());
    });
    if let Err(e) = fil {
        log::warn!("Mises à jour impossibles : {e}");
    }
}

// ---------------------------------------------------------------- recherche et remplacement

#[derive(Debug)]
enum Echec {
    Code(String),
    Autre(String),
}

impl From<String> for Echec {
    fn from(m: String) -> Echec {
        Echec::Autre(m)
    }
}

#[derive(Deserialize)]
struct Publication {
    tag_name: String,
    assets: Vec<Fichier>,
}

#[derive(Deserialize)]
struct Fichier {
    id: u64,
    name: String,
    size: usize,
    digest: Option<String>,
}

/// Cherche une version plus récente et la met en place. Rend son numéro.
fn chercher() -> Result<Option<String>, Echec> {
    let mut code = lire_code();
    let demande = |code: &Option<String>| demander(API, DERNIERE, "application/vnd.github+json", code.as_deref(), 1024 * 1024);
    let mut r = demande(&code)?;
    // Un vieux code ne doit pas bloquer les mises à jour si le dépôt est ouvert à tous.
    if code.is_some() && matches!(r.statut, 401 | 404) {
        let sans = demande(&None)?;
        if sans.statut == 200 {
            (r, code) = (sans, None);
        }
    }
    match r.statut {
        200 => {}
        401 => return Err(Echec::Code("Ton code GitHub n'est plus valable : crées-en un nouveau.".into())),
        404 if code.is_none() => return Err(Echec::Code("Il manque ton code GitHub pour recevoir les mises à jour.".into())),
        404 => return Err(Echec::Code("Ton code GitHub ne donne pas accès à CinnaSync : crées-en un nouveau.".into())),
        s => return Err(Echec::Autre(format!("GitHub a répondu {s}. Nouvel essai plus tard."))),
    }
    let p: Publication = serde_json::from_slice(&r.corps).map_err(|e| format!("Réponse de GitHub illisible : {e}"))?;
    let version = p.tag_name.trim_start_matches('v').to_string();
    if !plus_recente(&version, VERSION) {
        return Ok(None);
    }
    let f = p.assets.iter().find(|f| f.name == FICHIER).ok_or(format!("La version {version} n'a pas de fichier {FICHIER}."))?;
    let exe = telecharger(f, code.as_deref())?;
    let ici = std::env::current_exe().map_err(|e| e.to_string())?;
    remplacer(&ici, &exe).map_err(|e| format!("La version {version} n'a pas pu être mise en place : {e}."))?;
    Ok(Some(version))
}

fn telecharger(f: &Fichier, code: Option<&str>) -> Result<Vec<u8>, String> {
    if f.size > TAILLE_MAX {
        return Err("Le fichier de mise à jour est anormalement gros.".into());
    }
    let attendue = f.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).ok_or("GitHub ne donne pas l'empreinte de la mise à jour.")?;
    let chemin = format!("/repos/Unstellary/CinnaSync/releases/assets/{}", f.id);
    let mut r = demander(API, &chemin, "application/octet-stream", code, TAILLE_MAX)?;
    if let (302, Some(vers)) = (r.statut, &r.redirection) {
        // Le fichier est ailleurs : on y va sans le code, et seulement chez GitHub.
        let (hote, chemin) = hote_github(vers).ok_or("GitHub renvoie vers une adresse inattendue.")?;
        r = demander(hote, chemin, "application/octet-stream", None, TAILLE_MAX)?;
    }
    if r.statut != 200 {
        return Err(format!("Téléchargement refusé par GitHub ({}).", r.statut));
    }
    if r.corps.len() != f.size || !r.corps.starts_with(b"MZ") || !empreinte(&r.corps).eq_ignore_ascii_case(attendue) {
        return Err("La mise à jour est arrivée abîmée : rien n'a été changé.".into());
    }
    Ok(r.corps)
}

fn hote_github(url: &str) -> Option<(&str, &str)> {
    let reste = url.strip_prefix("https://")?;
    let (hote, chemin) = reste.split_at(reste.find('/')?);
    let sur = hote.ends_with(".githubusercontent.com") && hote.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    sur.then_some((hote, chemin))
}

fn plus_recente(a: &str, b: &str) -> bool {
    let lire = |v: &str| -> Option<[u32; 3]> { v.split('.').map(|n| n.parse().ok()).collect::<Option<Vec<_>>>()?.try_into().ok() };
    matches!((lire(a), lire(b)), (Some(a), Some(b)) if a > b)
}

/// Windows laisse renommer un exe qui tourne. En cas d'échec, l'ancien revient à sa place.
fn remplacer(exe: &Path, contenu: &[u8]) -> std::io::Result<()> {
    let (nouveau, ancien) = (exe.with_extension("nouveau.exe"), exe.with_extension("ancien.exe"));
    fs::write(&nouveau, contenu)?;
    let _ = fs::remove_file(&ancien);
    fs::rename(exe, &ancien)?;
    fs::rename(&nouveau, exe).inspect_err(|_| {
        let _ = fs::rename(&ancien, exe);
    })
}

fn empreinte(octets: &[u8]) -> String {
    let mut h = [0u8; 32];
    let r = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, octets.as_ptr(), octets.len() as u32, h.as_mut_ptr(), 32) };
    if r != 0 {
        return String::new();
    }
    h.iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------- code d'accès

fn proteger(octets: &[u8], chiffrer: bool) -> Option<Vec<u8>> {
    let entree = CRYPT_INTEGER_BLOB { cbData: octets.len() as u32, pbData: octets.as_ptr() as *mut u8 };
    let mut sortie = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    unsafe {
        let ok = if chiffrer {
            CryptProtectData(&entree, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut sortie)
        } else {
            CryptUnprotectData(&entree, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut sortie)
        };
        if ok == 0 {
            return None;
        }
        let v = std::slice::from_raw_parts(sortie.pbData, sortie.cbData as usize).to_vec();
        LocalFree(sortie.pbData as *mut c_void);
        Some(v)
    }
}

fn garder_code(code: &str) -> Result<(), String> {
    let chiffre = proteger(code.as_bytes(), true).ok_or("Windows n'a pas pu protéger le code.")?;
    fs::write(config::path("github.bin"), chiffre).map_err(|e| format!("Code non enregistré : {e}"))
}

fn lire_code() -> Option<String> {
    #[cfg(debug_assertions)]
    if let Ok(c) = std::env::var("CINNASYNC_CODE") {
        return Some(c);
    }
    String::from_utf8(proteger(&fs::read(config::path("github.bin")).ok()?, false)?).ok()
}

// ---------------------------------------------------------------- HTTPS, par Windows

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn ouvrir_page(url: &str) {
    unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), 1) };
}

struct Reponse {
    statut: u32,
    redirection: Option<String>,
    corps: Vec<u8>,
}

struct Poignee(*mut c_void);

impl Poignee {
    fn nouvelle(h: *mut c_void) -> Result<Poignee, String> {
        if h.is_null() {
            Err(hors_ligne())
        } else {
            Ok(Poignee(h))
        }
    }
}

impl Drop for Poignee {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn hors_ligne() -> String {
    format!("GitHub est injoignable (erreur Windows {}). Nouvel essai plus tard.", unsafe { GetLastError() })
}

/// Un GET en HTTPS, certificat vérifié par Windows, sans suivre les redirections.
fn demander(hote: &str, chemin: &str, accepte: &str, code: Option<&str>, max: usize) -> Result<Reponse, String> {
    let mut entetes = format!("Accept: {accepte}\r\nX-GitHub-Api-Version: 2022-11-28\r\n");
    if let Some(c) = code {
        debug_assert_eq!(hote, API);
        entetes += &format!("Authorization: Bearer {c}\r\n");
    }
    let entetes = wide(&entetes);
    let verifier = |ok: i32| if ok == 0 { Err(hors_ligne()) } else { Ok(()) };
    unsafe {
        let session = Poignee::nouvelle(WinHttpOpen(wide("CinnaSync").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        verifier(WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000))?;
        let connexion = Poignee::nouvelle(WinHttpConnect(session.0, wide(hote).as_ptr(), 443, 0))?;
        let requete = Poignee::nouvelle(WinHttpOpenRequest(connexion.0, wide("GET").as_ptr(), wide(chemin).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE))?;
        let sans = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        verifier(WinHttpSetOption(requete.0, WINHTTP_OPTION_DISABLE_FEATURE, &sans as *const u32 as *const c_void, 4))?;
        verifier(WinHttpSendRequest(requete.0, entetes.as_ptr(), u32::MAX, null(), 0, 0, 0))?;
        verifier(WinHttpReceiveResponse(requete.0, null_mut()))?;

        let (mut statut, mut taille) = (0u32, 4u32);
        let quoi = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        verifier(WinHttpQueryHeaders(requete.0, quoi, null(), &mut statut as *mut u32 as *mut c_void, &mut taille, null_mut()))?;
        let mut lieu = vec![0u16; 8192];
        let mut taille = (lieu.len() * 2) as u32;
        let redirige = WinHttpQueryHeaders(requete.0, WINHTTP_QUERY_LOCATION, null(), lieu.as_mut_ptr().cast(), &mut taille, null_mut()) != 0;
        let redirection = redirige.then(|| String::from_utf16_lossy(&lieu[..taille as usize / 2]));

        let mut corps = Vec::new();
        let mut bloc = vec![0u8; 64 * 1024];
        loop {
            let mut lus = 0;
            verifier(WinHttpReadData(requete.0, bloc.as_mut_ptr().cast(), bloc.len() as u32, &mut lus))?;
            if lus == 0 {
                return Ok(Reponse { statut, redirection, corps });
            }
            corps.extend_from_slice(&bloc[..lus as usize]);
            if corps.len() > max {
                return Err("Réponse de GitHub trop longue.".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_les_versions() {
        assert!(plus_recente("0.10.0", "0.9.9"));
        assert!(plus_recente("1.0.0", "0.99.0"));
        for v in ["0.2.0", "0.1.9", "", "0.3", "0.3.0-essai", "n'importe quoi"] {
            assert!(!plus_recente(v, "0.2.0"), "{v}");
        }
    }

    #[test]
    fn redirections_seulement_chez_github() {
        assert_eq!(hote_github("https://release-assets.githubusercontent.com/a?b=c"), Some(("release-assets.githubusercontent.com", "/a?b=c")));
        for u in ["http://x.githubusercontent.com/a", "https://githubusercontent.com.mechant.fr/a", "https://a@mechant.fr/.githubusercontent.com/", "https://x.githubusercontent.com"] {
            assert_eq!(hote_github(u), None, "{u}");
        }
    }

    #[test]
    fn empreinte_connue() {
        assert_eq!(empreinte(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn code_chiffre_puis_relu() {
        let c = proteger(b"github_pat_essai", true).unwrap();
        assert!(!c.windows(10).any(|w| w == b"github_pat"));
        assert_eq!(proteger(&c, false).unwrap(), b"github_pat_essai");
        assert_eq!(proteger(b"abime", false), None);
    }

    #[test]
    fn remplace_et_garde_l_ancien() {
        let d = std::env::temp_dir().join(format!("cinnasync-essai-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let exe = d.join("CinnaSync.exe");
        fs::write(&exe, "v1").unwrap();
        remplacer(&exe, b"v2").unwrap();
        remplacer(&exe, b"v3").unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"v3");
        assert_eq!(fs::read(d.join("CinnaSync.ancien.exe")).unwrap(), b"v2");
        assert!(!d.join("CinnaSync.nouveau.exe").exists());
        fs::remove_dir_all(&d).unwrap();
    }
}
