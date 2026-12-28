//! Clavier et souris simulés, par `SendInput`.
//!
//! Les touches sont envoyées par leur place (code matériel), comme un vrai clavier : les jeux
//! les voient, et une touche reste la même en AZERTY ou en QWERTY. Windows interdit à un
//! programme normal d'écrire dans une fenêtre lancée en administrateur.

use crate::reglages_souris::{Clic, Media};
use crate::securite::sans_echec;
use std::sync::Mutex;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

/// Code matériel d'une touche, et si elle fait partie des touches étendues.
pub fn code(nom: &str) -> Option<(u16, bool)> {
    const LETTRES: [(&str, u16); 3] = [("QWERTYUIOP", 0x10), ("ASDFGHJKL", 0x1e), ("ZXCVBNM", 0x2c)];
    let un = |s: &str| (s.len() == 1).then(|| s.chars().next()).flatten();
    if let Some(l) = nom.strip_prefix("Key").and_then(un) {
        return LETTRES.iter().find_map(|(r, debut)| r.find(l).map(|i| (debut + i as u16, false)));
    }
    if let Some(d) = nom.strip_prefix("Digit").and_then(un).and_then(|c| c.to_digit(10)) {
        return Some((if d == 0 { 0x0b } else { d as u16 + 1 }, false));
    }
    if let Some(d) = nom.strip_prefix("Numpad").and_then(un).and_then(|c| c.to_digit(10)) {
        return Some(([0x52, 0x4f, 0x50, 0x51, 0x4b, 0x4c, 0x4d, 0x47, 0x48, 0x49][d as usize], false));
    }
    if let Some(n) = nom.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
        return match n {
            1..=10 => Some((0x3a + n, false)),
            11 | 12 => Some((0x57 + n - 11, false)),
            13..=23 => Some((0x64 + n - 13, false)),
            24 => Some((0x76, false)),
            _ => None,
        };
    }
    Some(match nom {
        "Escape" => (0x01, false),
        "Minus" => (0x0c, false),
        "Equal" => (0x0d, false),
        "Backspace" => (0x0e, false),
        "Tab" => (0x0f, false),
        "BracketLeft" => (0x1a, false),
        "BracketRight" => (0x1b, false),
        "Enter" => (0x1c, false),
        "ControlLeft" => (0x1d, false),
        "Semicolon" => (0x27, false),
        "Quote" => (0x28, false),
        "Backquote" => (0x29, false),
        "ShiftLeft" => (0x2a, false),
        "Backslash" => (0x2b, false),
        "Comma" => (0x33, false),
        "Period" => (0x34, false),
        "Slash" => (0x35, false),
        "ShiftRight" => (0x36, false),
        "NumpadMultiply" => (0x37, false),
        "AltLeft" => (0x38, false),
        "Space" => (0x39, false),
        "CapsLock" => (0x3a, false),
        "NumLock" => (0x45, true),
        "ScrollLock" => (0x46, false),
        "NumpadSubtract" => (0x4a, false),
        "NumpadAdd" => (0x4e, false),
        "NumpadDecimal" => (0x53, false),
        "IntlBackslash" => (0x56, false),
        "NumpadEnter" => (0x1c, true),
        "ControlRight" => (0x1d, true),
        "NumpadDivide" => (0x35, true),
        "PrintScreen" => (0x37, true),
        "AltRight" => (0x38, true),
        "Home" => (0x47, true),
        "ArrowUp" => (0x48, true),
        "PageUp" => (0x49, true),
        "ArrowLeft" => (0x4b, true),
        "ArrowRight" => (0x4d, true),
        "End" => (0x4f, true),
        "ArrowDown" => (0x50, true),
        "PageDown" => (0x51, true),
        "Insert" => (0x52, true),
        "Delete" => (0x53, true),
        "MetaLeft" => (0x5b, true),
        "MetaRight" => (0x5c, true),
        "ContextMenu" => (0x5d, true),
        _ => return None,
    })
}

