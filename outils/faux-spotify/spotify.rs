//! Un faux Spotify pour les essais : une fenêtre dont le titre dit ce qui « joue », et qui obéit aux
//! touches multimédias. `rustc -o Spotify.exe spotify.rs`, puis
//! `cargo test -p cinnasync-core -- --ignored la_fenetre`. Il se ferme seul au bout d'une minute.
use std::ptr::null_mut;
type H = *mut core::ffi::c_void;
#[repr(C)]
struct Classe { style: u32, proc: unsafe extern "system" fn(H, u32, usize, isize) -> isize, a: i32, b: i32, inst: H, icone: H, curseur: H, fond: H, menu: *const u16, nom: *const u16 }
#[repr(C)]
struct Msg { h: H, m: u32, w: usize, l: isize, t: u32, x: i32, y: i32, p: u32 }
#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(c: *const Classe) -> u16;
    fn CreateWindowExW(e: u32, c: *const u16, t: *const u16, s: u32, x: i32, y: i32, l: i32, h: i32, p: H, m: H, i: H, d: H) -> H;
    fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    fn SetWindowTextW(h: H, t: *const u16) -> i32;
    fn GetMessageW(m: *mut Msg, h: H, a: u32, b: u32) -> i32;
    fn DispatchMessageW(m: *const Msg) -> isize;
}
static mut ETAT: (bool, i32) = (true, 1);
fn large(t: &str) -> Vec<u16> { t.encode_utf16().chain([0]).collect() }
unsafe fn titre(h: H) {
    let (joue, n) = ETAT;
    SetWindowTextW(h, large(&if joue { format!("Artiste - Titre {n} - Live") } else { "Spotify Premium".into() }).as_ptr());
}
unsafe extern "system" fn recevoir(h: H, m: u32, w: usize, l: isize) -> isize {
    if m == 0x319 {
        let (joue, n) = ETAT;
        ETAT = match (l >> 16) & 0xfff { 11 => (true, n + 1), 12 => (true, n - 1), 14 => (!joue, n), _ => (joue, n) };
        titre(h);
        return 1;
    }
    DefWindowProcW(h, m, w, l)
}
fn main() {
    std::thread::spawn(|| { std::thread::sleep(std::time::Duration::from_secs(60)); std::process::exit(0) });
    unsafe {
        let nom = large("Chrome_WidgetWin_1");
        RegisterClassW(&Classe { style: 0, proc: recevoir, a: 0, b: 0, inst: null_mut(), icone: null_mut(), curseur: null_mut(), fond: null_mut(), menu: std::ptr::null(), nom: nom.as_ptr() });
        // Jamais montrée, comme Spotify rangé près de l'heure.
        let h = CreateWindowExW(0, nom.as_ptr(), nom.as_ptr(), 0, 0, 0, 200, 100, null_mut(), null_mut(), null_mut(), null_mut());
        titre(h);
        let mut m = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 { DispatchMessageW(&m); }
    }
}
