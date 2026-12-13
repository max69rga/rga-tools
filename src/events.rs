//! Lecture des journaux d'événements Windows et diagnostic des problèmes connus.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::util::{self, ja, js};

pub fn log_name(l: &str) -> &str {
    match l {
        "Defender" => "Microsoft-Windows-Windows Defender/Operational",
        other => other,
    }
}

// ─── Lecture ───

#[derive(Clone, Debug)]
pub struct Ev {
    pub t: String,
    pub ms: i64,
    pub log: String,
    pub lvl: i64,
    pub p: String,
    pub id: i64,
    pub m: String,
    pub d: Vec<String>,
}

impl Ev {
    fn d(&self, i: usize) -> &str {
        self.d.get(i).map(|s| s.as_str()).unwrap_or("")
    }
}

pub struct Raw {
    pub events: Vec<Ev>,
    pub disks: HashMap<String, String>,
    pub pci: HashMap<String, String>,
    pub boots: Vec<i64>,
}

pub struct Query {
    pub days: u32,
    pub levels: Vec<u8>,
    pub logs: Vec<String>,
}

fn parse_ms(t: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(t).map(|d| d.timestamp_millis()).unwrap_or(0)
}

fn str_map(v: &Value) -> HashMap<String, String> {
    v.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), js(v))).collect()).unwrap_or_default()
}

pub fn fetch_events(q: &Query) -> Raw {
    let logs = q.logs.iter().map(|l| format!("'{}'", util::ps_quote(log_name(l)))).collect::<Vec<_>>().join(",");
    let mut lv: Vec<String> = q.levels.iter().filter(|n| (1..=4).contains(*n)).map(|n| n.to_string()).collect();
    if lv.is_empty() {
        lv = vec!["1".into(), "2".into(), "3".into()];
    }
    let script = include_str!("ps/events.ps1")
        .replace("{{DAYS}}", &q.days.clamp(1, 90).to_string())
        .replace("{{LOGS}}", &logs)
        .replace("{{LEVELS}}", &lv.join(","))
        .replace("{{MAX}}", "3000");
    let r = util::ps_json(&script, 240, "journaux").unwrap_or(Value::Null);
    let events = ja(util::jp(&r, "events"))
        .into_iter()
        .map(|e| {
            let t = js(util::jp(e, "t"));
            Ev {
                ms: parse_ms(&t),
                t,
                log: js(util::jp(e, "log")),
                lvl: util::jf(util::jp(e, "lvl")).unwrap_or(4.0) as i64,
                p: js(util::jp(e, "p")),
                id: util::jf(util::jp(e, "id")).unwrap_or(0.0) as i64,
                m: match util::jp(e, "m") {
                    Value::String(s) => s.clone(),
                    other => js(other),
                },
                d: ja(util::jp(e, "d")).into_iter().map(|x| match x {
                    Value::String(s) => s.clone(),
                    other => js(other),
                }).collect(),
            }
        })
        .collect();
    Raw {
        events,
        disks: str_map(util::jp(&r, "disks")),
        pci: str_map(util::jp(&r, "pci")),
        boots: ja(util::jp(&r, "boots")).into_iter().map(|b| parse_ms(&js(b))).filter(|b| *b > 0).collect(),
    }
}

// ─── Utilitaires de décodage ───

fn rx(s: &str) -> Regex {
    Regex::new(s).unwrap()
}

macro_rules! re {
    ($name:ident, $pat:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| rx($pat));
    };
}

re!(RE_HEX_IN, r"(?i)0x([0-9a-f]{1,8})\b");
re!(RE_PARAMS, r"\(([^)]*)\)");
re!(RE_DMP_M, r"(?i)[A-Z]:\\[^\s]+\.dmp");
re!(RE_PCI, r"(?i)0x([0-9a-f]{4})\s*:\s*0x([0-9a-f]{4})");
re!(RE_WHEA_COMP, r"(?i)(?:Composant|Component)\s*:\s*([^\r\n]+)");
re!(RE_STORE_APP, r"^[0-9A-Z]{12}-(.+)$");
re!(RE_HARDDISK, r"(?i)Harddisk(\d+)");
re!(RE_EXE_PATH, r"(?i)[A-Z]:\\[^\r\n]+\.exe");
re!(RE_DOTNET_APP, r"(?i)Application\s*:\s*([^\s\r\n]+)");
re!(RE_THREAT, r"(?i)(?:Nom|Name)\s*:\s*([^\r\n]+)");
re!(RE_HEX8_ONLY, r"(?i)^[0-9a-f]{8}$");
re!(RE_HAS_AF, r"(?i)[a-f]");
re!(RE_JUNK_LINE, r"^[\d\s|.\-]*$");

fn hex_in(s: &str) -> Option<u32> {
    RE_HEX_IN.captures(s).and_then(|c| u32::from_str_radix(&c[1], 16).ok())
}

/// parseInt(s, 10) de JavaScript : chiffres de tête, puis conversion non signée 32 bits (>>> 0).
fn parse_int10(s: &str) -> Option<i64> {
    let s = s.trim();
    let (neg, rest) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let n: i64 = digits.parse().ok().or_else(|| digits.parse::<i128>().ok().map(|x| x as i64))?;
    Some(if neg { -n } else { n })
}

fn u32w(n: i64) -> u32 {
    n as u32
}

fn hex8(n: u32) -> String {
    format!("0x{n:08X}")
}

fn num(v: &str) -> Option<u32> {
    let s = v.trim().trim_start_matches("%%");
    if s.len() > 2 && s[..2].eq_ignore_ascii_case("0x") {
        let h: String = s[2..].chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        return u64::from_str_radix(&h, 16).ok().map(|n| n as u32);
    }
    if RE_HEX8_ONLY.is_match(s) && RE_HAS_AF.is_match(s) {
        return u32::from_str_radix(s, 16).ok();
    }
    parse_int10(s).map(u32w)
}

fn hr(v: &str) -> String {
    match parse_int10(v) {
        Some(n) => hex8(u32w(n)),
        None => v.to_string(),
    }
}

fn line1(m: &str) -> String {
    m.lines().map(|s| s.trim()).find(|s| !s.is_empty()).unwrap_or("").to_string()
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() > n { format!("{}…", s.chars().take(n - 1).collect::<String>()) } else { s.to_string() }
}