/// Ce que CinnaSync tient enfoncé, pour ne rien laisser coincé derrière lui.
struct Tenu {
    touches: Vec<String>,
    clics: Vec<Clic>,
    /// L'appli se ferme : plus rien ne s'enfonce.
    ferme: bool,
}
static TENU: Mutex<Tenu> = Mutex::new(Tenu { touches: Vec::new(), clics: Vec::new(), ferme: false });

/// Relâche tout. `fermer` : l'appli s'en va, une macro en retard ne doit plus rien enfoncer.
pub fn tout_relacher(fermer: bool) {
    let (t, c) = {
        // Après un plantage, le verrou a pu rester pris par le fil tombé.
        let Ok(mut l) = TENU.try_lock() else { return };
        l.ferme |= fermer;
        (std::mem::take(&mut l.touches), std::mem::take(&mut l.clics))
    };
    touches(&t, false);
    c.into_iter().for_each(|c| clic(c, false));
}

/// Pour le gardien, qui ne sait pas ce que l'appli tuée tenait : relâche tout ce que Windows croit
/// encore enfoncé, au clavier comme à la souris.
pub fn debloquer() {
    let enfoncee = |vk: u16| unsafe { GetAsyncKeyState(vk as i32) } < 0;
    // Les trois codes communs à gauche et à droite suivent leurs deux touches.
    for vk in (VK_BACK..=VK_OEM_CLEAR).filter(|vk| ![VK_SHIFT, VK_CONTROL, VK_MENU].contains(vk) && enfoncee(*vk)) {
        envoyer(&[clavier(vk, 0, KEYEVENTF_KEYUP)]);
    }
    for (vk, c) in [(VK_LBUTTON, Clic::Gauche), (VK_RBUTTON, Clic::Droit), (VK_MBUTTON, Clic::Milieu), (VK_XBUTTON1, Clic::Reculer), (VK_XBUTTON2, Clic::Avancer)] {
        if enfoncee(vk) {
            clic(c, false);
        }
    }
}

/// Note ce qui s'enfonce et se relâche. `false` : il ne faut plus rien enfoncer.
fn noter(appuyer: bool, f: impl FnOnce(&mut Tenu)) -> bool {
    let mut l = TENU.lock().unwrap_or_else(|e| e.into_inner());
    if appuyer && (l.ferme || sans_echec()) {
        return false;
    }
    f(&mut l);
    true
}

fn envoyer(entrees: &[INPUT]) {
    if !entrees.is_empty() {
        unsafe { SendInput(entrees.len() as u32, entrees.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    }
}

fn clavier(vk: u16, scan: u16, drapeaux: u32) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: drapeaux, time: 0, dwExtraInfo: 0 } } }
}

/// Appuie dans l'ordre, relâche dans l'ordre inverse.
pub fn touches(noms: &[String], appuyer: bool) {
    let permis = noter(appuyer, |l| {
        l.touches.retain(|t| !noms.contains(t));
        if appuyer {
            l.touches.extend_from_slice(noms);
        }
    });
    if !permis {
        return;
    }
    let mut e: Vec<INPUT> = noms
        .iter()
        .filter_map(|n| code(n))
        .map(|(scan, etendue)| {
            let e = if etendue { KEYEVENTF_EXTENDEDKEY } else { 0 };
            clavier(0, scan, KEYEVENTF_SCANCODE | e | if appuyer { 0 } else { KEYEVENTF_KEYUP })
        })
        .collect();
    if !appuyer {
        e.reverse();
    }
    envoyer(&e);
}

pub fn texte(t: &str) {
    if sans_echec() {
        return;
    }
    for u in t.encode_utf16() {
        // Un retour à la ligne est la touche Entrée.
        let (vk, scan, d) = if u == 10 { (VK_RETURN, 0, 0) } else { (0, u, KEYEVENTF_UNICODE) };
        envoyer(&[clavier(vk, scan, d), clavier(vk, scan, d | KEYEVENTF_KEYUP)]);
    }
}

pub fn media(m: Media) {
    let vk = match m {
        Media::LecturePause => VK_MEDIA_PLAY_PAUSE,
        Media::Suivant => VK_MEDIA_NEXT_TRACK,
        Media::Precedent => VK_MEDIA_PREV_TRACK,
        Media::Stop => VK_MEDIA_STOP,
        Media::Muet => VK_VOLUME_MUTE,
        Media::VolumePlus => VK_VOLUME_UP,
        Media::VolumeMoins => VK_VOLUME_DOWN,
    };
    envoyer(&[clavier(vk, 0, KEYEVENTF_EXTENDEDKEY), clavier(vk, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)]);
}

