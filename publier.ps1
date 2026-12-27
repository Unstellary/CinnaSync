<#
.SYNOPSIS
    Publie la version de Cargo.toml sur GitHub. L'appli installée se met à jour toute seule.
.EXAMPLE
    pwsh -File publier.ps1 -Notes "Ce qui change, en une phrase"
#>
param([Parameter(Mandatory)][string]$Notes)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$depot = 'Unstellary/CinnaSync'
$version = ([regex]'(?m)^version = "(\d+\.\d+\.\d+)"').Match((Get-Content Cargo.toml -Raw)).Groups[1].Value
if (git status --porcelain) { throw 'Des fichiers ne sont pas commités.' }
git fetch -q; if ((git rev-parse HEAD) -ne (git rev-parse '@{u}')) { throw 'Le dernier commit n''est pas poussé.' }
# L'exe contient les photos de Corsair : la publication doit rester privée.
if ((gh repo view $depot --json visibility -q .visibility) -ne 'PRIVATE') { throw 'Le dépôt n''est plus privé : publication arrêtée.' }
if (-not (Test-Path web\photos\k100.webp)) { throw 'Photos absentes : lance python outils/photos.py' }
if (-not (Get-Command npm -ErrorAction SilentlyContinue)) { throw 'Node.js absent : l''appli partirait sans le plugin Stream Deck.' }
gh release view "v$version" -R $depot *> $null
if ($LASTEXITCODE -eq 0) { throw "La version $version existe déjà : augmente-la dans Cargo.toml." }
& .\build.ps1
gh release create "v$version" dist\CinnaSync.exe -R $depot --target (git rev-parse HEAD) --title "CinnaSync $version" --notes $Notes
if ($LASTEXITCODE -ne 0) { throw 'La publication a échoué.' }