fn bugcheck(code: u32) -> Option<(&'static str, &'static str)> {
    Some(match code {
        0x0A => ("IRQL_NOT_LESS_OR_EQUAL", "Pilote défectueux ou RAM instable."),
        0x1A => ("MEMORY_MANAGEMENT", "Erreur de gestion mémoire : RAM défectueuse ou instable (XMP), parfois un pilote."),
        0x1E => ("KMODE_EXCEPTION_NOT_HANDLED", "Exception dans un pilote noyau."),
        0x3B => ("SYSTEM_SERVICE_EXCEPTION", "Pilote ou composant système défaillant (souvent pilote graphique ou antivirus)."),
        0x50 => ("PAGE_FAULT_IN_NONPAGED_AREA", "Accès mémoire invalide : RAM, pilote ou fichier système corrompu."),
        0x7A => ("KERNEL_DATA_INPAGE_ERROR", "Lecture impossible depuis le disque (fichier d'échange) : disque ou câble défaillant."),
        0x7E => ("SYSTEM_THREAD_EXCEPTION_NOT_HANDLED", "Pilote défectueux."),
        0x7F => ("UNEXPECTED_KERNEL_MODE_TRAP", "Problème matériel (RAM, CPU) ou overclocking."),
        0x9F => ("DRIVER_POWER_STATE_FAILURE", "Pilote bloqué lors d'une mise en veille / sortie de veille."),
        0xA0 => ("INTERNAL_POWER_ERROR", "Erreur de gestion d'alimentation (veille prolongée)."),
        0xC2 => ("BAD_POOL_CALLER", "Pilote défectueux."),
        0xD1 => ("DRIVER_IRQL_NOT_LESS_OR_EQUAL", "Pilote défectueux (souvent réseau, WiFi ou USB)."),
        0xEF => ("CRITICAL_PROCESS_DIED", "Un processus système vital s'est arrêté : fichiers système corrompus ou disque défaillant."),
        0xF4 => ("CRITICAL_OBJECT_TERMINATION", "Processus critique arrêté : souvent disque ou câble SATA défaillant."),
        0x101 => ("CLOCK_WATCHDOG_TIMEOUT", "Un cœur du processeur ne répond plus : CPU instable, overclocking ou BIOS."),
        0x116 => ("VIDEO_TDR_FAILURE", "La carte graphique ne répond plus : pilote, surchauffe ou carte défaillante."),
        0x117 => ("VIDEO_TDR_TIMEOUT_DETECTED", "La carte graphique ne répond plus : pilote, surchauffe ou carte défaillante."),
        0x119 => ("VIDEO_SCHEDULER_INTERNAL_ERROR", "Erreur du pilote graphique."),
        0x124 => ("WHEA_UNCORRECTABLE_ERROR", "Erreur matérielle non corrigible : CPU, RAM, carte mère ou alimentation (vérifier l'overclocking et les températures)."),
        0x133 => ("DPC_WATCHDOG_VIOLATION", "Un pilote bloque le système trop longtemps (souvent stockage SSD/SATA ou firmware à mettre à jour)."),
        0x139 => ("KERNEL_SECURITY_CHECK_FAILURE", "Corruption détectée : pilote incompatible ou RAM défectueuse."),
        0x13A => ("KERNEL_MODE_HEAP_CORRUPTION", "Corruption mémoire par un pilote."),
        0x154 => ("UNEXPECTED_STORE_EXCEPTION", "Erreur du stockage ou de la compression mémoire : SSD/disque à vérifier."),
        0x1C7 => ("STORE_DATA_STRUCTURE_CORRUPTION", "Corruption mémoire : RAM ou disque."),
        0x19 => ("BAD_POOL_HEADER", "Corruption mémoire par un pilote."),
        0x24 => ("NTFS_FILE_SYSTEM", "Erreur du système de fichiers NTFS : lancer une vérification du disque."),
        0xC000_021A => ("WINLOGON_FATAL_ERROR", "Processus de connexion arrêté : fichiers système corrompus."),
        _ => return None,
    })
}

struct Bug {
    code: String,
    name: String,
    cause: String,
}

fn bugcheck_info(code: Option<u32>) -> Option<Bug> {
    let code = code?;
    let (name, cause) = bugcheck(code).unwrap_or((
        "Code inconnu",
        "Analyser le fichier de vidage mémoire (C:\\Windows\\Minidump) avec WinDbg ou BlueScreenView.",
    ));
    Some(Bug { code: hex8(code), name: name.into(), cause: cause.into() })
}

/// Codes d'exception (plantages d'applications, paramètres d'écran bleu).
fn exc_desc(n: u32) -> Option<&'static str> {
    Some(match n {
        0xC000_0005 => "violation d’accès mémoire",
        0xC000_0409 => "dépassement de tampon détecté",
        0xC000_0374 => "corruption du tas mémoire",
        0xC000_00FD => "débordement de pile",
        0x8000_0003 => "point d’arrêt (arrêt volontaire de l’application)",
        0xE043_4352 => "exception .NET non gérée",
        0xE06D_7363 => "exception C++ non gérée",
        0xC000_001D => "instruction illégale (processeur instable ou incompatible)",
        0xC000_0096 => "instruction privilégiée",
        0xC000_0006 => "erreur de lecture de page (disque ou réseau)",
        0xC000_0135 => "DLL introuvable",
        0xC000_0142 => "échec d’initialisation d’une DLL",
        0xC000_0417 => "paramètre invalide",
        0xC000_0602 => "arrêt immédiat demandé par l’application",
        0xC000_027B => "erreur d’application Microsoft Store",
        0x4000_0015 => "arrêt forcé (abort)",
        0xC000_0420 => "échec d’assertion",
        0xC000_041D => "exception dans une fonction de rappel",
        _ => return None,
    })
}

fn exc(v: &str) -> String {
    match num(v) {
        None => String::new(),
        Some(n) => match exc_desc(n) {
            Some(d) => format!("{} ({d})", hex8(n)),
            None => hex8(n),
        },
    }
}

/// Codes d'échec Windows Update.
fn wu_err(n: Option<u32>) -> Option<&'static str> {
    Some(match n? {
        0x8007_3D02 => "l’application est ouverte pendant la mise à jour : la fermer puis relancer la mise à jour",
        0x8007_0002 => "fichiers de mise à jour manquants : vider le cache Windows Update",
        0x8007_0003 => "chemin introuvable dans le cache Windows Update",
        0x8007_0005 => "accès refusé (antivirus ou droits)",
        0x8007_000D => "données de mise à jour corrompues : vider le cache Windows Update",
        0x8007_0070 => "espace disque insuffisant",
        0x8007_0643 => "échec de l’installateur (souvent .NET Framework ou Defender)",
        0x8007_3712 => "magasin de composants endommagé : lancer DISM",
        0x800F_081F => "sources de réparation introuvables : lancer DISM",
        0x800F_0922 => "partition réservée au système pleine, ou connexion / VPN coupé pendant l’installation",
        0x800F_0831 => "mise à jour précédente manquante : lancer DISM",
        0x800F_0988 => "nettoyage des composants nécessaire (DISM /StartComponentCleanup)",
        0x8024_200D => "téléchargement incomplet",
        0x8024_402C => "serveurs Windows Update injoignables (proxy ou DNS)",
        0x8024_0034 => "téléchargement échoué",
        0x8024_0017 => "mise à jour non applicable à ce PC",
        0x8024_A105 => "agent Windows Update en erreur",
        0x8024_6007 => "téléchargement non terminé",
        0x8007_05B4 => "délai dépassé",
        0x8007_0020 => "fichier verrouillé par un autre programme (souvent l’antivirus)",
        0xC190_0101 => "pilote incompatible pendant la mise à niveau de Windows",
        0xC190_0208 => "application incompatible qui bloque la mise à niveau",
        _ => return None,
    })
}

