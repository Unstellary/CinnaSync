//! Trames de la clé SLIPSTREAM v2 et de la Nightsword v2.
//!
//! Ce module **construit et lit** des trames, il n'envoie rien. Tout vient d'OpenLinkHub
//! (Nikola Jurkovic, GPL-3.0), commit 4bf0a064 : `slipstreamV2.go`, `nightswordv2W.go`
//! (par la clé) et `nightswordv2WU.go` (en câble).
//!
//! Forme commune : `[0, cible, 0x01, base, commande..., données...]`, où le premier octet
//! est le numéro de rapport. La cible et la base changent selon le destinataire, voir
//! [`Cible`].
//!
//! Règle du projet : aucune commande qui ne soit pas dans le code d'OpenLinkHub, et ni
//! firmware, ni réinitialisation, ni appairage.

use crate::couleur::Rgb;

pub const NB_LED: usize = 3;
pub const NB_BOUTONS: usize = 11;
pub const DPI_MIN: u16 = 100;
pub const DPI_MAX: u16 = 26000;

const BATTEMENT_SOURIS: &[u8] = &[0x12];
const BATTEMENT_CLE: &[u8] = &[0x02, 0xe1];
const IDENTIFICATION: &[u8] = &[0x1b, 0x01];
const MODE_LOGICIEL: &[u8] = &[0x01, 0x03, 0x00, 0x02];
const MODE_MATERIEL: &[u8] = &[0x01, 0x03, 0x00, 0x01];
const FIRMWARE: &[u8] = &[0x02, 0x13];
const BATTERIE: &[u8] = &[0x02, 0x0f];
const REGLER_DPI: &[u8] = &[0x01, 0x20, 0x00];
const OUVRIR_LED: &[u8] = &[0x0d, 0x00, 0x01];
const ECRIRE_LED: &[u8] = &[0x06, 0x00];
const OUVRIR_BOUTONS: &[u8] = &[0x0d, 0x01, 0x02];
const ECRIRE_BOUTONS: &[u8] = &[0x06, 0x01];
const FERMER_BOUTONS: &[u8] = &[0x05, 0x01, 0x01];
const FREQUENCE: &[u8] = &[0x01, 0x01, 0x00];
const OUVRIR_VEILLE: &[u8] = &[0x01, 0x0d, 0x00, 0x01];
const VEILLES: [&[u8]; 2] = [&[0x01, 0x37, 0x00], &[0x01, 0x0e, 0x00]];
const CLE_FERMER: &[u8] = &[0x05, 0x01];
const CLE_OUVRIR: &[u8] = &[0x0d, 0x00];
const CLE_DEMANDER: &[u8] = &[0x09, 0x00];
const CLE_LIRE: &[u8] = &[0x08, 0x00];
const CLE_APPAREILS: u8 = 0x24;

/// À qui la trame est destinée. L'en-tête n'est pas le même.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cible {
    /// La clé elle-même : cible 0, base 2.
    Cle,
    /// La souris, à travers la clé : cible = sa place dans la clé, base 1.
    SourisParCle(u8),
    /// La souris branchée en câble : cible 0, base 1.
    SourisEnCable,
}

/// Une trame prête à être mise à la taille exigée par Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trame(Vec<u8>);

impl Trame {
    fn nouvelle(cible: Cible, commande: &[u8], donnees: &[u8]) -> Trame {
        let (adresse, base) = match cible {
            Cible::Cle => (0x00, 0x02),
            Cible::SourisParCle(place) => (place, 0x01),
            Cible::SourisEnCable => (0x00, 0x01),
        };
        Trame::brute(adresse, base, commande, donnees)
    }

    fn brute(adresse: u8, base: u8, commande: &[u8], donnees: &[u8]) -> Trame {
        let mut t = vec![0x00, adresse, 0x01, base];
        t.extend_from_slice(commande);
        t.extend_from_slice(donnees);
        Trame(t)
    }

    /// Pour les autres familles, qui ont leur propre en-tête (`k100`, `casque`).
    pub(crate) fn libre(octets: Vec<u8>) -> Trame {
        Trame(octets)
    }

    /// Octets utiles, sans remplissage.
    pub fn octets(&self) -> &[u8] {
        &self.0
    }

