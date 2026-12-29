//! CinnaSync : tout le matériel Corsair dans une seule appli.
//!
//! `CinnaSync.exe [--background] [--demo] [--redemarrer] [--stop]`
//! - `--background` : démarre sans ouvrir la fenêtre (Windows la lance ainsi, voir `lancement`)
//! - `--demo` : faux appareils, même si iCUE est là
//! - `--redemarrer` : ferme l'instance en cours et prend sa place, après une mise à jour
//! - `--ram`, `--ram-auto`, `--ram-poser`, `--ram-retirer` : lancés par l'appli elle-même avec les
//!   droits administrateur, pour allumer la RAM et pour installer ou retirer sa tâche planifiée
//! - `--sans-echec` : n'envoie rien à aucun appareil, jusqu'à ce qu'on l'éteigne dans les Réglages
//! - `--gardien` : lancé par l'appli elle-même, pour rendre la main si elle est tuée
//! - `--stop` : demande à CinnaSync de se fermer, et attend que ce soit fait
//!
//! L'appli règle les appareils d'iCUE à travers iCUE, sauf les ventilos et la pompe. Elle
//! n'écrit elle-même que sur la souris, et seulement une fois que l'utilisateur a cliqué sur
//! « Connecter ma souris ».
//!
//! Dérivé d'OpenLinkHubWindows (CodeCat04, GPL-3.0), voir AUTEURS.md.

// La version finale n'a pas de console ; la version de développement la garde.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod canal;
mod config;
mod discord;
mod gardien;
mod icon;
mod lancement;
mod logging;
mod maj;
mod ram;
mod reseau;
mod serveur;
mod sites;
mod tache;
mod urgence;
mod virtuel;
mod veille;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |f: &str| args.iter().any(|a| a.eq_ignore_ascii_case(f));

    // Lancés avec les droits administrateur : le premier mot décide seul, le reste n'y peut rien.
    let deuxieme = args.get(1).map(String::as_str);
    match args.first().map(String::as_str) {
        Some("--ram") => return ram::travailler(deuxieme, true),
        Some(tache::OPTION) => return ram::travailler(deuxieme, false),
        Some(gardien::OPTION) => return gardien::veiller(deuxieme),
        Some(ram::POSER) => std::process::exit(ram::poser()),
        Some(ram::RETIRER) => std::process::exit(ram::retirer()),
        _ => {}
    }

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

    logging::init(cfg!(debug_assertions), "cinnasync");
    log::info!("CinnaSync {} démarre{}", env!("CARGO_PKG_VERSION"), if flag("--background") { " sans fenêtre" } else { "" });
    // Un plantage ne doit pas laisser la souris en mode logiciel, sans personne aux commandes.
    let habituel = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        cinnasync_core::touches::tout_relacher(false);
        cinnasync_core::pilote::rendre_en_urgence();
        cinnasync_core::natif::rendre_en_urgence();
        cinnasync_core::deck::rendre_en_urgence();
        log::error!("Plantage : {p}");
        habituel(p);
    }));
    let mut reglages = config::charger();
    if flag("--sans-echec") {
        reglages.sans_echec = true;
        config::enregistrer(&reglages);
    }
    if reglages.sans_echec {
        log::info!("Mode sans échec : rien n'est envoyé aux appareils");
    }
    if !flag("--demo") {
        // Le dernier CinnaSync a été tué et son gardien aussi : on répare d'abord.
        if !reglages.sans_echec && !cinnasync_core::natif::icue_ouvert() {
            for ligne in cinnasync_core::securite::rendre_ce_qui_reste(&gardien::note()) {
                log::warn!("Resté en main la dernière fois, {ligne}");
            }
        }
        cinnasync_core::securite::noter_dans(gardien::note());
        gardien::lancer(reglages.sans_echec);
    }
    let demo = serveur::demarrer(reglages, flag("--demo"));
    urgence::surveiller();
    ram::demarrer(demo);
    lancement::demarrer(demo);
    discord::demarrer(demo);
    canal::demarrer();
    veille::surveiller();
    maj::demarrer();
    sites::demarrer();
    let _ = ctrlc::set_handler(app::request_shutdown);
    app::run(instance, !flag("--background"));
}
