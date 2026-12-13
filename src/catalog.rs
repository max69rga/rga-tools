//! Catalogue des logiciels et outils.

pub struct Program {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub desc: &'static str,
    pub x64: &'static str,
    pub x86: &'static str,
    pub args: &'static str,
    pub msi: bool,
    pub uninstall_guid: Option<&'static str>,
    /// Nom affiché dans « Applications installées » (expression régulière) : sert à vérifier l'installation.
    pub detect: &'static str,
}

pub const PROGRAMS: &[Program] = &[
    Program { id: "winrar", name: "WinRAR", group: "essentiels", desc: "Archiveur RAR / ZIP / 7z",
        x64: "https://www.rarlab.com/rar/winrar-x64-701.exe", x86: "https://www.rarlab.com/rar/wrar701.exe", args: "/S", msi: false, detect: r"^WinRAR", uninstall_guid: None },
    Program { id: "vlc", name: "VLC", group: "essentiels", desc: "Lecteur multimédia universel",
        x64: "https://download.videolan.org/pub/videolan/vlc/last/win64/vlc-3.0.23-win64.exe",
        x86: "https://download.videolan.org/pub/videolan/vlc/last/win32/vlc-3.0.23-win32.exe", args: "/S", msi: false, detect: r"^VLC media player", uninstall_guid: None },
    Program { id: "onlyoffice", name: "OnlyOffice", group: "essentiels", desc: "Suite bureautique gratuite",
        x64: "https://github.com/ONLYOFFICE/DesktopEditors/releases/latest/download/DesktopEditors_x64.exe",
        x86: "https://github.com/ONLYOFFICE/DesktopEditors/releases/latest/download/DesktopEditors_x86.exe", args: "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-", msi: false, detect: r"(?i)^ONLYOFFICE", uninstall_guid: None },
    Program { id: "chrome", name: "Google Chrome", group: "essentiels", desc: "Navigateur (MSI entreprise)",
        x64: "https://dl.google.com/dl/chrome/install/googlechromestandaloneenterprise64.msi",
        x86: "https://dl.google.com/dl/chrome/install/googlechromestandaloneenterprise.msi", args: "/qn /norestart ALLUSERS=1", msi: true, detect: r"^Google Chrome$", uninstall_guid: None },
    Program { id: "anydesk", name: "AnyDesk", group: "essentiels", desc: "Prise en main à distance",
        x64: "https://download.anydesk.com/AnyDesk.exe", x86: "https://download.anydesk.com/AnyDesk.exe",
        args: "--install \"C:\\Program Files (x86)\\AnyDesk\" --start-with-win --create-shortcuts --create-desktop-icon --silent", msi: false, detect: r"^AnyDesk", uninstall_guid: None },
    Program { id: "reader", name: "Adobe Reader DC", group: "essentiels", desc: "Lecteur PDF (FR)",
        x64: "https://ardownload3.adobe.com/pub/adobe/acrobat/win/AcrobatDC/2500121288/AcroRdrDCx642500121288_fr_FR.exe",
        x86: "https://ardownload3.adobe.com/pub/adobe/acrobat/win/AcrobatDC/2500121288/AcroRdrDC2500121288_fr_FR.exe",
        args: "/sAll /rs /msi EULA_ACCEPT=YES", msi: false, detect: r"^Adobe Acrobat", uninstall_guid: Some("{AC76BA86-7AD7-1033-7B44-AC0F074E4100}") },
    Program { id: "firefox", name: "Mozilla Firefox", group: "option", desc: "Navigateur open source (FR)",
        x64: "https://download.mozilla.org/?product=firefox-latest-ssl&os=win64&lang=fr",
        x86: "https://download.mozilla.org/?product=firefox-latest-ssl&os=win&lang=fr", args: "-ms", msi: false, detect: r"^Mozilla Firefox", uninstall_guid: None },
    Program { id: "thunderbird", name: "Thunderbird", group: "option", desc: "Client de messagerie (FR)",
        x64: "https://download.mozilla.org/?product=thunderbird-latest-ssl&os=win64&lang=fr",
        x86: "https://download.mozilla.org/?product=thunderbird-latest-ssl&os=win&lang=fr", args: "-ms", msi: false, detect: r"^Mozilla Thunderbird", uninstall_guid: None },
    Program { id: "openshell", name: "Open Shell", group: "option", desc: "Menu Démarrer classique",
        x64: "https://github.com/Open-Shell/Open-Shell-Menu/releases/download/v4.4.191/OpenShellSetup_4_4_191.exe",
        x86: "https://github.com/Open-Shell/Open-Shell-Menu/releases/download/v4.4.191/OpenShellSetup_4_4_191.exe", args: "/quiet /norestart", msi: false, detect: r"^Open-Shell", uninstall_guid: None },
];

