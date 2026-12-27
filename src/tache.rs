//! La tâche planifiée qui allume la RAM sans redemander l'accord de Windows (accord de Luc du
//! 27/12/2026, pour la RAM seulement).
//!
//! Elle n'a aucun déclencheur : seul CinnaSync la lance, avec le numéro de son canal. Elle ne
//! peut lancer qu'une chose, la copie rangée dans Program Files. Sans droits administrateur, on
//! peut la lancer et la lire, pas la changer. Elle s'installe et se retire par un clic.

use std::path::Path;
use windows::core::{Result, BSTR, HRESULT};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::TaskScheduler::{ITaskFolder, ITaskService, TaskScheduler, TASK_CREATE, TASK_CREATION, TASK_DONT_ADD_PRINCIPAL_ACE, TASK_LOGON_INTERACTIVE_TOKEN};
use windows::Win32::System::Variant::VARIANT;

const NOM: &str = "CinnaSync RAM";
/// Premier et seul mot que la copie accepte de la tâche, avant le numéro du canal.
pub const OPTION: &str = "--ram-auto";

/// La racine du planificateur. À appeler depuis un fil à soi, jamais celui de la fenêtre.
fn dossier() -> Result<ITaskFolder> {
    unsafe {
        // Déjà fait sur ce fil : sans importance.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let rien = VARIANT::default();
        s.Connect(&rien, &rien, &rien, &rien)?;
        s.GetFolder(&BSTR::from("\\"))
    }
}

pub fn existe() -> bool {
    dossier().and_then(|d| unsafe { d.GetTask(&BSTR::from(NOM)) }).is_ok()
}

pub fn lancer(numero: u64) -> Result<()> {
    unsafe { dossier()?.GetTask(&BSTR::from(NOM))?.Run(&VARIANT::from(numero.to_string().as_str())).map(|_| ()) }
}

/// Demande les droits administrateur. `sid` : l'utilisateur pour qui elle tourne.
pub fn poser(exe: &Path, sid: &str) -> Result<()> {
    // Repartir de zéro : une tâche du même nom garderait ses anciens droits d'accès.
    retirer()?;
    enregistrer(exe, sid, TASK_CREATION(TASK_CREATE.0 | TASK_DONT_ADD_PRINCIPAL_ACE.0))
}

pub fn retirer() -> Result<()> {
    let absente = |e: &windows::core::Error| [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].iter().any(|c| e.code() == HRESULT::from_win32(c.0));
    match dossier().and_then(|d| unsafe { d.DeleteTask(&BSTR::from(NOM), 0) }) {
        Err(e) if !absente(&e) => Err(e),
        _ => Ok(()),
    }
}

/// Administrateurs et Windows : tout. L'utilisateur : lire et lancer.
fn droits(sid: &str) -> String {
    format!("O:BAG:BAD:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;FRFX;;;{sid})")
}

fn enregistrer(exe: &Path, sid: &str, comment: TASK_CREATION) -> Result<()> {
    let rien = VARIANT::default();
    let nom = BSTR::from(NOM);
    unsafe { dossier()?.RegisterTask(&nom, &BSTR::from(definition(exe, sid)), comment.0, &rien, &rien, TASK_LOGON_INTERACTIVE_TOKEN, &VARIANT::from(droits(sid).as_str())).map(|_| ()) }
}

fn definition(exe: &Path, sid: &str) -> String {
    let propre = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Author>CinnaSync</Author><Description>Donne ses couleurs à la RAM, à la demande de CinnaSync. Se retire dans CinnaSync, page RAM.</Description></RegistrationInfo>
  <Principals><Principal id="moi"><UserId>{}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="moi"><Exec><Command>"{}"</Command><Arguments>{OPTION} $(Arg0)</Arguments></Exec></Actions>
</Task>"#,
        propre(sid),
        propre(&exe.display().to_string())
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::TaskScheduler::TASK_VALIDATE_ONLY;

    /// Windows relit la définition sans rien installer.
    #[test]
    fn windows_accepte_la_definition() {
        let sid = crate::canal::mon_sid().unwrap();
        let exe = Path::new(r"C:\Program Files\CinnaSync\R&D <x>.exe");
        // Une simple relecture ne rend pas de tâche : « erreur 0 » veut dire que tout va bien.
        let d = definition(exe, &sid);
        let relire = |xml: &str| unsafe {
            let rien = VARIANT::default();
            dossier().unwrap().RegisterTask(&BSTR::from("CinnaSync essai"), &BSTR::from(xml), TASK_VALIDATE_ONLY.0, &rien, &rien, TASK_LOGON_INTERACTIVE_TOKEN, &rien).err().map_or(0, |e| e.code().0)
        };
        assert_eq!(relire(&d), 0);
        assert_ne!(relire(&d.replace("Priority", "Priorite")), 0);
        assert!(!d.contains("<Triggers>") && d.contains("--ram-auto $(Arg0)</Arguments>") && d.contains("R&amp;D"));
    }

    #[test]
    fn sans_droits_on_peut_la_lancer_mais_pas_la_changer() {
        use windows_sys::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
        let droits = droits(&crate::canal::mon_sid().unwrap());
        let texte: Vec<u16> = droits.encode_utf16().chain([0]).collect();
        let mut d = std::ptr::null_mut();
        assert_ne!(unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(texte.as_ptr(), SDDL_REVISION_1, &mut d, std::ptr::null_mut()) }, 0);
        assert!(droits.contains("(A;;FRFX;;;S-1-5-") && !droits.contains("FW"));
    }
}
