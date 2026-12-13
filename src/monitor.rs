//! Capteurs temps réel.
//! - Charge, fréquence, débits : compteurs de performance Windows (PDH, noms anglais non localisés).
//! - Températures / puissances : LibreHardwareMonitorLib (vendor/lhm, MPL-2.0) dans un processus
//!   PowerShell persistant. La température du processeur nécessite les droits administrateur et le
//!   pilote PawnIO. Replis : pilote NVIDIA (nvidia-smi) pour le GPU, zones thermiques ACPI pour le CPU.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::util;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub cpu: Option<f64>,
    pub perf: Option<f64>,
    pub mhz: Option<f64>,
    pub gpu: Option<f64>,
    pub disk_r: f64,
    pub disk_w: f64,
    pub disk_busy: f64,
    pub rx: f64,
    pub tx: f64,
    pub ram: f64,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub sensors: String,
    pub cpu_temp: Option<f64>,
    pub cpu_temp_src: Option<String>,
    pub gpu_temp: Option<f64>,
    pub gpu_temp_src: Option<String>,
    pub gpu_hotspot: Option<f64>,
    pub vrm_temp: Option<f64>,
    pub disk_temp: Option<f64>,
    pub cpu_power: Option<f64>,
    pub gpu_power: Option<f64>,
    pub cpu_temp_approx: bool,
    pub gpu_temp_approx: bool,
    /// Température la plus haute (garde-fou des tests de charge).
    pub temp: Option<f64>,
    /// Horodatage (ms).
    pub t: i64,
}

// ───────────────────────── Compteurs PDH ─────────────────────────

mod pdh {
    use windows::Win32::System::Performance::*;
    use windows::core::{HSTRING, PCWSTR};

    const FMT: PDH_FMT = PDH_FMT(0x0000_0200 | 0x0000_8000); // DOUBLE | NOCAP100
    const MORE_DATA: u32 = 0x8000_07D2;

    pub struct Query {
        q: PDH_HQUERY,
        counters: Vec<(&'static str, PDH_HCOUNTER, bool)>,
    }

    // Les poignées PDH ne sont utilisées que par le fil du monitoring.
    unsafe impl Send for Query {}

    impl Query {
        pub fn open() -> Option<Self> {
            let mut q = PDH_HQUERY::default();
            let r = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut q) };
            if r != 0 {
                return None;
            }
            Some(Self { q, counters: vec![] })
        }

        pub fn add(&mut self, key: &'static str, path: &str, multi: bool) {
            let mut c = PDH_HCOUNTER::default();
            let p = HSTRING::from(path);
            let r = unsafe { PdhAddEnglishCounterW(self.q, &p, 0, &mut c) };
            if r == 0 {
                self.counters.push((key, c, multi));
            }
        }

        pub fn collect(&self) {
            unsafe {
                PdhCollectQueryData(self.q);
            }
        }

        /// Valeur d'un compteur simple.
        pub fn value(&self, key: &str) -> Option<f64> {
            let (_, c, _) = self.counters.iter().find(|(k, _, m)| *k == key && !*m)?;
            let mut v = PDH_FMT_COUNTERVALUE::default();
            let r = unsafe { PdhGetFormattedCounterValue(*c, FMT, None, &mut v) };
            if r != 0 || v.CStatus > 1 {
                return None;
            }
            let d = unsafe { v.Anonymous.doubleValue };
            d.is_finite().then_some(d)
        }

        /// Valeurs de toutes les instances d'un compteur générique (nom d'instance, valeur).
        pub fn values(&self, key: &str) -> Vec<(String, f64)> {
            let Some((_, c, _)) = self.counters.iter().find(|(k, _, m)| *k == key && *m) else { return vec![] };
            let (mut size, mut count) = (0u32, 0u32);
            let r = unsafe { PdhGetFormattedCounterArrayW(*c, FMT, &mut size, &mut count, None) };
            if r != MORE_DATA || size == 0 {
                return vec![];
            }
            let mut buf: Vec<u64> = vec![0; (size as usize).div_ceil(8) + 1];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            let r = unsafe { PdhGetFormattedCounterArrayW(*c, FMT, &mut size, &mut count, Some(items)) };
            if r != 0 {
                return vec![];
            }
            let mut out = Vec::with_capacity(count as usize);
            for i in 0..count as usize {
                let it = unsafe { &*items.add(i) };
                if it.FmtValue.CStatus > 1 {
                    continue;
                }
                let name = unsafe { it.szName.to_string().unwrap_or_default() };
                let d = unsafe { it.FmtValue.Anonymous.doubleValue };
                if d.is_finite() {
                    out.push((name, d));
                }
            }
            out
        }
    }

    impl Drop for Query {
        fn drop(&mut self) {
            unsafe {
                PdhCloseQuery(self.q);
            }
        }
    }
}

