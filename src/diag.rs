//! Moteur de diagnostic : profils, tests de charge, mesures et analyse.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::monitor::{self, Sample};
use crate::util::{self, Level, ja, jb, jf, jp, js, log};
use crate::{events, gpu, stress, sysinfo};

pub struct Profile {
    pub id: &'static str,
    pub name: &'static str,
    pub steps: &'static [&'static str],
}

pub const PROFILES: &[Profile] = &[
    Profile { id: "config", name: "Export configuration", steps: &["inventory", "health"] },
    Profile { id: "quick", name: "Diagnostic rapide", steps: &["inventory", "health", "idle:10", "cpu1:20", "cpuN:20", "gpu:30", "mix:40", "disk"] },
    Profile { id: "long", name: "Diagnostic long", steps: &["inventory", "health", "idle:10", "cpu1:30", "cpuN:60", "gpu:60", "mix:900", "disk"] },
    Profile { id: "extreme", name: "Diagnostic extrême", steps: &["inventory", "health", "idle:10", "power:900", "disk"] },
];

pub fn profile(id: &str) -> &'static Profile {
    PROFILES.iter().find(|p| p.id == id).unwrap_or(&PROFILES[1])
}

pub fn step_label(k: &str) -> &'static str {
    match k {
        "inventory" => "Lecture de la configuration matérielle et logicielle",
        "health" => "Analyse des journaux et de la santé du système",
        "idle" => "Observation du système au repos",
        "cpu1" => "Test CPU — 1 cœur",
        "cpuN" => "Test CPU — multi-cœurs",
        "gpu" => "Test GPU 3D",
        "mix" => "Test combiné CPU multi-cœurs + GPU",
        "power" => "Test extrême CPU + GPU + RAM (alimentation)",
        "disk" => "Test de débit des stockages",
        _ => "",
    }
}

pub fn split_step(s: &str) -> (&str, Option<u64>) {
    match s.split_once(':') {
        Some((k, d)) => (k, d.parse().ok()),
        None => (s, None),
    }
}

fn step_cost(s: &str) -> u64 {
    let (k, d) = split_step(s);
    d.unwrap_or(match k {
        "inventory" => 25,
        "health" => 20,
        "disk" => 40,
        _ => 0,
    })
}

pub fn step_estimate(steps: &[&str]) -> u64 {
    steps.iter().map(|s| step_cost(s)).sum()
}

