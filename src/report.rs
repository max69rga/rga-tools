//! Rapport HTML autonome (un seul fichier, logo inclus) enregistré sur le Bureau.
//! Le rapport met en avant ce qui sert au diagnostic : problèmes, mesures des tests effectués et
//! résumé de la machine. La configuration complète reste disponible dans une section repliée.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde_json::Value;

use crate::diag::{DiagResult, Finding, SeriesPt, TestResult};
use crate::util::{self, ja, jb, jf, jp, js};

pub const LOGO_PNG: &[u8] = include_bytes!("../assets/logo-rga.png");

pub(crate) fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

/// Valeur JSON échappée, « — » si absente.
fn v(x: &Value, unit: &str) -> String {
    let s = js(x);
    if s.is_empty() { "—".into() } else { format!("{}{unit}", esc(&s)) }
}

fn e(x: &Value) -> String {
    esc(&js(x))
}

fn has(x: Option<f64>) -> bool {
    x.is_some_and(|v| v != 0.0)
}

fn f(x: f64) -> String {
    util::fmt_num(x)
}

fn spark(series: &[SeriesPt], key: fn(&SeriesPt) -> Option<f64>, color: &str, max_y: Option<f64>) -> String {
    let pts: Vec<f64> = series.iter().filter_map(key).collect();
    if pts.len() < 2 {
        return String::new();
    }
    let (w, h) = (300.0, 60.0);
    let m = max_y.unwrap_or_else(|| pts.iter().cloned().fold(1.0, f64::max));
    let d = pts
        .iter()
        .enumerate()
        .map(|(i, y)| format!("{:.1},{:.1}", i as f64 / (pts.len() - 1) as f64 * w, h - (y / m) * (h - 4.0) - 2.0))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        r#"<svg viewBox="0 0 {w} {h}" preserveAspectRatio="none" class="spark"><polyline points="{d}" fill="none" stroke="{color}" stroke-width="1.6" vector-effect="non-scaling-stroke"/></svg>"#
    )
}

fn test_name(k: &str) -> &str {
    match k {
        "idle" => "Repos",
        "cpu1" => "CPU 1 cœur",
        "cpuN" => "CPU multi-cœurs",
        "gpu" => "GPU 3D",
        "mix" => "CPU + GPU",
        "power" => "Extrême CPU + GPU + RAM",
        other => other,
    }
}

fn lvl(l: &str) -> (&'static str, &'static str) {
    match l {
        "error" => ("Problème", "#e5484d"),
        "warn" => ("Attention", "#f5a524"),
        "info" => ("Conseil", "#3b9eff"),
        _ => ("OK", "#30a46c"),
    }
}

#[derive(Default)]
struct Uses {
    cpu: bool,
    mhz: bool,
    gpu: bool,
    cpu_temp: bool,
    gpu_temp: bool,
    temp: bool,
    cpu_power: bool,
    gpu_power: bool,
    cpu_score: bool,
    gpu_score: bool,
    mem: bool,
}

/// Mesures utiles selon le type de test (un test CPU n'affiche pas le score GPU, etc.).
fn uses(k: &str) -> Uses {
    let all = Uses { cpu: true, mhz: true, gpu: true, cpu_temp: true, gpu_temp: true, temp: false, cpu_power: true, gpu_power: true, cpu_score: true, gpu_score: true, mem: true };
    match k {
        "idle" => Uses { cpu: true, temp: true, ..Default::default() },
        "cpu1" | "cpuN" => Uses { cpu: true, mhz: true, cpu_temp: true, cpu_power: true, cpu_score: true, ..Default::default() },
        "gpu" => Uses { gpu: true, gpu_temp: true, gpu_power: true, gpu_score: true, ..Default::default() },
        "mix" => Uses { mem: false, ..all },
        _ => all,
    }
}