// ───────────────────────── LibreHardwareMonitor ─────────────────────────

#[derive(Clone, Debug, Default)]
struct LhmRaw {
    lhm: Option<String>,
    hw: String,
    nv: Option<String>,
}

struct Row {
    kind: String,
    hw: String,
    name: String,
    v: Option<f64>,
}

enum Pat {
    Re(Regex),
    /// Tout nom qui ne contient pas ce motif.
    Not(Regex),
}

fn re(s: &str) -> Regex {
    Regex::new(&format!("(?i){s}")).unwrap()
}

fn pick(rows: &[Row], kind: &str, hw: &Regex, pats: &[Pat], max: bool) -> Option<f64> {
    for p in pats {
        // 0 = capteur inaccessible (sans droits admin).
        let hits: Vec<f64> = rows
            .iter()
            .filter(|r| r.kind == kind && hw.is_match(&r.hw))
            .filter(|r| match p {
                Pat::Re(x) => x.is_match(&r.name),
                Pat::Not(x) => !x.is_match(&r.name),
            })
            .filter_map(|r| r.v)
            .filter(|v| *v > 0.5 && *v < 250.0)
            .collect();
        if !hits.is_empty() {
            return Some(if max { hits.iter().cloned().fold(f64::MIN, f64::max) } else { hits[0] });
        }
    }
    None
}

struct Patterns {
    cpu: Regex,
    gpu: Regex,
    mb: Regex,
    disk: Regex,
    cpu_temp: Vec<Pat>,
    gpu_temp: Vec<Pat>,
    gpu_hot: Vec<Pat>,
    vrm: Vec<Pat>,
    disk_temp: Vec<Pat>,
    cpu_alt: Vec<Pat>,
    mb_cpu: Vec<Pat>,
    gpu_alt: Vec<Pat>,
    cpu_power: Vec<Pat>,
    gpu_power: Vec<Pat>,
}

static PATS: LazyLock<Patterns> = LazyLock::new(|| {
    let r = |v: &[&str]| v.iter().map(|s| Pat::Re(re(s))).collect::<Vec<_>>();
    Patterns {
        cpu: re("^Cpu$"),
        gpu: re("^Gpu"),
        mb: re("Motherboard|SuperIO|EmbeddedController"),
        disk: re("^Storage$"),
        cpu_temp: r(&[
            r"^Core \(Tctl/Tdie\)$", "^CPU Package$", r"^Core \(Tctl\)$", r"^Core \(Tdie\)$", "^Package$", "^Core Max$",
            "^Core Average$", r"^CCD\d? ?\(Tdie\)$", "^CPU Core$",
        ]),
        gpu_temp: r(&["^GPU Core$", "^GPU Edge$", "^GPU Temperature$"]),
        gpu_hot: r(&["^GPU Hot ?Spot$", "^GPU Junction$"]),
        vrm: r(&["VRM|MOS"]),
        disk_temp: r(&["^Composite Temperature$", "^Temperature$", "^Temperature #1$"]),
        cpu_alt: vec![Pat::Not(re("distance|tj ?max|delta"))],
        mb_cpu: r(&["^CPU( Socket| Package| Temp(erature)?)?$", "PECI|CPUTIN|CPU"]),
        gpu_alt: vec![Pat::Not(re("hot ?spot|junction|memory|vram|mem"))],
        cpu_power: r(&["^Package$", "^CPU Package$", "^CPU Cores$"]),
        gpu_power: r(&["^GPU Package$", "^GPU Power$", "^GPU Total$", "^GPU Core$"]),
    }
});

