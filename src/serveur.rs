//! La page et ses entrées, servies directement à la fenêtre par
//! WebView2 (`http://cinnasync.localhost/`). Tout reste dans le processus : aucun port
//! n'est ouvert et rien ne passe par le réseau.
//!
//! - `POST /api/commande` : tout ce qui touche au matériel et aux ambiances ;
//! - `POST /api/maj` : les mises à jour de l'appli elle-même (voir `maj`) ;
//! - `POST /api/lancement` : se lancer avec Windows (voir `lancement`) ;
//! - `POST /api/discord` : la connexion à Discord (voir `discord`) ;
//! - `POST /api/streamdeck` : le plugin Stream Deck (voir `canal`).

use crate::{app, canal, config, discord, lancement, maj, ram, virtuel};
use cinnasync_core::commandes::{Coeur, Commande, Etat, Reglages, Resume};
use serde_json::json;
use std::borrow::Cow;
use std::sync::mpsc::channel;
use std::sync::Mutex;
use wry::http::{Method, Request, Response};

const INDEX_HTML: &str = include_str!("../web/index.html");
/// Nom et contenu de chaque photo (voir build.rs).
static PHOTOS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/photos.rs"));
/// De quoi envoyer onze boutons avec de longues macros.
const MAX_BODY: usize = 256 * 1024;
const CSP: &str = "default-src 'none'; connect-src 'self'; style-src 'unsafe-inline'; script-src 'self' 'unsafe-inline'; img-src 'self' data:";

type Reply = Response<Cow<'static, [u8]>>;

static COEUR: Mutex<Option<Coeur>> = Mutex::new(None);
static RYTHME: Mutex<Option<std::thread::Thread>> = Mutex::new(None);

/// Montre le vrai matériel, sauf si on demande la démo. L'exe suffit : la DLL de Corsair, qu'on n'a
/// pas le droit de distribuer, ne sert qu'à passer par iCUE.
/// Rend vrai pour la démo.
pub fn demarrer(reglages: Reglages, demo: bool) -> bool {
    let dossier = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf()));
    let direct = dossier.filter(|_| !demo);
    log::info!("Mode {}", if direct.is_some() { "direct" } else { "démo" });
    let demo = direct.is_none();
    *COEUR.lock().unwrap() = Some(match direct {
        Some(d) => {
            // Les boutons de la souris passent par la même porte que la page.
            let (tx, rx) = channel();
            fil("commandes", move || {
                for c in rx {
                    if let Err(e) = commander(c) {
                        log::warn!("Bouton de la souris : {e}");
                    }
                }
            });
            cinnasync_core::musique::journal(config::path("musique.log"));
            Coeur::direct(reglages, d, tx, config::path("souris.log"))
        }
        None => Coeur::demo(reglages),
    });
    // Garde la souris en couleurs quand la fenêtre est fermée.
    fil("rythme", || {
        *RYTHME.lock().unwrap() = Some(std::thread::current());
        loop {
            let Some((attente, panneau)) = COEUR.lock().unwrap().as_mut().map(|c| (c.battre(), c.panneau())) else { return };
            virtuel::suivre(panneau);
            std::thread::park_timeout(attente);
        }
    });
    demo
}

/// Les touches se redessinent tout de suite, sans attendre le prochain battement.
pub fn reveiller() {
    if let Some(t) = &*RYTHME.lock().unwrap() {
        t.unpark();
    }
}

pub fn fil(nom: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(nom.into()).spawn(f) {
        log::error!("Fil « {nom} » impossible à lancer : {e}");
    }
}

/// Le PC s'endort ou se réveille. Ne revient qu'une fois la souris rendue.
pub fn veille_du_pc(dort: bool) {
    log::info!("{}", if dort { "Le PC s'endort" } else { "Le PC se réveille" });
    if let Some(c) = COEUR.lock().unwrap().as_mut() {
        c.veille_du_pc(dort);
    }
}

/// Rend la main à tous les appareils.
pub fn arreter() {
    cinnasync_core::bascules::tout_arreter();
    COEUR.lock().unwrap().take();
    cinnasync_core::touches::tout_relacher(true);
    virtuel::suivre(None);
}

/// Passe une commande au coeur, d'où qu'elle vienne, puis garde les réglages et met
/// l'icône à jour s'ils ont changé.
pub fn commander(commande: Commande) -> Result<Etat, String> {
    let mut verrou = COEUR.lock().unwrap();
    let coeur = verrou.as_mut().ok_or("CinnaSync se ferme.")?;
    let avant = coeur.reglages().clone();
    let etat = coeur.executer(commande)?;
    virtuel::suivre(coeur.panneau());
    if etat.reglages != avant {
        config::enregistrer(&etat.reglages);
        app::etat_change();
        crate::sites::revoir();
    }
    Ok(etat)
}

/// Les sites des touches, chacun une fois.
pub fn sites() -> std::collections::BTreeSet<String> {
    COEUR.lock().unwrap().as_ref().map_or_else(Default::default, |c| c.reglages().stream_deck.sites().chain(c.reglages().deck_ecran.sites()).collect())
}