fn test_card(t: &TestResult) -> String {
    let s = &t.sensors;
    let u = uses(&t.kind);
    let mut kv: Vec<String> = vec![];
    let mut item = |label: &str, html: String| kv.push(format!("<div><small>{label}</small>{html}</div>"));
    if u.cpu && has(s.cpu_avg) {
        item("CPU moyen", format!("{} %", f(s.cpu_avg.unwrap())));
    }
    if u.mhz && has(s.mhz_avg) {
        let min = if has(s.mhz_min) { format!(r#" <span class="mut">(min {})</span>"#, f(s.mhz_min.unwrap())) } else { String::new() };
        item("Fréquence moyenne", format!("{} MHz{min}", f(s.mhz_avg.unwrap())));
    }
    if u.gpu && has(s.gpu_avg) {
        item("GPU moyen", format!("{} %", f(s.gpu_avg.unwrap())));
    }
    if (u.cpu_temp || u.temp) && has(s.cpu_temp_max) {
        item("Temp. CPU max", format!("{} °C{}", f(s.cpu_temp_max.unwrap()), if s.cpu_temp_approx { r#" <span class="mut">(estimée)</span>"# } else { "" }));
    }
    if (u.gpu_temp || u.temp) && has(s.gpu_temp_max) && !s.gpu_shared {
        let hs = if has(s.hotspot_max) { format!(r#" <span class="mut">(point chaud {} °C)</span>"#, f(s.hotspot_max.unwrap())) } else { String::new() };
        item("Temp. GPU max", format!("{} °C{hs}", f(s.gpu_temp_max.unwrap())));
    }
    if u.cpu_power && has(s.cpu_power_max) {
        item("Puissance CPU max", format!("{} W", f(s.cpu_power_max.unwrap())));
    }
    if u.gpu_power && has(s.gpu_power_max) {
        item("Puissance GPU max", format!("{} W", f(s.gpu_power_max.unwrap())));
    }
    if u.cpu_score {
        if let Some(c) = t.cpu_score.filter(|c| *c > 0) {
            item("Score CPU", util::fmt_thousands(c));
        }
    }
    if u.gpu_score {
        if let Some(g) = t.gpu.as_ref().filter(|g| g.score > 0) {
            item("Score GPU", format!(r#"{} passes/s <span class="mut">({} FPS)</span>"#, g.score, g.fps_avg));
        }
    }
    if u.mem {
        if let Some(m) = &t.mem {
            item("Erreurs RAM", format!(r#"{} <span class="mut">({} Go vérifiés)</span>"#, m.errors, m.gb_checked));
        }
    }
    let sr = &t.series;
    let mut sp: Vec<String> = vec![];
    if u.cpu && sr.iter().any(|x| x.cpu.unwrap_or(0.0) > 0.0) {
        sp.push(format!("<div><small>CPU %</small>{}</div>", spark(sr, |x| x.cpu, "#d0202b", Some(100.0))));
    }
    if u.mhz && sr.iter().any(|x| x.mhz.unwrap_or(0.0) > 0.0) {
        sp.push(format!("<div><small>Fréquence</small>{}</div>", spark(sr, |x| x.mhz, "#f5a524", None)));
    }
    if u.gpu && sr.iter().any(|x| x.gpu.unwrap_or(0.0) > 0.0) {
        sp.push(format!("<div><small>GPU %</small>{}</div>", spark(sr, |x| x.gpu, "#3b9eff", Some(100.0))));
    }
    if (u.cpu_temp || u.temp) && sr.iter().any(|x| has(x.cpu_temp)) {
        sp.push(format!("<div><small>Temp. CPU °C</small>{}</div>", spark(sr, |x| x.cpu_temp, "#e5484d", Some(110.0))));
    }
    if (u.gpu_temp || u.temp) && !s.gpu_shared && sr.iter().any(|x| has(x.gpu_temp)) {
        sp.push(format!("<div><small>Temp. GPU °C</small>{}</div>", spark(sr, |x| x.gpu_temp, "#8e4ec6", Some(110.0))));
    }
    let dur = if t.seconds >= 60 { format!("{} min", (t.seconds as f64 / 60.0).round()) } else { format!("{} s", t.seconds) };
    format!(
        r#"<div class="test">
    <div class="test-h"><b>{}</b><span>{dur}{}</span></div>
    {}
    {}
  </div>"#,
        test_name(&t.kind),
        if !t.completed { r#" · <b style="color:#e5484d">interrompu</b>"# } else { "" },
        if kv.is_empty() { r#"<p class="mut" style="margin:0">Aucune mesure disponible.</p>"#.to_string() } else { format!(r#"<div class="kv">{}</div>"#, kv.join("")) },
        if sp.is_empty() { String::new() } else { format!(r#"<div class="sparks">{}</div>"#, sp.join("")) }
    )
}

fn finding(x: &Finding) -> String {
    let (label, color) = lvl(&x.level);
    format!(
        r#"<div class="f"><span class="tag" style="background:{color}">{label}</span><div>
    <div class="area">{}</div><b>{}</b>{}
    {}</div></div>"#,
        esc(&x.area),
        esc(&x.title),
        if x.detail.is_empty() { String::new() } else { format!("<p>{}</p>", esc(&x.detail)) },
        if x.extra.is_empty() { String::new() } else { format!("<ul>{}</ul>", x.extra.iter().map(|y| format!("<li>{}</li>", esc(y))).collect::<String>()) }
    )
}

fn generic(x: &str) -> bool {
    let l = x.to_lowercase();
    x.is_empty() || l.contains("system manufacturer") || l.contains("system product name") || l.contains("to be filled") || l.contains("default string") || l.contains("o.e.m") || l == "none"
}

fn is_pci(g: &Value) -> bool {
    js(jp(g, "pnp")).to_uppercase().starts_with("PCI")
}

/// Résumé de la machine : uniquement ce qui aide à interpréter le diagnostic.
fn machine(i: &Value) -> String {
    let mut rows = String::new();
    let mut row = |k: &str, x: String| {
        if !x.is_empty() {
            let _ = write!(rows, "<tr><th>{k}</th><td>{x}</td></tr>");
        }
    };
    let (maker, model) = (js(jp(i, "system.maker")), js(jp(i, "system.model")));
    if !generic(&model) {
        row("Ordinateur", esc(&[maker, model].into_iter().filter(|x| !generic(x)).collect::<Vec<_>>().join(" ")));
    } else if !js(jp(i, "board.model")).is_empty() {
        let b = [js(jp(i, "board.maker")), js(jp(i, "board.model"))].into_iter().filter(|x| !generic(x)).collect::<Vec<_>>().join(" ");
        row("Carte mère", format!(r#"{} <span class="mut">(PC assemblé)</span>"#, esc(&b)));
    }
    row("Windows", format!(r#"{} {} <span class="mut">(build {})</span>"#, e(jp(i, "os.name")), e(jp(i, "os.version")), e(jp(i, "os.build"))));
    for c in ja(jp(i, "cpu")) {
        row("Processeur", format!(r#"{} <span class="mut">{} cœurs / {} threads</span>"#, e(jp(c, "name")), js(jp(c, "cores")), js(jp(c, "threads"))));
    }
    let mods = ja(jp(i, "ram.modules"));
    if jf(jp(i, "ram.totalGB")).is_some() {
        let speed = mods.first().map(|m| {
            let c = js(jp(m, "configured"));
            format!(" · {} MHz", if c.is_empty() || c == "0" { js(jp(m, "speed")) } else { c })
        });
        let slots = js(jp(i, "ram.slots"));
        row(
            "Mémoire",
            format!(
                r#"{} Go <span class="mut">{} barrette(s){}{}</span>"#,
                js(jp(i, "ram.totalGB")),
                mods.len(),
                speed.unwrap_or_default(),
                if slots.is_empty() || slots == "0" { String::new() } else { format!(" · {}/{slots} emplacements", mods.len()) }
            ),
        );
    }
    let gpus = ja(jp(i, "gpu"));
    let any_pci = gpus.iter().any(|g| is_pci(g));
    for g in gpus.iter().filter(|g| is_pci(g) || !any_pci) {
        let dd = js(jp(g, "driverDate"));
        row("Carte graphique", format!(r#"{} <span class="mut">pilote {}{}</span>"#, e(jp(g, "name")), e(jp(g, "driver")), if dd.is_empty() { String::new() } else { format!(" ({})", esc(&dd)) }));
    }
    for d in ja(jp(i, "disks")) {
        let health = js(jp(d, "health"));
        let lh = health.to_lowercase();
        let bad = !health.is_empty() && !(lh.contains("healthy") || lh.contains("sain"));
        let hl = match health.as_str() {
            "Healthy" => "sain".to_string(),
            "Warning" => "à surveiller".to_string(),
            "Unhealthy" => "défaillant".to_string(),
            o => o.to_string(),
        };
        let mut facts = vec![format!("{} {}", e(jp(d, "media")), e(jp(d, "bus"))), format!("{} Go", js(jp(d, "sizeGB")))];
        if !health.is_empty() {
            facts.push(format!(r#"<span style="color:{}">{}</span>"#, if bad { "#e5484d" } else { "inherit" }, esc(&hl)));
        }
        if has(jf(jp(d, "wear"))) {
            facts.push(format!("usure {} %", js(jp(d, "wear"))));
        }
        if has(jf(jp(d, "temp"))) {
            facts.push(format!("{} °C", js(jp(d, "temp"))));
        }
        row("Stockage", format!(r#"{} <span class="mut">{}</span>"#, e(jp(d, "name")), facts.join(" · ")));
    }
    if !js(jp(i, "board.bios")).is_empty() {
        row("BIOS", format!(r#"{} <span class="mut">{}</span>"#, e(jp(i, "board.bios")), e(jp(i, "board.biosDate"))));
    }
    if !jp(i, "battery").is_null() {
        row("Batterie", format!(r#"santé {} <span class="mut">{} / {} mWh</span>"#, v(jp(i, "battery.health"), " %"), v(jp(i, "battery.full"), ""), v(jp(i, "battery.design"), "")));
    }
    format!(r#"<div class="card"><h3>Machine</h3><table>{rows}</table></div>"#)
}

fn rows(pairs: &[(String, String)]) -> String {
    pairs.iter().filter(|p| !p.1.is_empty()).map(|(k, x)| format!("<tr><th>{k}</th><td>{x}</td></tr>")).collect()
}

fn p(k: &str, x: String) -> (String, String) {
    (k.to_string(), x)
}

fn yes_no(b: Option<bool>, y: &str, n: &str) -> String {
    match b {
        None => "—".into(),
        Some(true) => y.into(),
        Some(false) => n.into(),
    }
}

fn full_config(i: &Value, h: &Value) -> String {
    let mut s = String::from(r#"<div class="grid">"#);
    let _ = write!(
        s,
        r#"<div class="card"><h3>Système</h3><table>{}</table></div>"#,
        rows(&[
            p("Windows", format!("{} {}", e(jp(i, "os.name")), e(jp(i, "os.version")))),
            p("Build", v(jp(i, "os.build"), "")),
            p("Installé le", v(jp(i, "os.installed"), "")),
            p("Démarré le", format!(r#"{} <span class="mut">({} h)</span>"#, v(jp(i, "os.boot"), ""), v(jp(i, "os.uptimeH"), ""))),
            p("Fabricant / modèle", format!("{} {}", e(jp(i, "system.maker")), e(jp(i, "system.model")))),
            p("N° de série", v(jp(i, "system.serial"), "")),
            p("Mode d'alimentation", v(jp(i, "powerPlan"), "")),
            p("Antivirus", {
                let a = ja(jp(i, "security.antivirus")).into_iter().map(js).collect::<Vec<_>>().join(", ");
                if a.is_empty() { "—".into() } else { esc(&a) }
            }),
        ])
    );
    let _ = write!(
        s,
        r#"<div class="card"><h3>Carte mère</h3><table>{}</table></div>"#,
        rows(&[
            p("Modèle", format!("{} {}", e(jp(i, "board.maker")), e(jp(i, "board.model")))),
            p("BIOS", format!(r#"{} <span class="mut">({})</span>"#, v(jp(i, "board.bios"), ""), v(jp(i, "board.biosDate"), ""))),
            p("Firmware", v(jp(i, "board.uefi"), "")),
            p("Secure Boot", yes_no(jb(jp(i, "board.secureBoot")), "Activé", "Désactivé")),
            p("TPM", v(jp(i, "board.tpm"), "")),
        ])
    );
    for c in ja(jp(i, "cpu")) {
        let _ = write!(
            s,
            r#"<div class="card"><h3>Processeur</h3><table>{}</table></div>"#,
            rows(&[
                p("Modèle", e(jp(c, "name"))),
                p("Cœurs / threads", format!("{} / {}", js(jp(c, "cores")), js(jp(c, "threads")))),
                p("Fréquence de base", v(jp(c, "maxMHz"), " MHz")),
                p("Cache L2 / L3", format!("{} / {} Mo", (jf(jp(c, "l2KB")).unwrap_or(0.0) / 1024.0).round(), (jf(jp(c, "l3KB")).unwrap_or(0.0) / 1024.0).round())),
                p("Socket", v(jp(c, "socket"), "")),
                p("Virtualisation", if jb(jp(c, "virt")) == Some(true) { "Activée".into() } else { "Désactivée".into() }),
            ])
        );
    }
    let mods = ja(jp(i, "ram.modules"));
    let mut ram = vec![p("Emplacements", format!("{} / {} utilisés", mods.len(), v(jp(i, "ram.slots"), "")))];
    for m in &mods {
        let c = js(jp(m, "configured"));
        let sp = if c.is_empty() || c == "0" { js(jp(m, "speed")) } else { c };
        ram.push((e(jp(m, "slot")), format!(r#"{} Go · {sp} MHz <span class="mut">{} {}</span>"#, js(jp(m, "sizeGB")), e(jp(m, "maker")), e(jp(m, "part")))));
    }
    let _ = write!(s, r#"<div class="card"><h3>Mémoire — {}</h3><table>{}</table></div>"#, v(jp(i, "ram.totalGB"), " Go"), rows(&ram));
    for g in ja(jp(i, "gpu")) {
        let vram = jf(jp(g, "vramMB")).filter(|x| *x > 0.0).map(|x| format!("{} Mo", f(x))).unwrap_or_else(|| "—".into());
        let _ = write!(
            s,
            r#"<div class="card"><h3>Carte graphique</h3><table>{}</table></div>"#,
            rows(&[
                p("Modèle", e(jp(g, "name"))),
                p("Mémoire", vram),
                p("Pilote", format!(r#"{} <span class="mut">({})</span>"#, v(jp(g, "driver"), ""), v(jp(g, "driverDate"), ""))),
                p("Affichage", v(jp(g, "res"), "")),
            ])
        );
    }
    for d in ja(jp(i, "disks")) {
        let _ = write!(
            s,
            r#"<div class="card"><h3>{}</h3><table>{}</table></div>"#,
            e(jp(d, "name")),
            rows(&[
                p("Type", format!("{} · {}", e(jp(d, "media")), e(jp(d, "bus")))),
                p("Capacité", v(jp(d, "sizeGB"), " Go")),
                p("État", v(jp(d, "health"), "")),
                p("Température", v(jp(d, "temp"), " °C")),
                p("Usure", v(jp(d, "wear"), " %")),
                p("Heures de fonctionnement", v(jp(d, "hours"), " h")),
            ])
        );
    }
    let vols: Vec<(String, String)> = ja(jp(i, "volumes"))
        .into_iter()
        .map(|x| (format!("{}: {}", e(jp(x, "letter")), e(jp(x, "label"))), format!(r#"{} Go libres / {} Go <span class="mut">{}</span>"#, js(jp(x, "freeGB")), js(jp(x, "sizeGB")), e(jp(x, "fs")))))
        .collect();
    let _ = write!(s, r#"<div class="card"><h3>Volumes</h3><table>{}</table></div>"#, rows(&vols));
    let mut net = vec![
        p("IPv4", v(jp(i, "network.ipv4"), "")),
        p("Passerelle", v(jp(i, "network.gateway"), "")),
        p("DNS", {
            let d = ja(jp(i, "network.dns")).into_iter().map(js).collect::<Vec<_>>().join(", ");
            if d.is_empty() { "—".into() } else { esc(&d) }
        }),
    ];
    for a in ja(jp(i, "network.adapters")) {
        net.push((e(jp(a, "name")), format!(r#"{} <span class="mut">{} {}</span>"#, e(jp(a, "desc")), e(jp(a, "status")), e(jp(a, "speed")))));
    }
    let _ = write!(s, r#"<div class="card"><h3>Réseau</h3><table>{}</table></div>"#, rows(&net));
    if !jp(i, "battery").is_null() {
        let _ = write!(
            s,
            r#"<div class="card"><h3>Batterie</h3><table>{}</table></div>"#,
            rows(&[
                p("Modèle", v(jp(i, "battery.name"), "")),
                p("Charge", v(jp(i, "battery.charge"), " %")),
                p("Capacité d'origine", v(jp(i, "battery.design"), " mWh")),
                p("Capacité actuelle", v(jp(i, "battery.full"), " mWh")),
                p("Santé", v(jp(i, "battery.health"), " %")),
            ])
        );
    }
    let de = jf(jp(h, "diskErrors")).unwrap_or(0.0);
    let _ = write!(
        s,
        r#"<div class="card"><h3>Santé (30 derniers jours)</h3><table>{}</table></div>"#,
        rows(&[
            p("Erreurs WHEA", v(jp(h, "whea"), "")),
            p("Écrans bleus", v(jp(h, "bsod"), "")),
            p("Arrêts inattendus", v(jp(h, "unexpectedShutdown"), "")),
            p("Erreurs disque", if de >= 1000.0 { "1000+".into() } else { v(jp(h, "diskErrors"), "") }),
            p("Plantages d'applications", v(jp(h, "appCrashes"), "")),
            p("Programmes au démarrage", v(jp(h, "startupCount"), "")),
            p("Windows activé", yes_no(jb(jp(h, "activated")), "Oui", "Non")),
            p("Dernière mise à jour", v(jp(h, "lastUpdate"), "")),
        ])
    );
    s.push_str("</div>");
    s
}

pub fn qr_svg(text: &str, size: u32) -> String {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else { return String::new() };
    let svg = code.render::<qrcode::render::svg::Color>().min_dimensions(size, size).quiet_zone(true).build();
    let svg = svg.split_once("?>").map(|(_, s)| s.to_string()).unwrap_or(svg);
    // Taille d'affichage fixe ; le viewBox garde la netteté.
    match (svg.find(" width=\""), svg.find(" viewBox=")) {
        (Some(a), Some(b)) if a < b => format!("{} width=\"{size}\" height=\"{size}\"{}", &svg[..a], &svg[b..]),
        _ => svg,
    }
}

pub fn render(r: &DiagResult, share_url: Option<&str>) -> String {
    use base64_lite::encode;
    let logo = format!("data:image/png;base64,{}", encode(LOGO_PNG));
    let i = &r.inventory;
    let h = &r.health;
    let score_col = if r.score >= 85 { "#30a46c" } else if r.score >= 60 { "#f5a524" } else { "#e5484d" };
    let date = util::fmt_datetime_fr(&r.started_at);
    let order = ["error", "warn", "info", "ok"];
    let mut sorted: Vec<&Finding> = r.findings.iter().collect();
    sorted.sort_by_key(|x| order.iter().position(|o| *o == x.level).unwrap_or(4));
    let count = |l: &str| sorted.iter().filter(|x| x.level == l).count();
    let (ce, cw) = (count("error"), count("warn"));
    let issues: Vec<&&Finding> = sorted.iter().filter(|x| x.level != "ok").collect();
    let oks: Vec<&&Finding> = sorted.iter().filter(|x| x.level == "ok").collect();
    let has_tests = !r.tests.is_empty() || !r.disk.is_empty();
    let verdict = if ce > 0 {
        format!("{ce} problème(s) à traiter")
    } else if cw > 0 {
        format!("{cw} point(s) à surveiller")
    } else {
        "Aucun problème détecté".into()
    };
    let host = js(jp(i, "host"));

    let mut out = String::with_capacity(64 * 1024);
    let _ = write!(
        out,
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Diagnostic {host_e} — RGA Informatique</title>
<style>
:root{{--red:#c31a24;--bg:#f6f6f7;--card:#fff;--b:#e6e6e9;--t:#17181a;--m:#6b6f76}}
*{{box-sizing:border-box}}body{{margin:0;background:var(--bg);color:var(--t);font:14px/1.5 "Segoe UI",system-ui,sans-serif}}
.wrap{{max-width:1040px;margin:0 auto;padding:28px 20px 60px}}
header{{display:flex;align-items:center;gap:24px;justify-content:space-between;flex-wrap:wrap;margin-bottom:22px}}
header img{{height:64px}}header .meta{{text-align:right;color:var(--m)}}header h1{{margin:0;font-size:22px;color:var(--t)}}
.top{{display:grid;grid-template-columns:220px 1fr;gap:16px;margin-bottom:16px}}
.card{{background:var(--card);border:1px solid var(--b);border-radius:12px;padding:18px}}
.score{{display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center}}
.ring{{width:130px;height:130px;border-radius:50%;display:grid;place-items:center;background:conic-gradient({score_col} {score}%, #eceef0 0)}}
.ring div{{width:104px;height:104px;border-radius:50%;background:#fff;display:grid;place-items:center;font-size:34px;font-weight:700;color:{score_col}}}
.verdict{{margin-top:10px;font-weight:600;color:{score_col}}}
h2{{font-size:13px;text-transform:uppercase;letter-spacing:.8px;color:var(--m);margin:26px 0 10px}}
.f{{display:flex;gap:12px;padding:10px 0;border-top:1px solid var(--b)}}.f:first-child{{border-top:0}}
.tag{{flex:none;font-size:11px;font-weight:700;padding:2px 8px;border-radius:5px;color:#fff;height:fit-content;margin-top:2px;min-width:72px;text-align:center}}
.f .area{{color:var(--m);font-size:12px}}.f p{{margin:2px 0 0;color:var(--m);font-size:13px}}
.f ul{{margin:6px 0 0;padding-left:18px;font-size:12.5px;color:var(--t)}}.f li{{margin:1px 0;word-break:break-word}}
.oks{{display:flex;flex-wrap:wrap;gap:6px}}.oks span{{background:#eef8f2;color:#1d7a4a;border-radius:6px;padding:3px 9px;font-size:12.5px}}
.grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(300px,1fr));gap:16px}}
table{{width:100%;border-collapse:collapse}}th{{text-align:left;color:var(--m);font-weight:500;width:30%;padding:5px 8px 5px 0;vertical-align:top}}td{{padding:5px 0;font-weight:500;word-break:break-word}}
.card h3{{margin:0 0 8px;font-size:15px;display:flex;align-items:center;gap:8px}}.card h3:before{{content:"";width:4px;height:16px;border-radius:2px;background:var(--red)}}
.test{{background:var(--card);border:1px solid var(--b);border-radius:12px;padding:16px;margin-bottom:12px}}
.test-h{{display:flex;justify-content:space-between;margin-bottom:10px}}.test-h span{{color:var(--m)}}
.kv{{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:10px;font-weight:600}}.kv small,.sparks small{{display:block;color:var(--m);font-weight:500;font-size:12px}}
.sparks{{display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));gap:12px;margin-top:12px}}.spark{{width:100%;height:60px;background:#fafafb;border:1px solid var(--b);border-radius:6px}}
.mut{{color:var(--m);font-weight:400}}.note{{background:#fff7f7;border:1px solid #f3d0d2;border-radius:10px;padding:10px 14px;margin-bottom:16px}}
details{{margin-top:26px}}details summary{{cursor:pointer;font-size:13px;text-transform:uppercase;letter-spacing:.8px;color:var(--m);margin-bottom:10px}}
details .grid th{{width:42%}}

.qr{{display:flex;align-items:center;gap:18px;margin-bottom:16px}}.qr svg{{flex:none;border-radius:6px}}.qr b{{font-size:15px}}.qr p{{margin:4px 0 0;color:var(--m);font-size:13px}}.qr code{{font-size:12px;color:var(--t);word-break:break-all}}
footer{{margin-top:40px;color:var(--m);font-size:12px;text-align:center}}
@media(max-width:640px){{.top{{grid-template-columns:1fr}}header .meta{{text-align:left}}}}
@media print{{body{{background:#fff}}.qr{{display:none}}.card,.test,.f{{break-inside:avoid}}details:not([open]){{display:none}}}}
</style></head><body><div class="wrap">
<header><img src="{logo}" alt="RGA Informatique"><div class="meta"><h1>{pname}</h1>{host_e} · {date_e}</div></header>
"#,
        host_e = esc(&host),
        score = r.score,
        pname = esc(&r.profile_name),
        date_e = esc(&date),
    );
    if !r.note.is_empty() {
        let _ = write!(out, r#"<div class="note"><b>Symptôme signalé :</b> {}</div>"#, esc(&r.note));
    }
    let _ = write!(
        out,
        r#"<div class="top">
  <div class="card score"><div class="ring"><div>{}</div></div><div class="mut" style="margin-top:8px">Note globale / 100</div><div class="verdict">{}</div></div>
  <div class="card"><h3>À traiter</h3>{}</div>
</div>
"#,
        r.score,
        esc(&verdict),
        if issues.is_empty() {
            r#"<p class="mut">Aucun problème ni point d’attention : la machine est saine sur les tests effectués.</p>"#.to_string()
        } else {
            issues.iter().map(|x| finding(x)).collect::<String>()
        }
    );
    if let Some(url) = share_url {
        let _ = write!(
            out,
            r#"<!--qr--><div class="card qr">{}<div><b>Ouvrir ce rapport sur un smartphone</b><p>Scannez le QR code avec l’appareil photo : le rapport s’ouvre sur le téléphone, qui peut l’imprimer ou l’enregistrer en PDF (menu Partager → Imprimer).</p><p>Le téléphone doit être connecté au même Wi-Fi que ce PC, et RGA Tools doit rester ouvert.<br><code>{}</code></p></div></div><!--/qr-->"#,
            qr_svg(url, 132),
            esc(url)
        );
    }
    if !oks.is_empty() {
        let _ = write!(
            out,
            r#"<h2>Vérifié sans problème</h2><div class="card oks">{}</div>"#,
            oks.iter().map(|x| format!(r#"<span title="{}">✓ {}</span>"#, esc(&x.detail), esc(&x.title))).collect::<String>()
        );
    }
    if !r.tests.is_empty() {
        let _ = write!(out, "<h2>Mesures des tests</h2>{}", r.tests.iter().map(test_card).collect::<String>());
    }
    if !r.disk.is_empty() {
        let vv = |x: Option<i64>| x.map(|n| format!("{n} Mo/s")).unwrap_or_else(|| "—".into());
        let _ = write!(
            out,
            r#"<h2>Débit des stockages</h2><div class="grid">{}</div>"#,
            r.disk
                .iter()
                .map(|d| format!(
                    r#"<div class="card"><h3>Lecteur {}:</h3><table><tr><th>Lecture séquentielle</th><td>{}</td></tr><tr><th>Écriture séquentielle</th><td>{}</td></tr><tr><th>Lecture aléatoire</th><td>{}</td></tr></table></div>"#,
                    esc(&d.drive),
                    vv(d.seq_read),
                    vv(d.seq_write),
                    vv(d.ran_read)
                ))
                .collect::<String>()
        );
    }
    let _ = write!(
        out,
        r#"<div style="margin-top:26px">{}</div>
<details {}><summary>Configuration complète</summary>{}</details>
<footer>Rapport généré par RGA Tools v{} — RGA Informatique · {}</footer>
</div></body></html>"#,
        machine(i),
        if has_tests { "" } else { "open" },
        full_config(i, h),
        esc(&r.version),
        esc(&date)
    );
    out
}

/// Enregistre le rapport HTML et les données brutes JSON ; renvoie le chemin du HTML.
pub fn save(r: &DiagResult, share: bool) -> std::io::Result<PathBuf> {
    let dir = util::reports_dir();
    std::fs::create_dir_all(&dir)?;
    let stamp = chrono::DateTime::parse_from_rfc3339(&r.started_at)
        .map(|d| d.with_timezone(&chrono::Utc).format("%Y-%m-%d-%H-%M").to_string())
        .unwrap_or_else(|_| chrono::Utc::now().format("%Y-%m-%d-%H-%M").to_string());
    let host: String = js(jp(&r.inventory, "host")).chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-').collect();
    let host = if host.is_empty() { "PC".to_string() } else { host };
    let file = dir.join(format!("{host}_{}_{stamp}.html", r.profile));
    let url = if share { crate::share::url_for(&file) } else { None };
    std::fs::write(&file, render(r, url.as_deref()))?;
    let mut copy = r.clone();
    copy.report_file = Some(file.to_string_lossy().to_string());
    std::fs::write(file.with_extension("json"), serde_json::to_string_pretty(&copy).unwrap_or_default())?;
    Ok(file)
}

#[derive(Clone, Debug)]
pub struct ReportInfo {
    pub file: PathBuf,
    pub name: String,
    pub mtime: std::time::SystemTime,
    pub score: Option<i64>,
    pub profile_name: Option<String>,
    pub host: Option<String>,
}

pub fn list() -> Vec<ReportInfo> {
    let dir = util::reports_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else { return vec![] };
    let mut v: Vec<ReportInfo> = rd
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().to_lowercase().ends_with(".html"))
        .map(|e| {
            let file = e.path();
            let j: Value = std::fs::read_to_string(file.with_extension("json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
            ReportInfo {
                name: e.file_name().to_string_lossy().to_string(),
                mtime: e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH),
                score: jf(jp(&j, "score")).map(|s| s as i64),
                profile_name: Some(js(jp(&j, "profileName"))).filter(|s| !s.is_empty()),
                host: Some(js(jp(&j, "inventory.host"))).filter(|s| !s.is_empty()),
                file,
            }
        })
        .collect();
    v.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    v.truncate(20);
    v
}

/// Encodage base64 minimal (logo du rapport).
pub(crate) mod base64_lite {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    pub fn encode(data: &[u8]) -> String {
        let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
        for c in data.chunks(3) {
            let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
            let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
            out.push(T[(n >> 18) as usize & 63] as char);
            out.push(T[(n >> 12) as usize & 63] as char);
            out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
            out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
        }
        out
    }
}