#[derive(Default)]
struct Lhm {
    cpu_temp: Option<f64>,
    gpu_temp: Option<f64>,
    gpu_hotspot: Option<f64>,
    vrm_temp: Option<f64>,
    disk_temp: Option<f64>,
    cpu_temp_alt: Option<f64>,
    mb_cpu_temp: Option<f64>,
    gpu_temp_alt: Option<f64>,
    cpu_power: Option<f64>,
    gpu_power: Option<f64>,
}

fn parse_lhm(txt: &str) -> Lhm {
    let rows: Vec<Row> = txt
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut it = l.split('\t');
            Row {
                kind: it.next().unwrap_or("").to_string(),
                hw: it.next().unwrap_or("").to_string(),
                name: it.next().unwrap_or("").to_string(),
                v: it.next().and_then(|v| v.trim().parse().ok()),
            }
        })
        .collect();
    let p = &*PATS;
    Lhm {
        cpu_temp: pick(&rows, "Temperature", &p.cpu, &p.cpu_temp, false),
        gpu_temp: pick(&rows, "Temperature", &p.gpu, &p.gpu_temp, false),
        gpu_hotspot: pick(&rows, "Temperature", &p.gpu, &p.gpu_hot, false),
        vrm_temp: pick(&rows, "Temperature", &p.mb, &p.vrm, true),
        disk_temp: pick(&rows, "Temperature", &p.disk, &p.disk_temp, true),
        cpu_temp_alt: pick(&rows, "Temperature", &p.cpu, &p.cpu_alt, true),
        mb_cpu_temp: pick(&rows, "Temperature", &p.mb, &p.mb_cpu, false),
        gpu_temp_alt: pick(&rows, "Temperature", &p.gpu, &p.gpu_alt, true),
        cpu_power: pick(&rows, "Power", &p.cpu, &p.cpu_power, false),
        gpu_power: pick(&rows, "Power", &p.gpu, &p.gpu_power, false),
    }
}

pub fn lhm_dir() -> std::path::PathBuf {
    crate::lhm::dir()
}

fn nvsmi() -> String {
    util::env_path("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()).join("System32").join("nvidia-smi.exe").to_string_lossy().to_string()
}

fn start_sidecar(latest: Arc<Mutex<Option<LhmRaw>>>) -> Option<Child> {
    let script = include_str!("ps/sensors_loop.ps1")
        .replace("{{LHM_DIR}}", &util::ps_quote(&lhm_dir().to_string_lossy()))
        .replace("{{NVSMI}}", &util::ps_quote(&nvsmi()));
    let file = util::ps_file(&script, "capteurs");
    let mut child = util::ps_command(&file).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let out = child.stdout.take()?;
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines() {
            let Ok(l) = line else { break };
            let l = l.trim();
            if !l.starts_with('{') {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(l) {
                let raw = LhmRaw {
                    lhm: v.get("lhm").and_then(|x| x.as_str()).map(String::from),
                    hw: v.get("hw").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    nv: v.get("nv").and_then(|x| x.as_str()).map(String::from),
                };
                *latest.lock().unwrap() = Some(raw);
            }
        }
    });
    Some(child)
}

// ───────────────────────── Monitor ─────────────────────────

#[derive(Default)]
struct Inner {
    users: usize,
    running: bool,
    restart: bool,
    last: Option<Sample>,
    history: VecDeque<(u64, Sample)>,
    seq: u64,
}

static MON: LazyLock<Mutex<Inner>> = LazyLock::new(|| Mutex::new(Inner::default()));

/// Tant qu'une garde existe, les capteurs sont lus.
pub struct Guard(());

impl Drop for Guard {
    fn drop(&mut self) {
        let mut m = MON.lock().unwrap();
        m.users = m.users.saturating_sub(1);
    }
}

pub fn acquire() -> Guard {
    let mut m = MON.lock().unwrap();
    m.users += 1;
    if !m.running {
        m.running = true;
        std::thread::Builder::new().name("capteurs".into()).spawn(run_loop).ok();
    }
    Guard(())
}

pub fn last() -> Option<Sample> {
    MON.lock().unwrap().last.clone()
}

pub fn seq() -> u64 {
    MON.lock().unwrap().seq
}

/// Échantillons reçus après `seq`.
pub fn since(seq: u64) -> Vec<Sample> {
    MON.lock().unwrap().history.iter().filter(|(s, _)| *s > seq).map(|(_, x)| x.clone()).collect()
}

