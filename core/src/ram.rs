//! La RAM Corsair sans iCUE. Pour l'instant, on la cherche : rien ici ne sait écrire.
//!
//! Windows donne la référence de chaque barrette sans droits particuliers (tables SMBIOS). Leurs
//! lumières, elles, sont sur le bus SMBus de la carte mère, qu'on n'atteint qu'avec un pilote
//! (`pawnio`). Adresses, familles et registres viennent d'OpenLinkHub
//! (`src/devices/memory/memory.go`, Nikola Jurkovic, GPL-3.0).

use serde::{Deserialize, Serialize};
use windows_sys::Win32::System::SystemInformation::GetSystemFirmwareTable;

/// La lettre après « CM » dans la référence : (lettre, génération, nom, lumières).
const FAMILLES: &[(u8, u8, &str, u8)] = &[
    (b'U', 4, "VENGEANCE LED", 0),
    (b'W', 4, "VENGEANCE RGB PRO", 10),
    (b'H', 4, "VENGEANCE RGB PRO SL", 10),
    (b'N', 4, "VENGEANCE RGB RT", 10),
    (b'G', 4, "VENGEANCE RGB RS", 6),
    (b'D', 4, "DOMINATOR PLATINUM", 0),
    (b'T', 4, "DOMINATOR PLATINUM RGB", 12),
    (b'K', 4, "VENGEANCE LPX", 0),
    (b'P', 4, "DOMINATOR TITANIUM", 0),
    (b'K', 5, "VENGEANCE", 0),
    (b'G', 5, "VENGEANCE RGB RS", 6),
    (b'H', 5, "VENGEANCE RGB", 10),
    (b'T', 5, "DOMINATOR PLATINUM RGB", 12),
    (b'P', 5, "DOMINATOR TITANIUM RGB", 11),
];

/// Une barrette Corsair, d'après Windows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Barrette {
    /// Le nom de son emplacement sur la carte mère.
    pub emplacement: String,
    pub reference: String,
    pub modele: String,
    /// 4 ou 5.
    pub ddr: u8,
    pub go: u32,
    pub leds: u8,
}

pub fn barrettes() -> Vec<Barrette> {
    const RSMB: u32 = u32::from_be_bytes(*b"RSMB");
    unsafe {
        let n = GetSystemFirmwareTable(RSMB, 0, std::ptr::null_mut(), 0);
        let mut v = vec![0u8; n as usize];
        let lus = GetSystemFirmwareTable(RSMB, 0, v.as_mut_ptr(), n);
        if lus == 0 || lus > n {
            return Vec::new();
        }
        // Windows met 8 octets d'en-tête devant la table.
        lire_smbios(v.get(8..lus as usize).unwrap_or_default())
    }
}

/// Les barrettes Corsair d'une table SMBIOS (structures de type 17).
fn lire_smbios(mut t: &[u8]) -> Vec<Barrette> {
    let mut v = Vec::new();
    while t.len() >= 4 {
        let (genre, taille) = (t[0], t[1] as usize);
        if taille < 4 || taille > t.len() || genre == 127 {
            break;
        }
        let (s, suite) = t.split_at(taille);
        // Les textes suivent la structure ; deux zéros de suite la terminent.
        let Some(fin) = suite.windows(2).position(|w| w == [0, 0]) else { break };
        let textes: Vec<&[u8]> = suite[..fin].split(|b| *b == 0).collect();
        if genre == 17 {
            let octet = |i: usize| s.get(i).copied().unwrap_or(0);
            let mot = |i: usize| u16::from_le_bytes([octet(i), octet(i + 1)]);
            let texte = |i: usize| match octet(i) {
                0 => String::new(),
                n => textes.get(n as usize - 1).map(|t| String::from_utf8_lossy(t).trim().to_string()).unwrap_or_default(),
            };
            let go = match mot(0x0C) {
                0x7FFF => u32::from_le_bytes([octet(0x1C), octet(0x1D), octet(0x1E), octet(0x1F)]) / 1024,
                m if m & 0x8000 != 0 => 0, // en kilo-octets : bien trop petit pour une barrette
                m => m as u32 / 1024,
            };
            let ddr = match octet(0x12) { 0x1A => 4, 0x22 => 5, _ => 0 };
            let reference = texte(0x1A);
            if go > 0 && ddr > 0 && reference.len() > 3 && reference.starts_with("CM") {
                let f = FAMILLES.iter().find(|(l, d, ..)| *l == reference.as_bytes()[2] && *d == ddr);
                v.push(Barrette {
                    emplacement: texte(0x10),
                    modele: f.map_or("Corsair", |f| f.2).into(),
                    leds: f.map_or(0, |f| f.3),
                    reference,
                    ddr,
                    go,
                });
            }
        }
        t = &suite[fin + 2..];
    }
    v
}

