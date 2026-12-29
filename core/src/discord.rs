//! La connexion directe à l'appli Discord de ce PC, par son canal local. Protocole officiel :
//! <https://docs.discord.com/developers/topics/rpc>.
//!
//! Un seul fil, lancé quand un compte est relié. La demande d'autorisation ne part que si
//! l'utilisateur clique sur « Connecter ». Discord garde pour lui le vrai état du micro et prévient
//! à chaque changement. Il remet le micro comme avant quand CinnaSync se déconnecte.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

/// Le dernier sert aux pings. S'il est refusé, on se connecte sans lui.
const DROITS: [&str; 4] = ["rpc", "rpc.voice.read", "rpc.voice.write", PINGS];
const PINGS: &str = "rpc.notifications.read";
const PAS_TESTEUR: &str = "Discord n'ouvre pas encore CinnaSync à tout le monde : demande à Luc d'ajouter ton pseudo Discord à la liste des testeurs (App Testers).";
const SANS_PINGS: &str = "Discord ne laisse pas encore CinnaSync voir tes pings.";
/// Pendant qu'il y a des pings : Discord est-il passé devant ?
const REGARD: Duration = Duration::from_secs(1);
/// À déclarer dans l'application Discord. Rien n'écoute à cette adresse : Discord veut juste la même.
pub const RETOUR: &str = "http://127.0.0.1:8765/callback";
const REPONSE: Duration = Duration::from_secs(10);
/// Le temps de lire la fenêtre de Discord et de cliquer sur « Autoriser ».
const AUTORISATION: Duration = Duration::from_secs(180);
const NOUVEL_ESSAI: Duration = Duration::from_secs(5);
/// Le jeton de Discord dure sept jours : on le renouvelle un jour avant.
const MARGE: u64 = 24 * 3600;
/// Passé ce temps, Discord ne répondra plus au réglage envoyé.
const ECHO: Duration = Duration::from_secs(2);
const TRAME_MAX: usize = 1024 * 1024;

const OUVERTURE: u32 = 0;
const TRAME: u32 = 1;
const FERMETURE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Faire {
    /// Coupe ou rallume.
    Micro,
    Casque,
    /// Tant qu'on appuie.
    Parler,
    SeTaire,
    /// Quitte le salon vocal.
    Quitter,
    /// Ouvre Discord, sur le dernier ping s'il y en a un.
    Ouvrir,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Etape {
    /// Aucun compte relié.
    #[default]
    Absent,
    /// Discord ne tourne pas.
    Ferme,
    /// L'utilisateur doit cliquer sur « Autoriser » dans Discord.
    Autorisation,
    Connexion,
    Connecte,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Vue {
    pub etape: Etape,
    pub nom: String,
    pub muet: bool,
    pub sourd: bool,
    pub vocal: bool,
    /// Depuis la dernière fois que Discord était devant. `None` : pas autorisé à les voir.
    pub pings: Option<u32>,
    /// Qui, et dans quel salon. Le message lui-même n'est jamais gardé.
    pub dernier: String,
    /// Ce qui n'a pas marché.
    pub message: String,
}

impl Vue {
    pub fn parle(&self) -> bool {
        !self.muet && !self.sourd
    }
}

/// Ce que Discord a donné à CinnaSync. L'appli le garde chiffré par Windows.
#[derive(Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct Compte {
    /// Le numéro public de l'application Discord.
    pub appli: String,
    pub acces: String,
    pub renouveau: String,
    /// Fin de validité, en secondes depuis 1970.
    pub fin: u64,
}

/// Ce que l'appli fait pour ce module : le réseau et le disque.
pub trait Portes: Send + 'static {
    fn compte(&self) -> Option<Compte>;
    fn garder(&self, c: Option<&Compte>);
    /// Un POST à `https://discord.com/api/oauth2/token`. Rend le statut et la réponse.
    fn jeton(&self, corps: &str) -> Result<(u32, Vec<u8>), String>;
    /// La vue a changé.
    fn change(&self) {}
    fn canal(&self) -> String {
        r"\\.\pipe\discord-ipc-".into()
    }
}

enum Msg {
    Faire(Faire, bool),
    Connecter(String),
    Oublier,
    /// Venu de la connexion de ce numéro.
    Recu(u64, u32, Value),
    Coupe(u64),
}

static VUE: Mutex<Option<Vue>> = Mutex::new(None);
static ORDRES: Mutex<Option<Sender<Msg>>> = Mutex::new(None);

pub fn vue() -> Vue {
    VUE.lock().unwrap().clone().unwrap_or_default()
}

/// Pour la démo.
pub fn exemple() -> Vue {
    Vue { etape: Etape::Connecte, nom: "Démo".into(), vocal: true, pings: Some(2), dernier: "Cinna (#général)".into(), ..Default::default() }
}

pub fn demarrer(portes: impl Portes) {
    let (tx, rx) = channel();
    *ORDRES.lock().unwrap() = Some(tx.clone());
    let _ = std::thread::Builder::new().name("discord".into()).spawn(move || Fil::nouveau(portes, tx, rx).tourner());
}

fn envoyer(m: Msg) {
    if let Some(tx) = &*ORDRES.lock().unwrap() {
        let _ = tx.send(m);
    }
}

pub fn faire(f: Faire, appuyer: bool) {
    envoyer(Msg::Faire(f, appuyer));
}

pub fn numero_valable(n: &str) -> bool {
    (17..=20).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit())
}

