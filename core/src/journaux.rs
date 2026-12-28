//! Les journaux gardés sur le PC : l'heure, et les cinq précédents.

use std::path::Path;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

const GARDES: u32 = 5;

/// Range `souris.log` en `souris.1.log`, l'ancien `souris.1.log` en `souris.2.log`, etc.
pub fn tourner(fichier: &Path) {
    let numero = |n: u32| fichier.with_extension(format!("{n}.log"));
    for n in (1..GARDES).rev() {
        let _ = std::fs::rename(numero(n), numero(n + 1));
    }
    let _ = std::fs::rename(fichier, numero(1));
}

/// Date et heure du PC, au millième.
pub fn heure() -> String {
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:02}/{:02} {:02}:{:02}:{:02}.{:03}", t.wDay, t.wMonth, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
}

#[cfg(test)]
mod tests {
    #[test]
    fn garde_les_cinq_derniers() {
        let d = std::env::temp_dir().join(format!("cinnasync-journaux-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("souris.log");
        for i in 0..8 {
            super::tourner(&f);
            std::fs::write(&f, i.to_string()).unwrap();
        }
        let lu = |n: &str| std::fs::read_to_string(d.join(n)).unwrap_or_default();
        assert_eq!((lu("souris.log"), lu("souris.1.log"), lu("souris.5.log"), lu("souris.6.log")), ("7".into(), "6".into(), "2".into(), String::new()));
        std::fs::remove_dir_all(d).unwrap();
        assert_eq!(super::heure().len(), 18);
    }
}