/// Le bus de la carte mère, en lecture seule.
pub trait Bus {
    /// `None` : personne à cette adresse.
    fn lire(&mut self, adresse: u8, registre: u8) -> Option<u8>;
}

/// Où sont les lumières. Jamais 0x50 à 0x57 : c'est la carte d'identité des barrettes.
pub fn adresses(ddr: u8) -> std::ops::RangeInclusive<u8> {
    if ddr == 5 { 0x18..=0x1F } else { 0x58..=0x5F }
}

/// Ce qui répond à une adresse de lumières.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Reponse {
    pub adresse: u8,
    /// Ce que valent les registres 0x43 et 0x44. OpenRGB (GPL-2.0-or-later) y reconnaît Corsair.
    pub signature: [Option<u8>; 2],
}

impl Reponse {
    pub fn corsair(&self) -> bool {
        matches!(self.signature, [Some(0x1A..=0x1C), Some(0x01 | 0x03 | 0x04)])
    }
}

pub fn chercher(bus: &mut dyn Bus, ddr: u8) -> Vec<Reponse> {
    adresses(ddr)
        .filter_map(|adresse| {
            bus.lire(adresse, 0x00)?;
            Some(Reponse { adresse, signature: [bus.lire(adresse, 0x43), bus.lire(adresse, 0x44)] })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn structure(emplacement: &str, reference: &str, type_memoire: u8, mo: u16) -> Vec<u8> {
        let mut s = vec![0u8; 0x28];
        (s[0], s[1], s[0x10], s[0x12], s[0x1A]) = (17, 0x28, 1, type_memoire, 2);
        s[0x0C..0x0E].copy_from_slice(&mo.to_le_bytes());
        s.extend(emplacement.bytes().chain([0]).chain(reference.bytes()).chain([0, 0]));
        s
    }

    #[test]
    fn lit_les_barrettes_que_windows_connait() {
        let mut t = vec![0, 4, 0, 0, 0, 0]; // une structure sans texte
        t.extend(structure("DIMM_A1", "CMW32GX4M2D3600C18  ", 0x1A, 16384));
        t.extend(structure("DIMM_A2", "CMT32GX4M2Z3600C18", 0x1A, 16384));
        t.extend(structure("DIMM_B1", "", 0x1A, 0)); // emplacement vide
        t.extend(structure("DIMM_B2", "F4-3600C16", 0x1A, 8192)); // autre marque
        t.extend([127, 4, 0, 0, 0, 0]);
        let v = lire_smbios(&t);
        let vus: Vec<_> = v.iter().map(|b| (b.emplacement.as_str(), b.modele.as_str(), b.go, b.leds)).collect();
        assert_eq!(vus, [("DIMM_A1", "VENGEANCE RGB PRO", 16, 10), ("DIMM_A2", "DOMINATOR PLATINUM RGB", 16, 12)]);
        assert_eq!(v[0].reference, "CMW32GX4M2D3600C18");
    }

    #[test]
    fn une_table_abimee_ne_plante_pas() {
        let t = structure("A", "CMW32GX4", 0x1A, 8192);
        for n in 0..t.len() {
            lire_smbios(&t[..n]);
        }
        lire_smbios(&[17, 0, 0, 0, 0, 0]);
        barrettes();
    }

    struct Faux(Vec<(u8, u8)>);
    impl Bus for Faux {
        fn lire(&mut self, adresse: u8, registre: u8) -> Option<u8> {
            self.0.push((adresse, registre));
            let valeurs = match adresse { 0x58 | 0x5A => [0, 0x1A, 0x04], 0x5B => [0, 0xFF, 0xFF], _ => return None };
            Some(valeurs[match registre { 0x43 => 1, 0x44 => 2, _ => 0 }])
        }
    }

    #[test]
    fn ne_regarde_que_les_adresses_des_lumieres() {
        let mut bus = Faux(vec![]);
        let v = chercher(&mut bus, 4);
        assert_eq!(v.iter().map(|r| (r.adresse, r.corsair())).collect::<Vec<_>>(), [(0x58, true), (0x5A, true), (0x5B, false)]);
        assert!(bus.0.iter().all(|(a, _)| (0x58..=0x5F).contains(a)));
        assert_eq!(adresses(5), 0x18..=0x1F);
    }
}
