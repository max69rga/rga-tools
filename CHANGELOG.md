# Historique des versions

Format inspiré de [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/), versions selon [SemVer](https://semver.org/lang/fr/).

## [4.2.1] — 2026-12-29

### Corrigé
- **Mise à jour de la version portable** : des fenêtres « timeout /t 1 /nobreak » s'ouvraient en boucle et la mise à jour échouait. L'exe est maintenant remplacé directement par l'application, sans script ni fenêtre, et l'ancienne version est conservée en cas d'échec. Depuis une version portable 4.0.0 à 4.2.0, téléchargez cette version à la main une dernière fois.

## [4.2.0] — 2026-12-29

### Ajouté
- **Pilote de capteurs PawnIO proposé par l'installeur** (coché par défaut) : la température du processeur est disponible dès le premier lancement. La mise à jour automatique n'ajoute pas le pilote d'elle-même ; en installation silencieuse, ajouter `/PAWNIO`.

### Modifié
- Depuis l'application, PawnIO s'installe en un clic, sans assistant à suivre. Le fichier téléchargé est contrôlé avec l'empreinte SHA-256 officielle.

### Corrigé
- **Office** : l'outil d'installation est récupéré directement sur les serveurs Microsoft, toujours dans sa dernière version et avec contrôle de sa signature. RGA Tools ne cherche plus un `setup.exe` extrait en local, et aucun fichier resté d'une installation précédente n'est réutilisé.
- Le relevé des capteurs indique maintenant la version de PawnIO installée.

## [4.1.1] — 2026-12-15

### Corrigé
- **RGA Tools ne démarrait pas sur certains PC** (« VCRUNTIME140.dll est introuvable ») : les versions 4.0.0 et 4.1.0 avaient besoin du runtime Visual C++, absent d'un Windows neuf. Il est maintenant intégré à l'exe, rien n'est à installer. Sur un PC bloqué, téléchargez et lancez le setup 4.1.1 : la mise à jour automatique ne peut pas s'y faire, puisque l'application ne s'ouvre pas.

## [4.1.0] — 2026-12-14

### Ajouté
- **Fiche d'intervention** (bouton « Démarrer une intervention » en haut, ou Ctrl+I) : client, n° de dossier, technicien. Chaque résultat d'action réalisé ensuite (installations, nettoyage, réparations, optimisations) et chaque diagnostic sont notés automatiquement. La fiche HTML imprimable (PDF) reprend le PC, les travaux, les diagnostics, les observations et deux cadres de signature. Elle est enregistrée à chaque changement et reprise si RGA Tools est fermé en cours de route.
- **Profils en un clic** sur l'accueil : « PC neuf ou réinstallé », « Nettoyage complet » et « PC gaming ». Les étapes (point de restauration, logiciels, nettoyage, SFC, optimisations, diagnostics) s'enchaînent sans surveillance, après une confirmation qui les liste avec la durée indicative.
- **Avant / après** : la fiche compare le premier et le dernier diagnostic de l'intervention (note, problèmes, températures, scores, espace libre, programmes au démarrage) et indique l'espace libéré par le nettoyage. Le tableau est aussi visible dans l'application.
- **Catégorie Gaming** dans Logiciels : Steam, Discord, Epic Games, EA app, Ubisoft Connect, Battle.net, GOG Galaxy, MSI Afterburner, Visual C++ et Display Driver Uninstaller.
- **Optimisations gaming** : Mode Jeu, arrêt de l'enregistrement en arrière-plan, planification GPU matérielle, plan d'alimentation Performances optimales, accélération de la souris. État actuel affiché, retour aux réglages Windows en un clic.
- **Pilotes graphiques** : cartes NVIDIA, AMD et Intel détectées avec la version et l'âge du pilote, et lien vers la page de mise à jour officielle.
- **Carte mère et BIOS** : modèle et version du BIOS détectés, ouverture de la page de support du fabricant (ASUS, MSI, Gigabyte, ASRock ; Dell avec le numéro de série, HP, Lenovo, Acer pour les PC de marque).
- **Recherche winget** en bas de Logiciels : tout logiciel du dépôt winget de Microsoft peut être installé en silence.

### Modifié
- **Catalogue des logiciels en ligne** (`catalog/programs.json`) : RGA Tools charge la dernière version publiée sur GitHub au démarrage. Ajouter un logiciel ou corriger un lien ne demande plus de nouvelle version.
- **winget en secours** : si le téléchargement officiel ou l'installation échoue, RGA Tools réessaie avec winget. Adobe Reader passe d'abord par winget (toujours la dernière version).

## [4.0.0] — 2026-12-14

### Modifié
- **Application entièrement réécrite en Rust** (interface native egui, plus d'Electron) : un seul exe d'environ 28 Mo (capteurs LibreHardwareMonitor inclus), démarrage quasi instantané. Toutes les fonctions de la 3.4.6 sont reprises à l'identique : diagnostic et rapport HTML (avec QR code), monitoring et overlay, configuration, journaux Windows, outils, logiciels, Office, extensions, nettoyage, réseau & comptes, optimisation, licences, paramètres et mises à jour.
- Compteurs système lus directement par l'API Windows (PDH) ; températures toujours via LibreHardwareMonitor et PawnIO.
- **Test 3D** en wgpu (Vulkan / DirectX 12) dans un processus séparé : un plantage du pilote graphique reste détecté sans fermer RGA Tools.
- Les paramètres de la 3.x sont conservés. La mise à jour depuis la 3.4.6 se fait comme d'habitude : l'installeur supprime l'ancienne version Electron puis installe la nouvelle au même endroit.
- **Installation des logiciels fiabilisée** : chaque installeur est suivi jusqu'à la fin de tous ses sous-processus, l'installation attend que Windows Installer soit libre, et le résultat est vérifié dans les applications installées (second essai sinon). Téléchargements contrôlés (taille, signature, 3 tentatives) et faits 3 par 3 pendant les installations.
- Chaque carte de l'onglet Logiciels affiche l'état réel du PC (« Déjà installé · version » ou « Non installé »), puis le résultat de l'installation.
- WinRAR (en français), VLC et OnlyOffice s'installent toujours dans leur dernière version ; OnlyOffice est installé sans aucune fenêtre.
- Ergonomie : barre d'action fixe dans Logiciels et Réseau, lectures en arrière-plan qui ne bloquent plus les autres actions, raccourcis clavier (Ctrl+1…0, Ctrl+Tab, F5, Ctrl+J), listés dans Paramètres.

### Ajouté
- Onglet Extensions : page de recherche RGA Informatique (ouvrir la page ou copier le lien).

### À noter
- Les scores CPU et GPU des rapports 4.x ne sont pas comparables à ceux des rapports 3.x (moteurs de test différents).

## [3.4.6] — 2026-11-26

### Corrigé
- **QR code du rapport qui ne s'ouvrait pas sur le smartphone** : le pare-feu Windows bloquait la connexion. RGA Tools crée maintenant la règle « RGA Tools - rapports sur smartphone » (port 47610, réseau local uniquement, réseaux privés et d'entreprise). Un avertissement s'affiche dans le journal si elle ne peut pas être créée.
- L'adresse mise dans le QR code est celle de la carte réseau reliée à la box (route par défaut), et non plus une carte choisie d'après son nom.

## [3.4.5] — 2026-11-26

### Ajouté
- **Installation de PawnIO proposée au lancement d'un diagnostic** de charge quand le pilote est absent (sans lui, pas de température du processeur ni d'arrêt en cas de surchauffe). Une fois l'assistant terminé, la lecture des capteurs est relancée et le diagnostic démarre automatiquement, sans redémarrer RGA Tools. Même comportement pour les boutons « Installer » des Paramètres et du Monitoring.
- **Relevé des capteurs** (Paramètres) : enregistre dans un fichier texte le processeur, les droits administrateur, l'état et la version de PawnIO, les zones thermiques ACPI, tous les capteurs de LibreHardwareMonitor et son rapport interne. Sert à comprendre une température manquante sur un PC donné.

