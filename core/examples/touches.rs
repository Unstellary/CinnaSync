//! Dessine les touches de départ du Stream Deck dans un dossier, telles qu'on les voit.
use cinnasync_core::commandes::{Coeur, Commande, Reglages};
use cinnasync_core::dessin::Peintre;

fn main() {
    let dossier = std::path::PathBuf::from(std::env::args().nth(1).expect("un dossier"));
    let etat = Coeur::demo(Reglages::default()).executer(Commande::PiloterStreamDeck { actif: true }).unwrap();
    let p = Peintre::nouveau();
    for (i, svg) in etat.stream_deck.dessins.iter().enumerate() {
        std::fs::write(dossier.join(format!("{i:02}.jpg")), p.droite(svg, 144).unwrap()).unwrap();
    }
}
