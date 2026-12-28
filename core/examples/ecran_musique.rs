//! Dessine le petit écran du Neo avec des titres de plusieurs écritures, et mesure le temps.
use cinnasync_core::commandes::{Coeur, Reglages};
use cinnasync_core::dessin::{ecran, Horloge, Peintre};
use cinnasync_core::streamdeck::{Contenu, Lieu, ReglagesDeck};
use std::sync::Arc;

fn main() {
    let dossier = std::path::PathBuf::from(std::env::args().nth(1).expect("un dossier"));
    let coeur = Coeur::demo(Reglages::default());
    let p = Peintre::nouveau();
    let essais = [("I Have to Do It", "Kōsaki Satoru"), ("I Have to Do It", "神前 暁"), ("残酷な天使のテーゼ とても長い題名のうた", "高橋洋子"), ("봄날", "방탄소년단"), ("月亮代表我的心", "邓丽君"), ("I Have to Do It", "神前 暁")];
    for (i, (titre, artiste)) in essais.into_iter().enumerate() {
        let mut r = coeur.resumer();
        let mut m = r.musique.as_deref().cloned().expect("la démo joue un morceau");
        (m.titre, m.artiste) = (titre.into(), artiste.into());
        r.musique = Some(Arc::new(m));
        let svg = ecran(&ReglagesDeck { ecran: [Contenu::Musique, Contenu::Musique], ..Default::default() }, &Lieu::default(), &r, Horloge::maintenant());
        let debut = std::time::Instant::now();
        // Retourné, comme l'appareil le veut.
        let jpeg = p.jpeg_ecran(&svg, (248, 58)).unwrap();
        println!("{i} : {:.1} ms", debut.elapsed().as_secs_f32() * 1000.0);
        std::fs::write(dossier.join(format!("ecran{i}.jpg")), jpeg).unwrap();
    }
}