## [3.4.4] — 2026-11-23

### Modifié
- La notification « nouvelle version disponible » affichée au démarrage est cliquable (« Mettre à jour → ») : elle ouvre les Paramètres sur la carte Mises à jour, mise en surbrillance. Elle reste affichée 20 secondes.

## [3.4.3] — 2026-11-20

### Ajouté
- **QR code sur le rapport** : en le scannant, le client ouvre le rapport complet sur son smartphone, puis peut l'imprimer ou l'enregistrer en PDF. Le téléphone doit être sur le même Wi-Fi que le PC et RGA Tools doit rester ouvert : le rapport est servi sur le réseau local seulement (port 47610), à une adresse impossible à deviner. Le bloc QR n'apparaît ni à l'impression ni sur le téléphone. Option « QR code sur les rapports » dans les Paramètres, activée par défaut.

## [3.4.2] — 2026-11-20

### Ajouté
- **Températures de repli** : quand le capteur principal manque (selon le processeur Intel / AMD, le portable ou les droits), l'application prend le capteur le plus proche : cœur le plus chaud, sonde CPU de la carte mère, zone ACPI ; pour la carte graphique, point chaud ou température du processeur sur un GPU intégré. Les valeurs estimées sont précédées de « ~ » dans l'overlay et signalées dans le monitoring et le rapport.
- **Journaux Windows plus précis** :
  - Écrans bleus : pilote désigné par Windows (avec son rôle), exception expliquée, paramètres et fichier de vidage.
  - Arrêts brutaux distingués : écran bleu, appui long sur le bouton, plantage pendant la veille, coupure d'alimentation ; contexte des 15 minutes précédant l'arrêt.
  - Plantages d'applications : version, module en cause, exception expliquée, emplacement du programme.
  - Windows Update : une trentaine de codes d'erreur expliqués ; mises à jour d'applications du Microsoft Store signalées à part.
  - Services : code d'erreur traduit. WHEA : composant et périphérique PCIe nommés.
  - Fréquence de chaque problème (nombre de jours, 7 derniers jours) ; message réel pour les événements non reconnus.