/// Codes d'erreur des services (Service Control Manager).
fn svc_err(n: Option<u32>) -> Option<&'static str> {
    Some(match n? {
        2 => "fichier du service introuvable (logiciel mal désinstallé)",
        3 => "chemin introuvable",
        5 => "accès refusé",
        50 => "fonction non prise en charge sur ce PC",
        87 => "paramètre incorrect",
        193 => "exécutable invalide ou corrompu",
        577 => "signature numérique invalide (fichier modifié ou bloqué)",
        1053 => "le service n’a pas répondu à temps",
        1058 => "service désactivé",
        1067 => "le processus s’est arrêté de façon inattendue",
        1068 => "un service dont il dépend n’a pas démarré",
        1069 => "échec d’ouverture de session du compte de service",
        1075 => "dépendance inexistante",
        1079 => "compte de service incorrect",
        1275 => "pilote bloqué par Windows",
        1455 => "fichier d’échange trop petit",
        _ => return None,
    })
}

/// Fabricants PCI (erreurs PCI Express).
fn pci_vendor(v: &str) -> Option<&'static str> {
    Some(match v {
        "10DE" => "NVIDIA",
        "1002" | "1022" => "AMD",
        "8086" => "Intel",
        "144D" => "Samsung",
        "15B7" => "Western Digital / SanDisk",
        "1987" => "Phison",
        "1C5C" => "SK hynix",
        "2646" => "Kingston",
        "1344" => "Micron / Crucial",
        "126F" => "Silicon Motion",
        "1E0F" => "KIOXIA",
        "1CC1" => "ADATA",
        "1D97" => "Lexar",
        "10EC" => "Realtek",
        "14E4" => "Broadcom",
        "168C" => "Qualcomm Atheros",
        "17CB" => "Qualcomm",
        "1B21" => "ASMedia",
        "1E49" => "YMTC",
        "1BB1" => "Seagate",
        "1E4B" => "MAXIO",
        _ => return None,
    })
}

pub struct Ctx {
    pub disks: HashMap<String, String>,
    pub pci: HashMap<String, String>,
}

fn pci_device(m: &str, ctx: &Ctx) -> Option<String> {
    let c = RE_PCI.captures(m)?;
    let k = format!("{}:{}", c[1].to_uppercase(), c[2].to_uppercase());
    Some(match ctx.pci.get(&k) {
        Some(n) if !n.is_empty() => n.clone(),
        _ => format!("{} {k}", pci_vendor(&k[..4]).unwrap_or("fabricant")),
    })
}

fn whea_component(m: &str) -> String {
    RE_WHEA_COMP.captures(m).map(|c| c[1].trim().to_string()).unwrap_or_default()
}

/// Paramètres d'un écran bleu : « 0x0000003b (0x00000000c0000005, 0x…, …) ».
fn bsod_details(e: &Ev) -> Vec<String> {
    let mut out = vec![];
    let src = if e.d(0).is_empty() { e.m.as_str() } else { e.d(0) };
    let code = hex_in(src);
    let params: Vec<String> = RE_PARAMS
        .captures(src)
        .map(|c| c[1].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if let (Some(c), Some(p0)) = (code, params.first()) {
        if [0x3B, 0x1E, 0x7E, 0x8E, 0x1000_007E, 0x1000_008E].contains(&c) {
            let mut h = p0.clone();
            if h.len() >= 2 && h[..2].eq_ignore_ascii_case("0x") {
                h = h[2..].to_string();
            }
            let h = h.trim_start_matches('0');
            let padded = format!("{h:0>8}");
            let last8 = &padded[padded.len() - 8..];
            out.push(format!("Exception : {}", exc(&format!("0x{last8}"))));
        }
    }
    if !params.is_empty() {
        out.push(format!("Paramètres : {}", params.join(", ")));
    }
    let dump = e
        .d
        .iter()
        .find(|x| x.to_lowercase().ends_with(".dmp"))
        .cloned()
        .or_else(|| RE_DMP_M.find(&e.m).map(|m| m.as_str().to_string()));
    if let Some(d) = dump {
        out.push(format!("Fichier de vidage : {d}"));
    }
    out
}

/// Kernel-Power 41 : BugcheckCode, P1..P4, SleepInProgress, PowerButtonTimestamp…
fn kp41_kind(e: &Ev) -> &'static str {
    if parse_int10(e.d(0)).is_some_and(|n| n != 0) {
        return "bsod";
    }
    if !e.d(6).is_empty() && e.d(6) != "0" {
        return "button";
    }
    if !e.d(5).is_empty() && e.d(5) != "0" {
        return "sleep";
    }
    "power"
}

fn store_app(s: &str) -> Option<String> {
    RE_STORE_APP.captures(s).map(|c| c[1].to_string())
}

/// Pilotes souvent cités dans les écrans bleus.
static DRIVERS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (r"^nvlddmkm", "pilote graphique NVIDIA"),
        (r"^(amdkmdag|atikmdag|amdkmpfd)", "pilote graphique AMD"),
        (r"^igd", "pilote graphique Intel"),
        (r"^(dxgkrnl|dxgmms\d|watchdog)", "noyau graphique DirectX de Windows (souvent déclenché par le pilote graphique)"),
        (r"^win32k", "composant graphique / fenêtres de Windows (souvent pilote graphique, RAM ou logiciel d’incrustation)"),
        (r"^(ntoskrnl|hal)", "noyau de Windows (cause réelle souvent matérielle : RAM, CPU, ou un autre pilote)"),
        (r"^(storport|stornvme|storahci|iastor|nvme|disk|classpnp|volmgr|ntfs|fltmgr)", "stockage / système de fichiers (SSD, contrôleur ou filtre antivirus)"),
        (r"^(tcpip|ndis|netio|afd|netwtw|netwbw|rt\d|e1[dcr]|rtwlan|athw|bcmwl)", "réseau (pilote de carte réseau ou WiFi)"),
        (r"^(usbxhci|usbport|usbhub|ucx01000|hidusb|hidclass)", "USB (contrôleur ou périphérique USB)"),
        (r"^(wdfilter|wdnisdrv|mpkslh)", "Microsoft Defender"),
        (r"^(klif|kl\w+)", "antivirus Kaspersky"),
        (r"^(asw|aswsp|aswsnx)", "antivirus Avast / AVG"),
        (r"^(bd\w+|gzflt|trufos)", "antivirus Bitdefender"),
        (r"^(eset|ehdrv|epfw)", "antivirus ESET"),
        (r"^(symefa|srtsp|bhdrvx|eeCtrl)", "antivirus Norton"),
        (r"^(portcls|ks|hdaudbus|rtkvhd|realtek)", "audio"),
        (r"^(cng|ksecdd)", "sécurité / chiffrement de Windows"),
    ]
    .into_iter()
    .map(|(p, d)| (rx(&format!("(?i){p}")), d))
    .collect()
});

fn driver_role(n: &str) -> Option<&'static str> {
    DRIVERS.iter().find(|(r, _)| r.is_match(n)).map(|(_, d)| *d)
}

fn driver_info(n: &str) -> String {
    driver_role(n).map(|d| format!("Pilote en cause : {d}.")).unwrap_or_default()
}

// ─── Base de connaissance ───

struct Hit {
    id: &'static str,
    key: String,
    sev: &'static str,
    cat: &'static str,
    title: String,
    cause: String,
    action: String,
    tool: Option<&'static str>,
    details: Vec<String>,
}

