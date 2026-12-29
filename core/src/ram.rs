//! La RAM Corsair sans iCUE : la trouver, puis lui donner ses couleurs.
//!
//! Windows donne la référence de chaque barrette sans droits particuliers (tables SMBIOS). Leurs
//! lumières, elles, sont sur le bus SMBus de la carte mère, qu'on n'atteint qu'avec un pilote
//! (`pawnio`). Adresses, familles, registres et trames viennent d'OpenLinkHub
//! (`src/devices/memory/memory.go`, Nikola Jurkovic, GPL-3.0).

use crate::couleur::Rgb;
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::Duration;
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

/// Le bus de la carte mère.
pub trait Bus {
    /// `None` : personne à cette adresse.
    fn lire(&mut self, adresse: u8, registre: u8) -> Option<u8>;
    /// Un bloc de 1 à 32 octets. `false` : refusé, ou pas de réponse.
    fn ecrire(&mut self, adresse: u8, registre: u8, bloc: &[u8]) -> bool;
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

// ------------------------------------------------------------------ deux modèles mélangés

/// Les barrettes lumineuses d'un même modèle.
#[derive(Debug, Clone, PartialEq)]
pub struct Groupe {
    pub modele: String,
    pub barrettes: usize,
    /// Pour chaque barrette.
    pub leds: usize,
}

/// Un groupe par modèle, dans l'ordre où Windows les donne.
pub fn groupes(barrettes: &[Barrette]) -> Vec<Groupe> {
    let mut v: Vec<Groupe> = Vec::new();
    for b in barrettes.iter().filter(|b| b.leds > 0) {
        match v.iter_mut().find(|g| g.modele == b.modele) {
            Some(g) => g.barrettes += 1,
            None => v.push(Groupe { modele: b.modele.clone(), barrettes: 1, leds: b.leds as usize }),
        }
    }
    v
}

/// Les deux façons de numéroter quatre emplacements sur deux canaux : par paire d'emplacements
/// (A0 B0 A1 B1), ou canal par canal (A0 A1 B0 B1). Rend les places de l'emplacement `n`.
const CABLAGES: [fn(u8) -> [u8; 2]; 2] = [|n| [2 * n, 2 * n + 1], |n| [n, n + 2]];

/// « DIMM 0 » ou « DIMM 1 ». Tout autre nom : on ne devine pas.
fn emplacement(b: &Barrette) -> Option<u8> {
    match b.emplacement.strip_prefix("DIMM ")?.trim() {
        "0" => Some(0),
        "1" => Some(1),
        _ => None,
    }
}

/// Le modèle de chaque réponse avec ce câblage, si tout tombe juste.
fn essayer(cablage: fn(u8) -> [u8; 2], barrettes: &[Barrette], adresses: &[u8]) -> Option<Vec<(u8, String)>> {
    let mut v = Vec::new();
    for n in 0..2 {
        let ici: Vec<&Barrette> = barrettes.iter().filter(|b| b.leds > 0 && emplacement(b) == Some(n)).collect();
        let places = cablage(n).map(|p| 0x58 + p);
        let la: Vec<u8> = adresses.iter().copied().filter(|a| places.contains(a)).collect();
        if ici.len() != la.len() || ici.iter().any(|b| b.modele != ici[0].modele) {
            return None;
        }
        v.extend(la.into_iter().map(|a| (a, ici[0].modele.clone())));
    }
    (v.len() == adresses.len() && v.len() == barrettes.iter().filter(|b| b.leds > 0).count()).then_some(v)
}

/// Quel modèle est à quelle adresse, sans rien écrire ni lire de plus : le nom des emplacements
/// et les adresses qui répondent doivent ne laisser qu'une possibilité. `avant` : une recherche
/// plus ancienne sur ce PC, qui a pu montrer comment la carte mère numérote.
pub fn demeler(barrettes: &[Barrette], adresses: &[u8], avant: Option<(&[Barrette], &[u8])>) -> Option<Vec<(u8, String)>> {
    if barrettes.iter().any(|b| b.leds > 0 && b.ddr != 4) {
        return None;
    }
    // Un ancien résultat qui ne tombe juste avec aucun câblage n'apprend rien.
    let avant = avant.filter(|(b, a)| CABLAGES.iter().any(|c| essayer(*c, b, a).is_some()));
    let mut possibles = CABLAGES.iter().filter(|c| avant.is_none_or(|(b, a)| essayer(**c, b, a).is_some())).filter_map(|c| {
        let mut v = essayer(*c, barrettes, adresses)?;
        v.sort();
        Some(v)
    });
    let v = possibles.next()?;
    possibles.all(|autre| autre == v).then_some(v)
}

// ------------------------------------------------------------------ couleurs

/// Les couleurs, puis leur suite au-delà de 32 octets.
pub const REGISTRES: std::ops::RangeInclusive<u8> = 0x31..=0x32;
pub const BLOC: usize = 32;

/// CRC-8, polynôme 0x07 (`crcTable` d'OpenLinkHub).
fn crc(octets: &[u8]) -> u8 {
    octets.iter().fold(0, |c, o| (0..8).fold(c ^ o, |c, _| if c & 0x80 != 0 { (c << 1) ^ 7 } else { c << 1 }))
}

/// Registre et contenu de chaque bloc (`transfer()` d'OpenLinkHub) : nombre de LED, couleurs, CRC.
fn trames(leds: &[Rgb]) -> Vec<(u8, Vec<u8>)> {
    let mut t = vec![leds.len() as u8];
    t.extend(leds.iter().flat_map(|c| [c.0, c.1, c.2]));
    t.push(crc(&t));
    REGISTRES.zip(t.chunks(BLOC)).map(|(r, b)| (r, b.to_vec())).collect()
}

/// Donne ses couleurs à une barrette. `false` : elle n'a pas tout reçu.
pub fn peindre(bus: &mut dyn Bus, adresse: u8, leds: &[Rgb]) -> bool {
    trames(leds).iter().all(|(registre, bloc)| {
        let ok = bus.ecrire(adresse, *registre, bloc);
        std::thread::sleep(Duration::from_millis(1));
        ok
    })
}

/// Vrai pour les barrettes montées la tête en bas par rapport à l'ordre des LED. Relevé dans
/// OpenRGB (`CorsairDRAMDevices.cpp`, GPL-2.0-or-later).
pub fn a_l_envers(modele: &str) -> bool {
    modele.starts_with("DOMINATOR")
}

/// Les barrettes d'un modèle que CinnaSync allume en ce moment. L'appli les remplit et envoie leurs couleurs,
/// la source `natif` les montre avec les autres appareils.
#[derive(Debug, Clone, Default)]
pub struct Allumees {
    pub modele: String,
    pub barrettes: usize,
    /// Pour chaque barrette.
    pub leds: usize,
    /// Toutes les barrettes à la suite, de haut en bas. Vide tant que rien n'est choisi.
    pub couleurs: Vec<Rgb>,
    pub probleme: Option<String>,
    pub pc_endormi: bool,
}

/// Une par modèle. Vide : la RAM n'est pas allumée.
pub static ALLUMEES: Mutex<Vec<Allumees>> = Mutex::new(Vec::new());
/// CinnaSync se passe d'iCUE : la RAM peut être allumée.
pub static SANS_ICUE: AtomicBool = AtomicBool::new(false);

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
        fn ecrire(&mut self, _: u8, _: u8, _: &[u8]) -> bool {
            unreachable!("chercher ne doit rien écrire")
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

    #[test]
    fn demele_deux_modeles_seulement_si_c_est_sur() {
        let b = |emplacement: &str, modele: &str| Barrette { emplacement: emplacement.into(), reference: "CM".into(), modele: modele.into(), ddr: 4, go: 8, leds: 10 };
        let (v, d) = (|e| b(e, "V"), |e| b(e, "D"));
        // Le PC de Luc : ses deux DOMINATOR seules, puis avec une VENGEANCE.
        let avant = [d("DIMM 1"), d("DIMM 1")];
        let avant = Some((&avant[..], &[0x5A, 0x5B][..]));
        let trois = [v("DIMM 0"), d("DIMM 1"), d("DIMM 1")];
        let noms = |r: Option<Vec<(u8, String)>>| r.map(|r| r.into_iter().map(|(a, m)| format!("{a:x}{m}")).collect::<String>());
        assert_eq!(noms(demeler(&trois, &[0x58, 0x5A, 0x5B], avant)).unwrap(), "58V5aD5bD");
        assert_eq!(noms(demeler(&trois, &[0x59, 0x5A, 0x5B], avant)).unwrap(), "59V5aD5bD");
        // Sans l'ancienne recherche, la deuxième se lit de deux façons.
        assert!(demeler(&trois, &[0x58, 0x5A, 0x5B], None).is_some());
        assert_eq!(demeler(&trois, &[0x59, 0x5A, 0x5B], None), None);
        // Une barrette muette, une en trop, une place qui ne colle pas, ou un nom inconnu : rien.
        for a in [&[0x5A, 0x5B][..], &[0x58, 0x59, 0x5A, 0x5B], &[0x58, 0x59, 0x5A], &[0x58, 0x5A, 0x5F]] {
            assert_eq!(demeler(&trois, a, avant), None, "{a:x?}");
        }
        assert_eq!(demeler(&[v("DIMM 0"), d("DIMM_A2"), d("DIMM 1")], &[0x58, 0x5A, 0x5B], avant), None);
        // Deux modèles sur le même numéro : impossible à dire.
        assert_eq!(demeler(&[v("DIMM 1"), d("DIMM 1")], &[0x5A, 0x5B], avant), None);
        assert_eq!(groupes(&trois).iter().map(|g| (g.modele.as_str(), g.barrettes)).collect::<Vec<_>>(), [("V", 1), ("D", 2)]);
    }

    #[derive(Default)]
    struct Carnet(Vec<(u8, u8, Vec<u8>)>, bool);
    impl Bus for Carnet {
        fn lire(&mut self, _: u8, _: u8) -> Option<u8> {
            unreachable!()
        }
        fn ecrire(&mut self, a: u8, r: u8, b: &[u8]) -> bool {
            self.0.push((a, r, b.to_vec()));
            !self.1
        }
    }

    #[test]
    fn le_crc_est_celui_d_openlinkhub() {
        assert_eq!(crc(b"123456789"), 0xF4); // valeur témoin du CRC-8 0x07
        assert_eq!([crc(&[1]), crc(&[2]), crc(&[0x10]), crc(&[0x40])], [0x07, 0x0E, 0x70, 0xC7]); // crcTable
    }

    #[test]
    fn une_dominator_tient_en_deux_blocs() {
        let leds: Vec<Rgb> = (0..12).map(|i| Rgb(i, 100 + i, 200 + i)).collect();
        let mut c = Carnet::default();
        assert!(peindre(&mut c, 0x59, &leds));
        assert_eq!(c.0.iter().map(|(a, r, b)| (*a, *r, b.len())).collect::<Vec<_>>(), [(0x59, 0x31, 32), (0x59, 0x32, 6)]);
        let tout: Vec<u8> = c.0.iter().flat_map(|x| x.2.clone()).collect();
        assert_eq!(tout[..7], [12, 0, 100, 200, 1, 101, 201]);
        assert_eq!(tout[37], crc(&tout[..37]));
    }

    #[test]
    fn dix_led_tiennent_dans_un_bloc_et_un_refus_arrete_tout() {
        let mut c = Carnet::default();
        assert!(peindre(&mut c, 0x58, &[Rgb::NOIR; 10]));
        assert_eq!((c.0.len(), c.0[0].2.len()), (1, 32));
        let mut c = Carnet(vec![], true);
        assert!(!peindre(&mut c, 0x58, &[Rgb::NOIR; 12]));
        assert_eq!(c.0.len(), 1);
    }
}
