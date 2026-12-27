//! Écrit la Nébuleuse sur un faux clavier de 22 x 6 touches : octets rouge, vert, bleu à la suite.
//! `cargo run -p cinnasync-core --example nebuleuse -- images.bin 200`
use cinnasync_core::nebuleuse::{image, GAZ};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p: Vec<[f32; 2]> = (0..132).map(|i| [(i % 22) as f32 / 21.0, (i / 22) as f32 / 5.0]).collect();
    let n: usize = a[2].parse().unwrap();
    let v: Vec<u8> = (0..n).flat_map(|k| image(&p, 132, 0, 30.0 + k as f64 * 0.05, &GAZ)).flat_map(|c| [c.0, c.1, c.2]).collect();
    std::fs::write(&a[1], v).unwrap();
}
