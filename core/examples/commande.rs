//! Le coeur en mode démo, sans interface : une commande JSON par ligne en entrée, l'état ou
//! l'erreur en sortie. Sert à essayer les commandes et la page sans l'appli.
//!
//! `echo {"commande":"lumieres"} | cargo run -p cinnasync-core --example commande`

use cinnasync_core::commandes::{Coeur, Commande, Reglages};
use std::io::BufRead;

fn main() {
    let mut coeur = Coeur::demo(Reglages::default());
    for ligne in std::io::stdin().lock().lines().map_while(Result::ok) {
        let r = serde_json::from_str::<Commande>(&ligne).map_err(|e| format!("Commande inconnue : {e}")).and_then(|c| coeur.executer(c));
        match r {
            Ok(e) => println!("{}", serde_json::to_string(&e).unwrap()),
            Err(e) => println!("{}", serde_json::json!({ "erreur": e })),
        }
    }
}
