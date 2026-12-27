//! La page et ses entrées, servies directement à la fenêtre par
//! WebView2 (`http://cinnasync.localhost/`). Tout reste dans le processus : aucun port
//! n'est ouvert et rien ne passe par le réseau.
//!
//! - `POST /api/commande` : tout ce qui touche au matériel et aux ambiances ;
//! - `POST /api/maj` : les mises à jour de l'appli elle-même (voir `maj`).

use crate::{app, config, maj};
use cinnasync_core::commandes::{Coeur, Commande, Etat, Reglages};
use cinnasync_core::icue::NOM_DLL;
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
const CSP: &str = "default-src 'none'; connect-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src 'self'";

type Reply = Response<Cow<'static, [u8]>>;

static COEUR: Mutex<Option<Coeur>> = Mutex::new(None);

/// Avec la DLL de Corsair à côté de l'exe, montre le vrai matériel ; sinon, la démo.
pub fn demarrer(reglages: Reglages, demo: bool) {
    let dossier = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf()));
    let direct = dossier.filter(|d| !demo && d.join(NOM_DLL).is_file());
    log::info!("Mode {}", if direct.is_some() { "direct" } else { "démo" });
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
            Coeur::direct(reglages, d, tx, config::path("souris.log"))
        }
        None => Coeur::demo(reglages),
    });
    // Garde la souris en couleurs quand la fenêtre est fermée.
    fil("rythme", || loop {
        let Some(attente) = COEUR.lock().unwrap().as_mut().map(Coeur::battre) else { return };
        std::thread::sleep(attente);
    });
}

fn fil(nom: &str, f: impl FnOnce() + Send + 'static) {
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
    COEUR.lock().unwrap().take();
}

/// Passe une commande au coeur, d'où qu'elle vienne, puis garde les réglages et met
/// l'icône à jour s'ils ont changé.
pub fn commander(commande: Commande) -> Result<Etat, String> {
    let mut verrou = COEUR.lock().unwrap();
    let coeur = verrou.as_mut().ok_or("CinnaSync se ferme.")?;
    let avant = coeur.reglages().clone();
    let etat = coeur.executer(commande)?;
    if etat.reglages != avant {
        config::enregistrer(&etat.reglages);
        app::etat_change();
    }
    Ok(etat)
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

pub fn handle(request: Request<Vec<u8>>) -> Reply {
    match (request.method(), request.uri().path()) {
        (&Method::GET, "/") => reply(200, "text/html; charset=utf-8", INDEX_HTML.as_bytes().to_vec()),
        (&Method::GET, chemin) => match PHOTOS.iter().find(|(nom, _)| chemin.strip_prefix("/photos/") == Some(nom)) {
            Some((_, octets)) => reply(200, "image/webp", octets.to_vec()),
            None => fail(404, "Page introuvable."),
        },
        (&Method::POST, chemin @ ("/api/commande" | "/api/maj")) => {
            // Défense en plus : seule la page de l'appli met cet en-tête.
            if !request.headers().contains_key("X-CinnaSync") {
                return fail(403, "Demande refusée.");
            }
            if request.body().len() > MAX_BODY {
                return fail(413, "Demande trop longue.");
            }
            if chemin == "/api/maj" {
                return match serde_json::from_slice(request.body()).map_err(|e| e.to_string()).and_then(maj::agir) {
                    Ok(v) => reply(200, "application/json", json!(v).to_string().into_bytes()),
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
        let get = |u: &str| handle(Request::get(u).body(Vec::new()).unwrap());
        assert_eq!(get("http://cinnasync.localhost/").status(), 200);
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
