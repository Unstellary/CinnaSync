//! CinnaSync : tout le matériel Corsair dans une seule appli.
//!
//! `CinnaSync.exe [--background] [--demo] [--redemarrer] [--stop]`
//! - `--background` : démarre sans ouvrir la fenêtre
//! - `--demo` : faux appareils, même si iCUE est là
//! - `--redemarrer` : ferme l'instance en cours et prend sa place, après une mise à jour
//! - `--stop` : demande à CinnaSync de se fermer, et attend que ce soit fait
//!
//! Pour l'instant, l'appli lit les couleurs d'iCUE mais n'écrit sur aucun appareil.
//!
//! Dérivé d'OpenLinkHubWindows (CodeCat04, GPL-3.0), voir AUTEURS.md.

// La version finale n'a pas de console ; la version de développement la garde.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod icon;
mod logging;
mod maj;
mod serveur;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |f: &str| args.iter().any(|a| a.eq_ignore_ascii_case(f));

    if flag("--stop") {
        app::stop_running_instance();
        return;
    }

    if flag("--redemarrer") {
        app::stop_running_instance();
    }

    // Une seule instance : un deuxième lancement ramène la fenêtre au premier plan.
    let Some(instance) = app::Instance::acquire() else {
        if !flag("--background") {
            app::show_running_instance();
        }
        return;
    };

    logging::init(cfg!(debug_assertions));
    log::info!("CinnaSync {} démarre", env!("CARGO_PKG_VERSION"));
    serveur::demarrer(config::charger(), flag("--demo"));
    maj::demarrer();
    let _ = ctrlc::set_handler(app::request_shutdown);
    app::run(instance, !flag("--background"));
}