pub fn history(n: usize) -> Vec<Sample> {
    let m = MON.lock().unwrap();
    let skip = m.history.len().saturating_sub(n);
    m.history.iter().skip(skip).map(|(_, x)| x.clone()).collect()
}

/// Relance la lecture des températures (ex. après l'installation de PawnIO) si elle tourne.
pub fn restart() {
    MON.lock().unwrap().restart = true;
}

fn run_loop() {
    let mut q = pdh::Query::open();
    if let Some(q) = q.as_mut() {
        q.add("cpu", r"\Processor Information(_Total)\% Processor Utility", false);
        q.add("perf", r"\Processor Information(_Total)\% Processor Performance", false);
        q.add("gpu", r"\GPU Engine(*)\Utilization Percentage", true);
        q.add("diskR", r"\PhysicalDisk(_Total)\Disk Read Bytes/sec", false);
        q.add("diskW", r"\PhysicalDisk(_Total)\Disk Write Bytes/sec", false);
        q.add("diskBusy", r"\PhysicalDisk(_Total)\% Disk Time", false);
        q.add("rx", r"\Network Interface(*)\Bytes Received/sec", true);
        q.add("tx", r"\Network Interface(*)\Bytes Sent/sec", true);
        q.add("tzHi", r"\Thermal Zone Information(*)\High Precision Temperature", true);
        q.add("tz", r"\Thermal Zone Information(*)\Temperature", true);
        q.collect();
    }
    let base = crate::sysinfo::base_mhz();
    let latest: Arc<Mutex<Option<LhmRaw>>> = Arc::new(Mutex::new(None));
    let mut child = start_sidecar(latest.clone());
    loop {
        std::thread::sleep(Duration::from_millis(1000));
        {
            let mut m = MON.lock().unwrap();
            if m.users == 0 {
                m.running = false;
                break;
            }
            if m.restart {
                m.restart = false;
                if let Some(mut c) = child.take() {
                    let _ = c.kill();
                }
                *latest.lock().unwrap() = None;
                drop(m);
                child = start_sidecar(latest.clone());
            }
        }
        let raw = latest.lock().unwrap().clone();
        let s = build_sample(q.as_ref(), base, raw.as_ref());
        let mut m = MON.lock().unwrap();
        m.seq += 1;
        let seq = m.seq;
        m.last = Some(s.clone());
        m.history.push_back((seq, s));
        if m.history.len() > 3600 {
            m.history.pop_front();
        }
        drop(m);
        util::repaint();
        crate::overlay::repaint();
    }
    if let Some(mut c) = child {
        let _ = c.kill();
    }
}

