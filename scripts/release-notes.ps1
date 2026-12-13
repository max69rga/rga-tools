# Affiche les notes de release de la version courante (extraites de CHANGELOG.md).
# Utilisé par GitHub Actions : pwsh scripts/release-notes.ps1 > notes.md
$root = Split-Path $PSScriptRoot -Parent
$v = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$log = (Get-Content (Join-Path $root 'CHANGELOG.md') -Raw -Encoding UTF8) -replace "`r", ''
$m = [regex]::Match($log, "## \[$([regex]::Escape($v))\][^\n]*\n([\s\S]*?)(?=\n## \[|$)")
if (-not $m.Success) { Write-Error "Pas d'entrée $v dans CHANGELOG.md"; exit 1 }
@"
$($m.Groups[1].Value.Trim())

---
**Téléchargements**
- ``RGA-Tools-$v-portable.exe`` : exécutable unique, sans installation
- ``RGA-Tools-$v-setup.exe`` : installeur

Les versions déjà installées proposent automatiquement cette mise à jour au démarrage.
"@
