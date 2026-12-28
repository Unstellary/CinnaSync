//! Va chercher l'icône des touches « Site web », sur le site lui-même, une seule fois. Elle est
//! gardée dans `%APPDATA%\CinnaSync\sites`. Un site qui refuse est laissé tranquille jusqu'au
//! prochain démarrage.

use crate::reseau::{self, Exces};
use crate::{app, config, serveur};
use cinnasync_core::sites;
use std::fs;
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;

static A_VOIR: Mutex<Option<Sender<()>>> = Mutex::new(None);
const PAGE_MAX: usize = 1024 * 1024;
const ICONE_MAX: usize = 512 * 1024;

pub fn demarrer() {
    let (tx, rx) = channel();
    let _ = tx.send(());
    *A_VOIR.lock().unwrap() = Some(tx);
    serveur::fil("sites", move || {
        for () in rx {
            for hote in serveur::sites().into_iter().filter(|h| !sites::connu(h)) {
                let fichier = config::path("sites").join(format!("{hote}.png"));
                let icone = fs::read(&fichier).ok().or_else(|| {
                    let i = chercher(&hote);
                    log::info!("Icône de {hote} : {}", if i.is_some() { "trouvée" } else { "le site ne la donne pas" });
                    if let Some(i) = &i {
                        let _ = fs::create_dir_all(config::path("sites"));
                        let _ = fs::write(&fichier, i);
                    }
                    i
                });
                sites::retenir(&hote, icone.as_deref());
                app::etat_change();
            }
        }
    });
}

/// Une touche a peut-être changé.
pub fn revoir() {
    if let Some(tx) = &*A_VOIR.lock().unwrap() {
        let _ = tx.send(());
    }
}

fn chercher(hote: &str) -> Option<Vec<u8>> {
    let page = lire(hote, "/", "text/html", PAGE_MAX, Exces::Couper);
    let mut essais: Vec<(String, String)> = Vec::new();
    if let Some((h, c, corps)) = &page {
        essais.extend(sites::annoncees(&String::from_utf8_lossy(corps)).iter().filter_map(|(a, _)| sites::suivre(h, c, a)).take(4));
        essais.push((h.clone(), "/favicon.ico".into()));
    }
    essais.push((hote.into(), "/favicon.ico".into()));
    essais.dedup();
    essais.iter().find_map(|(h, c)| sites::preparer(&lire(h, c, "image/png,image/x-icon,image/jpeg", ICONE_MAX, Exces::Refuser)?.2))
}

/// Suit quelques redirections, en HTTPS seulement. Rend l'endroit final et ce qu'il contient.
fn lire(hote: &str, chemin: &str, accepte: &str, max: usize, exces: Exces) -> Option<(String, String, Vec<u8>)> {
    let (mut h, mut c) = (hote.to_string(), chemin.to_string());
    for _ in 0..5 {
        let r = reseau::demander(&h, &c, &format!("Accept: {accepte}\r\n"), max, exces).ok()?;
        match r.statut {
            200 => return Some((h, c, r.corps)),
            300..=399 => (h, c) = sites::suivre(&h, &c, &r.redirection?)?,
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    /// Sur le vrai réseau : `cargo test vrais_sites -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn vrais_sites() {
        let dossier = std::path::Path::new("target/sites");
        std::fs::create_dir_all(dossier).unwrap();
        for h in ["www.youtube.com", "github.com", "www.twitch.tv", "discord.com", "www.netflix.com", "modrinth.com", "www.google.com", "www.curseforge.com", "store.steampowered.com", "www.reddit.com", "x.com", "claude.ai"] {
            let i = super::chercher(h);
            println!("{h} : {:?}", i.as_ref().map(Vec::len));
            if let Some(i) = i {
                std::fs::write(dossier.join(format!("{h}.png")), i).unwrap();
            }
        }
    }
}