/// Le thème choisi.
pub fn clair() -> bool {
    COEUR.lock().unwrap().as_ref().is_some_and(|c| c.reglages().clair)
}

/// L'essentiel de l'état, pour le Stream Deck. `None` si CinnaSync se ferme.
pub fn resumer() -> Option<Resume> {
    COEUR.lock().unwrap().as_ref().map(Coeur::resumer)
}

fn reply(status: u16, content_type: &str, body: Vec<u8>) -> Reply {
    Response::builder()
        .status(status)
        .header("Content-Type", content_type)
        .header("Cache-Control", "no-store")
        .header("Content-Security-Policy", CSP)
        .body(Cow::Owned(body))
        .expect("valid response")
}

fn fail(status: u16, message: &str) -> Reply {
    reply(status, "application/json", json!({ "erreur": message }).to_string().into_bytes())
}

fn agir<A: serde::de::DeserializeOwned, V: serde::Serialize>(corps: &[u8], f: fn(A) -> Result<V, String>) -> Result<Vec<u8>, String> {
    let v = f(serde_json::from_slice(corps).map_err(|e| e.to_string())?)?;
    serde_json::to_vec(&v).map_err(|e| e.to_string())
}

pub fn handle(request: Request<Vec<u8>>) -> Reply {
    match (request.method(), request.uri().path()) {
        (&Method::GET, "/") => reply(200, "text/html; charset=utf-8", INDEX_HTML.as_bytes().to_vec()),
        (&Method::GET, "/pc3d.js") => reply(200, "text/javascript; charset=utf-8", include_bytes!("../web/pc3d.js").to_vec()),
        (&Method::GET, "/three.js") => reply(200, "text/javascript; charset=utf-8", include_bytes!("../web/three.js").to_vec()),
        (&Method::GET, chemin) => match PHOTOS.iter().find(|(nom, _)| chemin.strip_prefix("/photos/") == Some(nom)) {
            Some((_, octets)) => reply(200, "image/webp", octets.to_vec()),
            None => fail(404, "Page introuvable."),
        },
        (&Method::POST, chemin @ ("/api/commande" | "/api/maj" | "/api/ram" | "/api/lancement" | "/api/discord" | "/api/streamdeck")) => {
            // Défense en plus : seule la page de l'appli met cet en-tête.
            if !request.headers().contains_key("X-CinnaSync") {
                return fail(403, "Demande refusée.");
            }
            if request.body().len() > MAX_BODY {
                return fail(413, "Demande trop longue.");
            }
            let autre = match chemin {
                "/api/maj" => Some(agir(request.body(), maj::agir)),
                "/api/ram" => Some(agir(request.body(), ram::agir)),
                "/api/lancement" => Some(agir(request.body(), lancement::agir)),
                "/api/discord" => Some(agir(request.body(), discord::agir)),
                "/api/streamdeck" => Some(agir(request.body(), canal::agir)),
                _ => None,
            };
            if let Some(r) = autre {
                return match r {
                    Ok(v) => reply(200, "application/json", v),
                    Err(e) => fail(400, &e),
                };
            }
            let commande: Commande = match serde_json::from_slice(request.body()) {
                Ok(c) => c,
                Err(e) => return fail(400, &format!("Commande inconnue : {e}")),
            };
            match commander(commande).and_then(|e| serde_json::to_vec(&e).map_err(|e| e.to_string())) {
                Ok(v) => reply(200, "application/json", v),
                Err(e) => fail(400, &e),
            }
        }
        _ => fail(404, "Page introuvable."),
    }
}

/// Le coeur est unique : les tests qui le démarrent passent un par un.
#[cfg(test)]
pub static SEUL: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    fn post(body: &str, avec_entete: bool) -> u16 {
        let mut b = Request::builder().method("POST").uri("http://cinnasync.localhost/api/commande");
        if avec_entete {
            b = b.header("X-CinnaSync", "1");
        }
        handle(b.body(body.as_bytes().to_vec()).unwrap()).status().as_u16()
    }

    #[test]
    fn sert_la_page_et_refuse_le_reste() {
        let _seul = SEUL.lock().unwrap();
        let get = |u: &str| handle(Request::get(u).body(Vec::new()).unwrap());
        assert_eq!(get("http://cinnasync.localhost/").status(), 200);
        assert_eq!(get("http://cinnasync.localhost/pc3d.js").headers()["Content-Type"], "text/javascript; charset=utf-8");
        assert_eq!(get("http://cinnasync.localhost/autre").status(), 404);
        assert_eq!(get("http://cinnasync.localhost/photos/../index.html").status(), 404);
        let etat = r#"{"commande":"etat"}"#;
        assert_eq!(post(etat, false), 403);
        assert_eq!(post("{pas du json", true), 400);
        assert_eq!(post(&" ".repeat(MAX_BODY + 1), true), 413);
        assert_eq!(post(etat, true), 400); // pas encore démarré
        demarrer(Reglages::default(), true);
        assert_eq!(post(etat, true), 200);
        arreter();
    }
}