pub fn connecter(appli: &str) -> Result<(), String> {
    if !numero_valable(appli) {
        return Err("Ce numéro n'est pas bon : c'est une suite de 17 à 20 chiffres.".into());
    }
    envoyer(Msg::Connecter(appli.into()));
    Ok(())
}

pub fn oublier() {
    envoyer(Msg::Oublier);
}

// ---------------------------------------------------------------- le fil

enum Panne {
    /// Aucun Discord ouvert.
    Ferme,
    /// À réessayer tout seul.
    Passager(String),
    /// L'utilisateur doit faire quelque chose.
    Refus(String),
    /// Un autre ordre est arrivé entre-temps.
    Interrompu,
}

/// Pourquoi on s'est arrêté d'attendre ou de servir.
enum Suite {
    Reprendre,
    Connecter(String),
    Oublier,
    Fin,
}

struct Fil<P: Portes> {
    portes: P,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    /// Arrivés pendant l'attente d'une réponse.
    gardes: VecDeque<Msg>,
    lien: Option<Lien>,
    connexions: u64,
    demandes: u64,
    /// Le micro était-il ouvert avant « se taire » ?
    rouvrir: bool,
    /// Le dernier réglage envoyé, tant que Discord n'y a pas répondu.
    en_vol: Option<(String, Instant)>,
    /// À dire une fois connecté.
    avis: String,
    /// La demande de suivre les pings, et le salon du dernier.
    suivi_pings: String,
    salon: String,
    /// Discord était-il déjà devant au dernier regard ?
    devant: bool,
}

impl<P: Portes> Fil<P> {
    fn nouveau(portes: P, tx: Sender<Msg>, rx: Receiver<Msg>) -> Self {
        Fil { portes, tx, rx, gardes: VecDeque::new(), lien: None, connexions: 0, demandes: 0, rouvrir: false, en_vol: None, avis: String::new(), suivi_pings: String::new(), salon: String::new(), devant: false }
    }

    fn montrer(&self, f: impl FnOnce(&mut Vue)) {
        let mut v = VUE.lock().unwrap();
        let avant = v.clone().unwrap_or_default();
        let mut apres = avant.clone();
        f(&mut apres);
        let change = apres != avant;
        *v = Some(apres);
        drop(v);
        if change {
            self.portes.change();
        }
    }

    fn etape(&self, etape: Etape, message: &str) {
        self.montrer(|v| *v = Vue { etape, message: message.into(), ..Default::default() });
    }

    fn tourner(mut self) {
        let mut compte = self.portes.compte().filter(|c| !c.acces.is_empty());
        let mut demande: Option<String> = None;
        let mut message = String::new();
        loop {
            let nouvelle = demande.take();
            let essai = if let Some(appli) = &nouvelle {
                self.autoriser(appli, compte.is_some()).map(|c| compte = Some(c))
            } else if let Some(c) = &mut compte {
                self.reprendre(c)
            } else {
                self.lien = None;
                self.etape(Etape::Absent, &message);
                match self.patienter(None) {
                    Suite::Fin => return,
                    Suite::Connecter(a) => demande = Some(a),
                    Suite::Oublier => {
                        self.portes.garder(None);
                        message.clear();
                    }
                    Suite::Reprendre => {}
                }
                continue;
            };
            message.clear();
            let suite = match essai {
                Ok(()) => self.servir(),
                Err(p) => {
                    self.lien = None;
                    match p {
                        // Déjà connecté, il demandait seulement les pings : l'ancien accès vaut toujours.
                        Panne::Refus(m) if nouvelle.is_some() && compte.is_some() => {
                            self.avis = if m == PAS_TESTEUR { SANS_PINGS.into() } else { m };
                            continue;
                        }
                        Panne::Refus(m) => {
                            // L'ancien accès ne sert plus, mais on garde le numéro à remontrer.
                            if let Some(c) = compte.take() {
                                self.portes.garder(Some(&Compte { appli: c.appli, ..Default::default() }));
                            }
                            message = m;
                            continue;
                        }
                        Panne::Ferme if compte.is_none() => {
                            message = "Ouvre d'abord Discord sur ce PC, puis recommence.".into();
                            continue;
                        }
                        Panne::Passager(m) if compte.is_none() => {
                            message = m;
                            continue;
                        }
                        Panne::Ferme => self.etape(Etape::Ferme, ""),
                        Panne::Passager(m) => self.etape(Etape::Connexion, &m),
                        Panne::Interrompu => {}
                    }
                    self.patienter(Some(NOUVEL_ESSAI))
                }
            };
            self.lien = None;
            match suite {
                Suite::Reprendre => {}
                Suite::Connecter(a) => demande = Some(a),
                Suite::Oublier => {
                    compte = None;
                    self.portes.garder(None);
                }
                Suite::Fin => return,
            }
        }
    }

    fn prendre(&mut self, delai: Option<Duration>) -> Result<Msg, RecvTimeoutError> {
        match (self.gardes.pop_front(), delai) {
            (Some(m), _) => Ok(m),
            (None, Some(d)) => self.rx.recv_timeout(d),
            (None, None) => self.rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        }
    }

    /// Hors connexion : les touches ne font rien, et ne s'accumulent pas.
    fn patienter(&mut self, delai: Option<Duration>) -> Suite {
        let fin = delai.map(|d| Instant::now() + d);
        loop {
            match self.prendre(fin.map(|f| f.saturating_duration_since(Instant::now()))) {
                Ok(Msg::Connecter(a)) => return Suite::Connecter(a),
                Ok(Msg::Oublier) => return Suite::Oublier,
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => return Suite::Reprendre,
                Err(RecvTimeoutError::Disconnected) => return Suite::Fin,
            }
        }
    }

