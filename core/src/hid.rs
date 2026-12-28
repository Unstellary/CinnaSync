//! Inventaire des interfaces HID Corsair, en **lecture seule**.
//!
//! Les appareils sont ouverts avec un accès nul (`dwDesiredAccess = 0`) : Windows laisse
//! alors lire la description des rapports, mais refuse toute lecture ou écriture de
//! rapport. Rien ne peut donc être envoyé à un appareil par ce module.
//!
//! Le hub iCUE LINK et ses écrans ne sont même pas ouverts : ce qu'on en dit vient du
//! registre Plug and Play de Windows.

use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_PropertyW,
    CM_Locate_DevNodeW, CM_GET_DEVICE_INTERFACE_LIST_FLAGS, CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_BUFFER_SMALL, CR_SUCCESS,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetHidGuid, HidD_GetManufacturerString, HidD_GetPreparsedData, HidD_GetProductString, HidP_GetButtonCaps,
    HidP_GetCaps, HidP_GetValueCaps, HidP_Input, HidP_Output, HIDP_BUTTON_CAPS, HIDP_CAPS, HIDP_REPORT_TYPE, HIDP_STATUS_SUCCESS,
    HIDP_VALUE_CAPS, PHIDP_PREPARSED_DATA,
};
use windows_sys::Win32::Devices::Properties::{DEVPKEY_Device_HardwareIds, DEVPKEY_Device_InstanceId};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, DEVPROPKEY, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};

pub const VID_CORSAIR: u16 = 0x1b1c;
/// Clé SLIPSTREAM v2 (OpenLinkHub `slipstreamV2`, PID 11035).
pub const PID_CLE: u16 = 0x2b1b;
/// Nightsword v2 en câble (OpenLinkHub `nightswordv2WU`, PID 11036).
pub const PID_NIGHTSWORD: u16 = 0x2b1c;

/// Jamais ouverts, même en lecture : hub iCUE LINK, écran de pompe, écran XD5.
const PROTEGES: &[(u16, &str)] =
    &[(0x0c3f, "Hub iCUE LINK"), (0x0c4e, "Écran de pompe iCUE LINK"), (0x0c43, "Écran XD5 ELITE")];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rapports {
    pub usage_page: u16,
    pub usage: u16,
    /// Tailles en octets, numéro de rapport compris, telles que Windows les exige.
    pub entree: u16,
    pub sortie: u16,
    pub fonction: u16,
    pub ids_entree: Vec<u8>,
    pub ids_sortie: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct Interface {
    /// Adresse Windows de l'interface.
    pub chemin: String,
    pub vid: u16,
    pub pid: u16,
    /// Numéro d'interface USB (`mi_XX`) et de collection HID (`colXX`), s'ils existent.
    pub interface: Option<u8>,
    pub collection: Option<u8>,
    /// Usage lu dans les identifiants Plug and Play, sans ouvrir l'appareil.
    pub usage_pnp: Option<(u16, u16)>,
    pub fabricant: String,
    pub produit: String,
    pub rapports: Option<Rapports>,
    pub remarque: Option<String>,
}

impl Interface {
    pub fn protege(&self) -> Option<&'static str> {
        nom_protege(self.pid)
    }
}

pub fn nom_protege(pid: u16) -> Option<&'static str> {
    PROTEGES.iter().find(|(p, _)| *p == pid).map(|(_, n)| *n)
}

/// Résultat de l'inventaire. `total` compte toutes les interfaces HID du PC, pour
/// distinguer « pas de Corsair » d'un inventaire qui n'a rien pu lire.
#[derive(Debug, Default)]
pub struct Inventaire {
    pub total: usize,
    pub corsair: Vec<Interface>,
}

pub fn inventaire() -> Result<Inventaire, String> {
    let chemins = chemins_hid(CM_GET_DEVICE_INTERFACE_LIST_PRESENT)?;
    let mut corsair: Vec<Interface> = chemins.iter().filter_map(|c| decrire(c)).collect();
    corsair.sort_by_key(|i| (i.pid, i.interface, i.collection));
    Ok(Inventaire { total: chemins.len(), corsair })
}