fn build_sample(q: Option<&pdh::Query>, base: f64, raw: Option<&LhmRaw>) -> Sample {
    let mut s = Sample::default();
    if let Some(q) = q {
        q.collect();
        s.cpu = q.value("cpu").map(|v| v.clamp(0.0, 100.0));
        s.perf = q.value("perf").map(|v| v.round());
        if let Some(p) = q.value("perf") {
            if base > 0.0 {
                s.mhz = Some((base * p / 100.0).round());
            }
        }
        // GPU : moteur le plus chargé (somme par type de moteur, tous processus confondus).
        let mut per: HashMap<String, f64> = HashMap::new();
        for (name, v) in q.values("gpu") {
            if let Some(t) = name.split("engtype_").nth(1) {
                *per.entry(t.to_string()).or_default() += v;
            }
        }
        let g = per.values().cloned().fold(0.0, f64::max);
        s.gpu = Some(util::round1(g.min(100.0)));
        s.disk_r = q.value("diskR").unwrap_or(0.0);
        s.disk_w = q.value("diskW").unwrap_or(0.0);
        s.disk_busy = q.value("diskBusy").unwrap_or(0.0).min(100.0);
        s.rx = q.values("rx").iter().map(|x| x.1).sum();
        s.tx = q.values("tx").iter().map(|x| x.1).sum();
    }
    let (total, free) = crate::sysinfo::mem_status();
    if total > 0 {
        s.ram = util::round1((total - free) as f64 / total as f64 * 100.0);
        s.ram_used_gb = util::round1((total - free) as f64 / 1_073_741_824.0);
        s.ram_total_gb = util::round1(total as f64 / 1_073_741_824.0);
    }
    // Zone thermique ACPI la plus chaude (repli de la température CPU).
    let acpi = q.and_then(|q| {
        let hi = q.values("tzHi");
        let lo = q.values("tz");
        let pick = |vals: Vec<f64>| vals.into_iter().filter(|c| *c > 5.0 && *c < 130.0).fold(None, |b: Option<f64>, c| Some(b.map_or(c, |b| b.max(c))));
        let best = pick(hi.iter().filter(|(_, v)| *v > 0.0).map(|(_, v)| v / 10.0 - 273.15).collect())
            .or_else(|| pick(lo.iter().filter(|(_, v)| *v > 0.0).map(|(_, v)| v - 273.15).collect()));
        best.map(util::round1)
    });

    let lhm = raw.and_then(|r| r.lhm.as_deref()).filter(|t| *t != "OFF").map(parse_lhm);
    s.sensors = if lhm.is_some() { "lhm".into() } else { "off".into() };
    let l = lhm.unwrap_or_default();
    s.cpu_temp = l.cpu_temp;
    s.gpu_temp = l.gpu_temp;
    s.gpu_hotspot = l.gpu_hotspot;
    s.vrm_temp = l.vrm_temp;
    s.disk_temp = l.disk_temp;
    s.cpu_power = l.cpu_power;
    s.gpu_power = l.gpu_power;

    // Température CPU : capteur principal, puis autre capteur du processeur, carte mère, zone ACPI.
    if s.cpu_temp.is_some() {
        s.cpu_temp_src = Some("lhm".into());
    } else if let Some(v) = l.cpu_temp_alt {
        s.cpu_temp = Some(v);
        s.cpu_temp_src = Some("cores".into());
    } else if let Some(v) = l.mb_cpu_temp {
        s.cpu_temp = Some(v);
        s.cpu_temp_src = Some("mb".into());
    } else if let Some(v) = acpi {
        s.cpu_temp = Some(v);
        s.cpu_temp_src = Some("acpi".into());
    }
    // Température GPU : capteur principal, autre capteur du GPU, pilote NVIDIA, point chaud, puis
    // température du processeur si la machine n'a qu'un GPU intégré (même puce).
    if s.gpu_temp.is_some() {
        s.gpu_temp_src = Some("lhm".into());
    } else if let Some(v) = l.gpu_temp_alt {
        s.gpu_temp = Some(v);
        s.gpu_temp_src = Some("lhm".into());
    }
    let nv = raw.and_then(|r| r.nv.clone()).filter(|x| !x.trim().is_empty());
    if let Some(nv) = &nv {
        let mut it = nv.split(',').map(|x| x.trim().parse::<f64>().ok());
        let t = it.next().flatten();
        let p = it.next().flatten();
        if let (Some(t), None) = (t, s.gpu_temp) {
            s.gpu_temp = Some(t);
            s.gpu_temp_src = Some("nv".into());
        }
        if let (Some(p), None) = (p, s.gpu_power) {
            s.gpu_power = Some(p);
        }
    }
    if s.gpu_temp.is_none() && s.gpu_hotspot.is_some() {
        s.gpu_temp = s.gpu_hotspot;
        s.gpu_temp_src = Some("hotspot".into());
    }
    let hw = raw.map(|r| r.hw.as_str()).unwrap_or("");
    let dedicated = re("Gpu(Nvidia|Amd)").is_match(hw) || nv.is_some();
    if s.gpu_temp.is_none() && s.cpu_temp.is_some() && !hw.is_empty() && !dedicated {
        s.gpu_temp = s.cpu_temp;
        s.gpu_temp_src = Some("cpu".into());
    }
    s.cpu_temp_approx = matches!(s.cpu_temp_src.as_deref(), Some("mb" | "acpi"));
    s.gpu_temp_approx = matches!(s.gpu_temp_src.as_deref(), Some("hotspot" | "cpu"));
    for v in [&mut s.cpu_temp, &mut s.gpu_temp, &mut s.gpu_hotspot, &mut s.vrm_temp, &mut s.disk_temp, &mut s.cpu_power, &mut s.gpu_power] {
        if let Some(x) = v {
            *x = util::round1(*x);
        }
    }
    s.temp = [s.cpu_temp, s.gpu_temp, s.gpu_hotspot].into_iter().flatten().reduce(f64::max);
    s.t = chrono::Utc::now().timestamp_millis();
    s
}