    // ------------------------------------------------------------ connexion

    /// Ouvre une connexion neuve : Discord n'en accepte qu'une par autorisation.
    fn brancher(&mut self, appli: &str) -> Result<(), Panne> {
        self.lien = None;
        let mut panne = Panne::Ferme;
        for n in 0..10 {
            self.connexions += 1;
            let Some(lien) = Lien::ouvrir(&format!("{}{n}", self.portes.canal()), self.connexions, self.tx.clone()) else { continue };
            lien.ecrire(OUVERTURE, &json!({ "v": 1, "client_id": appli }));
            self.lien = Some(lien);
            match self.attendre(|_, v| v["evt"] == "READY", REPONSE) {
                Ok(_) => return Ok(()),
                Err(Panne::Passager(m)) => panne = Panne::Passager(m),
                Err(p) => return Err(p),
            }
        }
        self.lien = None;
        Err(panne)
    }

    /// Attend une réponse en suivant ce que Discord raconte entre-temps.
    fn attendre(&mut self, voulue: impl Fn(u32, &Value) -> bool, delai: Duration) -> Result<Value, Panne> {
        let fin = Instant::now() + delai;
        let muet = || Panne::Passager("Discord ne répond pas.".into());
        loop {
            match self.rx.recv_timeout(fin.saturating_duration_since(Instant::now())) {
                Ok(Msg::Recu(n, op, v)) if n == self.connexions => {
                    if op == FERMETURE {
                        return Err(match v["code"].as_u64() {
                            Some(4000) => Panne::Refus("Discord ne connaît pas ce numéro d'application.".into()),
                            _ => Panne::Passager(format!("Discord a fermé la connexion : {}", mot(&v))),
                        });
                    }
                    if voulue(op, &v) {
                        return Ok(v);
                    }
                    self.recu(op, &v);
                }
                Ok(Msg::Coupe(n)) if n == self.connexions => return Err(Panne::Passager("Discord s'est déconnecté.".into())),
                Ok(m @ (Msg::Connecter(_) | Msg::Oublier)) => {
                    self.gardes.push_back(m);
                    return Err(Panne::Interrompu);
                }
                // Une touche appuyée avant la connexion ne doit pas agir après.
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => return Err(muet()),
                Err(RecvTimeoutError::Disconnected) => return Err(Panne::Interrompu),
            }
        }
    }

    fn envoyer(&mut self, cmd: &str, evt: Option<&str>, args: Value) -> String {
        self.demandes += 1;
        let nonce = self.demandes.to_string();
        let mut m = json!({ "cmd": cmd, "args": args, "nonce": nonce });
        if let Some(e) = evt {
            m["evt"] = e.into();
        }
        if let Some(l) = &self.lien {
            l.ecrire(TRAME, &m);
        }
        nonce
    }

    fn demander(&mut self, cmd: &str, args: Value, delai: Duration) -> Result<Value, Panne> {
        let nonce = self.envoyer(cmd, None, args);
        let mut r = self.attendre(|op, v| op == TRAME && v["nonce"] == nonce.as_str(), delai)?;
        if r["evt"] == "ERROR" {
            return Err(Panne::Refus(refus(&r["data"])));
        }
        Ok(r["data"].take())
    }

    fn autoriser(&mut self, appli: &str, deja: bool) -> Result<Compte, Panne> {
        self.etape(Etape::Connexion, "");
        self.avis.clear();
        // Gardé même si la suite rate : pas à recoller.
        if self.portes.compte().is_none_or(|c| c.appli != appli) {
            self.portes.garder(Some(&Compte { appli: appli.into(), ..Default::default() }));
        }
        let secret = au_hasard();
        let mut droits = &DROITS[..];
        let r = loop {
            self.brancher(appli)?;
            self.etape(Etape::Autorisation, "");
            match self.demander("AUTHORIZE", json!({ "client_id": appli, "scopes": droits, "code_challenge": defi(&secret), "code_challenge_method": "S256" }), AUTORISATION) {
                Err(Panne::Refus(m)) if m == PAS_TESTEUR && !deja && droits.len() == DROITS.len() => {
                    droits = &DROITS[..DROITS.len() - 1];
                    self.avis = SANS_PINGS.into();
                }
                r => break r?,
            }
        };
        let code = r["code"].as_str().unwrap_or_default();
        self.etape(Etape::Connexion, "");
        let c = self.echanger(appli, &format!("grant_type=authorization_code&code={}&redirect_uri={}&code_verifier={secret}", en_adresse(code), en_adresse(RETOUR)))?;
        self.entrer(&c)?;
        Ok(c)
    }

    /// Discord donne ou renouvelle l'accès. Le nouveau est gardé tout de suite : l'ancien ne vaut plus rien.
    fn echanger(&mut self, appli: &str, corps: &str) -> Result<Compte, Panne> {
        let (statut, r) = self.portes.jeton(&format!("client_id={appli}&{corps}")).map_err(Panne::Passager)?;
        let v: Value = serde_json::from_slice(&r).unwrap_or_default();
        match statut {
            200 => {}
            400 | 401 => {
                let precision = v["error_description"].as_str().unwrap_or_default();
                return Err(Panne::Refus(match v["error"].as_str().unwrap_or_default() {
                    "invalid_client" | "unauthorized_client" => "Discord ne reconnaît plus CinnaSync. Mets l'appli à jour, puis recommence.".into(),
                    _ if precision.contains("redirect_uri") => "Discord ne reconnaît plus CinnaSync. Mets l'appli à jour, puis recommence.".into(),
                    "invalid_grant" => "Discord demande de te reconnecter.".into(),
                    e => format!("Discord refuse : {e}"),
                }));
            }
            s => return Err(Panne::Passager(format!("Discord a répondu {s}."))),
        }
        let texte = |n: &str| v[n].as_str().filter(|t| !t.is_empty()).map(str::to_string);
        let (Some(acces), Some(renouveau)) = (texte("access_token"), texte("refresh_token")) else {
            return Err(Panne::Passager("Réponse de Discord illisible.".into()));
        };
        let c = Compte { appli: appli.into(), acces, renouveau, fin: maintenant() + v["expires_in"].as_u64().unwrap_or(0) };
        self.portes.garder(Some(&c));
        Ok(c)
    }