fn hit(id: &'static str, sev: &'static str, cat: &'static str, title: impl Into<String>, cause: impl Into<String>, action: impl Into<String>) -> Hit {
    Hit { id, key: String::new(), sev, cat, title: title.into(), cause: cause.into(), action: action.into(), tool: None, details: vec![] }
}

impl Hit {
    fn key(mut self, k: impl Into<String>) -> Self {
        self.key = k.into();
        self
    }
    fn tool(mut self, t: &'static str) -> Self {
        self.tool = Some(t);
        self
    }
    fn details(mut self, d: Vec<String>) -> Self {
        self.details = d.into_iter().filter(|x| !x.is_empty()).collect();
        self
    }
}

re!(RE_USERPROFILE, r"(?i)User Profiles? (General|Service)");

static RE_NETADAPTER: LazyLock<Regex> =
    LazyLock::new(|| rx(r"(?i)^(Netwtw\d*|e1[cdi]express|e1d|e2f|rt640x64|rtwlane|rtux64w10|Netwbw\d*|athw\w*|BCMWL\w*|mrvlpcie\w*)$"));
static RE_STOR: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)^(storahci|stornvme|iaStorA|iaStorAC|iaStorAVC|nvme|amd_sata|amdsata)$"));
static RE_GPUDRV: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)^(nvlddmkm|amdkmdag|amdwddmg|igfx|igfxn)$"));
static RE_SYS_MOD: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)ntdll|kernelbase|ucrtbase|msvcp|vcruntime"));
static RE_GFX_MOD: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)nvwgf|atiumd|amdxx|igd|d3d|dxgi"));

