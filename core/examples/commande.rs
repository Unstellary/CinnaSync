//! Le coeur sans interface : une commande JSON par ligne en entrée, l'état ou l'erreur en
//! sortie. Sert à essayer les commandes et la page sans l'appli.
//!
//! `echo {"commande":"lumieres"} | cargo run -p cinnasync-core --example commande`
//!
//! `--direct <dossier>` : avec la DLL de ce dossier, par exemple celle de `outils/faux-icue`.
//! La ligne `allumer` fait comme si deux barrettes de RAM étaient allumées ; `attendre 500`
//! laisse vivre le coeur pendant 500 ms.

use cinnasync_core::commandes::{Coeur, Commande, Reglages};
use cinnasync_core::ram::{Allumees, ALLUMEES};
use std::io::BufRead;
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (tx, demandes) = std::sync::mpsc::channel();
    let mut coeur = match args.iter().position(|a| a == "--direct").and_then(|i| args.get(i + 1)) {
        Some(d) => Coeur::direct(Reglages::default(), d.into(), tx, std::path::Path::new(d).join("souris.log")),
        None => Coeur::demo(Reglages::default()),
    };
    for ligne in std::io::stdin().lock().lines().map_while(Result::ok) {
        if let Some(ms) = ligne.strip_prefix("attendre ").and_then(|n| n.trim().parse().ok()) {
            let fin = Instant::now() + Duration::from_millis(ms);
            while Instant::now() < fin {
                for c in demandes.try_iter() {
                    println!("touche : {}", serde_json::to_string(&c).unwrap());
                    let _ = coeur.executer(c);
                }
                std::thread::sleep(coeur.battre().min(Duration::from_millis(50)));
            }
            continue;
        }
        if ligne.trim() == "allumer" {
            *ALLUMEES.lock().unwrap() = Some(Allumees { modele: "DOMINATOR PLATINUM RGB".into(), barrettes: 2, leds: 12, ..Default::default() });
            println!("{{}}");
            continue;
        }
        let r = serde_json::from_str::<Commande>(&ligne).map_err(|e| format!("Commande inconnue : {e}")).and_then(|c| coeur.executer(c));
        match r {
            Ok(e) => println!("{}", serde_json::to_string(&e).unwrap()),
            Err(e) => println!("{}", serde_json::json!({ "erreur": e })),
        }
    }
}