    fn renouveler(&mut self, c: &mut Compte) -> Result<(), Panne> {
        *c = self.echanger(&c.appli.clone(), &format!("grant_type=refresh_token&refresh_token={}", en_adresse(&c.renouveau)))?;
        Ok(())
    }

    fn reprendre(&mut self, c: &mut Compte) -> Result<(), Panne> {
        self.brancher(&c.appli)?;
        let neuf = c.fin < maintenant() + MARGE;
        if neuf {
            self.renouveler(c)?;
        }
        match self.entrer(c) {
            // Accès retiré ou périmé : un seul renouvellement, sur une connexion neuve.
            Err(Panne::Refus(_)) if !neuf => {
                self.renouveler(c)?;
                self.brancher(&c.appli)?;
                self.entrer(c)
            }
            r => r,
        }
    }

    fn entrer(&mut self, c: &Compte) -> Result<(), Panne> {
        let r = self.demander("AUTHENTICATE", json!({ "access_token": c.acces }), REPONSE)?;
        let u = &r["user"];
        let nom = u["global_name"].as_str().or(u["username"].as_str()).unwrap_or_default().to_string();
        let voix = self.demander("GET_VOICE_SETTINGS", json!({}), REPONSE)?;
        let salon = self.demander("GET_SELECTED_VOICE_CHANNEL", json!({}), REPONSE)?;
        (self.rouvrir, self.en_vol) = (false, None);
        let pings = r["scopes"].as_array().is_some_and(|s| s.iter().any(|d| d == PINGS)).then_some(0);
        let message = std::mem::take(&mut self.avis);
        self.montrer(|v| {
            *v = Vue { etape: Etape::Connecte, nom, vocal: !salon.is_null(), pings, message, ..Default::default() };
            suivre(v, &voix);
        });
        for e in ["VOICE_SETTINGS_UPDATE", "VOICE_CHANNEL_SELECT"] {
            self.envoyer("SUBSCRIBE", Some(e), json!({}));
        }
        if pings.is_some() {
            self.suivi_pings = self.envoyer("SUBSCRIBE", Some("NOTIFICATION_CREATE"), json!({}));
        }
        Ok(())
    }

    // ------------------------------------------------------------ connecté

    fn servir(&mut self) -> Suite {
        loop {
            let des_pings = vue().pings.is_some_and(|n| n > 0);
            match self.prendre(des_pings.then_some(REGARD)) {
                Err(RecvTimeoutError::Timeout) => {
                    // Discord ne dit pas quand un message est lu : le voir passer devant suffit.
                    let avant = std::mem::replace(&mut self.devant, discord_devant());
                    if self.devant && !avant {
                        self.pings_vus();
                    }
                }
                Ok(Msg::Faire(f, appuyer)) => self.faire(f, appuyer),
                Ok(Msg::Recu(n, op, v)) if n == self.connexions => {
                    if op == FERMETURE {
                        return Suite::Reprendre;
                    }
                    self.recu(op, &v);
                }
                Ok(Msg::Coupe(n)) if n == self.connexions => return Suite::Reprendre,
                Ok(Msg::Connecter(a)) => return Suite::Connecter(a),
                Ok(Msg::Oublier) => return Suite::Oublier,
                Ok(_) => {}
                Err(_) => return Suite::Fin,
            }
        }
    }

    fn recu(&mut self, op: u32, v: &Value) {
        if op == PING {
            if let Some(l) = &self.lien {
                l.ecrire(PONG, v);
            }
            return;
        }
        let d = &v["data"];
        let reponse = v["cmd"] == "SET_VOICE_SETTINGS";
        if let Some((nonce, depuis)) = &self.en_vol {
            if (reponse && v["nonce"] == nonce.as_str()) || depuis.elapsed() > ECHO {
                self.en_vol = None;
            } else if reponse || v["evt"] == "VOICE_SETTINGS_UPDATE" {
                // L'écho d'un réglage déjà dépassé : le croire rouvrirait un micro coupé.
                return;
            }
        }
        match (v["cmd"].as_str(), v["evt"].as_str()) {
            (Some("SET_VOICE_SETTINGS"), Some("ERROR")) => {
                // Refusé : la touche doit remontrer la vérité.
                let m = refus(d);
                self.montrer(|v| v.message = m);
                self.envoyer("GET_VOICE_SETTINGS", None, json!({}));
            }
            (Some("SET_VOICE_SETTINGS"), _) => self.montrer(|v| {
                v.message.clear();
                suivre(v, d);
            }),
            (Some("GET_VOICE_SETTINGS"), None) | (Some("DISPATCH"), Some("VOICE_SETTINGS_UPDATE")) => self.montrer(|v| suivre(v, d)),
            (Some("DISPATCH"), Some("VOICE_CHANNEL_SELECT")) => self.montrer(|v| v.vocal = !d["channel_id"].is_null()),
            (Some("SUBSCRIBE"), Some("ERROR")) if v["nonce"] == self.suivi_pings.as_str() => self.montrer(|v| {
                v.pings = None;
                v.message = SANS_PINGS.into();
            }),
            (Some("DISPATCH"), Some("NOTIFICATION_CREATE")) => {
                if vue().pings.is_none_or(|n| n == 0) {
                    self.devant = discord_devant();
                }
                self.salon = d["channel_id"].as_str().unwrap_or_default().into();
                let dernier = d["title"].as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(60).collect();
                self.montrer(|v| {
                    v.pings = Some(v.pings.unwrap_or(0).saturating_add(1));
                    v.dernier = dernier;
                });
            }
            _ => {}
        }
    }

