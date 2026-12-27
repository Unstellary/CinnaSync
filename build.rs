//! Met l'icône, les informations de version et le manifeste dans CinnaSync.exe.
//! D'après le `build.rs` d'OpenLinkHubWindows.

use std::path::Path;

/// Embarque les photos préparées par `outils/photos.py`. Elles ne sont pas dans le dépôt :
/// sans elles, l'appli compile et la page montre des cadres simples.
fn photos(root: &Path, out: &str) {
    let dossier = root.join("web").join("photos");
    println!("cargo:rerun-if-changed=web");
    println!("cargo:rerun-if-changed=web/photos");
    let mut noms: Vec<String> = std::fs::read_dir(&dossier)
        .map(|d| d.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".webp")).collect())
        .unwrap_or_default();
    noms.sort();
    if noms.is_empty() {
        println!("cargo:warning=pas de photos des produits : lance python outils/photos.py");
    }
    let lignes: String = noms.iter().map(|n| format!("    ({n:?}, include_bytes!({:?})),\n", dossier.join(n).display().to_string())).collect();
    std::fs::write(Path::new(out).join("photos.rs"), format!("&[\n{lignes}]")).unwrap();
}

/// Embarque le plugin Stream Deck construit par `streamdeck/construire.mjs`.
fn plugin(root: &Path, out: &str) {
    let fichier = root.join("streamdeck/sortie/com.unstellary.cinnasync.streamDeckPlugin");
    println!("cargo:rerun-if-changed={}", fichier.display());
    println!("cargo:rerun-if-changed=streamdeck/package.json");
    let version = std::fs::read_to_string(root.join("streamdeck/package.json")).ok().and_then(|t| Some(t.split("\"version\": \"").nth(1)?.split('"').next()?.to_string()));
    let code = match version.filter(|_| fichier.is_file()) {
        Some(v) => format!("Some(({v:?}, include_bytes!({:?})))", fichier.display().to_string()),
        None => {
            println!("cargo:warning=pas de plugin Stream Deck : lance pwsh -File build.ps1");
            "None".into()
        }
    };
    std::fs::write(Path::new(out).join("plugin.rs"), code).unwrap();
}

fn main() {
    for f in ["assets/CinnaSync.ico", "app.manifest", "build.rs"] {
        println!("cargo:rerun-if-changed={f}");
    }
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let root = Path::new(&root);
    let out = std::env::var("OUT_DIR").unwrap();
    photos(root, &out);
    plugin(root, &out);
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut parts: Vec<u16> = version.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    parts.resize(4, 0);
    let v = format!("{},{},{},{}", parts[0], parts[1], parts[2], parts[3]);
    // rc.exe accepte les barres obliques, ce qui évite d'échapper les barres inverses.
    let path = |p: &Path| p.display().to_string().replace('\\', "/");
    let rc = format!(
        r#"#include <winver.h>
1 ICON "{icone}"
1 24 "{manifeste}"
VS_VERSION_INFO VERSIONINFO
FILEVERSION {v}
PRODUCTVERSION {v}
FILEOS VOS_NT_WINDOWS32
FILETYPE VFT_APP
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "CinnaSync"
      VALUE "ProductName", "CinnaSync"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "CinnaSync.exe"
      VALUE "LegalCopyright", "GPL-3.0-or-later"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icone = path(&root.join("assets").join("CinnaSync.ico")),
        manifeste = path(&root.join("app.manifest")),
    );
    let rc_path = Path::new(&out).join("CinnaSync.rc");
    std::fs::write(&rc_path, rc).unwrap();
    let resultat = embed_resource::compile_for(&rc_path, ["CinnaSync"], embed_resource::NONE).manifest_required();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        // Sans les Build Tools C++, on vérifie seulement que l'appli compile.
        if resultat.is_err() {
            println!("cargo:warning=pas de compilateur de ressources : ni icône ni manifeste dans l'exe");
        }
    } else {
        resultat.unwrap();
    }
}
