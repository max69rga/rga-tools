<p align="center">
  <img src="assets/logo-rga.png" alt="RGA Informatique" width="320" />
</p>

<h1 align="center">RGA Tools</h1>

<p align="center">
  Boîte à outils technicien Windows de <b>RGA Informatique</b> : diagnostic matériel, monitoring, installation de logiciels et d'Office, nettoyage, réparation réseau et système.
</p>

<p align="center">
  <img alt="Version" src="https://img.shields.io/badge/version-4.0.0-c31a24" />
  <img alt="Plateforme" src="https://img.shields.io/badge/plateforme-Windows%2010%20%2F%2011-555" />
  <img alt="Rust" src="https://img.shields.io/badge/Rust-natif-b7410e" />
  <a href="https://github.com/max69rga/rga-tools/actions/workflows/release.yml"><img alt="Build" src="https://github.com/max69rga/rga-tools/actions/workflows/release.yml/badge.svg" /></a>
</p>

---

## Fonctionnalités

| Domaine | Contenu |
|---|---|
| **Diagnostic PC** | 4 profils (export config, rapide, long, extrême) : stress CPU / GPU / RAM, débit disques, analyse des journaux, note sur 100, rapport HTML local |
| **Monitoring** | CPU, fréquence, RAM, GPU, disques, réseau, températures CPU / GPU en temps réel, overlay au premier plan |
| **Configuration PC** | Inventaire matériel et logiciel + santé du système sur 30 jours |
| **Journaux Windows** | Lecture des journaux Système / Application / Defender, problèmes connus expliqués (écrans bleus décodés, disques, pilotes, mises à jour, réseau…) avec la marche à suivre, export CSV |
| **Outils de test** | OCCT, HWiNFO, Cinebench, diagnostic mémoire Windows, CrystalDiskInfo, FurMark, Core Temp |
| **Profils en un clic** | PC neuf, nettoyage complet, PC gaming : étapes enchaînées sans surveillance |
| **Fiche d'intervention** | Client, dossier, technicien ; actions et diagnostics notés automatiquement ; comparaison avant / après ; fiche HTML imprimable avec signatures |
| **Logiciels** | Installation silencieuse et vérifiée depuis les sites officiels (x64 / x86), winget en secours, recherche winget ; catégorie Gaming (lanceurs de jeux, optimisations Windows, pilotes NVIDIA / AMD / Intel, site du fabricant de la carte mère) |
| **Microsoft Office** | 2013 → 2024 Professional Plus via Office Deployment Tool, désinstallation propre |
| **Extensions** | Adblock Plus pour Chrome, Edge, Firefox |
| **Nettoyage** | AdwCleaner, Malwarebytes, ESET Online Scanner, Defender Offline |
| **Réseau & comptes** | Test de connectivité, réparation (DNS, Winsock, IP…), profils WiFi, identifiants Outlook |
| **Optimisation** | Point de restauration, fichiers temporaires, SFC, DISM, WinUtil |
| **Licences** | Statut et activation par clé produit (`slmgr`, `OSPP`) |

Toutes les analyses sont réalisées **localement** : aucune donnée n'est transmise.

## Installation

