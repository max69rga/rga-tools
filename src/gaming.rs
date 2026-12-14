//! Gaming : réglages Windows pour les jeux, pilotes graphiques et site du fabricant de la carte mère.

use serde_json::Value;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE};

use crate::util::{self, Level, js, log};

// ───────────────────────── Réglages ─────────────────────────

pub struct Tweak {
    pub id: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    /// Pris en compte après un redémarrage.
    pub reboot: bool,
}

pub const TWEAKS: &[Tweak] = &[
    Tweak { id: "game_mode", title: "Mode Jeu de Windows", desc: "Donne la priorité au jeu en cours et suspend les mises à jour pendant la partie.", reboot: false },
    Tweak { id: "game_dvr", title: "Couper l'enregistrement en arrière-plan", desc: "Désactive la capture vidéo permanente de la Xbox Game Bar, qui coûte des images par seconde.", reboot: false },
    Tweak { id: "hags", title: "Planification GPU à accélération matérielle", desc: "Réduit la latence d'affichage. Nécessite un pilote graphique récent.", reboot: true },
    Tweak { id: "power", title: "Plan d'alimentation Performances optimales", desc: "Processeur à pleine fréquence en permanence. Déconseillé sur un portable sur batterie.", reboot: false },
    Tweak { id: "mouse", title: "Couper l'accélération de la souris", desc: "Désactive « Améliorer la précision du pointeur » pour une visée constante.", reboot: false },
];

const ULTIMATE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
const HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";

fn dword(root: winreg::HKEY, path: &str, name: &str) -> Option<u32> {
    RegKey::predef(root).open_subkey_with_flags(path, KEY_READ).ok()?.get_value::<u32, _>(name).ok()
}

fn set_dword(root: winreg::HKEY, path: &str, name: &str, v: u32) -> bool {
    RegKey::predef(root).create_subkey_with_flags(path, KEY_WRITE).and_then(|(k, _)| k.set_value(name, &v)).is_ok()
}

fn mouse_accel_on() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(r"Control Panel\Mouse", KEY_READ)
        .ok()
        .and_then(|k| k.get_value::<String, _>("MouseSpeed").ok())
        .map(|v| v.trim() != "0")
        .unwrap_or(true)
}

/// Accélération de la souris, appliquée tout de suite et enregistrée (SystemParametersInfo).
fn set_mouse_accel(on: bool) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SPI_SETMOUSE, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW};
    let mut v: [i32; 3] = if on { [6, 10, 1] } else { [0, 0, 0] };
    unsafe { SystemParametersInfoW(SPI_SETMOUSE, 0, Some(v.as_mut_ptr().cast()), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE).is_ok() }
}

/// GUID du plan d'alimentation actif et liste (GUID, nom) des plans.
fn power_plans() -> (String, Vec<(String, String)>) {
    let re = regex::Regex::new(r"([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})\s+\((.*)\)").unwrap();
    let active = util::run_t("powercfg /getactivescheme", 15).out;
    let active = re.captures(&active).map(|c| c[1].to_lowercase()).unwrap_or_default();
    let list = util::run_t("powercfg /list", 15).out;
    let plans = re.captures_iter(&list).map(|c| (c[1].to_lowercase(), c[2].trim().to_string())).collect();
    (active, plans)
}

fn is_perf_plan(name: &str, guid: &str) -> bool {
    let n = name.to_lowercase();
    guid == ULTIMATE || guid == HIGH || n.contains("optimal") || n.contains("ultimate") || n.contains("élevées") || n.contains("high performance")
}