/// Couleur de marque et initiales des tuiles logiciels.
pub fn brand(id: &str) -> (u32, &'static str) {
    match id {
        "winrar" => (0x7c4dff, "Rr"),
        "vlc" => (0xff8800, "VL"),
        "onlyoffice" => (0xff6f3d, "OO"),
        "chrome" => (0x4285f4, "Ch"),
        "anydesk" => (0xef443b, "AD"),
        "reader" => (0xd4151c, "Ar"),
        "firefox" => (0xff7139, "Fx"),
        "thunderbird" => (0x0a84ff, "Tb"),
        "openshell" => (0x3aa0d8, "OS"),
        _ => (0x555555, "??"),
    }
}

pub struct Office {
    pub id: &'static str,
    pub name: &'static str,
    pub product: &'static str,
    pub channel: &'static str,
    pub note: &'static str,
}

pub const OFFICE: &[Office] = &[
    Office { id: "o2024", name: "Office 2024", product: "ProPlus2024Volume", channel: "PerpetualVL2024", note: "Professional Plus LTSC — Volume" },
    Office { id: "o2021", name: "Office 2021", product: "ProPlus2021Volume", channel: "PerpetualVL2021", note: "Professional Plus LTSC — Volume" },
    Office { id: "o2019", name: "Office 2019", product: "ProPlus2019Volume", channel: "PerpetualVL2019", note: "Professional Plus — Volume" },
    Office { id: "o2016", name: "Office 2016", product: "ProPlusRetail", channel: "Current", note: "ProPlusRetail via ODT" },
    Office { id: "o2013", name: "Office 2013", product: "ProPlusRetail", channel: "Current", note: "ProPlusRetail via ODT" },
];

pub const ODT_URL: &str = "https://download.microsoft.com/download/2/7/A/27AF1BE6-DD20-4CB4-B154-EBAB8A7D4A7E/officedeploymenttool_18227-20162.exe";
pub const OFFSCRUB_URL: &str = "https://aka.ms/SaraSetup";

pub const OFFICE_LANGS: &[(&str, &str)] = &[("fr-fr", "Français"), ("en-us", "English"), ("de-de", "Deutsch"), ("es-es", "Español"), ("it-it", "Italiano")];

/// Page de recherche RGA Informatique (proposée comme page d'accueil / de recherche des navigateurs).
pub const RGA_SEARCH_URL: &str = "https://rgainformatique.com/recherche.html";

pub struct Extension {
    pub id: &'static str,
    pub name: &'static str,
    pub exe: &'static str,
    pub url: &'static str,
}

pub const EXTENSIONS: &[Extension] = &[
    Extension { id: "chrome", name: "Google Chrome", exe: "chrome.exe", url: "https://chromewebstore.google.com/detail/adblock-plus-free-ad-bloc/cfhdojbkjhnklbpkdaibdccddilifddb" },
    Extension { id: "edge", name: "Microsoft Edge", exe: "msedge.exe", url: "https://microsoftedge.microsoft.com/addons/detail/adblock-plus-free-ad-bl/gmgoamodcdcjnbaobigkjelfplakmdhh" },
    Extension { id: "firefox", name: "Mozilla Firefox", exe: "firefox.exe", url: "https://addons.mozilla.org/fr/firefox/addon/adblock-plus/" },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Download,
    Zip,
    Url,
    Memtest,
    Defender,
}

pub struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub kind: ToolKind,
    pub url: &'static str,
    pub file: &'static str,
    pub launch: &'static str,
    pub action: &'static str,
    pub icon: &'static str,
}