### Modifié
- Un même plantage (écran bleu, Kernel-Power 41, EventLog 6008) ne compte plus que pour un seul problème.
- **Rapport recentré sur le diagnostic** : liste « À traiter » avec les détails, points sains regroupés sur une ligne, mesures utiles à chaque test seulement, fiche « Machine » courte (sans noms génériques ni écrans virtuels). La configuration complète reste disponible, repliée.

## [3.4.1] — 2026-11-20

### Modifié
- Plus aucune commande PowerShell encodée (`-EncodedCommand`) : les scripts sont écrits en clair dans `%TEMP%\RGATools\ps` (nommés selon leur rôle : `capteurs`, `inventaire`, `sante`, `journaux`…) puis exécutés avec `-File` et la stratégie `RemoteSigned` au lieu de `Bypass`. Réduit les faux positifs des antivirus (quarantaine Norton signalée).
- Informations d'éditeur complétées dans les exe (RGA Informatique).

## [3.4.0] — 2026-11-20

### Ajouté
- **Températures intégrées** grâce à [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) (v0.9.6, MPL-2.0), embarqué dans l'application : processeur (Tctl/Tdie, package), carte graphique (cœur, point chaud), SSD, consommation CPU / GPU, VRM quand la carte mère les nomme. Aucun logiciel tiers à installer ou à lancer.
  - Température GPU NVIDIA aussi lue via le pilote (`nvidia-smi`) en secours.
  - Température processeur : droits administrateur + pilote **PawnIO** (signé, open source). Statut et installation en un clic dans **Paramètres**.
- **Overlay** toujours au premier plan (en haut à droite) pendant les tests de charge : températures CPU / GPU, point chaud, consommation, charge CPU / GPU / RAM, progression du test. Activable aussi depuis **Monitoring** ; désactivable dans **Paramètres**.
- Monitoring : cartes Température CPU et Température GPU.

### Modifié
- Diagnostic PC et rapport : températures CPU et GPU séparées (max, point chaud, puissances, courbes), seuils propres à chaque composant, garde-fou de température sur le plus chaud des deux.

## [3.3.0] — 2026-11-19

