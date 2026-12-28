//! La fenêtre du Stream Deck à l'écran. Dessinée par Windows, sans WebView2 : elle s'ouvre tout de
//! suite et ne pèse presque rien. Elle ne prend jamais le clavier : ce qu'on tape, et ce que ses
//! touches tapent, va au programme qui était devant.
//!
//! Elle ne fait rien d'elle-même : un clic part au coeur, et `suivre` lui dit quoi montrer.

use crate::serveur;
use cinnasync_core::commandes::Commande;
use cinnasync_core::dessin::{Dessinateur, Grille};
use cinnasync_core::virtuel::Panneau;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW, MonitorFromPoint, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const A_JOUR: u32 = WM_APP + 1;
/// Suit le bouton de la souris tant qu'il est enfoncé. Jamais de `SetCapture` : si la souris
/// disparaissait à cet instant, la capture durerait jusqu'à la fermeture de l'appli.
const SUIVI: usize = 1;
/// Personne ne garde une touche du panneau plus longtemps : la souris a dû disparaître.
const TENUE_MAX: Duration = Duration::from_secs(60);

static VOULU: Mutex<Option<Panneau>> = Mutex::new(None);
static FENETRE: AtomicIsize = AtomicIsize::new(0);
static LANCEE: AtomicBool = AtomicBool::new(false);

/// Ce que la fenêtre doit montrer ; `None` la cache. Peut s'appeler souvent.
pub fn suivre(panneau: Option<Panneau>) {
    let mut voulu = VOULU.lock().unwrap();
    if *voulu == panneau {
        return;
    }
    let ouvrir = panneau.is_some();
    *voulu = panneau;
    drop(voulu);
    let h = FENETRE.load(Ordering::SeqCst);
    if h != 0 {
        unsafe { PostMessageW(h as HWND, A_JOUR, 0, 0) };
    } else if ouvrir && !LANCEE.swap(true, Ordering::SeqCst) {
        serveur::fil("deck-a-l-ecran", boucle);
    }
}

#[derive(Default)]
struct Etat {
    dessinateur: Option<Dessinateur>,
    grille: Option<Grille>,
    coin: (i32, i32),
    /// Une touche est enfoncée.
    tenue: bool,
    /// On déplace le panneau : l'écart entre le curseur et son coin.
    tire: Option<(i32, i32)>,
    depuis: Option<Instant>,
}

thread_local!(static ETAT: RefCell<Etat> = RefCell::default());

fn boucle() {
    let classe: Vec<u16> = "CinnaSyncDeck\0".encode_utf16().collect();
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let c = WNDCLASSW { lpfnWndProc: Some(recevoir), hInstance: module, hCursor: LoadCursorW(std::ptr::null_mut(), IDC_HAND), lpszClassName: classe.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&c);
        let h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            classe.as_ptr(), classe.as_ptr(), WS_POPUP, 0, 0, 1, 1,
            std::ptr::null_mut(), std::ptr::null_mut(), module, std::ptr::null(),
        );
        if h.is_null() {
            log::error!("Le Stream Deck à l'écran ne s'ouvre pas : {}", std::io::Error::last_os_error());
            LANCEE.store(false, Ordering::SeqCst);
            return;
        }
        FENETRE.store(h as isize, Ordering::SeqCst);
        mettre_a_jour(h);
        let mut m = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&m);
        }
    }
}

/// L'écran où se trouve ce point : sa zone libre et son agrandissement.
unsafe fn ecran(p: POINT) -> (RECT, f32) {
    let m = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
    GetMonitorInfoW(m, &mut i);
    let (mut x, mut y) = (96, 96);
    GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    (i.rcWork, x as f32 / 96.0)
}