/// Les numéros des appareils Corsair branchés, sans rien ouvrir : peut se demander souvent.
pub fn branches() -> Vec<u16> {
    let chemins = chemins_hid(CM_GET_DEVICE_INTERFACE_LIST_PRESENT).unwrap_or_default();
    let mut v: Vec<u16> = chemins.iter().filter_map(|c| vid_pid(c)).filter(|(v, _)| *v == VID_CORSAIR).map(|(_, p)| p).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Les appareils d'Elgato. Sans rien ouvrir s'il n'y en a pas : peut se demander souvent.
pub fn elgato() -> Result<Vec<Interface>, String> {
    let vid_elgato = crate::streamdeck::VID_ELGATO;
    let v = chemins_hid(CM_GET_DEVICE_INTERFACE_LIST_PRESENT)?;
    Ok(v.into_iter()
        .filter_map(|chemin| {
            let (vid, pid) = vid_pid(&chemin).filter(|(v, _)| *v == vid_elgato)?;
            let mut i = Interface { vid, pid, ..Interface::default() };
            lire_description(&chemin, &mut i);
            Some(Interface { chemin, ..i })
        })
        .collect())
}

fn decrire(chemin: &str) -> Option<Interface> {
    let (vid, pid) = vid_pid(chemin)?;
    if vid != VID_CORSAIR {
        return None;
    }
    let mut i = Interface {
        chemin: chemin.to_string(),
        vid,
        pid,
        interface: champ_hex(chemin, "&mi_"),
        collection: champ_hex(chemin, "&col"),
        usage_pnp: identifiants_materiels(chemin).iter().find_map(|id| usage_pnp(id)),
        ..Interface::default()
    };
    if let Some(nom) = i.protege() {
        i.produit = nom.to_string();
        i.remarque = Some("non ouvert, par sécurité".into());
        return Some(i);
    }
    lire_description(chemin, &mut i);
    Some(i)
}

// ------------------------------------------------------------------ lecture des noms

/// VID et PID d'un chemin d'interface, en USB (`vid_1b1c&pid_2b1b`) ou en Bluetooth
/// (`vid&021b1c_pid&2b1c`, les deux premiers chiffres étant le type de fabricant).
pub fn vid_pid(chemin: &str) -> Option<(u16, u16)> {
    let c = chemin.to_ascii_lowercase();
    let quatre = |s: &str| s.get(..4).and_then(|h| u16::from_str_radix(h, 16).ok());
    if let Some(p) = c.find("vid_") {
        let vid = quatre(&c[p + 4..])?;
        let q = c.find("pid_")?;
        return Some((vid, quatre(&c[q + 4..])?));
    }
    let apres = &c[c.find("vid&")? + 4..];
    let chiffres = apres.find(|x: char| !x.is_ascii_hexdigit()).unwrap_or(apres.len());
    let vid = quatre(apres.get(chiffres.checked_sub(4)?..chiffres)?)?;
    let q = c.find("pid&")?;
    Some((vid, quatre(&c[q + 4..])?))
}

fn champ_hex(chemin: &str, cle: &str) -> Option<u8> {
    let c = chemin.to_ascii_lowercase();
    let p = c.find(cle)? + cle.len();
    u8::from_str_radix(c.get(p..p + 2)?, 16).ok()
}

/// `HID\VID_1B1C&UP:FF42_U:0001` -> (0xFF42, 0x0001)
pub fn usage_pnp(id: &str) -> Option<(u16, u16)> {
    let id = id.to_ascii_uppercase();
    let hex = |s: &str| s.get(..4).and_then(|h| u16::from_str_radix(h, 16).ok());
    let p = id.find("UP:")?;
    let q = id.find("_U:")?;
    Some((hex(&id[p + 3..])?, hex(&id[q + 3..])?))
}

// ------------------------------------------------------------------ appels Windows

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn texte(b: &[u16]) -> String {
    let fin = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    String::from_utf16_lossy(&b[..fin]).trim().to_string()
}

fn liste(b: &[u16]) -> Vec<String> {
    b.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

fn chemins_hid(lesquels: CM_GET_DEVICE_INTERFACE_LIST_FLAGS) -> Result<Vec<String>, String> {
    unsafe {
        let mut guid: GUID = std::mem::zeroed();
        HidD_GetHidGuid(&mut guid);
        // La liste peut grandir entre les deux appels si on branche un appareil.
        for _ in 0..5 {
            let mut n = 0u32;
            let r = CM_Get_Device_Interface_List_SizeW(&mut n, &guid, null(), lesquels);
            if r != CR_SUCCESS {
                return Err(format!("Windows ne donne pas la liste des appareils (code {r})"));
            }
            let mut b = vec![0u16; n as usize + 1];
            let r = CM_Get_Device_Interface_ListW(&guid, null(), b.as_mut_ptr(), b.len() as u32, lesquels);
            match r {
                CR_SUCCESS => return Ok(liste(&b)),
                CR_BUFFER_SMALL => continue,
                r => return Err(format!("Windows ne donne pas la liste des appareils (code {r})")),
            }
        }
        Err("la liste des appareils change sans arrêt".into())
    }
}

fn identifiants_materiels(chemin: &str) -> Vec<String> {
    unsafe {
        let chemin = wide(chemin);
        let mut instance = [0u16; 512];
        let mut taille = std::mem::size_of_val(&instance) as u32;
        let mut genre = 0u32;
        let cle: DEVPROPKEY = DEVPKEY_Device_InstanceId;
        if CM_Get_Device_Interface_PropertyW(chemin.as_ptr(), &cle, &mut genre, instance.as_mut_ptr().cast(), &mut taille, 0) != CR_SUCCESS {
            return Vec::new();
        }
        let mut noeud = 0u32;
        if CM_Locate_DevNodeW(&mut noeud, instance.as_ptr(), 0) != CR_SUCCESS {
            return Vec::new();
        }
        let mut ids = [0u16; 2048];
        let mut taille = std::mem::size_of_val(&ids) as u32;
        let cle: DEVPROPKEY = DEVPKEY_Device_HardwareIds;
        if CM_Get_DevNode_PropertyW(noeud, &cle, &mut genre, ids.as_mut_ptr().cast(), &mut taille, 0) != CR_SUCCESS {
            return Vec::new();
        }
        liste(&ids[..taille as usize / 2])
    }
}

struct Poignee(HANDLE);
impl Drop for Poignee {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

struct Preparees(PHIDP_PREPARSED_DATA);
impl Drop for Preparees {
    fn drop(&mut self) {
        unsafe { HidD_FreePreparsedData(self.0) };
    }
}

fn lire_description(chemin: &str, i: &mut Interface) {
    const AUCUN_ACCES: u32 = 0;
    unsafe {
        let h = CreateFileW(wide(chemin).as_ptr(), AUCUN_ACCES, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut());
        if h == INVALID_HANDLE_VALUE {
            i.remarque = Some(format!("description illisible (erreur Windows {})", GetLastError()));
            return;
        }
        let h = Poignee(h);
        let mut nom = [0u16; 127];
        let taille = std::mem::size_of_val(&nom) as u32;
        if HidD_GetProductString(h.0, nom.as_mut_ptr().cast(), taille) {
            i.produit = texte(&nom);
        }
        nom.fill(0);
        if HidD_GetManufacturerString(h.0, nom.as_mut_ptr().cast(), taille) {
            i.fabricant = texte(&nom);
        }
        let mut p: PHIDP_PREPARSED_DATA = std::mem::zeroed();
        if !HidD_GetPreparsedData(h.0, &mut p) {
            i.remarque = Some(format!("rapports illisibles (erreur Windows {})", GetLastError()));
            return;
        }
        let p = Preparees(p);
        let mut caps = HIDP_CAPS::default();
        if HidP_GetCaps(p.0, &mut caps) != HIDP_STATUS_SUCCESS {
            i.remarque = Some("rapports illisibles".into());
            return;
        }
        i.rapports = Some(Rapports {
            usage_page: caps.UsagePage,
            usage: caps.Usage,
            entree: caps.InputReportByteLength,
            sortie: caps.OutputReportByteLength,
            fonction: caps.FeatureReportByteLength,
            ids_entree: ids_rapports(p.0, HidP_Input, caps.NumberInputButtonCaps, caps.NumberInputValueCaps),
            ids_sortie: ids_rapports(p.0, HidP_Output, caps.NumberOutputButtonCaps, caps.NumberOutputValueCaps),
        });
    }
}

unsafe fn ids_rapports(p: PHIDP_PREPARSED_DATA, genre: HIDP_REPORT_TYPE, boutons: u16, valeurs: u16) -> Vec<u8> {
    let mut ids = Vec::new();
    if boutons > 0 {
        let mut n = boutons;
        let mut c = vec![HIDP_BUTTON_CAPS::default(); n as usize];
        if HidP_GetButtonCaps(genre, c.as_mut_ptr(), &mut n, p) == HIDP_STATUS_SUCCESS {
            ids.extend(c[..n as usize].iter().map(|x| x.ReportID));
        }
    }
    if valeurs > 0 {
        let mut n = valeurs;
        let mut c = vec![HIDP_VALUE_CAPS::default(); n as usize];
        if HidP_GetValueCaps(genre, c.as_mut_ptr(), &mut n, p) == HIDP_STATUS_SUCCESS {
            ids.extend(c[..n as usize].iter().map(|x| x.ReportID));
        }
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chemin_usb() {
        let c = r"\\?\hid#vid_1b1c&pid_2b1b&mi_01&col02#8&1f2e3d4c&0&0001#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(vid_pid(c), Some((VID_CORSAIR, PID_CLE)));
        assert_eq!(champ_hex(c, "&mi_"), Some(1));
        assert_eq!(champ_hex(c, "&col"), Some(2));
    }

    #[test]
    fn chemin_bluetooth() {
        let c = r"\\?\hid#{00001812-0000-1000-8000-00805f9b34fb}_dev_vid&021b1c_pid&2b1c_rev&0100_aabbccddeeff&col01#9&1#{4d1e55b2}";
        assert_eq!(vid_pid(c), Some((VID_CORSAIR, PID_NIGHTSWORD)));
    }

    #[test]
    fn chemins_sans_vid() {
        assert_eq!(vid_pid(r"\\?\hid#convertedDevice&col01#5&1#{4d1e55b2}"), None);
        assert_eq!(vid_pid(r"\\?\hid#vid_1b"), None);
        assert_eq!(vid_pid("vid&1c_pid&2b1c"), None);
    }

    #[test]
    fn usage_dans_les_identifiants() {
        assert_eq!(usage_pnp(r"HID\VID_1B1C&UP:FF42_U:0001"), Some((0xff42, 1)));
        assert_eq!(usage_pnp("HID_DEVICE_SYSTEM_MOUSE"), None);
    }

    #[test]
    fn le_hub_est_protege_la_souris_non() {
        assert!(nom_protege(0x0c3f).is_some());
        assert!(nom_protege(PID_CLE).is_none() && nom_protege(PID_NIGHTSWORD).is_none());
    }

    /// Passe sur n'importe quel PC : la description de chaque interface présente se lit sans
    /// plantage. `cargo test -- --nocapture description` pour voir le détail.
    #[test]
    fn description_reelle() {
        for c in chemins_hid(CM_GET_DEVICE_INTERFACE_LIST_PRESENT).unwrap() {
            let mut i = Interface::default();
            lire_description(&c, &mut i);
            println!("{:?} pnp {:?} {:?} {:?}", vid_pid(&c), identifiants_materiels(&c).iter().find_map(|x| usage_pnp(x)), i.rapports, i.remarque);
        }
    }

    /// Tout appareil USB déjà branché un jour doit donner un VID et un PID.
    #[test]
    fn appareils_debranches_aussi() {
        use windows_sys::Win32::Devices::DeviceAndDriverInstallation::CM_GET_DEVICE_INTERFACE_LIST_ALL_DEVICES;
        for c in chemins_hid(CM_GET_DEVICE_INTERFACE_LIST_ALL_DEVICES).unwrap() {
            println!("{:04x?} mi {:?} col {:?}  {c}", vid_pid(&c), champ_hex(&c, "&mi_"), champ_hex(&c, "&col"));
            if c.to_ascii_lowercase().contains("hid#vid_") {
                assert!(vid_pid(&c).is_some(), "{c}");
            }
        }
    }

    /// Passe sur n'importe quel PC : l'inventaire répond, sans exiger d'appareil Corsair.
    #[test]
    fn inventaire_reel() {
        assert!(inventaire().is_ok());
    }
}
