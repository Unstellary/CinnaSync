<#
.SYNOPSIS
    Compile CinnaSync. D'après le build.ps1 d'OpenLinkHubWindows.
.EXAMPLE
    pwsh -File build.ps1            # tests, puis dist\CinnaSync.exe (mode démo)
    pwsh -File build.ps1 -Diag      # tests, puis dist\CinnaSync-diag.exe et son zip
#>
param([switch]$Diag, [switch]$SansTests)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

# Sans les Build Tools C++, Rust (chaîne gnu) a besoin d'un dlltool : c'est llvm-ar, livré
# avec Rust (composant llvm-tools), sous un autre nom.
$hote = ((rustc -vV) -match '^host:') -replace '^host: ', ''
if ($hote -like '*-gnu') {
    $outil = Join-Path $PSScriptRoot '.outils\dlltool.exe'
    if (-not (Test-Path $outil)) {
        New-Item -ItemType Directory -Force .outils | Out-Null
        Copy-Item (Join-Path (rustc --print sysroot) "lib\rustlib\$hote\bin\llvm-ar.exe") $outil
    }
    $env:Path = "$(Split-Path $outil);$env:Path"
}

function Lancer { cargo @args; if ($LASTEXITCODE -ne 0) { throw "cargo $args a échoué" } }

$gnu = $hote -like '*-gnu'

# Le plugin Stream Deck, que l'appli embarque. Il demande Node.js ; sans lui, l'appli compile
# quand même, sans le bouton d'installation.
if (-not $Diag -and (Get-Command npm -ErrorAction SilentlyContinue)) {
    Push-Location streamdeck
    try {
        if (-not (Test-Path node_modules)) { npm ci --ignore-scripts; if ($LASTEXITCODE) { throw 'npm ci a échoué' } }
        npm run -s verifier; if ($LASTEXITCODE) { throw 'Le plugin Stream Deck a une erreur' }
        node construire.mjs | Out-Null; if ($LASTEXITCODE) { throw 'Le plugin Stream Deck ne se construit pas' }
    } finally { Pop-Location }
}

# Avec la chaîne gnu, l'exe de l'appli plante au démarrage (table des imports incomplète,
# voir ETAT.md) : on teste le coeur et on vérifie seulement que l'appli compile.
if (-not $SansTests) {
    if ($gnu) { Lancer test --locked -p cinnasync-core -p cinnasync-diag; Lancer check --locked -p cinnasync }
    else { Lancer test --locked --workspace }
}

if ($Diag) {
    # SDK iCUE 4.0.84 de Corsair, à télécharger à part : https://github.com/CorsairOfficial/cue-sdk/releases
    $dll = '..\thirdparty\icuesdk\x\iCUESDK\redist\x64\iCUESDK.x64_2019.dll'
    if (-not (Test-Path $dll)) { throw "DLL du SDK iCUE introuvable : $dll" }
    Lancer build --locked --release -p cinnasync-diag
    New-Item -ItemType Directory -Force dist | Out-Null
    Copy-Item target\release\CinnaSync-diag.exe, $dll dist -Force
    Get-Content diag\LISEZ-MOI.txt | Set-Content dist\LISEZ-MOI.txt -Encoding utf8BOM
    Compress-Archive dist\CinnaSync-diag.exe, dist\iCUESDK.x64_2019.dll, dist\LISEZ-MOI.txt dist\CinnaSync-diag.zip -Force
    Get-Item dist\CinnaSync-diag.*
} elseif ($gnu) {
    Write-Host "`nL'appli a besoin des Build Tools C++ (accord de Luc nécessaire) :" -ForegroundColor Yellow
    Write-Host '  winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"'
    Write-Host '  rustup toolchain install stable-x86_64-pc-windows-msvc'
    Write-Host '  rustup override set stable-x86_64-pc-windows-msvc   # dans ce dossier seulement'
} else {
    Lancer build --locked --release -p cinnasync
    New-Item -ItemType Directory -Force dist | Out-Null
    Copy-Item target\release\CinnaSync.exe dist -Force
    Get-Item dist\CinnaSync.exe
}