pub fn clic(c: Clic, appuyer: bool) {
    let permis = noter(appuyer, |l| {
        l.clics.retain(|t| *t != c);
        if appuyer && c != Clic::Double {
            l.clics.push(c);
        }
    });
    if !permis {
        return;
    }
    let un = |drapeaux, donnee| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: donnee, dwFlags: drapeaux, time: 0, dwExtraInfo: 0 } } };
    let (bas, haut, donnee) = match c {
        Clic::Gauche | Clic::Double => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        Clic::Droit => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        Clic::Milieu => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        Clic::Reculer => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        Clic::Avancer => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
    };
    match (c, appuyer) {
        (Clic::Double, true) => envoyer(&[un(bas, 0), un(haut, 0), un(bas, 0), un(haut, 0)]),
        (Clic::Double, false) => {}
        (_, true) => envoyer(&[un(bas, donnee)]),
        (_, false) => envoyer(&[un(haut, donnee)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Appuie pour de vrai sur F24, que rien n'utilise. À lancer à la main, dans une session
    /// ouverte : `cargo test -p cinnasync-core -- --ignored vraie_touche`.
    #[test]
    #[ignore]
    fn vraie_touche() {
        let tenue = || unsafe { GetAsyncKeyState(VK_F24 as i32) } < 0;
        let f24 = ["F24".to_string()];
        assert!(!tenue());
        touches(&f24, true);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let appuyee = tenue();
        touches(&f24, false);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(appuyee && !tenue());
    }

    /// Chaque code est connu, et deux touches n'ont jamais le même.
    #[test]
    fn codes_connus_et_uniques() {
        let mut noms: Vec<String> = ('A'..='Z').map(|c| format!("Key{c}")).collect();
        noms.extend((0..10).flat_map(|d| [format!("Digit{d}"), format!("Numpad{d}")]));
        noms.extend((1..=24).map(|n| format!("F{n}")));
        noms.extend("Escape Minus Equal Backspace Tab BracketLeft BracketRight Enter ControlLeft Semicolon Quote Backquote ShiftLeft Backslash Comma Period Slash ShiftRight NumpadMultiply AltLeft Space CapsLock NumLock ScrollLock NumpadSubtract NumpadAdd NumpadDecimal IntlBackslash NumpadEnter ControlRight NumpadDivide PrintScreen AltRight Home ArrowUp PageUp ArrowLeft ArrowRight End ArrowDown PageDown Insert Delete MetaLeft MetaRight ContextMenu".split(' ').map(String::from));
        let mut vus = std::collections::HashMap::new();
        for n in &noms {
            let c = code(n).unwrap_or_else(|| panic!("{n} inconnue"));
            assert_eq!(vus.insert(c, n), None, "{n} en double");
        }
        assert_eq!(code("KeyA"), Some((0x1e, false)));
        assert_eq!(code("KeyM"), Some((0x32, false)));
        assert_eq!(code("Digit0"), Some((0x0b, false)));
        assert_eq!((code("F12"), code("F13")), (Some((0x58, false)), Some((0x64, false))));
        for n in ["", "Key", "Keya", "KeyAB", "F0", "F25", "Digit", "Zorro"] {
            assert_eq!(code(n), None, "{n}");
        }
    }

    /// Appuie pour de vrai : `cargo test -- --ignored rien_ne_reste`.
    #[test]
    #[ignore]
    fn rien_ne_reste_enfonce_apres_un_kill() {
        let bas = |vk: u16| unsafe { GetAsyncKeyState(vk as i32) } < 0;
        touches(&["F23".into(), "ControlRight".into()], true);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!((bas(VK_F23), bas(VK_RCONTROL)), (true, true));
        debloquer();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!bas(VK_F23) && !bas(VK_RCONTROL) && !bas(VK_CONTROL));
    }
}