fn classify(e: &Ev, ctx: &Ctx) -> Option<Hit> {
    let (p, id) = (e.p.as_str(), e.id);

    // Écran bleu
    if (p == "Microsoft-Windows-WER-SystemErrorReporting" && id == 1001) || (p == "BugCheck" && id == 1001) {
        let code = hex_in(&e.m).or_else(|| hex_in(e.d(0)));
        let b = bugcheck_info(code);
        return Some(
            hit(
                "bsod",
                "error",
                "Stabilité",
                format!("Écran bleu {}", b.as_ref().map(|b| format!("{} ({})", b.name, b.code)).unwrap_or_default()),
                b.as_ref().map(|b| b.cause.clone()).unwrap_or_else(|| "Arrêt critique du système.".into()),
                "Mettre à jour les pilotes (chipset, graphique, stockage) et le BIOS, désactiver l'overclocking, puis lancer le diagnostic mémoire et un diagnostic PC complet.",
            )
            .key(code.map(|c| c.to_string()).unwrap_or_else(|| "?".into()))
            .tool("minidump")
            .details(bsod_details(e)),
        );
    }
    // Arrêt brutal
    if p == "Microsoft-Windows-Kernel-Power" && id == 41 {
        let k = kp41_kind(e);
        let bc = parse_int10(e.d(0)).map(u32w);
        let b = bugcheck_info(bc);
        let (title, cause, action) = match k {
            "bsod" => (
                format!("Redémarrage brutal après écran bleu ({})", b.as_ref().map(|b| b.name.as_str()).unwrap_or("?")),
                b.as_ref().map(|b| b.cause.clone()).unwrap_or_default(),
                "Mettre à jour les pilotes et le BIOS, désactiver l’overclocking, puis lancer le diagnostic mémoire et le diagnostic extrême.",
            ),
            "button" => (
                "Arrêt forcé par un appui long sur le bouton d’alimentation".to_string(),
                "Le PC a été éteint en maintenant le bouton d’alimentation : en général parce qu’il était figé ou ne répondait plus.".to_string(),
                "Si le PC se fige : vérifier les températures, lancer le diagnostic extrême et contrôler l’état du disque.",
            ),
            "sleep" => (
                "Arrêt brutal pendant la mise en veille ou la sortie de veille".to_string(),
                "Le PC s’est arrêté pendant un changement d’état de veille : pilote (graphique, réseau, USB), BIOS ou démarrage rapide en cause.".to_string(),
                "Mettre à jour les pilotes (chipset, graphique, réseau) et le BIOS ; désactiver le démarrage rapide si le problème revient.",
            ),
            _ => (
                "Arrêt brutal sans écran bleu (coupure d’alimentation)".to_string(),
                "Le PC s’est éteint d’un coup, sans écran bleu ni appui sur le bouton : coupure de courant, bloc d’alimentation défaillant ou surchauffe.".to_string(),
                "Vérifier l’alimentation (bloc, multiprise, onduleur) et les températures, puis lancer le diagnostic extrême.",
            ),
        };
        let details = if k == "bsod" {
            let c = bc.unwrap_or(0);
            let mut d = vec![format!("Code {}", hex8(c))];
            if [0x3B, 0x1E, 0x7E].contains(&c) && !e.d(1).is_empty() {
                d.push(format!("Exception : {}", exc(e.d(1))));
            }
            d
        } else {
            vec![]
        };
        return Some(hit("kp41", if k == "button" { "warn" } else { "error" }, "Stabilité", title, cause, action).key(k).tool("diag").details(details));
    }
    if p == "Microsoft-Windows-WER-SystemErrorReporting" && id == 1019 {
        let d0 = e.d(0);
        let cause = driver_info(d0);
        return Some(
            hit(
                "bsoddrv",
                "info",
                "Stabilité",
                format!("Pilote associé à un écran bleu : {}", if d0.is_empty() { "?" } else { d0 }),
                if cause.is_empty() { "Windows désigne ce pilote comme cause probable de l’écran bleu.".to_string() } else { cause },
                "Mettre à jour ou réinstaller le pilote (ou le logiciel) auquel il appartient.",
            )
            .key(d0.to_lowercase())
            .tool("drivers"),
        );
    }
    if p == "EventLog" && id == 6008 {
        return Some(hit("unexp", "warn", "Stabilité", "Arrêt précédent inattendu", "Windows ne s'est pas arrêté proprement.", "Voir les événements Kernel-Power 41 associés."));
    }
    if p == "Microsoft-Windows-WHEA-Logger" {
        let dev = pci_device(&e.m, ctx);
        let comp = whea_component(&e.m);
        let title = match (id, &dev) {
            (17, Some(d)) => format!("Erreur PCI Express corrigée sur « {d} »"),
            (17, None) => "Erreur PCI Express corrigée (WHEA 17)".into(),
            (47, _) => "Erreur mémoire corrigée (WHEA 47)".into(),
            (18, _) => "Erreur matérielle fatale du processeur (WHEA 18)".into(),
            (19, _) => "Erreur matérielle corrigée du processeur (WHEA 19)".into(),
            (1, _) => "Erreur matérielle (WHEA 1)".into(),
            _ => format!("Erreur matérielle WHEA {id}"),
        };
        let cause = match id {
            17 => "Un périphérique PCIe (carte graphique, SSD NVMe, carte réseau) génère des erreurs de bus, souvent liées à la gestion d'énergie ASPM.",
            47 => "La RAM a produit des erreurs corrigées : barrette instable ou défaillante.",
            _ => "Le processeur, la RAM ou la carte mère signale des erreurs : instabilité (overclocking, XMP, tension) ou composant défaillant.",
        };
        let action = if id == 17 {
            "Mettre à jour BIOS et pilotes chipset ; si l'erreur persiste, désactiver ASPM / PCIe Link State Power Management."
        } else {
            "Désactiver l'overclocking et le profil XMP pour tester, mettre à jour le BIOS, lancer le diagnostic mémoire et le diagnostic extrême."
        };
        let mut details = vec![];
        if !comp.is_empty() {
            details.push(format!("Composant : {comp}"));
        }
        if let Some(d) = &dev {
            details.push(format!("Périphérique : {d}"));
        }
        let key = format!("{id}:{}", dev.clone().unwrap_or_else(|| comp.clone()));
        return Some(hit("whea", if id == 17 || id == 47 { "warn" } else { "error" }, "Matériel", title, cause, action).key(key).tool("diag").details(details));
    }
    if (p == "disk" || p == "Disk") && [7, 11, 15, 51, 52, 153, 154, 157].contains(&id) {
        let n = RE_HARDDISK.captures(&e.m).map(|c| c[1].to_string());
        let name = match &n {
            Some(n) => match ctx.disks.get(n) {
                Some(d) if !d.is_empty() => format!("« {d} »"),
                _ => format!("n° {n} (amovible ou déconnecté)"),
            },
            None => String::new(),
        };
        let title = match id {
            7 => format!("Secteurs défectueux sur le disque {name}"),
            11 => format!("Erreur du contrôleur du disque {name}"),
            15 => format!("Disque {name} non prêt"),
            51 => format!("Erreur de pagination sur le disque {name}"),
            52 => format!("Défaillance SMART imminente du disque {name}"),
            153 => format!("Opérations disque réessayées sur {name}"),
            154 => format!("Erreur matérielle d'E/S sur {name}"),
            157 => format!("Disque {name} retiré à chaud"),
            _ => format!("Erreur disque {id}"),
        };
        let cause = match id {
            7 => "Le disque contient des secteurs illisibles : il est en train de se dégrader.",
            11 => "Problème de communication avec le disque : câble SATA, port, alimentation ou contrôleur.",
            51 => "Échec d'écriture/lecture lors de la pagination : souvent un périphérique USB débranché, un câble défectueux ou un disque en fin de vie.",
            52 => "Le disque prévient lui-même d'une panne prochaine.",
            153 => "Le disque a mis trop de temps à répondre : disque lent/défaillant, câble ou pilote de stockage.",
            157 => "Un disque (souvent USB) a été déconnecté sans être éjecté.",
            _ => "Erreur de stockage.",
        };
        let action = if id == 7 || id == 52 {
            "Sauvegarder immédiatement les données et prévoir le remplacement du disque. Vérifier l'état SMART avec CrystalDiskInfo."
        } else {
            "Vérifier les câbles / ports (essayer un autre port USB ou câble SATA), contrôler l'état SMART avec CrystalDiskInfo et lancer une vérification du disque."
        };
        return Some(
            hit("disk", if [7, 11, 52].contains(&id) { "error" } else { "warn" }, "Stockage", title, cause, action)
                .key(format!("{id}:{}", n.unwrap_or_default()))
                .tool("chkdsk"),
        );
    }
    if p == "Ntfs" && [55, 98, 137, 140].contains(&id) {
        return Some(
            hit(
                "ntfs",
                "error",
                "Stockage",
                "Corruption du système de fichiers NTFS",
                "La structure du système de fichiers est endommagée (arrêt brutal ou disque défaillant).",
                "Lancer une vérification du disque (chkdsk) puis contrôler l'état SMART.",
            )
            .tool("chkdsk"),
        );
    }
    if RE_STOR.is_match(p) && [129, 11, 153].contains(&id) {
        return Some(
            hit(
                "storreset",
                "warn",
                "Stockage",
                format!("Réinitialisation du contrôleur de stockage ({p})"),
                "Le SSD/disque ne répondait plus et a été réinitialisé : firmware, pilote de stockage, gestion d'énergie ou câble.",
                "Mettre à jour le firmware du SSD, le pilote de stockage / chipset et le BIOS ; vérifier le câble SATA.",
            )
            .tool("drivers"),
        );
    }
    if (p == "Display" && id == 4101) || (RE_GPUDRV.is_match(p) && [13, 14, 153, 4101].contains(&id)) {
        return Some(
            hit(
                "gpu",
                "warn",
                "Carte graphique",
                "Le pilote graphique a cessé de répondre et a été redémarré",
                "Plantage du pilote graphique (TDR) : pilote corrompu ou instable, surchauffe, overclocking GPU ou alimentation insuffisante.",
                "Réinstaller proprement le pilote graphique (DDU), vérifier les températures GPU et lancer le test GPU du diagnostic.",
            )
            .tool("drivers"),
        );
    }
    if p == "Microsoft-Windows-Kernel-Processor-Power" && id == 37 {
        return Some(
            hit(
                "cputhrottle",
                "warn",
                "Températures",
                "Processeur bridé par le firmware",
                "La fréquence du processeur a été réduite par le système (surchauffe ou limite d'alimentation).",
                "Nettoyer le refroidissement, vérifier la pâte thermique et le mode d'alimentation.",
            )
            .tool("diag"),
        );
    }
    if p == "Microsoft-Windows-Resource-Exhaustion-Detector" && id == 2004 {
        return Some(hit(
            "lowmem",
            "warn",
            "Mémoire",
            "Mémoire virtuelle épuisée",
            "Windows a manqué de mémoire : RAM insuffisante ou application qui consomme trop (fuite mémoire).",
            "Identifier l'application en cause (le message la cite), ajouter de la RAM ou augmenter le fichier d'échange.",
        ));
    }
    if p == "Service Control Manager" && [7000, 7001, 7009, 7011, 7022, 7023, 7024, 7026, 7031, 7032, 7034, 7038, 7043].contains(&id) {
        let svc = if e.d(0).is_empty() { "?" } else { e.d(0) };
        let what = if [7031, 7034].contains(&id) {
            "s'est arrêté de façon inattendue"
        } else if [7009, 7011, 7022].contains(&id) {
            "ne répond pas au démarrage"
        } else {
            "n'a pas pu démarrer"
        };
        let code = if [7000, 7009, 7011, 7023, 7024, 7038, 7043].contains(&id) { num(e.d(1)) } else { None };
        let mut details = vec![];
        if let Some(c) = code {
            details.push(match svc_err(Some(c)) {
                Some(d) => format!("Erreur {c} : {d}"),
                None => format!("Erreur {c}"),
            });
        }
        let msg = clip(&e.m.split_whitespace().collect::<Vec<_>>().join(" "), 240);
        if !msg.is_empty() {
            details.push(msg);
        }
        let cause = match svc_err(code) {
            Some(d) => format!("Cause indiquée par Windows : {d}."),
            None => "Service Windows ou logiciel tiers défaillant, mal désinstallé ou bloqué.".into(),
        };
        return Some(
            hit(
                "svc",
                if [7031, 7034].contains(&id) { "warn" } else { "info" },
                "Services",
                format!("Service « {svc} » {what}"),
                cause,
                "Si le service appartient à un logiciel inutilisé, le désinstaller ; sinon réinstaller / mettre à jour ce logiciel. Les services Windows peuvent être réparés avec SFC.",
            )
            .key(format!("{id}:{}", e.d(0)))
            .tool("sfc")
            .details(details),
        );
    }
    if p == "Microsoft-Windows-Kernel-PnP" && [219, 411].contains(&id) {
        return Some(
            hit(
                "kpnp",
                "info",
                "Pilotes",
                "Pilote de périphérique non chargé au démarrage",
                "Un pilote n'a pas pu être chargé (périphérique absent ou pilote incompatible).",
                "Vérifier le Gestionnaire de périphériques et mettre à jour le pilote concerné.",
            )
            .tool("drivers"),
        );
    }
    if (p == "Application Error" && id == 1000) || (p == "Application Hang" && id == 1002) {
        let app = if e.d(0).is_empty() { "?" } else { e.d(0) };
        let details = if id == 1000 {
            let mut d = vec![];
            if !e.d(1).is_empty() {
                d.push(format!("Version de l’application : {}", e.d(1)));
            }
            if !e.d(3).is_empty() {
                d.push(format!("Module en cause : {}", e.d(3)));
            }
            if !e.d(6).is_empty() {
                d.push(format!("Exception : {}", exc(e.d(6))));
            }
            if let Some(m) = RE_EXE_PATH.find(&e.m) {
                d.push(m.as_str().to_string());
            }
            d
        } else {
            let mut d = vec![];
            if !e.d(1).is_empty() {
                d.push(format!("Version de l’application : {}", e.d(1)));
            }
            if !e.d(5).is_empty() {
                d.push(format!("Emplacement : {}", e.d(5)));
            }
            d
        };
        let cause = if id == 1000 && !e.d(3).is_empty() {
            let m3 = e.d(3);
            let x = if e.d(6).is_empty() { String::new() } else { format!(" (exception {})", exc(e.d(6))) };
            let hint = if RE_SYS_MOD.is_match(m3) {
                "Module système générique : souvent un bug de l'application elle-même ou des bibliothèques Visual C++ à réparer."
            } else if RE_GFX_MOD.is_match(m3) {
                "Module graphique : mettre à jour / réinstaller le pilote graphique."
            } else {
                "Le module indique souvent le composant fautif (plugin, pilote, antivirus)."
            };
            format!("Module en cause : {m3}{x}. {hint}")
        } else {
            "L'application ne répondait plus.".into()
        };
        return Some(
            hit(
                "apperr",
                "info",
                "Applications",
                format!("{} de l'application « {app} »", if id == 1002 { "Blocage" } else { "Plantage" }),
                cause,
                "Mettre à jour ou réinstaller l'application ; si plusieurs applications plantent, réparer Windows (SFC/DISM) et tester la RAM.",
            )
            .key(format!("{id}:{}", e.d(0).to_lowercase()))
            .details(details),
        );
    }
    if p == ".NET Runtime" && [1026, 1023, 1025].contains(&id) {
        let app = RE_DOTNET_APP.captures(&e.m).map(|c| c[1].to_string()).unwrap_or_default();
        return Some(
            hit(
                "dotnet",
                "info",
                "Applications",
                if app.is_empty() { "Erreur .NET".to_string() } else { format!("Erreur .NET dans « {app} »") },
                "Exception non gérée dans une application .NET.",
                "Mettre à jour l'application ; réparer .NET Framework / .NET Runtime si plusieurs applications sont touchées.",
            )
            .key(format!("{id}:{app}")),
        );
    }
    if p == "Microsoft-Windows-WindowsUpdateClient" && [20, 25, 31].contains(&id) {
        let store = store_app(e.d(1));
        let code = if e.d(0).is_empty() { String::new() } else { format!(" ({})", hr(e.d(0))) };
        let werr = wu_err(num(e.d(0)));
        let title = match &store {
            Some(a) => format!("Échec de mise à jour de l’application Store « {a} »{code}"),
            None => format!("Échec d'installation d'une mise à jour Windows{code}"),
        };
        let mut details = vec![];
        if !e.d(1).is_empty() {
            details.push(format!("Mise à jour : {}", e.d(1)));
        }
        if let Some(w) = werr {
            details.push(format!("Code {} : {w}", hr(e.d(0))));
        }
        let cause = match werr {
            Some(w) => format!("Cause indiquée par le code d’erreur : {w}."),
            None => "Composants Windows Update corrompus, espace disque insuffisant ou fichiers système endommagés.".into(),
        };
        let action = if store.is_some() {
            "Fermer l’application puis relancer la mise à jour depuis le Microsoft Store (Bibliothèque → Obtenir les mises à jour)."
        } else {
            "Lancer l'utilitaire de résolution des problèmes Windows Update, puis DISM et SFC ; vérifier l'espace libre sur C:."
        };
        return Some(
            hit("wu", if store.is_some() { "info" } else { "warn" }, "Mises à jour", title, cause, action)
                .key(format!("{}:{}", e.d(0), e.d(1)))
                .tool("wu")
                .details(details),
        );
    }
    if p == "Microsoft-Windows-Servicing" || (p == "Microsoft-Windows-CBS" && e.lvl <= 2) {
        return Some(
            hit("wuservicing", "warn", "Mises à jour", "Erreur de maintenance des composants Windows", "Le magasin de composants Windows est endommagé.", "Lancer DISM puis SFC.")
                .tool("dism"),
        );
    }
    if p == "Tcpip" && id == 4199 {
        return Some(
            hit(
                "ipconflict",
                "warn",
                "Réseau",
                "Conflit d'adresse IP",
                "Un autre appareil du réseau utilise la même adresse IP.",
                "Passer en DHCP automatique ou changer l'IP fixe ; redémarrer la box si besoin.",
            )
            .tool("net"),
        );
    }
    if p.to_lowercase().contains("dhcp-client") && [1001, 1002, 1003, 50103].contains(&id) {
        return Some(
            hit(
                "dhcp",
                "warn",
                "Réseau",
                "Impossible d'obtenir une adresse IP (DHCP)",
                "La box / le serveur DHCP ne répond pas : câble, WiFi, box ou pilote réseau.",
                "Lancer la réparation réseau (release / renew, reset Winsock), vérifier le câble ou redémarrer la box.",
            )
            .tool("net"),
        );
    }
    if p.to_lowercase().contains("dns-client") && id == 1014 {
        return Some(
            hit(
                "dns",
                "info",
                "Réseau",
                "Délais de résolution DNS",
                "Les serveurs DNS ont mis trop de temps à répondre (connexion instable ou DNS lents).",
                "Vider le cache DNS ; utiliser des DNS fiables (box, 1.1.1.1, 8.8.8.8).",
            )
            .tool("net"),
        );
    }
    if RE_NETADAPTER.is_match(p) && e.lvl <= 3 {
        return Some(
            hit(
                "netadapter",
                "warn",
                "Réseau",
                format!("Erreurs de la carte réseau ({p})"),
                "Le pilote de la carte réseau signale des réinitialisations ou erreurs : pilote, gestion d'énergie ou interférences WiFi.",
                "Mettre à jour le pilote réseau depuis le site du fabricant et désactiver « Autoriser l'ordinateur à éteindre ce périphérique » dans ses propriétés.",
            )
            .key(p)
            .tool("drivers"),
        );
    }
    if p.to_lowercase().contains("windows defender") && [1006, 1007, 1015, 1116, 1117, 1118, 1119].contains(&id) {
        let name = RE_THREAT.captures(&e.m).map(|c| c[1].to_string()).unwrap_or_default();
        let what = match id {
            1117 => "Menace traitée",
            1118 | 1119 => "Échec du traitement d'une menace",
            _ => "Menace détectée",
        };
        return Some(
            hit(
                "defender",
                if id == 1117 { "warn" } else { "error" },
                "Sécurité",
                format!("{what} : {}", if name.is_empty() { "logiciel malveillant" } else { &name }),
                "Microsoft Defender a détecté un logiciel malveillant ou indésirable.",
                "Lancer une analyse complète (Malwarebytes, AdwCleaner) et vérifier les programmes installés.",
            )
            .key(format!("{id}:{name}"))
            .tool("clean"),
        );
    }
    if (p == "VSS" && [8193, 12, 13, 8194].contains(&id)) || (p == "volsnap" && [25, 36].contains(&id)) {
        return Some(hit(
            "vss",
            "info",
            "Sauvegarde",
            "Erreurs du service de clichés instantanés (VSS)",
            "Les points de restauration / sauvegardes peuvent échouer (service VSS ou espace réservé insuffisant).",
            "Vérifier l'espace disque ; redémarrer ; si besoin réenregistrer VSS ou désinstaller le logiciel de sauvegarde en conflit.",
        ));
    }
    if p.to_lowercase().contains("bitlocker") && e.lvl <= 2 {
        return Some(hit(
            "bitlocker",
            "info",
            "Sécurité",
            "Avertissement BitLocker",
            "BitLocker signale un problème de configuration (TPM, clé de récupération ou chiffrement de périphérique).",
            "Vérifier l'état BitLocker et la sauvegarde de la clé de récupération (compte Microsoft).",
        ));
    }
    if p == "Microsoft-Windows-Time-Service" && e.lvl <= 3 {
        return Some(hit(
            "time",
            "info",
            "Système",
            "Synchronisation de l'heure impossible",
            "Le serveur de temps n'est pas joignable.",
            "Vérifier la connexion Internet ; resynchroniser l'heure dans Paramètres → Heure.",
        ));
    }
    if RE_USERPROFILE.is_match(p) {
        return Some(hit(
            "userprofile",
            "info",
            "Système",
            "Avertissements du service de profils utilisateur",
            "Fichiers de profil verrouillés à la fermeture de session (souvent sans conséquence).",
            "Aucune action si aucun symptôme ; sinon redémarrer et vérifier l'antivirus / la synchronisation OneDrive.",
        ));
    }
    if p == "Microsoft-Windows-Search" {
        return Some(hit(
            "search",
            "info",
            "Système",
            "Avertissements de l'indexation Windows Search",
            "L'index de recherche rencontre des fichiers inaccessibles.",
            "Si la recherche Windows est lente ou incomplète : reconstruire l'index (Options d'indexation).",
        ));
    }
    // Bruit connu, sans conséquence
    let noise = (p == "Microsoft-Windows-DistributedCOM" && [10016, 10010, 10005].contains(&id))
        || p == "Microsoft-Windows-Perflib"
        || p == "VBScriptDeprecationAlert"
        || (p == "Microsoft-Windows-WMI" && id == 63)
        || p == "Microsoft-Windows-RestartManager"
        || (p == "Microsoft-Windows-Security-SPP" && [8198, 16385].contains(&id))
        || (p == "Microsoft-Windows-Winlogon" && id == 6004)
        || (p == "ESENT" && e.lvl == 3)
        || (p == ".NET Runtime" && id == 1022)
        || (p == "volmgr" && [161, 162].contains(&id));
    if noise {
        return Some(hit("noise", "ignore", "Sans gravité", format!("{p} {id}"), "Événement fréquent et sans conséquence, ignoré par le diagnostic.", ""));
    }
    None
}

