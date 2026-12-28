//! Réglages gardés dans `%APPDATA%\CinnaSync`.

use cinnasync_core::commandes::Reglages;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

/// `%APPDATA%\CinnaSync`, créé au premier besoin.
pub fn path(name: &str) -> PathBuf {
    static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
    DATA_DIR
        .get_or_init(|| {
            let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            let dir = base.join("CinnaSync");
            let _ = fs::create_dir_all(&dir);
            dir
        })
        .join(name)
}

pub fn charger() -> Reglages {
    let Ok(texte) = fs::read_to_string(path("reglages.json")) else { return Reglages::default() };
    let mut r: Reglages = serde_json::from_str(&texte).unwrap_or_else(|e| {
        log::warn!("Réglages illisibles, retour aux réglages de départ : {e}");
        Reglages::default()
    });
    // Depuis le blocage du 28/12/2026 : à chaque lancement, la souris n'est reprise qu'après un
    // clic sur « Connecter ma souris ».
    r.souris.pilotee = false;
    r
}

/// Écrit d'abord à côté puis renomme : une coupure ne laisse jamais un fichier à moitié écrit.
pub fn enregistrer(r: &Reglages) {
    let fichier = path("reglages.json");
    let provisoire = fichier.with_extension("json.tmp");
    let resultat = serde_json::to_vec_pretty(r).map_err(std::io::Error::from).and_then(|v| fs::write(&provisoire, v)).and_then(|_| fs::rename(&provisoire, &fichier));
    if let Err(e) = resultat {
        log::warn!("Réglages non enregistrés : {e}");
    }
}
