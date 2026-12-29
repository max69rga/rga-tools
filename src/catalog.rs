//! Catalogue des logiciels et outils.

use std::sync::{LazyLock, RwLock};

use serde::Deserialize;

/// Catalogue des logiciels : intégré à l'exe, remplacé par une version plus récente publiée sur GitHub
/// (fichier `catalog/programs.json` de la branche main) sans avoir à republier l'application.
pub const CATALOG_URL: &str = "https://raw.githubusercontent.com/max69rga/rga-tools/main/catalog/programs.json";
const EMBEDDED: &str = include_str!("../catalog/programs.json");

pub struct Program {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub desc: &'static str,
    /// Liens directs (vides : installation par winget uniquement).
    pub x64: &'static str,
    pub x86: &'static str,
    pub args: &'static str,
    pub msi: bool,
    pub uninstall_guid: Option<&'static str>,
    /// Nom affiché dans « Applications installées » (expression régulière) : sert à vérifier l'installation.
    pub detect: &'static str,
    /// Identifiant winget, utilisé en secours (ou en premier avec `winget_first`).
    pub winget: &'static str,
    pub winget_x86: &'static str,
    pub winget_first: bool,
    /// Couleur (0xRRGGBB) et initiales de la tuile.
    pub color: u32,
    pub initials: &'static str,
}

impl Program {
    pub fn direct(&self) -> bool {
        !self.x64.is_empty()
    }
    pub fn winget_id(&self, x86: bool) -> &'static str {
        if x86 && !self.winget_x86.is_empty() { self.winget_x86 } else { self.winget }
    }
}

pub struct Group {
    pub id: &'static str,
    pub title: &'static str,
}

pub struct Catalog {
    pub rev: u32,
    pub groups: Vec<Group>,
    pub programs: Vec<Program>,
}

#[derive(Deserialize)]
struct GroupDef {
    id: String,
    title: String,
}

#[derive(Deserialize)]
struct ProgramDef {
    id: String,
    name: String,
    group: String,
    #[serde(default)]
    desc: String,
    #[serde(default)]
    x64: String,
    #[serde(default)]
    x86: String,
    #[serde(default)]
    args: String,
    #[serde(default)]
    msi: bool,
    #[serde(default)]
    uninstall_guid: Option<String>,
    detect: String,
    #[serde(default)]
    winget: String,
    #[serde(default)]
    winget_x86: String,
    #[serde(default)]
    winget_first: bool,
    #[serde(default)]
    color: String,
    #[serde(default)]
    initials: String,
}

#[derive(Deserialize)]
struct CatalogDef {
    rev: u32,
    groups: Vec<GroupDef>,
    programs: Vec<ProgramDef>,
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// Lit et contrôle un catalogue. Le résultat vit jusqu'à la fin du programme (les écrans gardent
/// des références vers les logiciels), un remplacement ne libère donc jamais l'ancien.
fn parse(text: &str) -> Result<&'static Catalog, String> {
    let def: CatalogDef = serde_json::from_str(text).map_err(|e| format!("JSON invalide : {e}"))?;
    let mut ids = std::collections::HashSet::new();
    for p in &def.programs {
        if !ids.insert(p.id.clone()) {
            return Err(format!("identifiant en double : {}", p.id));
        }
        if !def.groups.iter().any(|g| g.id == p.group) {
            return Err(format!("{} : groupe inconnu « {} »", p.id, p.group));
        }
        regex::Regex::new(&p.detect).map_err(|e| format!("{} : détection invalide ({e})", p.id))?;
        if p.x64.is_empty() && p.winget.is_empty() {
            return Err(format!("{} : ni lien de téléchargement ni identifiant winget", p.id));
        }
        for u in [&p.x64, &p.x86] {
            if !u.is_empty() && !u.starts_with("https://") {
                return Err(format!("{} : lien non sécurisé", p.id));
            }
        }
        if p.winget.chars().chain(p.winget_x86.chars()).any(|c| !(c.is_ascii_alphanumeric() || ".-_+".contains(c))) {
            return Err(format!("{} : identifiant winget invalide", p.id));
        }
    }
    if def.programs.is_empty() {
        return Err("catalogue vide".into());
    }
    let programs = def
        .programs
        .into_iter()
        .map(|p| {
            let x86 = if p.x86.is_empty() { p.x64.clone() } else { p.x86 };
            Program {
                id: leak(p.id),
                name: leak(p.name),
                group: leak(p.group),
                desc: leak(p.desc),
                x64: leak(p.x64),
                x86: leak(x86),
                args: leak(p.args),
                msi: p.msi,
                uninstall_guid: p.uninstall_guid.filter(|g| !g.is_empty()).map(leak),
                detect: leak(p.detect),
                winget: leak(p.winget),
                winget_x86: leak(p.winget_x86),
                winget_first: p.winget_first,
                color: u32::from_str_radix(p.color.trim_start_matches('#'), 16).unwrap_or(0x555555),
                initials: leak(if p.initials.is_empty() { "??".into() } else { p.initials }),
            }
        })
        .collect();
    let groups = def.groups.into_iter().map(|g| Group { id: leak(g.id), title: leak(g.title) }).collect();
    Ok(Box::leak(Box::new(Catalog { rev: def.rev, groups, programs })))
}

fn cache_path() -> std::path::PathBuf {
    crate::util::data_dir().join("catalog.json")
}

static CURRENT: LazyLock<RwLock<&'static Catalog>> = LazyLock::new(|| {
    let embedded = parse(EMBEDDED).expect("catalogue intégré invalide");
    // Copie téléchargée lors d'un lancement précédent, si elle est plus récente.
    let cached = std::fs::read_to_string(cache_path()).ok().and_then(|t| parse(&t).ok()).filter(|c| c.rev > embedded.rev);
    RwLock::new(cached.unwrap_or(embedded))
});

pub fn current() -> &'static Catalog {
    *CURRENT.read().unwrap()
}

pub fn programs() -> &'static [Program] {
    &current().programs
}

pub fn program(id: &str) -> Option<&'static Program> {
    programs().iter().find(|p| p.id == id)
}

/// Télécharge le catalogue publié sur GitHub. Renvoie sa révision s'il remplace le catalogue en cours.
pub fn refresh_remote() -> Option<u32> {
    let resp = crate::util::agent().get(CATALOG_URL).header("User-Agent", crate::util::UA).call().ok()?;
    // 404 tant que le fichier n'est pas publié : on garde le catalogue intégré, sans message.
    if resp.status() != 200 {
        return None;
    }
    let text = resp.into_body().read_to_string().ok()?;
    let cat = match parse(&text) {
        Ok(c) => c,
        Err(e) => {
            crate::util::log(format!("Catalogue en ligne ignoré : {e}."), crate::util::Level::Warn);
            return None;
        }
    };
    if cat.rev <= current().rev {
        return None;
    }
    let _ = std::fs::write(cache_path(), &text);
    *CURRENT.write().unwrap() = cat;
    Some(cat.rev)
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_catalog_is_valid() {
        let c = super::parse(super::EMBEDDED).unwrap();
        assert!(c.programs.iter().any(|p| p.group == "gaming"));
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

/// Outil d'installation Office (ODT) : toujours la dernière version, sans paquet à extraire.
pub const ODT_URL: &str = "https://officecdn.microsoft.com/pr/wsus/setup.exe";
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