    /// Complète avec des zéros jusqu'à `taille`, la taille du rapport de sortie donnée par
    /// `HidP_GetCaps`. Refuse plutôt que de couper une trame trop longue.
    pub fn a_la_taille(&self, taille: usize) -> Result<Vec<u8>, String> {
        if self.0.len() > taille {
            return Err(format!("trame de {} octets, mais l'appareil n'en accepte que {taille}", self.0.len()));
        }
        let mut t = self.0.clone();
        t.resize(taille, 0);
        Ok(t)
    }
}

// ------------------------------------------------------------------ communes

pub fn battement(cible: Cible) -> Trame {
    Trame::nouvelle(cible, if cible == Cible::Cle { BATTEMENT_CLE } else { BATTEMENT_SOURIS }, &[])
}

/// `jeton` : quatre octets aléatoires. Pour la clé, c'est la seule commande en base 1.
pub fn identification(cible: Cible, jeton: [u8; 4]) -> Trame {
    match cible {
        Cible::Cle => Trame::brute(0x00, 0x01, IDENTIFICATION, &jeton),
        c => Trame::nouvelle(c, IDENTIFICATION, &jeton),
    }
}

/// Attention : en mode logiciel, la souris ne gère plus seule ses boutons ni son DPI.
pub fn mode_logiciel(cible: Cible) -> Trame {
    Trame::nouvelle(cible, MODE_LOGICIEL, &[])
}

/// Rend la main au matériel.
pub fn mode_materiel(cible: Cible) -> Trame {
    Trame::nouvelle(cible, MODE_MATERIEL, &[])
}

pub fn demander_firmware(cible: Cible) -> Trame {
    Trame::nouvelle(cible, FIRMWARE, &[])
}

// ------------------------------------------------------------------ souris

/// Une commande de souris n'a pas de sens pour la clé.
fn pour_souris(cible: Cible) -> Result<Cible, String> {
    match cible {
        Cible::Cle => Err("cette commande est pour la souris, pas pour la clé".into()),
        c => Ok(c),
    }
}

pub fn demander_batterie(cible: Cible) -> Result<Trame, String> {
    Ok(Trame::nouvelle(pour_souris(cible)?, BATTERIE, &[]))
}

pub fn ouvrir_led(cible: Cible) -> Result<Trame, String> {
    Ok(Trame::nouvelle(pour_souris(cible)?, OUVRIR_LED, &[]))
}

/// `leds` : logo, molette, dessous. Sur le fil, les octets sont rangés **par couleur** :
/// trois rouges, trois verts, trois bleus.
pub fn couleurs(cible: Cible, leds: [Rgb; NB_LED]) -> Result<Trame, String> {
    let [a, b, c] = leds;
    let donnees = [a.0, b.0, c.0, a.1, b.1, c.1, a.2, b.2, c.2];
    Ok(Trame::nouvelle(pour_souris(cible)?, ECRIRE_LED, &avec_longueur(&donnees)))
}

pub fn regler_dpi(cible: Cible, dpi: u16) -> Result<Trame, String> {
    if !(DPI_MIN..=DPI_MAX).contains(&dpi) {
        return Err(format!("la vitesse du curseur doit être entre {DPI_MIN} et {DPI_MAX}"));
    }
    Ok(Trame::nouvelle(pour_souris(cible)?, REGLER_DPI, &dpi.to_le_bytes()))
}

/// Les trois trames, à envoyer dans l'ordre, qui disent quels boutons gardent leur rôle
/// normal (`true`). Ordre : gauche, droit, molette, inclinaison gauche, inclinaison
/// droite, avancer, reculer, profil, DPI +, DPI -, Elgato.
pub fn boutons(cible: Cible, normaux: [bool; NB_BOUTONS]) -> Result<[Trame; 3], String> {
    let cible = pour_souris(cible)?;
    if !normaux[0] {
        return Err("le clic gauche doit garder son rôle normal".into());
    }
    let donnees = normaux.map(u8::from);
    Ok([
        Trame::nouvelle(cible, OUVRIR_BOUTONS, &[]),
        Trame::nouvelle(cible, ECRIRE_BOUTONS, &avec_longueur(&donnees)),
        Trame::nouvelle(cible, FERMER_BOUTONS, &[]),
    ])
}

/// Réglages fins, un octet chacun (`setLiftHeight` et ses voisines).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fin {
    /// 2 basse, 3 moyenne, 4 haute.
    Hauteur,
    LignesDroites,
    /// 0 à 5.
    Surface,
    AntiOndulation,
    SynchroMouvement,
}

