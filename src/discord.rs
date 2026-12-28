//! Ce que la connexion à Discord demande à l'appli : garder l'accès, chiffré par Windows, et
//! l'échanger ou le renouveler chez Discord. Le reste est dans `core/src/discord.rs`.

use crate::reseau::{self, Panne};
use crate::{app, config, maj, serveur};
use cinnasync_core::discord::{self, Compte, Portes, Vue};
use serde::{Deserialize, Serialize};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

/// Le numéro public de l'application Discord de Luc. Vide : à coller dans la page.
const APPLI: &str = "";
const PORTAIL: &str = "https://discord.com/developers/applications";
static DEMO: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Action {
    Etat,
    Connecter { appli: String },
    Oublier,
    Portail,
}

#[derive(Serialize)]
pub struct Reponse {
    #[serde(flatten)]
    vue: Vue,
    appli: String,
    /// À déclarer dans l'application Discord.
    retour: &'static str,
}

struct Appli;

impl Portes for Appli {
    fn compte(&self) -> Option<Compte> {
        serde_json::from_slice(&maj::proteger(&fs::read(config::path("discord.bin")).ok()?, false)?).ok()
    }
    fn garder(&self, c: Option<&Compte>) {
        let fichier = config::path("discord.bin");
        let r = match c.map(|c| serde_json::to_vec(c).ok().and_then(|v| maj::proteger(&v, true))) {
            None => fs::remove_file(fichier).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }),
            Some(Some(v)) => fs::write(fichier, v),
            Some(None) => Err(std::io::Error::other("Windows n'a pas pu le protéger")),
        };
        if let Err(e) = r {
            log::warn!("Accès à Discord non enregistré : {e}");
        }
    }
    fn jeton(&self, corps: &str) -> Result<(u32, Vec<u8>), String> {
        // Le corps contient l'accès : il n'est jamais écrit dans le journal.
        match reseau::envoyer("discord.com", "/api/oauth2/token", "Content-Type: application/x-www-form-urlencoded\r\nAccept: application/json\r\n", corps.as_bytes(), 64 * 1024) {
            Ok(r) => Ok((r.statut, r.corps)),
            Err(Panne::Injoignable(e)) => Err(format!("Discord est injoignable (erreur Windows {e}).")),
            Err(Panne::TropLong) => Err("Réponse de Discord anormalement longue.".into()),
        }
    }
    fn change(&self) {
        let v = discord::vue();
        log::info!("Discord : {:?}{}{}", v.etape, if v.message.is_empty() { "" } else { ", " }, v.message);
        serveur::reveiller();
        app::etat_change();
    }
}

pub fn demarrer(demo: bool) {
    DEMO.store(demo, Ordering::SeqCst);
    if !demo {
        discord::demarrer(Appli);
    }
}

pub fn agir(action: Action) -> Result<Reponse, String> {
    let demo = DEMO.load(Ordering::SeqCst);
    match action {
        Action::Etat => {}
        Action::Portail => maj::ouvrir_page(PORTAIL),
        _ if demo => return Err("C'est la démo : rien n'est envoyé à Discord.".into()),
        Action::Connecter { appli } => discord::connecter(appli.trim())?,
        Action::Oublier => discord::oublier(),
    }
    let appli = Appli.compte().map(|c| c.appli).filter(|_| !demo).unwrap_or_else(|| APPLI.into());
    Ok(Reponse { vue: if demo { discord::exemple() } else { discord::vue() }, appli, retour: discord::RETOUR })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// À lancer à la main : demande vraiment à Discord, avec un numéro qui n'existe pas.
    #[test]
    #[ignore]
    fn discord_repond_a_nos_demandes() {
        let (statut, corps) = Appli.jeton("client_id=100000000000000000&grant_type=refresh_token&refresh_token=essai").unwrap();
        println!("{statut} {}", String::from_utf8_lossy(&corps));
        assert!(matches!(statut, 400 | 401) && serde_json::from_slice::<serde_json::Value>(&corps).unwrap()["error"].is_string());
    }
}