    fn faire(&mut self, f: Faire, appuyer: bool) {
        let v = vue();
        match (f, appuyer) {
            // Avec le son coupé, Discord coupe aussi le micro : le rallumer rallume les deux.
            (Faire::Micro, true) if v.parle() => self.regler(json!({ "mute": true })),
            (Faire::Micro, true) => self.regler(json!({ "mute": false, "deaf": false })),
            (Faire::Casque, true) => self.regler(json!({ "deaf": !v.sourd })),
            (Faire::Parler, _) => self.regler(json!({ "mute": !appuyer })),
            (Faire::SeTaire, true) => {
                self.rouvrir = !v.muet;
                self.regler(json!({ "mute": true }));
            }
            (Faire::SeTaire, false) if self.rouvrir => {
                self.rouvrir = false;
                self.regler(json!({ "mute": false }));
            }
            (Faire::Quitter, true) => {
                self.envoyer("SELECT_VOICE_CHANNEL", None, json!({ "channel_id": null }));
            }
            (Faire::Ouvrir, true) if v.pings.is_some_and(|n| n > 0) => {
                if !self.salon.is_empty() {
                    self.envoyer("SELECT_TEXT_CHANNEL", None, json!({ "channel_id": self.salon }));
                }
                self.pings_vus();
            }
            _ => {}
        }
    }

    fn pings_vus(&mut self) {
        self.salon.clear();
        self.montrer(|v| {
            v.pings = v.pings.map(|_| 0);
            v.dernier.clear();
        });
    }

    fn regler(&mut self, args: Value) {
        // Sans attendre Discord : deux appuis rapides ne doivent pas demander la même chose.
        self.montrer(|v| suivre(v, &args));
        let nonce = self.envoyer("SET_VOICE_SETTINGS", None, args);
        self.en_vol = Some((nonce, Instant::now()));
    }
}

/// Discord, sa version PTB ou Canary.
fn discord_devant() -> bool {
    crate::fenetre_spotify::devant().starts_with("discord")
}

fn suivre(v: &mut Vue, d: &Value) {
    v.muet = d["mute"].as_bool().unwrap_or(v.muet);
    v.sourd = d["deaf"].as_bool().unwrap_or(v.sourd);
}

fn mot(d: &Value) -> String {
    d["message"].as_str().unwrap_or("sans raison").chars().take(160).collect()
}

fn refus(d: &Value) -> String {
    let m = mot(d);
    if m.contains("invalid_scope") {
        PAS_TESTEUR.into()
    } else if m.contains("access_denied") {
        "Tu as refusé l'accès dans Discord.".into()
    } else {
        format!("Discord refuse : {m}")
    }
}

fn maintenant() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// 43 caractères au hasard, connus seulement de cette demande (PKCE).
fn au_hasard() -> String {
    let mut b = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut b);
    URL_SAFE_NO_PAD.encode(b)
}

fn defi(secret: &str) -> String {
    let mut h = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, secret.as_ptr(), secret.len() as u32, h.as_mut_ptr(), 32) };
    URL_SAFE_NO_PAD.encode(h)
}