pub fn regler_fin(cible: Cible, quoi: Fin, valeur: u8) -> Result<Trame, String> {
    let (commande, max): (&[u8], u8) = match quoi {
        Fin::Hauteur => (&[0x01, 0x06, 0x00], 4),
        Fin::LignesDroites => (&[0x01, 0x07, 0x00], 1),
        Fin::Surface => (&[0x01, 0x3c, 0x00], 5),
        Fin::AntiOndulation => (&[0x01, 0x14, 0x01], 1),
        Fin::SynchroMouvement => (&[0x01, 0x13, 0x01], 1),
    };
    if valeur > max || (quoi == Fin::Hauteur && valeur < 2) {
        return Err(format!("valeur {valeur} interdite pour {quoi:?}"));
    }
    Ok(Trame::nouvelle(pour_souris(cible)?, commande, &[valeur]))
}

/// 1 = 125 Hz, puis le double à chaque cran, jusqu'à 7 = 8000 Hz. Vaut pour la clé et pour
/// la souris. L'appareil redémarre ensuite : il faut se reconnecter.
pub fn regler_frequence(cible: Cible, cran: u8) -> Result<Trame, String> {
    if !(1..=7).contains(&cran) {
        return Err("fréquence inconnue".into());
    }
    Ok(Trame::nouvelle(cible, FREQUENCE, &[cran]))
}

/// Trois trames, à envoyer dans l'ordre.
pub fn regler_veille(cible: Cible, minutes: u8) -> Result<[Trame; 3], String> {
    let cible = pour_souris(cible)?;
    if ![1, 5, 10, 15, 30, 60].contains(&minutes) {
        return Err("durée de veille inconnue".into());
    }
    let ms = (minutes as u32 * 60_000).to_le_bytes();
    Ok([Trame::nouvelle(cible, OUVRIR_VEILLE, &[]), Trame::nouvelle(cible, VEILLES[0], &ms), Trame::nouvelle(cible, VEILLES[1], &ms)])
}

/// `[longueur sur 2 octets, petit-boutiste, 0, 0, données...]`
fn avec_longueur(donnees: &[u8]) -> Vec<u8> {
    let mut t = (donnees.len() as u16).to_le_bytes().to_vec();
    t.extend_from_slice(&[0, 0]);
    t.extend_from_slice(donnees);
    t
}

// ------------------------------------------------------------------ clé : appareils appairés

/// Les quatre premières trames pour lire la liste des appareils appairés. La réponse à
/// la dernière dit combien de blocs suivent, voir [`blocs_attendus`].
pub fn demander_appareils() -> [Trame; 4] {
    [CLE_FERMER, CLE_OUVRIR, CLE_DEMANDER, CLE_LIRE].map(|c| Trame::nouvelle(Cible::Cle, c, &[CLE_APPAREILS]))
}

/// À renvoyer pour chaque bloc suivant.
pub fn appareils_bloc_suivant() -> Trame {
    Trame::nouvelle(Cible::Cle, CLE_LIRE, &[CLE_APPAREILS])
}

/// À envoyer une fois la liste lue.
pub fn fermer_appareils() -> Trame {
    Trame::nouvelle(Cible::Cle, CLE_FERMER, &[])
}

/// Nombre total de blocs de la liste, le premier compris.
pub fn blocs_attendus(premier: &[u8]) -> usize {
    premier.get(5).map_or(1, |n| (*n as usize).max(1))
}