/// État actuel de chaque réglage (true = réglage gaming en place).
pub fn tweak_state() -> Vec<(&'static str, bool)> {
    let (active, plans) = power_plans();
    let power = plans.iter().any(|(g, n)| *g == active && is_perf_plan(n, g));
    vec![
        ("game_mode", dword(HKEY_CURRENT_USER, r"Software\Microsoft\GameBar", "AutoGameModeEnabled").unwrap_or(1) != 0),
        ("game_dvr", dword(HKEY_CURRENT_USER, r"System\GameConfigStore", "GameDVR_Enabled") == Some(0)),
        ("hags", dword(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode") == Some(2)),
        ("power", power),
        ("mouse", !mouse_accel_on()),
    ]
}

fn set_power(gaming: bool) -> bool {
    if !gaming {
        return util::run_t(&format!("powercfg /setactive {BALANCED}"), 15).code == 0;
    }
    let (_, plans) = power_plans();
    // Plan « Performances optimales » déjà créé : on le réactive (pas de doublon).
    let existing = plans.iter().find(|(g, n)| g != HIGH && is_perf_plan(n, g)).map(|(g, _)| g.clone());
    let guid = existing.or_else(|| {
        let out = util::run_t(&format!("powercfg -duplicatescheme {ULTIMATE}"), 15).out;
        regex::Regex::new(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}").unwrap().find(&out).map(|m| m.as_str().to_lowercase())
    });
    if let Some(g) = guid {
        if util::run_t(&format!("powercfg /setactive {g}"), 15).code == 0 {
            return true;
        }
    }
    // Certains PC (veille moderne) refusent ce plan : Performances élevées à la place.
    log("   Plan « Performances optimales » indisponible sur ce PC : « Performances élevées » à la place.", Level::Warn);
    util::run_t(&format!("powercfg /setactive {HIGH}"), 15).code == 0
}

fn set_tweak(id: &str, gaming: bool) -> bool {
    match id {
        "game_mode" => {
            let v = gaming as u32;
            set_dword(HKEY_CURRENT_USER, r"Software\Microsoft\GameBar", "AutoGameModeEnabled", v) & set_dword(HKEY_CURRENT_USER, r"Software\Microsoft\GameBar", "AllowAutoGameMode", v)
        }
        "game_dvr" => {
            let v = (!gaming) as u32;
            set_dword(HKEY_CURRENT_USER, r"System\GameConfigStore", "GameDVR_Enabled", v) & set_dword(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", v)
        }
        "hags" => set_dword(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode", if gaming { 2 } else { 1 }),
        "power" => set_power(gaming),
        "mouse" => set_mouse_accel(!gaming),
        _ => false,
    }
}

/// Applique (gaming = true) ou rétablit les réglages Windows par défaut. Renvoie le nombre de réussites.
pub fn apply(ids: &[&str], gaming: bool) -> usize {
    let mut ok = 0;
    let mut reboot = false;
    for t in TWEAKS.iter().filter(|t| ids.contains(&t.id)) {
        if set_tweak(t.id, gaming) {
            ok += 1;
            reboot |= t.reboot;
            log(format!("{} : {}.", t.title, if gaming { "appliqué" } else { "réglage Windows rétabli" }), Level::Success);
        } else {
            log(format!("{} : échec (droits administrateur ?).", t.title), Level::Error);
        }
    }
    if reboot {
        log("Redémarrez le PC pour activer la planification GPU.", Level::Warn);
    }
    ok
}

// ───────────────────────── Matériel ─────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Gpu {
    pub name: String,
    /// nvidia, amd, intel ou autre.
    pub vendor: &'static str,
    pub driver: String,
    /// Date du pilote (AAAA-MM-JJ).
    pub date: String,
    pub age_days: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Hardware {
    pub board_maker: String,
    pub board: String,
    pub sys_maker: String,
    pub model: String,
    pub serial: String,
    pub bios: String,
    pub bios_date: String,
    pub laptop: bool,
    pub gpus: Vec<Gpu>,
}

const HW_PS: &str = r#"
$b = Get-CimInstance Win32_BaseBoard | Select-Object -First 1
$c = Get-CimInstance Win32_ComputerSystem
$o = Get-CimInstance Win32_BIOS
$g = @(Get-CimInstance Win32_VideoController | Where-Object { $_.PNPDeviceID -like 'PCI\*' } | ForEach-Object {
  [pscustomobject]@{ name = $_.Name; pnp = $_.PNPDeviceID; driver = $_.DriverVersion;
    date = if ($_.DriverDate) { $_.DriverDate.ToString('yyyy-MM-dd') } else { '' } } })
[pscustomobject]@{
  boardMaker = $b.Manufacturer; board = $b.Product; sysMaker = $c.Manufacturer; model = $c.Model;
  laptop = ($c.PCSystemType -eq 2); serial = $o.SerialNumber; bios = $o.SMBIOSBIOSVersion;
  biosDate = if ($o.ReleaseDate) { $o.ReleaseDate.ToString('yyyy-MM-dd') } else { '' }; gpus = $g }
"#;

/// Version NVIDIA lisible : 32.0.16.1088 → 610.88.
pub fn nvidia_version(driver: &str) -> Option<String> {
    let digits: String = driver.split('.').skip(2).collect::<Vec<_>>().join("");
    (digits.len() >= 5).then(|| {
        let d = &digits[digits.len() - 5..];
        format!("{}.{}", &d[..3], &d[3..])
    })
}

pub fn hardware() -> Hardware {
    let v = util::ps_json(HW_PS, 40, "gaming_hw").unwrap_or(Value::Null);
    let today = chrono::Local::now().date_naive();
    let gpus = util::ja(&v["gpus"])
        .into_iter()
        .map(|g| {
            let pnp = js(&g["pnp"]).to_uppercase();
            let vendor = if pnp.contains("VEN_10DE") {
                "nvidia"
            } else if pnp.contains("VEN_1002") {
                "amd"
            } else if pnp.contains("VEN_8086") {
                "intel"
            } else {
                "autre"
            };
            let date = js(&g["date"]);
            let age_days = chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").map(|d| (today - d).num_days()).unwrap_or(0);
            Gpu { name: js(&g["name"]), vendor, driver: js(&g["driver"]), date, age_days }
        })
        .collect();
    Hardware {
        board_maker: js(&v["boardMaker"]),
        board: js(&v["board"]),
        sys_maker: js(&v["sysMaker"]),
        model: js(&v["model"]),
        serial: js(&v["serial"]).trim().to_string(),
        bios: js(&v["bios"]),
        bios_date: js(&v["biosDate"]),
        laptop: util::jb(&v["laptop"]).unwrap_or(false),
        gpus,
    }
}

fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

/// Nom de modèle sans la référence interne entre parenthèses : « MAG B550 TOMAHAWK (MS-7C91) ».
fn clean_model(s: &str) -> String {
    let s = s.split('(').next().unwrap_or(s);
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Hardware {
    /// PC de marque (portable ou tour) : les pilotes sont chez le constructeur du PC, pas de la carte mère.
    fn oem(&self) -> Option<&'static str> {
        let m = self.sys_maker.to_lowercase();
        [("dell", "Dell"), ("hewlett", "HP"), ("hp", "HP"), ("lenovo", "Lenovo"), ("acer", "Acer"), ("microsoft", "Microsoft Surface"), ("toshiba", "Toshiba"), ("dynabook", "Dynabook"), ("fujitsu", "Fujitsu")]
            .iter()
            .find(|(k, _)| m.split(|c: char| !c.is_alphanumeric()).any(|w| w == *k) || m.starts_with(k))
            .map(|(_, n)| *n)
    }

    /// Libellé du matériel concerné et page de pilotes du fabricant.
    pub fn support(&self) -> (String, String) {
        if let Some(oem) = self.oem() {
            let label = format!("{oem} {}", self.model);
            let url = match oem {
                "Dell" if !self.serial.is_empty() => format!("https://www.dell.com/support/home/fr-fr/product-support/servicetag/{}/drivers", enc(&self.serial)),
                "Dell" => "https://www.dell.com/support/home/fr-fr".into(),
                "HP" => "https://support.hp.com/fr-fr/drivers".into(),
                "Lenovo" => "https://pcsupport.lenovo.com/fr/fr/".into(),
                "Acer" => "https://www.acer.com/fr-fr/support/drivers-and-manuals".into(),
                "Microsoft Surface" => "https://support.microsoft.com/surface".into(),
                _ => format!("https://www.google.com/search?q={}", enc(&format!("{label} pilotes support"))),
            };
            return (label, url);
        }
        let maker = self.board_maker.to_lowercase();
        let model = clean_model(&self.board);
        let short = if maker.contains("asus") {
            "ASUS"
        } else if maker.contains("micro-star") || maker.starts_with("msi") {
            "MSI"
        } else if maker.contains("gigabyte") {
            "Gigabyte"
        } else if maker.contains("asrock") {
            "ASRock"
        } else {
            ""
        };
        let q = enc(&model);
        let url = match short {
            "ASUS" => format!("https://www.asus.com/fr/searchresult?searchType=support&searchKey={q}"),
            "MSI" => format!("https://fr.msi.com/search/{q}"),
            "Gigabyte" => format!("https://www.gigabyte.com/fr/Search?kw={q}"),
            "ASRock" => format!("https://www.asrock.com/search/index.asp?Keyword={q}"),
            _ => format!("https://www.google.com/search?q={}", enc(&format!("{} {model} pilotes BIOS support", self.board_maker))),
        };
        let maker = if short.is_empty() { self.board_maker.clone() } else { short.to_string() };
        (format!("{maker} {model}").trim().to_string(), url)
    }
}

/// AAAA-MM-JJ → JJ/MM/AAAA.
pub fn fr_date(d: &str) -> String {
    chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map(|x| x.format("%d/%m/%Y").to_string()).unwrap_or_else(|_| d.to_string())
}

/// Page officielle des pilotes d'une carte graphique.
pub fn driver_page(vendor: &str) -> &'static str {
    match vendor {
        "nvidia" => "https://www.nvidia.com/fr-fr/software/nvidia-app/",
        "amd" => "https://www.amd.com/fr/support/download/drivers.html",
        "intel" => "https://www.intel.fr/content/www/fr/fr/support/detect.html",
        _ => "https://www.google.com/search?q=pilote+carte+graphique",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_versions() {
        assert_eq!(nvidia_version("32.0.16.1088").as_deref(), Some("610.88"));
        assert_eq!(nvidia_version("31.0.15.5222").as_deref(), Some("552.22"));
    }

    #[test]
    fn support_urls() {
        let hw = Hardware { board_maker: "Micro-Star International Co., Ltd.".into(), board: "MAG B550 TOMAHAWK (MS-7C91)".into(), sys_maker: "Micro-Star International Co., Ltd.".into(), ..Default::default() };
        assert_eq!(hw.support().1, "https://fr.msi.com/search/MAG%20B550%20TOMAHAWK");
        let dell = Hardware { sys_maker: "Dell Inc.".into(), model: "Latitude 5520".into(), serial: "ABC1234".into(), ..Default::default() };
        assert!(dell.support().1.contains("servicetag/ABC1234"));
    }
}