fn uses_detail(id: &str) -> bool {
    matches!(id, "bsod" | "kp41" | "whea" | "svc" | "apperr" | "wu")
}

// ─── Analyse ───

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SampleEv {
    pub t: String,
    pub m: String,
    pub lvl: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub key: String,
    pub rule: Option<String>,
    pub known: bool,
    pub sev: String,
    pub cat: String,
    pub title: String,
    pub cause: String,
    pub action: String,
    pub tool: Option<String>,
    pub provider: String,
    pub id: i64,
    pub log: String,
    pub count: u32,
    pub first: String,
    pub last: String,
    pub lvl: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<SampleEv>,
    #[serde(default)]
    pub details: Vec<String>,
    pub recent: u32,
    pub days: u32,
    pub trend: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    /// Premier message (copie allégée pour le rapport de diagnostic).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<String>,
    #[serde(skip)]
    first_ms: i64,
    #[serde(skip)]
    last_ms: i64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Totals {
    pub critical: u32,
    pub error: u32,
    pub warning: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Day {
    pub c: u32,
    pub e: u32,
    pub w: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub days: u32,
    pub total: usize,
    pub totals: Totals,
    pub per_day: BTreeMap<String, Day>,
    pub groups: Vec<Group>,
    pub problems: Vec<Group>,
    pub summary: String,
}

fn sev_rank(s: &str) -> u8 {
    match s {
        "error" => 0,
        "warn" => 1,
        "info" | "unknown" => 2,
        _ => 3,
    }
}

pub fn analyze(raw: &Raw, days: u32) -> Analysis {
    let ctx = Ctx { disks: raw.disks.clone(), pci: raw.pci.clone() };
    let now = chrono::Utc::now().timestamp_millis();
    let mut groups: Vec<Group> = vec![];
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut ev_group: Vec<usize> = Vec::with_capacity(raw.events.len());
    let mut daysets: Vec<std::collections::HashSet<String>> = vec![];
    let mut out = Analysis { days, total: raw.events.len(), ..Default::default() };

    for e in &raw.events {
        let day = e.t.get(..10).unwrap_or("").to_string();
        let d = out.per_day.entry(day.clone()).or_default();
        match e.lvl {
            1 => {
                d.c += 1;
                out.totals.critical += 1;
            }
            2 => {
                d.e += 1;
                out.totals.error += 1;
            }
            _ => {
                d.w += 1;
                out.totals.warning += 1;
            }
        }
        let h = classify(e, &ctx);
        let k = match &h {
            Some(h) => format!("{}|{}", h.id, h.key),
            None => format!("?|{}|{}", e.p, e.id),
        };
        let gi = match index.get(&k) {
            Some(i) => *i,
            None => {
                let base = match &h {
                    Some(h) => (Some(h.id.to_string()), h.id != "noise", h.sev.to_string(), h.cat.to_string(), h.title.clone(), h.cause.clone(), h.action.clone(), h.tool.map(String::from)),
                    None => {
                        let l1 = line1(&e.m);
                        let title = if !l1.is_empty() && !RE_JUNK_LINE.is_match(&l1) { format!("{} : {}", e.p, clip(&l1, 110)) } else { format!("{} — événement {}", e.p, e.id) };
                        (None, false, if e.lvl <= 2 { "unknown".into() } else { "ignore".into() }, "Autres".into(), title, String::new(), String::new(), None)
                    }
                };
                groups.push(Group {
                    key: k.clone(),
                    rule: base.0,
                    known: base.1,
                    sev: base.2,
                    cat: base.3,
                    title: base.4,
                    cause: base.5,
                    action: base.6,
                    tool: base.7,
                    provider: e.p.clone(),
                    id: e.id,
                    log: e.log.clone(),
                    count: 0,
                    first: e.t.clone(),
                    last: e.t.clone(),
                    first_ms: e.ms,
                    last_ms: e.ms,
                    lvl: e.lvl,
                    samples: vec![],
                    details: vec![],
                    recent: 0,
                    days: 0,
                    trend: String::new(),
                    before: None,
                    driver: None,
                    sample: None,
                });
                daysets.push(Default::default());
                index.insert(k, groups.len() - 1);
                groups.len() - 1
            }
        };
        ev_group.push(gi);
        let g = &mut groups[gi];
        g.count += 1;
        daysets[gi].insert(day);
        if now - e.ms < 7 * 86_400_000 {
            g.recent += 1;
        }
        if let Some(h) = &h {
            if uses_detail(h.id) {
                for x in &h.details {
                    if g.details.len() < 6 && !g.details.contains(x) {
                        g.details.push(x.clone());
                    }
                }
            }
        }
        if e.ms < g.first_ms {
            g.first_ms = e.ms;
            g.first = e.t.clone();
        }
        if e.ms > g.last_ms {
            g.last_ms = e.ms;
            g.last = e.t.clone();
        }
        g.lvl = g.lvl.min(e.lvl);
        if g.samples.len() < 5 {
            g.samples.push(SampleEv { t: e.t.clone(), m: e.m.clone(), lvl: e.lvl });
        }
    }

    // Contexte : ce qui s'est produit dans les 15 minutes avant un écran bleu ou un arrêt brutal.
    let mut sorted: Vec<usize> = (0..raw.events.len()).collect();
    sorted.sort_by_key(|&i| raw.events[i].ms);
    let crash = |r: &Option<String>| matches!(r.as_deref(), Some("bsod" | "kp41" | "unexp"));
    for gi in 0..groups.len() {
        groups[gi].days = daysets[gi].len() as u32;
        let g = &groups[gi];
        let trend = if g.count == 1 {
            "Une seule fois".to_string()
        } else {
            format!(
                "{} fois sur {} jour(s){}",
                g.count,
                g.days,
                if g.recent > 0 { format!(", dont {} ces 7 derniers jours", g.recent) } else { ", aucune ces 7 derniers jours".into() }
            )
        };
        groups[gi].trend = trend;
        if !crash(&groups[gi].rule) {
            continue;
        }
        // L'événement est écrit au redémarrage : on regarde avant ce démarrage.
        let tl = groups[gi].last_ms;
        let boot = raw.boots.iter().filter(|&&b| b <= tl + 1000 && tl - b < 3_600_000).max().copied();
        let t1 = boot.unwrap_or(tl);
        let t0 = t1 - 15 * 60_000;
        let is_bsod = groups[gi].rule.as_deref() == Some("bsod") || (groups[gi].rule.as_deref() == Some("kp41") && groups[gi].key.ends_with("|bsod"));
        if is_bsod {
            let drv = sorted.iter().find(|&&i| groups[ev_group[i]].rule.as_deref() == Some("bsoddrv") && (raw.events[i].ms - tl).abs() < 30 * 60_000);
            if let Some(&i) = drv {
                let d0 = raw.events[i].d(0).to_string();
                if !d0.is_empty() {
                    let role = driver_role(&d0).map(|r| format!(" ({r})")).unwrap_or_default();
                    groups[gi].details.insert(0, format!("Pilote désigné par Windows : {d0}{role}"));
                    groups[gi].driver = Some(d0);
                }
            }
        }
        let mut before: Vec<String> = vec![];
        for &i in &sorted {
            let t = raw.events[i].ms;
            if t < t0 {
                continue;
            }
            if t >= t1 {
                break;
            }
            let og = &groups[ev_group[i]];
            if crash(&og.rule) || og.sev == "ignore" || before.contains(&og.title) {
                continue;
            }
            before.push(og.title.clone());
        }
        let n = before.len();
        groups[gi].before = Some(before.into_iter().skip(n.saturating_sub(5)).collect());
    }
    groups.sort_by(|a, b| sev_rank(&a.sev).cmp(&sev_rank(&b.sev)).then(b.count.cmp(&a.count)));
    // Un même plantage produit plusieurs événements (écran bleu 1001, Kernel-Power 41, EventLog 6008) : on n'en garde qu'un.
    let has_bsod = groups.iter().any(|g| g.rule.as_deref() == Some("bsod"));
    let has_kp = groups.iter().any(|g| g.rule.as_deref() == Some("kp41"));
    let dup = |g: &Group| {
        (g.rule.as_deref() == Some("kp41") && g.key.ends_with("|bsod") && has_bsod) || (g.rule.as_deref() == Some("unexp") && (has_kp || has_bsod))
    };
    out.problems = groups.iter().filter(|g| g.known && (g.sev == "error" || g.sev == "warn") && !dup(g)).cloned().collect();
    let errs = out.problems.iter().filter(|p| p.sev == "error").count();
    out.summary = if raw.events.is_empty() {
        "Aucun événement d'erreur ou d'avertissement sur la période.".into()
    } else if errs > 0 {
        format!("{errs} problème(s) important(s) identifié(s).")
    } else if !out.problems.is_empty() {
        format!("{} point(s) à surveiller, aucun problème grave identifié.", out.problems.len())
    } else {
        "Aucun problème connu identifié : les événements relevés sont sans gravité ou non reconnus.".into()
    };
    out.groups = groups;
    out
}

/// Export CSV (séparateur « ; », BOM UTF-8 pour Excel).
pub fn to_csv(groups: &[Group]) -> String {
    let q = |v: &str| format!("\"{}\"", v.replace('"', "\"\"").replace("\r\n", " ").replace('\n', " "));
    let mut rows = vec![
        ["Gravité", "Catégorie", "Problème", "Source", "ID", "Nombre", "Premier", "Dernier", "Cause", "Action", "Exemple"].map(|s| q(s)).join(";"),
    ];
    for g in groups {
        let ex = g.samples.first().map(|s| s.m.as_str()).unwrap_or("");
        rows.push(
            [&g.sev, &g.cat, &g.title, &g.provider, &g.id.to_string(), &g.count.to_string(), &g.first, &g.last, &g.cause, &g.action, &ex.to_string()]
                .iter()
                .map(|s| q(s))
                .collect::<Vec<_>>()
                .join(";"),
        );
    }
    format!("\u{feff}{}", rows.join("\r\n"))
}