fn en_adresse(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

// ---------------------------------------------------------------- le canal de Windows

struct Poignee(HANDLE);
// Lecture et écriture ont chacune leur OVERLAPPED : les deux fils peuvent s'en servir ensemble.
unsafe impl Send for Poignee {}
unsafe impl Sync for Poignee {}

impl Drop for Poignee {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

impl Poignee {
    /// Une lecture ou une écriture, jusqu'au bout ou jusqu'au délai. 0 : la connexion est finie.
    fn operer(&self, delai: u32, lancer: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32) -> usize {
        unsafe {
            let evenement = Poignee(CreateEventW(null(), 1, 0, null()));
            let mut o: OVERLAPPED = std::mem::zeroed();
            o.hEvent = evenement.0;
            if lancer(self.0, &mut o) == 0 && GetLastError() != ERROR_IO_PENDING {
                return 0;
            }
            if WaitForSingleObject(evenement.0, delai) != WAIT_OBJECT_0 {
                CancelIoEx(self.0, &o);
            }
            // `o` et le tampon doivent vivre jusqu'à la fin réelle de l'opération.
            let mut n = 0;
            if GetOverlappedResult(self.0, &o, &mut n, 1) == 0 { 0 } else { n as usize }
        }
    }

    fn lire(&self, tampon: &mut [u8]) -> bool {
        let mut fait = 0;
        while fait < tampon.len() {
            let reste = &mut tampon[fait..];
            match self.operer(INFINITE, |h, o| unsafe { ReadFile(h, reste.as_mut_ptr(), reste.len() as u32, null_mut(), o) }) {
                0 => return false,
                n => fait += n,
            }
        }
        true
    }

    fn trame(&self) -> Option<(u32, Value)> {
        let mut tete = [0u8; 8];
        self.lire(&mut tete).then_some(())?;
        let nombre = |i: usize| u32::from_le_bytes([tete[i], tete[i + 1], tete[i + 2], tete[i + 3]]);
        let taille = nombre(4) as usize;
        if taille > TRAME_MAX {
            return None;
        }
        let mut corps = vec![0u8; taille];
        self.lire(&mut corps).then_some(())?;
        Some((nombre(0), serde_json::from_slice(&corps).ok()?))
    }
}

struct Lien {
    tuyau: Arc<Poignee>,
    fini: Arc<AtomicBool>,
    lecteur: Option<std::thread::JoinHandle<()>>,
}

impl Lien {
    fn ouvrir(chemin: &str, numero: u64, tx: Sender<Msg>) -> Option<Lien> {
        let large: Vec<u16> = chemin.encode_utf16().chain(std::iter::once(0)).collect();
        // Celui qui tient le canal ne peut pas agir au nom de l'utilisateur.
        let options = FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
        let h = unsafe { CreateFileW(large.as_ptr(), GENERIC_READ | GENERIC_WRITE, 0, null(), OPEN_EXISTING, options, null_mut()) };
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let (tuyau, fini) = (Arc::new(Poignee(h)), Arc::new(AtomicBool::new(false)));
        let (t, f) = (tuyau.clone(), fini.clone());
        let lecteur = std::thread::Builder::new().name("discord-lecture".into()).spawn(move || {
            while let Some((op, v)) = t.trame() {
                if f.load(Ordering::SeqCst) || tx.send(Msg::Recu(numero, op, v)).is_err() {
                    return;
                }
            }
            let _ = tx.send(Msg::Coupe(numero));
        });
        Some(Lien { tuyau, fini, lecteur: Some(lecteur.ok()?) })
    }

    /// Une panne d'écriture se voit à la lecture : le canal est coupé des deux côtés.
    fn ecrire(&self, op: u32, v: &Value) {
        let corps = v.to_string();
        let trame = [&op.to_le_bytes()[..], &(corps.len() as u32).to_le_bytes(), corps.as_bytes()].concat();
        self.tuyau.operer(2000, |h, o| unsafe { WriteFile(h, trame.as_ptr(), trame.len() as u32, null_mut(), o) });
    }
}

impl Drop for Lien {
    fn drop(&mut self) {
        self.fini.store(true, Ordering::SeqCst);
        let Some(l) = self.lecteur.take() else { return };
        // Il peut être juste entre deux lectures : on recommence jusqu'à ce qu'il ait compris.
        while !l.is_finished() {
            unsafe { CancelIoEx(self.tuyau.0, null()) };
            std::thread::sleep(Duration::from_millis(2));
        }
        let _ = l.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use windows_sys::Win32::Foundation::{ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW};

    const APPLI: &str = "123456789012345678";

    #[test]
    fn exemple_de_la_norme_pkce() {
        assert_eq!(defi("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(au_hasard().len(), 43);
        assert_eq!(en_adresse(RETOUR), "http%3A%2F%2F127.0.0.1%3A8765%2Fcallback");
        assert!(numero_valable(APPLI) && !numero_valable("12") && !numero_valable("12345678901234567a"));
    }

    /// Un faux Discord, qui parle le vrai protocole.
    struct Faux(File);

    impl Faux {
        fn attendre(nom: &str) -> Faux {
            Faux::ouvrir(nom).accepter()
        }
        fn ouvrir(nom: &str) -> Faux {
            let large: Vec<u16> = nom.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let h = CreateNamedPipeW(large.as_ptr(), PIPE_ACCESS_DUPLEX, 0, 4, 65536, 65536, 0, null());
                assert_ne!(h, INVALID_HANDLE_VALUE);
                Faux(File::from_raw_handle(h))
            }
        }
        fn accepter(self) -> Faux {
            unsafe { assert!(ConnectNamedPipe(self.0.as_raw_handle(), null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED) };
            self
        }
        fn lire(&mut self) -> (u32, Value) {
            let mut t = [0u8; 8];
            self.0.read_exact(&mut t).unwrap();
            let mut c = vec![0; u32::from_le_bytes(t[4..].try_into().unwrap()) as usize];
            self.0.read_exact(&mut c).unwrap();
            (u32::from_le_bytes(t[..4].try_into().unwrap()), serde_json::from_slice(&c).unwrap())
        }
        fn dire(&mut self, op: u32, v: Value) {
            let c = v.to_string();
            // En deux morceaux : le lecteur doit recoller.
            self.0.write_all(&[&op.to_le_bytes()[..], &(c.len() as u32).to_le_bytes()].concat()).unwrap();
            self.0.write_all(c.as_bytes()).unwrap();
        }
        fn evenement(&mut self, evt: &str, data: Value) {
            self.dire(TRAME, json!({ "cmd": "DISPATCH", "evt": evt, "data": data, "nonce": null }));
        }
        /// Lit une demande et vérifie son nom.
        fn demande(&mut self, cmd: &str) -> Value {
            let (op, v) = self.lire();
            assert_eq!((op, v["cmd"].as_str().unwrap()), (TRAME, cmd), "{v}");
            v
        }
        fn repondre(&mut self, cmd: &str, data: Value) -> Value {
            let v = self.demande(cmd);
            self.dire(TRAME, json!({ "cmd": cmd, "evt": null, "data": data, "nonce": v["nonce"] }));
            v["args"].clone()
        }
        fn refuser(&mut self, cmd: &str, message: &str) {
            let v = self.demande(cmd);
            self.dire(TRAME, json!({ "cmd": cmd, "evt": "ERROR", "data": { "code": 5000, "message": message }, "nonce": v["nonce"] }));
        }
        fn accueillir(&mut self) {
            let (op, v) = self.lire();
            assert_eq!((op, v), (OUVERTURE, json!({ "v": 1, "client_id": APPLI })));
            self.evenement("READY", json!({ "v": 1 }));
        }
        fn laisser_entrer(&mut self, jeton: &str, droits: &[&str]) {
            assert_eq!(self.repondre("AUTHENTICATE", json!({ "user": { "username": "luc", "global_name": "Luc" }, "scopes": droits }))["access_token"], jeton);
            self.repondre("GET_VOICE_SETTINGS", json!({ "mute": false, "deaf": false, "input": { "volume": 100 } }));
            self.repondre("GET_SELECTED_VOICE_CHANNEL", Value::Null);
            assert_eq!(self.demande("SUBSCRIBE")["evt"], "VOICE_SETTINGS_UPDATE");
            assert_eq!(self.demande("SUBSCRIBE")["evt"], "VOICE_CHANNEL_SELECT");
            if droits.contains(&PINGS) {
                assert_eq!(self.demande("SUBSCRIBE")["evt"], "NOTIFICATION_CREATE");
            }
        }
        fn reglage(&mut self) -> Value {
            let v = self.demande("SET_VOICE_SETTINGS");
            self.evenement("VOICE_SETTINGS_UPDATE", v["args"].clone());
            // Discord met un instant : les échos se croisent avec les appuis suivants.
            std::thread::sleep(Duration::from_millis(4));
            self.dire(TRAME, json!({ "cmd": "SET_VOICE_SETTINGS", "evt": null, "data": v["args"], "nonce": v["nonce"] }));
            v["args"].clone()
        }
    }

    #[derive(Clone)]
    struct Essai {
        canal: String,
        compte: Arc<Mutex<Option<Compte>>>,
        corps: Arc<Mutex<Vec<String>>>,
    }
    impl Portes for Essai {
        fn compte(&self) -> Option<Compte> {
            self.compte.lock().unwrap().clone()
        }
        fn garder(&self, c: Option<&Compte>) {
            *self.compte.lock().unwrap() = c.cloned();
        }
        fn jeton(&self, corps: &str) -> Result<(u32, Vec<u8>), String> {
            let mut l = self.corps.lock().unwrap();
            l.push(corps.into());
            Ok((200, json!({ "access_token": format!("acces{}", l.len()), "refresh_token": "suite", "expires_in": 604800 }).to_string().into_bytes()))
        }
        fn canal(&self) -> String {
            self.canal.clone()
        }
    }

    fn quand(f: impl Fn(&Vue) -> bool) -> Vue {
        let debut = Instant::now();
        loop {
            let v = vue();
            if f(&v) {
                return v;
            }
            assert!(debut.elapsed() < Duration::from_secs(12), "{v:?}");
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    /// Un seul essai : la vue est commune à toute l'appli.
    #[test]
    fn du_premier_clic_a_la_reconnexion() {
        let p = Essai { canal: format!(r"\\.\pipe\cinnasync-essai-{}-", std::process::id()), compte: Arc::default(), corps: Arc::default() };
        let nom = format!("{}0", p.canal);
        let (tx, rx) = channel();
        let fil = {
            let (p, tx) = (p.clone(), tx.clone());
            std::thread::spawn(move || Fil::nouveau(p, tx, rx).tourner())
        };
        let ordre = |m| tx.send(m).unwrap();

        // Discord fermé : rien ne s'acharne, on le dit.
        ordre(Msg::Connecter(APPLI.into()));
        quand(|v| v.etape == Etape::Absent && v.message.contains("Ouvre d'abord Discord"));

        // Un compte qui n'est pas testeur.
        let n = nom.clone();
        let faux = std::thread::spawn(move || {
            // D'abord avec les pings, puis sans.
            for combien in [4, 3] {
                let mut d = Faux::attendre(&n);
                d.accueillir();
                let v = d.demande("AUTHORIZE");
                assert_eq!(v["args"]["scopes"].as_array().unwrap().len(), combien);
                d.dire(TRAME, json!({ "cmd": "AUTHORIZE", "evt": "ERROR", "data": { "code": 5000, "message": "OAuth2 Error: invalid_scope: The requested scope is invalid" }, "nonce": v["nonce"] }));
            }
        });
        std::thread::sleep(Duration::from_millis(150));
        ordre(Msg::Connecter(APPLI.into()));
        quand(|v| v.etape == Etape::Absent && v.message.contains("App Testers"));
        faux.join().unwrap();
        // Le numéro reste, sans aucun accès.
        assert!(p.compte.lock().unwrap().as_ref().is_some_and(|c| c.appli == APPLI && c.acces.is_empty()));

        // La vraie connexion.
        let n = nom.clone();
        let faux = std::thread::spawn(move || {
            let mut d = Faux::attendre(&n);
            d.accueillir();
            let a = d.repondre("AUTHORIZE", json!({ "code": "le/code" }));
            assert_eq!((&a["scopes"], &a["code_challenge_method"]), (&json!(DROITS), &json!("S256")));
            d.laisser_entrer("acces1", &DROITS);
            d
        });
        std::thread::sleep(Duration::from_millis(150));
        ordre(Msg::Connecter(APPLI.into()));
        // Appuyée trop tôt : elle ne doit pas agir après la connexion.
        ordre(Msg::Faire(Faire::Quitter, true));
        let mut d = faux.join().unwrap();
        let v = quand(|v| v.etape == Etape::Connecte);
        assert!(v.nom == "Luc" && v.parle() && !v.vocal && v.pings == Some(0));
        let c = p.corps.lock().unwrap()[0].clone();
        assert!(c.starts_with(&format!("client_id={APPLI}&grant_type=authorization_code&code=le%2Fcode&redirect_uri=http%3A")) && !c.contains("secret"), "{c}");
        assert_eq!(p.compte.lock().unwrap().as_ref().unwrap().acces, "acces1");

        // Deux appuis rapides : coupé puis rallumé, sans attendre Discord.
        ordre(Msg::Faire(Faire::Micro, true));
        ordre(Msg::Faire(Faire::Micro, false));
        ordre(Msg::Faire(Faire::Micro, true));
        assert_eq!(d.reglage(), json!({ "mute": true }));
        assert_eq!(d.reglage(), json!({ "mute": false, "deaf": false }));
        // Tenir pour parler, puis se taire.
        ordre(Msg::Faire(Faire::Parler, true));
        ordre(Msg::Faire(Faire::Parler, false));
        assert_eq!((d.reglage(), d.reglage()), (json!({ "mute": false }), json!({ "mute": true })));
        // Déjà coupé : relâcher « se taire » ne rouvre pas le micro.
        quand(|v| v.muet);
        ordre(Msg::Faire(Faire::SeTaire, true));
        ordre(Msg::Faire(Faire::SeTaire, false));
        ordre(Msg::Faire(Faire::Casque, true));
        assert_eq!((d.reglage(), d.reglage()), (json!({ "mute": true }), json!({ "deaf": true })));
        // Changé dans Discord lui-même, et un signe de vie.
        d.evenement("VOICE_SETTINGS_UPDATE", json!({ "mute": false, "deaf": false }));
        d.evenement("VOICE_CHANNEL_SELECT", json!({ "channel_id": "42" }));
        quand(|v| v.parle() && v.vocal);
        d.dire(PING, json!({ "a": 1 }));
        assert_eq!(d.lire(), (PONG, json!({ "a": 1 })));
        ordre(Msg::Faire(Faire::Quitter, true));
        assert_eq!(d.demande("SELECT_VOICE_CHANNEL")["args"], json!({ "channel_id": null }));
        // Deux pings, puis un appui : Discord s'ouvre sur le dernier et le compteur retombe.
        d.evenement("NOTIFICATION_CREATE", json!({ "channel_id": "7", "title": "Cinna", "body": "secret" }));
        d.evenement("NOTIFICATION_CREATE", json!({ "channel_id": "8", "title": "Yuki (#général)", "body": "secret" }));
        let v = quand(|v| v.pings == Some(2));
        assert!(v.dernier == "Yuki (#général)" && !format!("{v:?}").contains("secret"));
        ordre(Msg::Faire(Faire::Ouvrir, true));
        assert_eq!(d.demande("SELECT_TEXT_CHANNEL")["args"], json!({ "channel_id": "8" }));
        quand(|v| v.pings == Some(0) && v.dernier.is_empty());
        // Un refus : la touche redemande la vérité.
        ordre(Msg::Faire(Faire::Micro, true));
        d.refuser("SET_VOICE_SETTINGS", "Voice settings locked");
        d.repondre("GET_VOICE_SETTINGS", json!({ "mute": false, "deaf": false }));
        assert!(quand(|v| v.parle() && !v.message.is_empty()).message.contains("locked"));

        // Discord redémarre, et l'accès a été retiré : il est renouvelé tout seul.
        let n = nom.clone();
        let faux = std::thread::spawn(move || {
            drop(d);
            let mut d = Faux::attendre(&n);
            d.accueillir();
            d.refuser("AUTHENTICATE", "Invalid token");
            drop(d);
            let mut d = Faux::attendre(&n);
            d.accueillir();
            d.laisser_entrer("acces2", &DROITS[..3]);
            d
        });
        let d = faux.join().unwrap();
        quand(|v| v.etape == Etape::Connecte && v.pings.is_none());
        assert!(p.corps.lock().unwrap()[1].ends_with("grant_type=refresh_token&refresh_token=suite"));

        // Il demande les pings, Discord les refuse : l'ancien accès reste.
        // Le canal suivant est prêt avant le clic, et l'ancien ne se ferme qu'après :
        // sinon l'appli peut se reconnecter toute seule avant de voir le clic.
        let n = nom.clone();
        let suivant = Faux::ouvrir(&nom);
        let faux = std::thread::spawn(move || {
            let ancien = d;
            let mut d = suivant.accepter();
            drop(ancien);
            d.accueillir();
            d.refuser("AUTHORIZE", "OAuth2 Error: invalid_scope: The requested scope is invalid");
            drop(d);
            let mut d = Faux::attendre(&n);
            d.accueillir();
            d.laisser_entrer("acces2", &DROITS[..3]);
            d
        });
        ordre(Msg::Connecter(APPLI.into()));
        let _d = faux.join().unwrap();
        assert_eq!(quand(|v| v.etape == Etape::Connecte && !v.message.is_empty()).message, SANS_PINGS);

        ordre(Msg::Oublier);
        quand(|v| *v == Vue::default());
        assert!(p.compte.lock().unwrap().is_none());
        drop(tx);
        drop(fil);
    }
}