/// Recolle les blocs de la liste : les suivants perdent leurs trois octets d'en-tête.
pub fn assembler(blocs: &[Vec<u8>]) -> Vec<u8> {
    let mut tout = blocs.first().cloned().unwrap_or_default();
    for b in blocs.iter().skip(1) {
        tout.extend_from_slice(b.get(3..).unwrap_or_default());
    }
    tout
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appaire {
    pub vid: u16,
    pub pid: u16,
    /// Place dans la clé, à donner à [`Cible::SourisParCle`].
    pub place: u8,
}

/// Lit la liste recollée. Une liste coupée ou incohérente est une erreur, jamais un
/// appareil inventé : on n'écrira qu'à une place dont on est sûr.
pub fn lire_appareils(tout: &[u8]) -> Result<Vec<Appaire>, String> {
    let coupee = || "liste d'appareils illisible".to_string();
    let nombre = *tout.get(7).ok_or_else(coupee)?;
    let mut reste = tout.get(8..).ok_or_else(coupee)?;
    let mut v = Vec::new();
    for _ in 0..nombre {
        let e = reste.get(..8).ok_or_else(coupee)?;
        v.push(Appaire {
            vid: u16::from_le_bytes([e[0], e[1]]),
            pid: u16::from_le_bytes([e[4], e[5]]),
            place: if nombre == 1 { 1 } else { e[6] },
        });
        reste = reste.get(8 + e[7] as usize..).ok_or_else(coupee)?;
    }
    Ok(v)
}

// ------------------------------------------------------------------ réponses

/// Batterie en pour cent. La souris répond en dixièmes ; 0 veut dire « pas encore connue ».
pub fn lire_batterie(reponse: &[u8]) -> Option<u8> {
    let dixiemes = u16::from_le_bytes([*reponse.get(5)?, *reponse.get(6)?]);
    (1..=1000).contains(&dixiemes).then_some((dixiemes / 10) as u8)
}

/// Ce que la clé annonce d'elle-même, sur son interface d'écoute (`backendListener`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evenement {
    /// Un bit par bouton appuyé, dans l'ordre de [`boutons`].
    Boutons(u16),
    /// La souris arrive ou s'en va.
    Presence(bool),
}

pub fn lire_evenement(d: &[u8]) -> Option<Evenement> {
    match (*d.first()?, *d.get(3)?, *d.get(4)?) {
        (_, 0x01, 0x36) => Some(Evenement::Presence(*d.get(6)? != 0)),
        (1, 0x02 | 0x05, _) => Some(Evenement::Boutons(u16::from_le_bytes([d[4], *d.get(5)?]))),
        _ => None,
    }
}