### Ajouté
- **Journaux Windows** : nouvelle page qui lit les journaux Système, Application et Microsoft Defender (24 h à 90 jours, filtres par niveau) et explique les problèmes reconnus avec la cause probable et la marche à suivre.
  - Écrans bleus avec décodage des codes d'arrêt (0x124, 0x133, 0x116, 0x1A…), arrêts inattendus, erreurs matérielles WHEA.
  - Disques (secteurs défectueux, pagination, contrôleur, NTFS, réinitialisations SSD) avec le nom du disque concerné.
  - Pilote graphique (TDR), bridage du processeur, mémoire épuisée, services en échec, plantages d'applications (module fautif), .NET.
  - Windows Update (code d'erreur), réseau (conflit IP, DHCP, DNS, carte réseau), menaces Defender, VSS, BitLocker…
  - Événements bénins connus (DCOM 10016, Perflib…) masqués ; recherche en ligne pour les événements non reconnus.
  - Graphique par jour, filtre texte, boutons d'action (vérification du disque, SFC, DISM, Gestionnaire de périphériques, fichiers de vidage…), export CSV.
- Le **Diagnostic PC** et son rapport intègrent l'analyse des journaux des 30 derniers jours.

## [3.2.0] — 2026-11-19

### Modifié
- Le dépôt est désormais **public** : [max69rga/rga-tools](https://github.com/max69rga/rga-tools). Les mises à jour ne nécessitent plus de jeton.
- Les releases sont compilées et publiées automatiquement par **GitHub Actions** à chaque tag `vX.Y.Z` (plus besoin de compiler en local).
- `npm run release` vérifie la version et le CHANGELOG puis pousse le tag.

### Supprimé
- Jeton GitHub intégré au build (`.update-token`, `scripts/embed-token.js`).

## [3.1.0] — 2026-11-19

### Ajouté
- **Mises à jour automatiques via GitHub** : vérification au démarrage (désactivable dans Paramètres), badge dans la barre de titre, notes de version, téléchargement avec contrôle de taille et d'empreinte SHA-256.
  - Version installée : le nouvel installeur s'exécute en silencieux puis relance RGA Tools.
  - Version portable : l'exe est remplacé automatiquement après fermeture, puis relancé.
- Jeton GitHub en lecture seule intégré au build (`.update-token`, jamais versionné) pour lire les releases du dépôt privé.
- Script `npm run release` : tag, push et publication de la release avec les deux exe et les notes du CHANGELOG.

## [3.0.0] — 2026-11-19

Fusion de RGA Tools avec un module de diagnostic matériel inspiré de UserDiag, et nouvelle identité visuelle RGA Informatique.

### Ajouté
- **Diagnostic PC** : 4 profils (export configuration, rapide ~3 min, long ~19 min, extrême ~17 min).
  - Tests de charge CPU 1 cœur / multi-cœurs (threads de calcul), GPU 3D (WebGL2 à charge adaptative), combiné CPU + GPU, extrême CPU + GPU + RAM avec vérification d'intégrité mémoire.
  - Débit des stockages (winsat, droits administrateur requis).
  - Analyse des journaux (WHEA, écrans bleus, arrêts inattendus, erreurs disque), pilotes en erreur, SMART, batterie, antivirus, mises à jour, profil XMP, simple canal…
  - Note globale sur 100, arrêt de sécurité sur limite de température.
  - Rapport HTML autonome + JSON enregistrés dans `Bureau\Diagnostics RGA`. Aucune donnée envoyée sur Internet.
- **Monitoring** temps réel : CPU, fréquence, RAM, GPU, disques, réseau, température (si exposée par l'ACPI).
- **Configuration PC** : inventaire complet (système, carte mère, CPU, RAM, GPU, disques, volumes, réseau, batterie, santé).
- **Réseau** : test de connectivité (passerelle, Internet, DNS).
- **Optimisation** : point de restauration, nettoyage des fichiers temporaires, SFC, DISM.
- **Paramètres** : thème clair / sombre, limite de température, désactivation du test 3D.

### Modifié
- Nouveau design aux couleurs RGA Informatique, logo officiel, icône d'application.
- Navigation réorganisée (Diagnostic / Installation / Maintenance).
- Les exécutables portable et installeur exigent les droits administrateur dès le lancement.
- Code découpé en modules (`src/lib`).

## [2.0.0] — 2026-11-16

Réécriture complète sous Electron du logiciel Python/Tkinter d'origine.

### Ajouté
- Installation silencieuse des logiciels (WinRAR, VLC, OnlyOffice, Chrome, AnyDesk, Adobe Reader, Firefox, Thunderbird, Open Shell).
- Déploiement Office 2013 → 2024 via Office Deployment Tool (architecture, langue, clé produit facultative) et outil de désinstallation Microsoft.
- Extensions Adblock Plus, outils de nettoyage (AdwCleaner, Malwarebytes, ESET, Defender Offline).
- Réparation réseau, profils WiFi (affichage, export, import), identifiants Outlook.
- Outils de diagnostic tiers, WinUtil.
- Page **Licences** basée sur `slmgr` / `OSPP` (remplace l'activation MAS de l'ancienne version, retirée).
- Journal, barres de progression, version portable et installeur NSIS.