// ───────────────────────── Résultats ─────────────────────────

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SensorStats {
    pub cpu_avg: Option<f64>,
    pub mhz_avg: Option<f64>,
    pub mhz_min: Option<f64>,
    pub mhz_max: Option<f64>,
    pub gpu_avg: Option<f64>,
    pub temp_avg: Option<f64>,
    pub temp_max: Option<f64>,
    pub ram_avg: Option<f64>,
    pub n: usize,
    pub cpu_temp_avg: Option<f64>,
    pub cpu_temp_max: Option<f64>,
    pub gpu_temp_avg: Option<f64>,
    pub gpu_temp_max: Option<f64>,
    pub hotspot_max: Option<f64>,
    pub vrm_max: Option<f64>,
    pub cpu_power_max: Option<f64>,
    pub gpu_power_max: Option<f64>,
    pub cpu_temp_approx: bool,
    pub gpu_shared: bool,
    pub temp_source: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesPt {
    pub cpu: Option<f64>,
    pub mhz: Option<f64>,
    pub gpu: Option<f64>,
    pub temp: Option<f64>,
    pub cpu_temp: Option<f64>,
    pub gpu_temp: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuRes {
    pub renderer: Option<String>,
    pub fps_avg: i64,
    pub fps_min: Option<f64>,
    pub score: i64,
    pub error: Option<String>,
    pub score_first: Option<i64>,
    pub score_last: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemRes {
    pub errors: u64,
    pub gb_checked: u64,
    pub alloc_fail: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResult {
    pub kind: String,
    pub seconds: u64,
    pub completed: bool,
    pub sensors: SensorStats,
    pub series: Vec<SeriesPt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_score: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_crashed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<GpuRes>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mem: Option<MemRes>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskRes {
    pub drive: String,
    pub seq_read: Option<i64>,
    pub seq_write: Option<i64>,
    pub ran_read: Option<i64>,
    #[serde(default)]
    pub need_admin: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventsSummary {
    pub total: usize,
    pub totals: events::Totals,
    pub summary: String,
    pub problems: Vec<events::Group>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Finding {
    pub level: String,
    pub area: String,
    pub title: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagResult {
    pub profile: String,
    pub profile_name: String,
    pub note: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub version: String,
    pub inventory: Value,
    pub health: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<EventsSummary>,
    pub tests: Vec<TestResult>,
    #[serde(default)]
    pub disk: Vec<DiskRes>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whea_during: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp_abort: Option<f64>,
    pub findings: Vec<Finding>,
    pub score: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_file: Option<String>,
}

impl DiagResult {
    pub fn test(&self, k: &str) -> Option<&TestResult> {
        self.tests.iter().find(|t| t.kind == k)
    }
}

// ───────────────────────── Progression partagée avec l'interface ─────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Live {
    pub running: bool,
    pub cur: usize,
    pub label: String,
    pub pct: u64,
    pub total: u64,
    pub elapsed: u64,
}

pub static LIVE: LazyLock<Mutex<Live>> = LazyLock::new(|| Mutex::new(Live::default()));
static CANCEL: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn cancel() {
    CANCEL.store(true, Ordering::Relaxed);
}

pub fn running() -> bool {
    RUNNING.load(Ordering::Relaxed)
}

fn set_live(f: impl FnOnce(&mut Live)) {
    f(&mut LIVE.lock().unwrap());
    util::repaint();
    crate::overlay::repaint();
}

struct Cancelled;

fn check() -> Result<(), Cancelled> {
    if CANCEL.load(Ordering::Relaxed) { Err(Cancelled) } else { Ok(()) }
}

// ───────────────────────── Mesures ─────────────────────────

fn avg(a: &[f64]) -> Option<f64> {
    (!a.is_empty()).then(|| a.iter().sum::<f64>() / a.len() as f64)
}
fn maxf(a: &[f64]) -> Option<f64> {
    a.iter().cloned().reduce(f64::max)
}
fn minf(a: &[f64]) -> Option<f64> {
    a.iter().cloned().reduce(f64::min)
}
fn r1(x: Option<f64>) -> Option<f64> {
    x.map(util::round1)
}

fn sample_stats(s: &[Sample]) -> SensorStats {
    let pick = |f: fn(&Sample) -> Option<f64>| s.iter().filter_map(f).collect::<Vec<_>>();
    let mhz = pick(|x| x.mhz);
    let mhz_avg = avg(&mhz).map(|v| v.round()).filter(|v| *v > 0.0);
    SensorStats {
        cpu_avg: r1(avg(&pick(|x| x.cpu))),
        mhz_avg,
        mhz_min: minf(&mhz),
        mhz_max: maxf(&mhz),
        gpu_avg: r1(avg(&pick(|x| x.gpu))),
        temp_avg: r1(avg(&pick(|x| x.temp))),
        temp_max: maxf(&pick(|x| x.temp)),
        ram_avg: r1(avg(&pick(|x| Some(x.ram)))),
        n: s.len(),
        cpu_temp_avg: r1(avg(&pick(|x| x.cpu_temp))),
        cpu_temp_max: maxf(&pick(|x| x.cpu_temp)),
        gpu_temp_avg: r1(avg(&pick(|x| x.gpu_temp))),
        gpu_temp_max: maxf(&pick(|x| x.gpu_temp)),
        hotspot_max: maxf(&pick(|x| x.gpu_hotspot)),
        vrm_max: maxf(&pick(|x| x.vrm_temp)),
        cpu_power_max: maxf(&pick(|x| x.cpu_power)),
        gpu_power_max: maxf(&pick(|x| x.gpu_power)),
        cpu_temp_approx: s.iter().any(|x| x.cpu_temp.is_some()) && s.iter().all(|x| x.cpu_temp.is_none() || x.cpu_temp_approx),
        gpu_shared: s.iter().any(|x| x.gpu_temp.is_some()) && s.iter().all(|x| x.gpu_temp.is_none() || x.gpu_temp_src.as_deref() == Some("cpu")),
        temp_source: if s.iter().any(|x| x.cpu_temp_src.as_deref() == Some("lhm")) {
            Some("lhm".into())
        } else if s.iter().any(|x| x.cpu_temp_src.as_deref() == Some("acpi")) {
            Some("acpi".into())
        } else if s.iter().any(|x| x.gpu_temp.is_some()) {
            Some("gpu".into())
        } else {
            None
        },
    }
}

fn series(s: &[Sample]) -> Vec<SeriesPt> {
    s.iter().map(|x| SeriesPt { cpu: x.cpu, mhz: x.mhz, gpu: x.gpu, temp: x.temp, cpu_temp: x.cpu_temp, gpu_temp: x.gpu_temp }).collect()
}

struct Ctx {
    temp_limit: f64,
    gpu_available: Option<bool>,
    temp_abort: Option<f64>,
}

/// Attente interruptible avec progression et garde-fou température. false = limite atteinte.
fn hold(seconds: u64, ctx: &mut Ctx, label: &str) -> Result<bool, Cancelled> {
    let start = Instant::now();
    while start.elapsed().as_secs_f64() < seconds as f64 {
        check()?;
        let el = start.elapsed().as_secs();
        set_live(|l| {
            l.label = label.to_string();
            l.elapsed = el;
            l.total = seconds;
        });
        if let Some(t) = monitor::last().and_then(|s| s.temp) {
            if ctx.temp_limit > 0.0 && t >= ctx.temp_limit {
                log(format!("Sécurité : température {t} °C ≥ {} °C, arrêt du test.", ctx.temp_limit), Level::Error);
                ctx.temp_abort = Some(t);
                return Ok(false);
            }
        }
        util::sleep_ms(500);
    }
    Ok(true)
}

fn stress_phase(kind: &str, seconds: u64, ctx: &mut Ctx) -> Result<TestResult, Cancelled> {
    let seq0 = monitor::seq();
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let cpu = match kind {
        "cpu1" => Some(stress::start(1, stress::Mode::Cpu)),
        "cpuN" => Some(stress::start(threads, stress::Mode::Cpu)),
        // Un thread laissé libre pour que le rendu 3D reste alimenté pendant les tests combinés.
        "mix" | "power" => Some(stress::start(threads.saturating_sub(1).max(1), stress::Mode::Cpu)),
        _ => None,
    };
    let gpu_run = if matches!(kind, "gpu" | "mix" | "power") && ctx.gpu_available != Some(false) { Some(gpu::start()) } else { None };
    let mem = if kind == "power" {
        let (_, free) = sysinfo::mem_status();
        let free_mb = (free / 1_048_576) as f64;
        let per = ((free_mb * 0.6 / 2.0).floor() as usize).clamp(64, 1024);
        log(format!("   Test mémoire : 2 × {per} Mo (motifs écrits puis vérifiés en boucle)"), Level::Dim);
        Some(stress::start(2, stress::Mode::Mem { mb: per }))
    } else {
        None
    };
    let t0 = Instant::now();
    let res = hold(seconds, ctx, step_label(kind));
    let elapsed = t0.elapsed().as_secs_f64().max(1.0);
    let cs = cpu.map(|c| c.stop());
    let gs = gpu_run.map(|g| g.stop());
    let ms = mem.map(|m| m.stop());
    let ok = res?;
    let samples = monitor::since(seq0);
    let mut out = TestResult { kind: kind.into(), seconds, completed: ok, sensors: sample_stats(&samples), series: series(&samples), ..Default::default() };
    // Score = milliers d'opérations par seconde, tous threads confondus.
    if let Some(cs) = cs {
        out.cpu_score = Some((cs.ops as f64 / (elapsed * 1000.0)).round() as i64);
        out.cpu_crashed = Some(cs.crashed);
    }
    if let Some(gs) = gs {
        // Les premières secondes servent à calibrer la charge.
        let skip = 8.min(gs.score.len() / 3);
        let f: Vec<f64> = gs.fps[skip.min(gs.fps.len())..].to_vec();
        let sc: Vec<f64> = gs.score[skip..].to_vec();
        let mut g = GpuRes {
            renderer: gs.renderer.clone(),
            fps_avg: avg(&f).unwrap_or(0.0).round() as i64,
            fps_min: minf(&f),
            score: avg(&sc).unwrap_or(0.0).round() as i64,
            error: gs.error.clone(),
            ..Default::default()
        };
        if sc.len() >= 9 {
            let third = sc.len() / 3;
            g.score_first = avg(&sc[..third]).map(|v| v.round() as i64);
            g.score_last = avg(&sc[sc.len() - third..]).map(|v| v.round() as i64);
        }
        if let Some(e) = &gs.error {
            ctx.gpu_available = Some(false);
            log(format!("Test 3D : {e}. Le diagnostic continue sans test 3D."), Level::Error);
        }
        out.gpu = Some(g);
    }
    if let Some(ms) = ms {
        out.mem = Some(MemRes { errors: ms.mem_errors, gb_checked: ms.mem_bytes / 1_073_741_824, alloc_fail: ms.alloc_fail });
    }
    Ok(out)
}

// ─── Stockage ───

static RE_MBS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)([\d.,]+)\s*MB/s").unwrap());
static RE_ADMIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)admin|privil|élev").unwrap());

fn disk_phase() -> Result<Vec<DiskRes>, Cancelled> {
    if !util::is_admin() {
        log("   Mesure du débit ignorée : droits administrateur requis (winsat).", Level::Warn);
        return Ok(vec![DiskRes { drive: "C".into(), need_admin: true, ..Default::default() }]);
    }
    let vols = util::ps_json(
        "Get-Volume | Where-Object { $_.DriveLetter -and $_.DriveType -eq 'Fixed' -and $_.SizeRemaining -gt 2GB } | ForEach-Object { [string]$_.DriveLetter }",
        120,
        "volumes",
    );
    let mut letters: Vec<String> = vols.as_ref().map(|v| ja(v).into_iter().map(js).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
    if letters.is_empty() {
        letters.push("C".into());
    }
    let mut res = vec![];
    for l in letters {
        check()?;
        let mut one = DiskRes { drive: l.clone(), ..Default::default() };
        for (key, args, label) in [("seqRead", "-seq -read", "lecture séquentielle"), ("seqWrite", "-seq -write", "écriture séquentielle"), ("ranRead", "-ran -read", "lecture aléatoire")] {
            set_live(|x| {
                x.label = format!("Stockage {l}: — {label}");
                x.elapsed = 0;
                x.total = 0;
            });
            log(format!("   {l}: {label}…"), Level::Dim);
            let r = util::run_t(&format!("winsat disk {args} -drive {l}"), 120);
            let v = RE_MBS.captures(&r.out).and_then(|c| c[1].replace(',', ".").parse::<f64>().ok()).map(|f| f.round() as i64);
            if v.is_none() && RE_ADMIN.is_match(&r.out) {
                one.need_admin = true;
            }
            match key {
                "seqRead" => one.seq_read = v,
                "seqWrite" => one.seq_write = v,
                _ => one.ran_read = v,
            }
        }
        let f = |v: Option<i64>| v.map(|x| x.to_string()).unwrap_or_else(|| "?".into());
        log(format!("   {l}: lecture {} Mo/s · écriture {} Mo/s · aléatoire {} Mo/s", f(one.seq_read), f(one.seq_write), f(one.ran_read)), Level::Info);
        res.push(one);
    }
    Ok(res)
}

// ───────────────────────── Analyse ─────────────────────────

static RE_RAM_RATED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:F4|F5|CMK|CMW|BL|KF|HX)\D{0,4}(\d{4})").unwrap());
static RE_GENERIC_POWER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)économ|saver").unwrap());

fn days_since(date: &str) -> Option<f64> {
    let d = chrono::NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?;
    Some((chrono::Local::now().date_naive() - d).num_days() as f64)
}

fn n(v: Option<f64>) -> String {
    v.map(util::fmt_num).unwrap_or_default()
}

pub fn analyse(r: &DiagResult) -> (Vec<Finding>, i64) {
    let mut f: Vec<Finding> = vec![];
    let mut add = |level: &str, area: &str, title: String, detail: String, extra: Vec<String>| {
        f.push(Finding { level: level.into(), area: area.into(), title, detail, extra })
    };
    let inv = &r.inventory;
    let h = &r.health;
    let hn = |k: &str| jf(jp(h, k)).unwrap_or(0.0);

    // Stabilité — problèmes identifiés dans les journaux Windows (plus précis que les simples compteurs).
    let mut covered: Vec<String> = vec![];
    if let Some(ev) = &r.events {
        for g in &ev.problems {
            if let Some(rule) = &g.rule {
                covered.push(rule.clone());
            }
            let detail = [g.cause.clone(), if g.action.is_empty() { String::new() } else { format!("À faire : {}", g.action) }]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let mut extra = g.details.clone();
            if let Some(b) = &g.before {
                extra.push(if b.is_empty() { "Aucune erreur dans les 15 minutes avant l’arrêt".into() } else { format!("Juste avant l’arrêt : {}", b.join(" ; ")) });
            }
            if !g.trend.is_empty() {
                extra.push(g.trend.clone());
            }
            add(&g.sev, &format!("Journaux · {}", g.cat), g.title.clone(), detail, extra);
        }
    }
    let cov = |k: &str| covered.iter().any(|c| c == k);
    let bsod_cov = cov("bsod");
    if hn("whea") > 0.0 && !cov("whea") {
        add("error", "Stabilité", format!("{} erreur(s) matérielle(s) WHEA sur 30 jours", n(Some(hn("whea")))), format!("Dernière : {}. Indique souvent une instabilité CPU/RAM (overclocking, XMP, tension) ou un composant défaillant.", js(jp(h, "wheaLast"))), vec![]);
    }
    if hn("bsod") > 0.0 && !bsod_cov {
        add("error", "Stabilité", format!("{} écran(s) bleu(s) sur 30 jours", n(Some(hn("bsod")))), format!("Dernier : {}.", js(jp(h, "bsodLast"))), vec![]);
    }
    // L'arrêt brutal vient de l'écran bleu déjà signalé.
    if hn("unexpectedShutdown") > 0.0 && !cov("kp41") && !bsod_cov {
        add("warn", "Stabilité", format!("{} arrêt(s) inattendu(s) sur 30 jours", n(Some(hn("unexpectedShutdown")))), "Coupures de courant, appui long sur le bouton, ou problème d'alimentation / surchauffe.".into(), vec![]);
    }
    if r.whea_during.unwrap_or(0) > 0 {
        add("error", "Stabilité", "Erreur WHEA détectée pendant les tests".into(), "Le matériel est instable sous charge.".into(), vec![]);
    }
    if hn("appCrashes") > 20.0 {
        add("info", "Stabilité", format!("{} plantages d'applications sur 30 jours", n(Some(hn("appCrashes")))), String::new(), vec![]);
    }
    let bad = ja(jp(h, "badDevices"));
    if !bad.is_empty() {
        add(
            "warn",
            "Pilotes",
            format!("{} périphérique(s) en erreur", bad.len()),
            bad.iter().map(|d| format!("{} (code {})", js(jp(d, "name")), js(jp(d, "code")))).collect::<Vec<_>>().join(" · "),
            vec![],
        );
    }

    // Processeur
    let cpu_n = r.test("cpuN").or(r.test("mix")).or(r.test("power"));
    let base = jf(jp(inv, "cpu.0.maxMHz"));
    if let Some(m) = cpu_n.and_then(|t| t.sensors.mhz_avg) {
        if base.is_some_and(|b| m < b * 0.85) {
            add("warn", "Processeur", "Fréquence sous charge inférieure à la fréquence de base".into(), format!("Moyenne {} MHz pour {} MHz de base : bridage thermique ou d'alimentation probable (refroidissement, pâte thermique, mode économie).", n(Some(m)), n(base)), vec![]);
        } else {
            add("ok", "Processeur", "Fréquence sous charge correcte".into(), format!("Moyenne {} MHz (base {} MHz).", n(Some(m)), n(base)), vec![]);
        }
    }
    if r.test("cpuN").and_then(|t| t.cpu_crashed).unwrap_or(0) > 0 || r.test("cpu1").and_then(|t| t.cpu_crashed).unwrap_or(0) > 0 {
        add("error", "Processeur", "Un thread de calcul a planté pendant le test".into(), String::new(), vec![]);
    }
    let mx = |k: fn(&SensorStats) -> Option<f64>| r.tests.iter().filter_map(|t| k(&t.sensors)).fold(0.0, f64::max);
    let g_shared = r.tests.iter().all(|t| t.sensors.gpu_temp_max.unwrap_or(0.0) == 0.0 || t.sensors.gpu_shared);
    let c_approx = if r.tests.iter().any(|t| t.sensors.cpu_temp_max.is_some() && t.sensors.cpu_temp_approx) { " (valeur estimée)" } else { "" };
    let ct = mx(|s| s.cpu_temp_max);
    let gt = if g_shared { 0.0 } else { mx(|s| s.gpu_temp_max) };
    let ht = mx(|s| s.hotspot_max);
    let vt = mx(|s| s.vrm_max);
    let fx = util::fmt_num;
    if ct >= 95.0 {
        add("error", "Températures", format!("Processeur à {} °C sous charge{c_approx}", fx(ct)), "Surchauffe du processeur : vérifier le ventirad, la poussière et la pâte thermique.".into(), vec![]);
    } else if ct >= 85.0 {
        add("warn", "Températures", format!("Processeur à {} °C sous charge{c_approx}", fx(ct)), "Température élevée : un nettoyage du refroidissement est conseillé.".into(), vec![]);
    } else if ct > 0.0 {
        add("ok", "Températures", format!("Processeur : {} °C maximum sous charge{c_approx}", fx(ct)), String::new(), vec![]);
    }
    let hot = if ht > 0.0 { format!(" (point chaud {} °C)", fx(ht)) } else { String::new() };
    if gt >= 90.0 || ht >= 105.0 {
        add("error", "Températures", format!("Carte graphique à {} °C{hot}", fx(gt)), "Surchauffe GPU : nettoyer les ventilateurs, vérifier le flux d’air du boîtier, éventuellement repâter la carte.".into(), vec![]);
    } else if gt >= 83.0 || ht >= 95.0 {
        add("warn", "Températures", format!("Carte graphique à {} °C{hot}", fx(gt)), "Température GPU élevée : améliorer le flux d’air.".into(), vec![]);
    } else if gt > 0.0 {
        add("ok", "Températures", format!("Carte graphique : {} °C maximum sous charge", fx(gt)), String::new(), vec![]);
    }
    if vt >= 105.0 {
        add("warn", "Températures", format!("Étage d'alimentation (VRM) à {} °C", fx(vt)), "Les VRM de la carte mère chauffent : vérifier la ventilation autour du processeur.".into(), vec![]);
    }
    if ct == 0.0 && r.tests.iter().any(|t| t.kind != "idle") {
        add("info", "Températures", "Température du processeur non mesurée".into(), "Installez le pilote de capteurs PawnIO (Paramètres) et lancez RGA Tools en administrateur pour relever la température du processeur.".into(), vec![]);
    }
    if let Some(t) = r.temp_abort {
        add("error", "Températures", format!("Test interrompu à {} °C (limite de sécurité)", fx(t)), String::new(), vec![]);
    }

    // GPU
    let g = r.test("gpu").or(r.test("mix")).or(r.test("power")).and_then(|t| t.gpu.as_ref());
    if let Some(g) = g {
        let drop = match (g.score_first, g.score_last) {
            (Some(a), Some(b)) if a > 0 && b > 0 && (b as f64) < a as f64 * 0.8 => Some((a, b)),
            _ => None,
        };
        if let Some(e) = &g.error {
            add("error", "Carte graphique", "Le test 3D a échoué".into(), e.clone(), vec![]);
        } else if let Some((a, b)) = drop {
            add("warn", "Carte graphique", "Chute des performances 3D au fil du test".into(), format!("Score {a} → {b} : bridage thermique probable de la carte graphique."), vec![]);
        } else if g.score > 0 {
            add("ok", "Carte graphique", "Test 3D stable".into(), format!("Score {} passes/s ({}).", g.score, g.renderer.clone().unwrap_or_default()), vec![]);
        }
    }
    for x in ja(jp(inv, "gpu")) {
        if !js(jp(x, "pnp")).to_uppercase().starts_with("PCI") {
            continue;
        }
        let dd = js(jp(x, "driverDate"));
        if days_since(&dd).is_some_and(|d| d > 540.0) {
            add("info", "Carte graphique", format!("Pilote graphique ancien ({dd})"), format!("{} — une mise à jour du pilote est conseillée.", js(jp(x, "name"))), vec![]);
        }
    }

    // Mémoire
    let mods = ja(jp(inv, "ram.modules"));
    if mods.len() == 1 && jf(jp(inv, "ram.slots")).unwrap_or(0.0) >= 2.0 {
        add("warn", "Mémoire", "Mémoire en simple canal (1 barrette)".into(), "Ajouter une 2e barrette identique double la bande passante.".into(), vec![]);
    }
    for m in &mods {
        let rated: f64 = RE_RAM_RATED.captures(&js(jp(m, "part"))).and_then(|c| c[1].parse().ok()).unwrap_or(0.0);
        let conf = jf(jp(m, "configured")).unwrap_or(0.0);
        if rated > 0.0 && conf > 0.0 && conf < rated * 0.9 {
            add("info", "Mémoire", format!("RAM configurée à {} MHz pour {} MHz", fx(conf), fx(rated)), "Le profil XMP / DOCP / EXPO ne semble pas activé dans le BIOS.".into(), vec![]);
            break;
        }
    }
    if let Some(mem) = r.test("power").and_then(|t| t.mem.as_ref()) {
        if mem.errors > 0 {
            add("error", "Mémoire", format!("{} erreur(s) de vérification mémoire", mem.errors), "La RAM renvoie des données corrompues : lancer le diagnostic mémoire Windows ou MemTest86.".into(), vec![]);
        } else if mem.gb_checked > 0 {
            add("ok", "Mémoire", format!("Aucune erreur mémoire ({} Go vérifiés)", mem.gb_checked), String::new(), vec![]);
        }
    }
    if let Some(ra) = r.test("idle").and_then(|t| t.sensors.ram_avg) {
        if ra > 85.0 {
            add("warn", "Mémoire", format!("RAM utilisée à {} % au repos", fx(ra)), "Mémoire insuffisante ou application gourmande en arrière-plan.".into(), vec![]);
        }
    }
    if let Some(t) = jf(jp(inv, "ram.totalGB")) {
        if t > 0.0 && t < 7.5 {
            add("info", "Mémoire", format!("{} Go de RAM", fx(t)), "8 Go minimum recommandés sous Windows 10/11.".into(), vec![]);
        }
    }

    // Stockage
    let disks = ja(jp(inv, "disks"));
    for d in &disks {
        let name = js(jp(d, "name"));
        let health = js(jp(d, "health"));
        if !health.is_empty() && health != "Healthy" {
            add("error", "Stockage", format!("Disque « {name} » : état {health}"), "Sauvegarder les données et remplacer le disque.".into(), vec![]);
        }
        if jf(jp(d, "wear")).is_some_and(|w| w >= 80.0) {
            add("warn", "Stockage", format!("SSD « {name} » usé à {} %", js(jp(d, "wear"))), String::new(), vec![]);
        }
        let (re_, we) = (jf(jp(d, "readErr")).unwrap_or(0.0), jf(jp(d, "writeErr")).unwrap_or(0.0));
        if re_ > 0.0 || we > 0.0 {
            add("warn", "Stockage", format!("Erreurs non corrigées sur « {name} »"), format!("Lecture {} · écriture {}", fx(re_), fx(we)), vec![]);
        }
        if jf(jp(d, "temp")).is_some_and(|t| t >= 70.0) {
            add("warn", "Stockage", format!("Disque « {name} » à {} °C", js(jp(d, "temp"))), String::new(), vec![]);
        }
        if js(jp(d, "media")).to_uppercase().contains("HDD") && js(jp(inv, "os.name")).to_lowercase().contains("windows") && disks.len() == 1 {
            add("info", "Stockage", "Windows installé sur un disque dur mécanique".into(), "Un SSD rendrait le PC nettement plus réactif.".into(), vec![]);
        }
    }
    let de = hn("diskErrors");
    if de > 0.0 && !cov("disk") {
        add("warn", "Stockage", format!("{} événement(s) d'erreur disque sur 30 jours", if de >= 1000.0 { "1000+".to_string() } else { fx(de) }), "Vérifier les câbles / ports, ou un périphérique USB défectueux.".into(), vec![]);
    }
    for v in ja(jp(inv, "volumes")) {
        let size = jf(jp(v, "sizeGB")).unwrap_or(0.0);
        let free = jf(jp(v, "freeGB")).unwrap_or(0.0);
        let pct = if size > 0.0 { free / size * 100.0 } else { 100.0 };
        if pct < 10.0 {
            add("warn", "Stockage", format!("Lecteur {}: presque plein", js(jp(v, "letter"))), format!("{} Go libres sur {} Go.", fx(free), fx(size)), vec![]);
        }
    }
    for d in &r.disk {
        if let Some(s) = d.seq_read {
            if s < 60 {
                add("warn", "Stockage", format!("Lecteur {}: lent ({s} Mo/s en lecture)", d.drive), String::new(), vec![]);
            }
        }
    }

    // Système
    let def = jp(h, "defender");
    if !def.is_null() {
        let other_av = ja(jp(inv, "security.antivirus")).iter().any(|a| !js(a).to_lowercase().contains("defender"));
        if (jb(jp(def, "enabled")) != Some(true) || jb(jp(def, "realtime")) != Some(true)) && !other_av {
            add("warn", "Sécurité", "Protection antivirus en temps réel désactivée".into(), String::new(), vec![]);
        }
        if let Some(age) = jf(jp(def, "sigAgeDays")) {
            if age > 7.0 {
                add("warn", "Sécurité", format!("Signatures antivirus vieilles de {} jours", fx(age)), String::new(), vec![]);
            }
        }
    }
    if jb(jp(h, "activated")) == Some(false) {
        add("warn", "Système", "Windows n'est pas activé".into(), String::new(), vec![]);
    }
    let lu = js(jp(h, "lastUpdate"));
    if days_since(&lu).is_some_and(|d| d > 60.0) {
        add("warn", "Système", format!("Dernière mise à jour Windows le {lu}"), String::new(), vec![]);
    }
    if jb(jp(h, "rebootPending")) == Some(true) {
        add("info", "Système", "Redémarrage en attente pour terminer des mises à jour".into(), String::new(), vec![]);
    }
    if let Some(up) = jf(jp(inv, "os.uptimeH")) {
        if up > 24.0 * 7.0 {
            add("info", "Système", format!("PC allumé depuis {} jours", (up / 24.0).round()), "Un redémarrage complet est conseillé.".into(), vec![]);
        }
    }
    if hn("startupCount") > 15.0 {
        add("info", "Système", format!("{} programmes au démarrage", fx(hn("startupCount"))), "Désactiver les inutiles accélère le démarrage.".into(), vec![]);
    }
    if let Some(c) = r.test("idle").and_then(|t| t.sensors.cpu_avg) {
        if c > 15.0 {
            add("warn", "Système", format!("Processeur occupé à {} % au repos", fx(c)), "Une application tourne en arrière-plan (mises à jour, antivirus, logiciel indésirable).".into(), vec![]);
        }
    }
    if let Some(bh) = jf(jp(inv, "battery.health")).filter(|v| *v > 0.0) {
        if bh < 60.0 {
            add("warn", "Batterie", format!("Batterie usée : {} % de la capacité d'origine", fx(bh)), String::new(), vec![]);
        } else {
            add("ok", "Batterie", format!("Batterie à {} % de sa capacité d'origine", fx(bh)), String::new(), vec![]);
        }
    }
    let plan = js(jp(inv, "powerPlan"));
    if jf(jp(inv, "system.pcType")) == Some(1.0) && RE_GENERIC_POWER.is_match(&plan) {
        add("info", "Système", format!("Mode d'alimentation « {plan} » sur un PC fixe"), String::new(), vec![]);
    }

    let penalty: i64 = f
        .iter()
        .map(|x| match x.level.as_str() {
            "error" => 18,
            "warn" => 6,
            "info" => 1,
            _ => 0,
        })
        .sum();
    (f, (100 - penalty).clamp(0, 100))
}

fn count_whea(since_local: &str) -> i64 {
    let r = util::ps_json(
        &format!("try {{ @(Get-WinEvent -FilterHashtable @{{LogName='System'; ProviderName='Microsoft-Windows-WHEA-Logger'; StartTime=[datetime]'{since_local}'}} -ErrorAction Stop).Count }} catch {{ 0 }}"),
        120,
        "whea",
    );
    r.as_ref().and_then(jf).unwrap_or(0.0) as i64
}

pub struct Opts {
    pub note: String,
    pub temp_limit: u32,
    pub skip_gpu: bool,
}

/// Lance un diagnostic (bloquant : à appeler depuis un fil dédié). None = annulé.
pub fn run(profile_id: &str, opts: Opts) -> Result<Option<DiagResult>, String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("Un diagnostic est déjà en cours.".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let p = profile(profile_id);
    let res = run_inner(p, &opts);
    RUNNING.store(false, Ordering::SeqCst);
    set_live(|l| l.running = false);
    match res {
        Ok(r) => Ok(Some(r)),
        Err(Cancelled) => {
            log("Diagnostic annulé.", Level::Warn);
            Ok(None)
        }
    }
}

fn run_inner(p: &Profile, opts: &Opts) -> Result<DiagResult, Cancelled> {
    let mut ctx = Ctx { temp_limit: opts.temp_limit as f64, gpu_available: if opts.skip_gpu { Some(false) } else { None }, temp_abort: None };
    let mut r = DiagResult {
        profile: p.id.into(),
        profile_name: p.name.into(),
        note: opts.note.clone(),
        started_at: util::now_iso(),
        version: util::VERSION.into(),
        ..Default::default()
    };
    let total = step_estimate(p.steps).max(1);
    let mut done = 0u64;
    let start_local = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let need_monitor = p.steps.iter().any(|s| s.contains(':'));
    set_live(|l| *l = Live { running: true, label: "Préparation…".into(), ..Default::default() });
    let _guard = if need_monitor {
        let g = monitor::acquire();
        let t0 = Instant::now();
        while monitor::last().is_none() && t0.elapsed().as_secs() < 10 {
            util::sleep_ms(250);
        }
        Some(g)
    } else {
        None
    };
    log(format!("Démarrage : {}{}", p.name, if opts.note.is_empty() { String::new() } else { format!(" — « {} »", opts.note) }), Level::Success);
    for (i, step) in p.steps.iter().enumerate() {
        let (k, d) = split_step(step);
        let pct = done * 100 / total;
        set_live(|l| {
            l.cur = i;
            l.label = step_label(k).into();
            l.pct = pct;
            l.total = d.unwrap_or(0);
            l.elapsed = 0;
        });
        util::progress("global", pct as i32, step_label(k));
        let dur = match d {
            Some(d) if d >= 60 => format!(" ({} min)", (d as f64 / 60.0).round()),
            Some(d) => format!(" ({d} s)"),
            None => String::new(),
        };
        log(format!("{}{dur}…", step_label(k)), Level::Info);
        check()?;
        match k {
            "inventory" => r.inventory = sysinfo::get_inventory(),
            "health" => {
                r.health = sysinfo::get_health();
                // Journaux Windows : problèmes connus des 30 derniers jours.
                let raw = events::fetch_events(&events::Query { days: 30, levels: vec![1, 2, 3], logs: vec!["System".into(), "Application".into(), "Defender".into()] });
                let ev = events::analyze(&raw, 30);
                let lvl = if ev.problems.iter().any(|p| p.sev == "error") { Level::Warn } else { Level::Dim };
                log(format!("   Journaux : {}", ev.summary), lvl);
                r.events = Some(EventsSummary {
                    total: ev.total,
                    totals: ev.totals,
                    summary: ev.summary.clone(),
                    problems: ev
                        .problems
                        .into_iter()
                        .map(|mut g| {
                            g.sample = g.samples.first().map(|s| s.m.clone());
                            g.samples.clear();
                            g
                        })
                        .collect(),
                });
            }
            "idle" => {
                let secs = d.unwrap_or(10);
                let seq0 = monitor::seq();
                hold(secs, &mut ctx, step_label("idle"))?;
                let s = monitor::since(seq0);
                let t = TestResult { kind: "idle".into(), seconds: secs, completed: true, sensors: sample_stats(&s), series: series(&s), ..Default::default() };
                if let Some(c) = t.sensors.cpu_avg.filter(|c| *c > 15.0) {
                    log(format!("   Processeur utilisé à {} % au repos : les résultats peuvent être faussés.", util::fmt_num(c)), Level::Warn);
                }
                r.tests.push(t);
            }
            "disk" => r.disk = disk_phase()?,
            _ => {
                if k == "gpu" && ctx.gpu_available == Some(false) {
                    log("   Test 3D ignoré.", Level::Warn);
                    done += step_cost(step);
                    continue;
                }
                let t = stress_phase(k, d.unwrap_or(30), &mut ctx)?;
                let s = &t.sensors;
                let q = |v: Option<f64>| v.map(util::fmt_num).unwrap_or_else(|| "?".into());
                log(
                    format!(
                        "   CPU {} % · {} MHz{}{}{}",
                        q(s.cpu_avg),
                        q(s.mhz_avg),
                        s.temp_max.map(|t| format!(" · {} °C max", util::fmt_num(t))).unwrap_or_default(),
                        t.cpu_score.map(|c| format!(" · score {c}")).unwrap_or_default(),
                        t.gpu.as_ref().filter(|g| g.score > 0).map(|g| format!(" · GPU {} passes/s", g.score)).unwrap_or_default()
                    ),
                    Level::Dim,
                );
                r.tests.push(t);
                if let Some(t) = ctx.temp_abort {
                    r.temp_abort = Some(t);
                    break;
                }
            }
        }
        done += step_cost(step);
    }
    if need_monitor {
        let w = count_whea(&start_local);
        r.whea_during = Some(w);
        if w > 0 {
            log("Erreur WHEA détectée pendant les tests !", Level::Error);
        }
    }
    r.finished_at = Some(util::now_iso());
    let (findings, score) = analyse(&r);
    r.findings = findings;
    r.score = score;
    set_live(|l| {
        l.cur = p.steps.len();
        l.label = "Terminé".into();
        l.pct = 100;
    });
    log(format!("Diagnostic terminé — note {}/100.", r.score), Level::Success);
    Ok(r)
}

/// Lance un diagnostic complet (overlay, rapport HTML, partage, fiche d'intervention) et attend la fin.
pub fn run_and_save(id: &'static str, note: String, s: &crate::settings::Settings) -> Result<Option<DiagResult>, String> {
    use crate::util::{self, Level};
    let stress = id != "config";
    if stress && s.overlay {
        crate::overlay::show(false);
    }
    let r = run(id, Opts { note, temp_limit: s.temp_limit, skip_gpu: s.skip_gpu });
    if stress && s.overlay {
        crate::overlay::hide_auto();
    }
    let r = match r {
        Ok(Some(mut r)) => {
            if s.share_qr {
                crate::share::start();
                if crate::share::firewall() == Some("failed") {
                    util::log("QR code : impossible d’ouvrir le port 47610 dans le pare-feu Windows (droits administrateur requis). Le téléphone ne pourra pas ouvrir le rapport.", Level::Warn);
                }
            }
            match crate::report::save(&r, s.share_qr) {
                Ok(f) => {
                    util::log(format!("Rapport enregistré : {}", f.display()), Level::Success);
                    crate::intervention::attach_diag(&f, &r);
                    r.report_file = Some(f.to_string_lossy().to_string());
                }
                Err(e) => util::log(format!("Rapport non enregistré : {e}"), Level::Error),
            }
            Ok(Some(r))
        }
        other => other,
    };
    if let Err(e) = &r {
        util::log(format!("Erreur diagnostic : {e}"), Level::Error);
    }
    r
}