/// Version du firmware, pour affichage. Le décalage diffère entre la clé et la souris.
pub fn lire_firmware(cible: Cible, reponse: &[u8]) -> Option<String> {
    let d = if cible == Cible::Cle { 3 } else { 5 };
    let r = reponse.get(d..d + 4)?;
    Some(format!("{}.{}.{}", r[0], r[1], u16::from_le_bytes([r[2], r[3]])))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAR_CLE: Cible = Cible::SourisParCle(2);
    const CABLE: Cible = Cible::SourisEnCable;

    /// Recopie de `transfer()` en Go, indices compris : `bufferW` a un octet de plus que
    /// `bufferSize` (64 pour la clé, 512 pour la souris) et `headerSize` vaut 4.
    fn go(taille: usize, b1: u8, b3: u8, endpoint: &[u8], buffer: &[u8]) -> Vec<u8> {
        let mut w = vec![0u8; taille + 1];
        w[1] = b1;
        w[2] = 0x01;
        w[3] = b3;
        w[4..4 + endpoint.len()].copy_from_slice(endpoint);
        w[4 + endpoint.len()..4 + endpoint.len() + buffer.len()].copy_from_slice(buffer);
        w
    }

    #[test]
    fn en_tetes_comme_en_go() {
        // slipstreamV2.go : transfer(cmdDongle, cmdCommand, ...)
        assert_eq!(mode_logiciel(Cible::Cle).a_la_taille(65).unwrap(), go(64, 0, 2, &[1, 3, 0, 2], &[]));
        assert_eq!(mode_materiel(Cible::Cle).a_la_taille(65).unwrap(), go(64, 0, 2, &[1, 3, 0, 1], &[]));
        assert_eq!(battement(Cible::Cle).a_la_taille(65).unwrap(), go(64, 0, 2, &[2, 0xe1], &[]));
        // slipstreamV2.go : setDeviceLogin() passe cmdBase, pas cmdCommand
        assert_eq!(identification(Cible::Cle, [9, 8, 7, 6]).a_la_taille(65).unwrap(), go(64, 0, 1, &[0x1b, 1], &[9, 8, 7, 6]));
        // nightswordv2W.go : bufferW[1] = d.Endpoint
        assert_eq!(mode_logiciel(PAR_CLE).a_la_taille(513).unwrap(), go(512, 2, 1, &[1, 3, 0, 2], &[]));
        assert_eq!(battement(PAR_CLE).a_la_taille(513).unwrap(), go(512, 2, 1, &[0x12], &[]));
        assert_eq!(identification(PAR_CLE, [9, 8, 7, 6]).a_la_taille(513).unwrap(), go(512, 2, 1, &[0x1b, 1], &[9, 8, 7, 6]));
        // nightswordv2WU.go : bufferW[1] reste à zéro
        assert_eq!(mode_materiel(CABLE).a_la_taille(513).unwrap(), go(512, 0, 1, &[1, 3, 0, 1], &[]));
        assert_eq!(demander_batterie(CABLE).unwrap().a_la_taille(513).unwrap(), go(512, 0, 1, &[2, 0x0f], &[]));
    }

    #[test]
    fn couleurs_rangees_par_couleur_et_non_par_led() {
        let t = couleurs(PAR_CLE, [Rgb(1, 2, 3), Rgb(4, 5, 6), Rgb(7, 8, 9)]).unwrap();
        assert_eq!(t.octets(), [0, 2, 1, 1, 0x06, 0x00, 9, 0, 0, 0, /* R */ 1, 4, 7, /* V */ 2, 5, 8, /* B */ 3, 6, 9]);
        assert_eq!(ouvrir_led(PAR_CLE).unwrap().octets(), [0, 2, 1, 1, 0x0d, 0x00, 0x01]);
    }

    #[test]
    fn dpi_petit_boutiste_et_borne() {
        assert_eq!(regler_dpi(CABLE, 1600).unwrap().octets(), [0, 0, 1, 1, 0x01, 0x20, 0x00, 0x40, 0x06]);
        assert!(regler_dpi(CABLE, 100).is_ok() && regler_dpi(CABLE, 26000).is_ok());
        assert!(regler_dpi(CABLE, 99).is_err() && regler_dpi(CABLE, 26001).is_err());
    }

    #[test]
    fn boutons_normaux() {
        let [ouvrir, ecrire, fermer] = boutons(CABLE, [true; NB_BOUTONS]).unwrap();
        assert_eq!(ouvrir.octets(), [0, 0, 1, 1, 0x0d, 0x01, 0x02]);
        assert_eq!(ecrire.octets(), [0, 0, 1, 1, 0x06, 0x01, 11, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]);
        assert_eq!(fermer.octets(), [0, 0, 1, 1, 0x05, 0x01, 0x01]);
        let mut sans_clic_gauche = [true; NB_BOUTONS];
        sans_clic_gauche[0] = false;
        assert!(boutons(CABLE, sans_clic_gauche).is_err());
    }

    #[test]
    fn reglages_fins_comme_en_go() {
        for (quoi, commande) in [
            (Fin::Hauteur, [1, 6, 0]), (Fin::LignesDroites, [1, 7, 0]), (Fin::Surface, [1, 0x3c, 0]),
            (Fin::AntiOndulation, [1, 0x14, 1]), (Fin::SynchroMouvement, [1, 0x13, 1]),
        ] {
            let v = if quoi == Fin::Hauteur { 3 } else { 1 };
            assert_eq!(regler_fin(PAR_CLE, quoi, v).unwrap().a_la_taille(513).unwrap(), go(512, 2, 1, &commande, &[v]));
            assert!(regler_fin(PAR_CLE, quoi, 9).is_err() && regler_fin(Cible::Cle, quoi, v).is_err());
        }
        assert!(regler_fin(CABLE, Fin::Hauteur, 0).is_err());
        assert_eq!(regler_frequence(PAR_CLE, 4).unwrap().a_la_taille(513).unwrap(), go(512, 2, 1, &[1, 1, 0], &[4]));
        assert_eq!(regler_frequence(Cible::Cle, 7).unwrap().a_la_taille(65).unwrap(), go(64, 0, 2, &[1, 1, 0], &[7]));
        assert!(regler_frequence(CABLE, 0).is_err() && regler_frequence(CABLE, 8).is_err());
        let [a, b, c] = regler_veille(PAR_CLE, 5).unwrap(); // 300 000 ms = 0x000493E0
        assert_eq!(a.octets(), [0, 2, 1, 1, 1, 0x0d, 0, 1]);
        assert_eq!(b.octets(), [0, 2, 1, 1, 1, 0x37, 0, 0xe0, 0x93, 0x04, 0]);
        assert_eq!(c.octets(), [0, 2, 1, 1, 1, 0x0e, 0, 0xe0, 0x93, 0x04, 0]);
        assert!(regler_veille(PAR_CLE, 0).is_err());
    }

    #[test]
    fn evenements_de_la_cle() {
        assert_eq!(lire_evenement(&[1, 0, 0, 2, 0x20, 0x04]), Some(Evenement::Boutons(0x0420)));
        assert_eq!(lire_evenement(&[1, 0, 0, 2, 0, 0]), Some(Evenement::Boutons(0)));
        assert_eq!(lire_evenement(&[0, 0, 0, 1, 0x36, 0, 2, 0]), Some(Evenement::Presence(true)));
        assert_eq!(lire_evenement(&[0, 0, 0, 1, 0x36, 0, 0, 0]), Some(Evenement::Presence(false)));
        for d in [&[][..], &[1, 0, 0, 2], &[1, 0, 0, 2, 1], &[2, 0, 0, 2, 1, 0], &[0, 0, 0, 1, 0x36, 0]] {
            assert_eq!(lire_evenement(d), None, "{d:?}");
        }
    }

    #[test]
    fn pas_de_commande_de_souris_pour_la_cle() {
        assert!(couleurs(Cible::Cle, [Rgb::NOIR; 3]).is_err());
        assert!(regler_dpi(Cible::Cle, 800).is_err());
        assert!(boutons(Cible::Cle, [true; NB_BOUTONS]).is_err());
        assert!(ouvrir_led(Cible::Cle).is_err() && demander_batterie(Cible::Cle).is_err());
    }

    #[test]
    fn jamais_de_trame_coupee() {
        let t = couleurs(CABLE, [Rgb::NOIR; 3]).unwrap();
        assert!(t.a_la_taille(10).is_err());
        assert_eq!(t.a_la_taille(64).unwrap().len(), 64);
    }

    #[test]
    fn demande_de_la_liste_comme_en_go() {
        let t = demander_appareils();
        for (t, c) in t.iter().zip([[5, 1], [0x0d, 0], [9, 0], [8, 0]]) {
            assert_eq!(t.a_la_taille(65).unwrap(), go(64, 0, 2, &c, &[0x24]));
        }
        assert_eq!(fermer_appareils().octets(), [0, 0, 1, 2, 5, 1]);
        assert_eq!(appareils_bloc_suivant(), t[3]);
    }

    /// Entrée de la liste : VID, 2 octets, PID, type, longueur du numéro, numéro.
    fn entree(pid: u16, genre: u8, serie: &[u8]) -> Vec<u8> {
        let mut e = vec![0x1c, 0x1b, 0, 0, pid as u8, (pid >> 8) as u8, genre, serie.len() as u8];
        e.extend_from_slice(serie);
        e
    }

    #[test]
    fn liste_des_appareils() {
        let mut un = vec![0, 0, 0, 0, 0, 1, 0, 1];
        un.extend(entree(0x2b1c, 5, b"ABC"));
        un.resize(64, 0);
        // Un seul appareil : place 1, quel que soit le type (comme en Go).
        assert_eq!(lire_appareils(&un).unwrap(), vec![Appaire { vid: 0x1b1c, pid: 0x2b1c, place: 1 }]);

        let mut deux = vec![0, 0, 0, 0, 0, 1, 0, 2];
        deux.extend(entree(0x2b0f, 1, b"CLAVIER"));
        deux.extend(entree(0x2b1c, 2, b"SOURIS"));
        let l = lire_appareils(&deux).unwrap();
        assert_eq!((l[1].pid, l[1].place), (0x2b1c, 2));

        assert_eq!(lire_appareils(&[0; 64]).unwrap(), vec![]);
        assert!(lire_appareils(&deux[..deux.len() - 1]).is_err());
        assert!(lire_appareils(&[]).is_err());
    }

    #[test]
    fn blocs_recolles() {
        assert_eq!(blocs_attendus(&[0, 0, 0, 0, 0, 3]), 3);
        assert_eq!(blocs_attendus(&[0; 64]), 1);
        assert_eq!(assembler(&[vec![1, 2, 3, 4], vec![9, 9, 9, 5, 6]]), [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn reponses() {
        assert_eq!(lire_batterie(&[0, 0, 0, 0, 0, 0x4d, 0x03]), Some(84)); // 845 dixièmes
        assert_eq!(lire_batterie(&[0; 64]), None);
        assert_eq!(lire_batterie(&[0xff; 64]), None);
        assert_eq!(lire_batterie(&[0; 4]), None);
        let r = [0, 0, 0, 1, 2, 5, 6, 7, 0];
        assert_eq!(lire_firmware(Cible::Cle, &r).as_deref(), Some("1.2.1541"));
        assert_eq!(lire_firmware(CABLE, &r).as_deref(), Some("5.6.7"));
    }
}