pub const CLEANERS: &[Tool] = &[
    Tool { id: "adw", name: "AdwCleaner", desc: "Supprime adwares, barres d'outils, PUP et hijackers. Portable, sans installation.",
        kind: ToolKind::Download, url: "https://downloads.malwarebytes.com/file/adwcleaner", file: "AdwCleaner.exe", launch: "", action: "", icon: "broom" },
    Tool { id: "mbam", name: "Malwarebytes", desc: "Détecte et supprime malwares, ransomwares et spywares. Version gratuite.",
        kind: ToolKind::Download, url: "https://downloads.malwarebytes.com/file/mb5_installer", file: "MBSetup.exe", launch: "", action: "", icon: "virus" },
    Tool { id: "eset", name: "ESET Online Scanner", desc: "Analyse approfondie sans installation permanente. Connexion Internet requise.",
        kind: ToolKind::Download, url: "https://download.eset.com/com/eset/tools/online_scanner/latest/esetonlinescanner.exe", file: "esetonlinescanner.exe", launch: "", action: "", icon: "scan" },
    Tool { id: "defender", name: "Windows Defender Offline", desc: "Analyse hors-ligne au redémarrage. Détecte rootkits et menaces profondes.",
        kind: ToolKind::Defender, url: "", file: "", launch: "", action: "Planifier et redémarrer", icon: "shield" },
];

pub const DIAG_TOOLS: &[Tool] = &[
    Tool { id: "occt", name: "OCCT", desc: "Test de stabilité CPU, GPU, RAM et alimentation sous charge.",
        kind: ToolKind::Download, url: "https://www.ocbase.com/download/edition:Personal", file: "OCCT-Personal.exe", launch: "", action: "", icon: "cpu" },
    Tool { id: "hwinfo", name: "HWiNFO", desc: "Monitoring temps réel — températures, tensions, fréquences.",
        kind: ToolKind::Url, url: "https://www.hwinfo.com/download/", file: "", launch: "", action: "", icon: "chart" },
    Tool { id: "cinebench", name: "Cinebench R23", desc: "Benchmark CPU mono et multi-cœurs par Maxon.",
        kind: ToolKind::Zip, url: "https://installer.maxon.net/cinebench/CinebenchR23.zip", file: "CinebenchR23.zip", launch: "Cinebench.exe", action: "", icon: "pulse" },
    Tool { id: "memtest", name: "Diagnostic mémoire Windows", desc: "Outil intégré : teste la RAM au prochain redémarrage.",
        kind: ToolKind::Memtest, url: "", file: "", launch: "", action: "", icon: "memory" },
    Tool { id: "crystaldisk", name: "CrystalDiskInfo", desc: "Santé des disques HDD/SSD via S.M.A.R.T.",
        kind: ToolKind::Url, url: "https://crystalmark.info/en/software/crystaldiskinfo/", file: "", launch: "", action: "", icon: "disk" },
    Tool { id: "furmark", name: "FurMark 2", desc: "Stress-test GPU : détecte instabilité, surchauffe et artefacts.",
        kind: ToolKind::Url, url: "https://geeks3d.com/furmark/", file: "", launch: "", action: "", icon: "gpu" },
    Tool { id: "coretemp", name: "Core Temp", desc: "Température de chaque cœur du processeur en temps réel.",
        kind: ToolKind::Url, url: "https://www.alcpu.com/CoreTemp/", file: "", launch: "", action: "", icon: "temp" },
];

pub struct NetFix {
    pub id: &'static str,
    pub cmd: &'static str,
    pub desc: &'static str,
    pub reboot: bool,
}

pub const NET_FIXES: &[NetFix] = &[
    NetFix { id: "flush_dns", cmd: "ipconfig /flushdns", desc: "Vide le cache DNS", reboot: false },
    NetFix { id: "reset_proxy", cmd: "netsh winhttp reset proxy", desc: "Réinitialise le proxy WinHTTP", reboot: false },
    NetFix { id: "reset_tracing", cmd: "netsh winhttp reset tracing", desc: "Réinitialise le traçage WinHTTP", reboot: false },
    NetFix { id: "reset_winsock", cmd: "netsh winsock reset catalog", desc: "Réinitialise le catalogue Winsock", reboot: true },
    NetFix { id: "reset_ipv4", cmd: "netsh int ipv4 reset catalog", desc: "Réinitialise la pile IPv4", reboot: true },
    NetFix { id: "reset_ipv6", cmd: "netsh int ipv6 reset catalog", desc: "Réinitialise la pile IPv6", reboot: true },
    NetFix { id: "release", cmd: "ipconfig /release", desc: "Libère l'adresse IP", reboot: false },
    NetFix { id: "renew", cmd: "ipconfig /renew", desc: "Renouvelle l'adresse IP", reboot: false },
];
