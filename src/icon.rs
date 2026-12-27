//! Icône dessinée à la volée : un anneau violet et rose autour d'un point clair (le même
//! dessin que `assets/CinnaSync.ico`).

/// Pixels RVBA d'une icône de `size` x `size`.
pub fn rgba(size: u32) -> (Vec<u8>, u32) {
    let mut px = Vec::with_capacity((size * size * 4) as usize);
    let c = size as f32 / 2.0;
    let bord = c - 0.5;
    let anneau = bord * 0.62;
    let point = bord * 0.30;
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let d = (dx * dx + dy * dy).sqrt();
            let tour = dy.atan2(dx) / std::f32::consts::TAU + 0.5;
            let k = (2.0 * tour - 1.0).abs();
            let melange = |a: f32, b: f32| (a + (b - a) * k) as u8;
            let couleur = if d >= anneau { [melange(139.0, 236.0), melange(92.0, 72.0), melange(246.0, 153.0)] } else { [245, 243, 255] };
            // Bords adoucis.
            let alpha = if d > (anneau + point) / 2.0 {
                (bord + 0.5 - d).clamp(0.0, 1.0) * (d - anneau + 0.5).clamp(0.0, 1.0)
            } else {
                (point + 0.5 - d).clamp(0.0, 1.0)
            };
            px.extend_from_slice(&couleur);
            px.push((alpha * 255.0) as u8);
        }
    }
    (px, size)
}