Télécharger la dernière version sur la page **[Releases](https://github.com/max69rga/rga-tools/releases/latest)** :

- `RGA-Tools-x.y.z-portable.exe` — exécutable unique, sans installation (idéal sur clé USB) ;
- `RGA-Tools-x.y.z-setup.exe` — installeur (raccourcis menu Démarrer / Bureau, désinstalleur).

Les deux demandent les droits administrateur au lancement (nécessaires pour les installations, les tests disque, SFC/DISM, etc.).

> Les exécutables ne sont pas signés : Windows SmartScreen peut afficher un avertissement au premier lancement (« Informations complémentaires » → « Exécuter quand même »).

## Rapports de diagnostic

Chaque diagnostic produit, dans `Bureau\Diagnostics RGA` :

- `<PC>_<profil>_<date>.html` — rapport autonome à ouvrir dans un navigateur, imprimable ;
- `<PC>_<profil>_<date>.json` — données brutes.

## Développement

Prérequis : Windows 10/11, [Rust](https://rustup.rs/) stable (toolchain MSVC) et les Build Tools Visual Studio (C++ et SDK Windows).

```powershell
cargo run                      # lancer l'application (debug, sans élévation)
cargo build --release          # exe optimisé, demande les droits administrateur : target\release\rga-tools.exe
```

Installeur local (facultatif, nécessite [NSIS](https://nsis.sourceforge.io/)) :

```powershell
makensis /DVERSION=4.0.0 installer\rga-tools.nsi
```

Outils de développement (builds debug uniquement) :

- `rga-tools --selftest <gpu|cpu|events|config|quick|all> <dossier>` : exerce le moteur sans interface et écrit un rapport d'exemple ;
- `RGA_SNAP=<dossier>` (+ `RGA_SNAP_PAGES=home,diag,…`, `RGA_SNAP_THEME=light`) : parcourt les pages et enregistre une capture PNG de chacune.

### Structure

```
src/
├─ main.rs          Point d'entrée : instance unique, test 3D (--gpu-test), fenêtre
├─ catalog.rs       Catalogue des logiciels (catalog/programs.json), Office, outils, réseau
├─ install.rs       Installation fiable : téléchargements vérifiés, suivi des installeurs, winget
├─ gaming.rs        Optimisations gaming, cartes graphiques, carte mère et BIOS
├─ intervention.rs  Fiche d'intervention (journal automatique, avant / après, fiche HTML)
├─ profiles.rs      Profils en un clic
├─ util.rs          Commandes cmd / PowerShell, téléchargements, journal, progression
├─ settings.rs      Paramètres (%APPDATA%\RGA Tools\settings.json, repris de la v3)
├─ sysinfo.rs       Inventaire matériel et contrôles de santé (CIM / WMI)
├─ monitor.rs       Capteurs temps réel (compteurs PDH natifs + LibreHardwareMonitor)
├─ lhm.rs           LibreHardwareMonitor embarqué, extrait dans %LOCALAPPDATA%
├─ stress.rs        Charge CPU multi-thread et test mémoire
├─ gpu.rs           Test 3D (wgpu : Vulkan / DirectX 12) dans un processus séparé
├─ events.rs        Journaux d'événements Windows + base de diagnostic
├─ diag.rs          Moteur de diagnostic : profils, tests, analyse, note
├─ report.rs        Rapport HTML autonome (+ QR code)
├─ share.rs         Serveur local des rapports pour smartphone
├─ updater.rs       Mises à jour via les releases GitHub
├─ actions.rs       Installations, Office, réseau, WiFi, licences, réparations
├─ overlay.rs       Overlay températures / charge (toujours au premier plan)
├─ ps/              Scripts PowerShell embarqués
└─ ui/              Interface egui : thème, composants, pages
installer/          Script NSIS de l'installeur
catalog/            Catalogue des logiciels (lu en ligne au démarrage)
```

### Mises à jour automatiques

Au démarrage, RGA Tools interroge la dernière release du dépôt public `max69rga/rga-tools` (modifiable via la variable d'environnement `RGA_UPDATE_REPO`). Si une version plus récente existe, elle est proposée (barre de titre et **Paramètres → Mises à jour**) :

- **version installée** : téléchargement de `RGA-Tools-x.y.z-setup.exe`, installation silencieuse, relance automatique ;
- **version portable** : téléchargement de `RGA-Tools-x.y.z-portable.exe`, remplacement de l'exe après fermeture, relance.

Le téléchargement est contrôlé (taille et empreinte SHA-256 fournies par GitHub).

### Catalogue des logiciels

Les cartes de l'onglet **Logiciels** viennent de [`catalog/programs.json`](catalog/programs.json). Ce fichier est intégré à l'exe ; au démarrage, RGA Tools charge aussi la version de la branche `main` sur GitHub. Pour ajouter un logiciel ou corriger un lien sans publier de nouvelle version :

1. Modifier `catalog/programs.json` et **augmenter `rev`** (les postes ne prennent un catalogue que si sa révision est plus grande).
2. Pousser sur `main`. Les postes le chargent au lancement suivant ; un fichier invalide est ignoré (catalogue précédent conservé).

Champs d'un logiciel : `id`, `name`, `group` (`essentiels`, `option`, `gaming` ou un groupe ajouté dans `groups`), `desc`, `x64` / `x86` (liens https, facultatifs), `args` (arguments silencieux), `msi`, `detect` (expression régulière du nom dans « Applications installées », sert à vérifier l'installation), `winget` / `winget_x86` (identifiants winget), `winget_first`, `color`, `initials`. Sans lien direct, l'installation passe par winget.

### Publier une version

Les exe sont compilés par **GitHub Actions** ([`.github/workflows/release.yml`](.github/workflows/release.yml)) : aucun outil n'est nécessaire en local à part Git.

1. Mettre à jour `version` dans `Cargo.toml` et ajouter une entrée `## [x.y.z]` dans `CHANGELOG.md`.
2. Commit, puis `git tag vX.Y.Z && git push origin vX.Y.Z`.
3. GitHub Actions compile le portable et l'installeur, puis publie la release avec les notes du CHANGELOG. Les postes la reçoivent au démarrage suivant.

Pour tester un build sans rien publier : onglet **Actions → Build & Release → Run workflow** ; les exe sont téléchargeables dans les artefacts de l'exécution.

## Températures

Les températures sont lues par **LibreHardwareMonitorLib** (v0.9.6, licence MPL-2.0), embarquée dans l'exe depuis `vendor/lhm` et extraite au lancement dans `%LOCALAPPDATA%\RGA Tools\lhm`.

- Carte graphique : sans prérequis (NVIDIA, AMD, Intel).
- Processeur, VRM : droits administrateur (toujours le cas avec les exe) **et** pilote **PawnIO** installé sur le PC. Le setup le propose (coché par défaut ; `/PAWNIO` en installation silencieuse) et **Paramètres** affiche son statut et l'installe en un clic. Il est téléchargé depuis son GitHub officiel et contrôlé (SHA-256).

## Antivirus

Les exe ne sont pas signés : certains antivirus (Norton, Defender…) peuvent les bloquer par manque de réputation ou par heuristique (accès matériel, scripts PowerShell, mots de passe WiFi…). RGA Tools n'utilise aucune commande encodée : tous les scripts PowerShell sont lisibles dans `%TEMP%\RGATools\ps`.

En cas de quarantaine : restaurer le fichier et l'exclure, puis signaler le faux positif :
- Norton : https://submit.norton.com (type *False Positive*) ;
- Microsoft Defender : https://www.microsoft.com/wdsi/filesubmission (*Software developer*).

## Notes

- Le score GPU provient d'un test 3D maison (wgpu) : il sert à comparer un même PC dans le temps (détection de bridage thermique), pas à se comparer à d'autres benchmarks.
- Depuis la version 4.0 (moteur Rust), les scores CPU et GPU ne sont pas comparables à ceux des rapports 3.x.

---

© RGA Informatique. Composants tiers : LibreHardwareMonitorLib (MPL-2.0, voir `vendor/lhm/LICENSE.txt`).
