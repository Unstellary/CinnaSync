//! Ce que Windows dit de la RAM, et si le pilote PawnIO est là. N'installe rien.
use cinnasync_core::{pawnio::Pilote, ram};

fn main() {
    println!("{:#?}", ram::barrettes());
    println!("pilote : {:?}", Pilote::ouvrir(&[]).err());
}