unsafe fn mettre_a_jour(h: HWND) {
    let Some(p) = VOULU.lock().unwrap().clone() else {
        ETAT.with_borrow_mut(|e| (e.tenue, e.tire) = (false, None));
        KillTimer(h, SUIVI);
        ShowWindow(h, SW_HIDE);
        return;
    };
    let ouverte = IsWindowVisible(h) != 0;
    let mut curseur = POINT { x: 0, y: 0 };
    GetCursorPos(&mut curseur);
    let place = p.forme.place.filter(|_| p.forme.fixe);
    let coin = ETAT.with_borrow(|e| e.coin);
    let repere = if ouverte { POINT { x: coin.0, y: coin.1 } } else { place.map_or(curseur, |(x, y)| POINT { x, y }) };
    let (zone, echelle) = ecran(repere);
    let grille = Grille { colonnes: p.colonnes, lignes: p.dessins.len().div_ceil(p.colonnes.max(1)), cote: (p.forme.taille as f32 * echelle).round() as u32 };
    let (l, haut) = grille.taille();
    let (x, y) = match (ouverte, place) {
        (true, _) => coin,
        (_, Some(c)) => c,
        _ => (curseur.x - l as i32 / 2, curseur.y - haut as i32 / 2),
    };
    // Toujours entier à l'écran, même si l'écran où on l'avait posé n'est plus là.
    let coin = (x.min(zone.right - l as i32).max(zone.left), y.min(zone.bottom - haut as i32).max(zone.top));
    let pixels = ETAT.with_borrow_mut(|e| {
        (e.coin, e.grille) = (coin, Some(grille));
        e.dessinateur.get_or_insert_with(Dessinateur::nouveau).panneau(&p.dessins, &grille, p.appuis)
    });
    let Some(pixels) = pixels else { return };
    peindre(h, coin, (l as i32, haut as i32), &pixels);
    if !ouverte {
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

/// `pixels` : bleu, vert, rouge, opacité, ligne par ligne depuis le haut.
unsafe fn peindre(h: HWND, coin: (i32, i32), (l, haut): (i32, i32), pixels: &[u8]) {
    let dc = CreateCompatibleDC(std::ptr::null_mut());
    let entete = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: l, biHeight: -haut, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
    let info = BITMAPINFO { bmiHeader: entete, ..std::mem::zeroed() };
    let mut octets = std::ptr::null_mut();
    let image = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut octets, std::ptr::null_mut(), 0);
    if !image.is_null() && pixels.len() == l as usize * haut as usize * 4 {
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), octets.cast(), pixels.len());
        let avant = SelectObject(dc, image);
        let (place, taille, origine) = (POINT { x: coin.0, y: coin.1 }, SIZE { cx: l, cy: haut }, POINT { x: 0, y: 0 });
        let melange = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(h, std::ptr::null_mut(), &place, &taille, dc, &origine, 0, &melange, ULW_ALPHA);
        SelectObject(dc, avant);
    }
    DeleteObject(image);
    DeleteDC(dc);
}

fn demander(c: Commande) {
    if let Err(e) = serveur::commander(c) {
        log::warn!("Stream Deck à l'écran : {e}");
    }
}

/// Le bouton principal est-il encore enfoncé, où que soit le curseur ?
unsafe fn enfonce() -> bool {
    GetAsyncKeyState(if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON } as i32) < 0
}

/// Le bouton de la souris est relâché.
unsafe fn relacher(h: HWND) {
    let (tenue, tire, coin) = ETAT.with_borrow_mut(|e| (std::mem::take(&mut e.tenue), e.tire.take(), e.coin));
    KillTimer(h, SUIVI);
    if tenue {
        demander(Commande::AppuyerDeckEcran { touche: 0, enfoncee: false });
    }
    if tire.is_some() {
        demander(Commande::PlacerDeckEcran { x: coin.0, y: coin.1 });
    }
}

unsafe extern "system" fn recevoir(h: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        A_JOUR => mettre_a_jour(h),
        // Le jeu ou la fenêtre de devant garde le clavier.
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_LBUTTONDOWN => {
            let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
            let touche = ETAT.with_borrow_mut(|e| {
                let t = e.grille.and_then(|g| g.touche(x, y));
                e.tenue = t.is_some();
                e.tire = t.is_none().then_some((x, y));
                e.depuis = Some(Instant::now());
                t
            });
            SetTimer(h, SUIVI, 15, None);
            if let Some(t) = touche {
                demander(Commande::AppuyerDeckEcran { touche: t as u8, enfoncee: true });
            }
        }
        WM_TIMER if w == SUIVI => {
            if !enfonce() || ETAT.with_borrow(|e| e.depuis.is_none_or(|d| d.elapsed() > TENUE_MAX)) {
                relacher(h);
                return 0;
            }
            let mut c = POINT { x: 0, y: 0 };
            GetCursorPos(&mut c);
            let coin = ETAT.with_borrow_mut(|e| e.tire.map(|(x, y)| { e.coin = (c.x - x, c.y - y); e.coin }));
            if let Some((x, y)) = coin {
                SetWindowPos(h, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        WM_LBUTTONUP => relacher(h),
        // Pour le fermer sans le bouton de la souris.
        WM_RBUTTONUP => demander(Commande::BasculerDeckEcran { visible: Some(false) }),
        _ => return DefWindowProcW(h, message, w, l),
    }
    0
}
