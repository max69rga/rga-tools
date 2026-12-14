//! Fiche d'intervention : client, technicien, journal automatique des actions réalisées,
//! diagnostics joints, notes ; fiche HTML imprimable à remettre au client.
//!
//! Tant qu'une intervention est ouverte, chaque résultat d'action écrit dans le journal
//! (réussite, avertissement, erreur) y est ajouté. La fiche est enregistrée sur disque à chaque
//! changement : un plantage ou une fermeture de RGA Tools ne la perd pas, elle est reprise au lancement suivant.

use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::report::{esc, base64_lite::encode, LOGO_PNG};
use crate::util::{self, Level};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub t: String,
    pub text: String,
    /// ok, warn, err.
    pub level: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiagRef {
    pub t: String,
    pub profile: String,
    pub score: i64,
    pub file: String,
    #[serde(default)]
    pub m: Metrics,
}

/// Mesures clés d'un diagnostic, comparées entre le premier et le dernier de l'intervention.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Metrics {
    pub errors: i64,
    pub warns: i64,
    pub cpu_temp_max: Option<f64>,
    pub gpu_temp_max: Option<f64>,
    pub cpu_score: Option<i64>,
    pub gpu_fps: Option<i64>,
    pub free_c_gb: Option<f64>,
    pub startup: Option<i64>,
}

impl Metrics {
    pub fn of(r: &crate::diag::DiagResult) -> Metrics {
        let maxf = |f: &dyn Fn(&crate::diag::SensorStats) -> Option<f64>| r.tests.iter().filter_map(|t| f(&t.sensors)).fold(None, |a: Option<f64>, v| Some(a.map_or(v, |a| a.max(v))));
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).trim_end_matches(':').to_uppercase();
        let free_c_gb = util::ja(&r.inventory["volumes"]).into_iter().find(|v| util::js(&v["letter"]).to_uppercase() == drive).and_then(|v| util::jf(&v["freeGB"]));
        Metrics {
            errors: r.findings.iter().filter(|f| f.level == "error").count() as i64,
            warns: r.findings.iter().filter(|f| f.level == "warn").count() as i64,
            cpu_temp_max: maxf(&|s| s.cpu_temp_max.or(s.temp_max)),
            gpu_temp_max: maxf(&|s| s.gpu_temp_max),
            cpu_score: r.tests.iter().filter_map(|t| t.cpu_score).max(),
            gpu_fps: r.tests.iter().filter_map(|t| t.gpu.as_ref().map(|g| g.fps_avg)).filter(|f| *f > 0).max(),
            free_c_gb,
            startup: util::jf(&r.health["startupCount"]).map(|v| v as i64),
        }
    }
}

/// Une ligne du tableau avant / après.
pub struct CmpRow {
    pub label: &'static str,
    pub before: String,
    pub after: String,
    /// 1 = mieux, -1 = moins bien, 0 = stable ou non comparable.
    pub trend: i8,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Intervention {
    pub id: String,
    pub client: String,
    pub ticket: String,
    pub tech: String,
    pub notes: String,
    pub pc: String,
    pub started: String,
    pub ended: Option<String>,
    pub entries: Vec<Entry>,
    pub diags: Vec<DiagRef>,
    /// Espace libéré par le nettoyage pendant l'intervention (Mo).
    pub freed_mb: i64,
}

impl Intervention {
    pub fn started_at(&self) -> Option<DateTime<Local>> {
        DateTime::parse_from_rfc3339(&self.started).ok().map(|d| d.with_timezone(&Local))
    }

    /// Durée lisible (« 1 h 05 », « 12 min »).
    pub fn duration(&self) -> String {
        let end = self.ended.as_deref().and_then(|e| DateTime::parse_from_rfc3339(e).ok()).map(|d| d.with_timezone(&Local)).unwrap_or_else(Local::now);
        let Some(start) = self.started_at() else { return String::new() };
        let m = (end - start).num_minutes().max(0);
        if m >= 60 { format!("{} h {:02}", m / 60, m % 60) } else { format!("{m} min") }
    }

    /// Comparaison du premier et du dernier diagnostic (au moins deux diagnostics).
    pub fn compare(&self) -> Option<Vec<CmpRow>> {
        if self.diags.len() < 2 {
            return None;
        }
        let (a, b) = (&self.diags[0], &self.diags[self.diags.len() - 1]);
        let mut rows = vec![];
        // higher : une valeur plus haute est meilleure ; tol : écart en dessous duquel on parle de stabilité.
        let mut add = |label: &'static str, x: Option<f64>, y: Option<f64>, unit: &str, dec: usize, higher: bool, tol: f64| {
            if let (Some(x), Some(y)) = (x, y) {
                let d = y - x;
                let trend = if d.abs() <= tol { 0 } else if (d > 0.0) == higher { 1 } else { -1 };
                rows.push(CmpRow { label, before: format!("{x:.dec$}{unit}").replace('.', ","), after: format!("{y:.dec$}{unit}").replace('.', ","), trend });
            }
        };
        add("Note globale", Some(a.score as f64), Some(b.score as f64), " / 100", 0, true, 0.0);
        add("Problèmes importants", Some(a.m.errors as f64), Some(b.m.errors as f64), "", 0, false, 0.0);
        add("Points à surveiller", Some(a.m.warns as f64), Some(b.m.warns as f64), "", 0, false, 0.0);
        add("Température processeur max.", a.m.cpu_temp_max, b.m.cpu_temp_max, " °C", 0, false, 3.0);
        add("Température carte graphique max.", a.m.gpu_temp_max, b.m.gpu_temp_max, " °C", 0, false, 3.0);
        add("Score processeur", a.m.cpu_score.map(|v| v as f64), b.m.cpu_score.map(|v| v as f64), "", 0, true, a.m.cpu_score.unwrap_or(0) as f64 * 0.03);
        add("Images par seconde (test 3D)", a.m.gpu_fps.map(|v| v as f64), b.m.gpu_fps.map(|v| v as f64), " i/s", 0, true, a.m.gpu_fps.unwrap_or(0) as f64 * 0.03);
        add("Espace libre sur C:", a.m.free_c_gb, b.m.free_c_gb, " Go", 1, true, 0.2);
        add("Programmes au démarrage", a.m.startup.map(|v| v as f64), b.m.startup.map(|v| v as f64), "", 0, false, 0.0);
        Some(rows)
    }

    pub fn title(&self) -> String {
        if self.client.trim().is_empty() { "Client non renseigné".into() } else { self.client.trim().to_string() }
    }
}

static CURRENT: LazyLock<Mutex<Option<Intervention>>> = LazyLock::new(|| Mutex::new(resume()));

fn dir() -> PathBuf {
    let d = util::data_dir().join("interventions");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn save(i: &Intervention) {
    if let Ok(s) = serde_json::to_string_pretty(i) {
        let _ = std::fs::write(dir().join(format!("{}.json", i.id)), s);
    }
}

/// Intervention restée ouverte lors du dernier lancement (fermeture ou plantage).
fn resume() -> Option<Intervention> {
    list().into_iter().find(|i| i.ended.is_none())
}

/// Toutes les interventions enregistrées, la plus récente d'abord.
pub fn list() -> Vec<Intervention> {
    let mut v: Vec<Intervention> = std::fs::read_dir(dir())
        .map(|rd| rd.flatten().filter_map(|e| std::fs::read_to_string(e.path()).ok()).filter_map(|s| serde_json::from_str(&s).ok()).collect())
        .unwrap_or_default();
    v.sort_by(|a, b| b.started.cmp(&a.started));
    v
}

pub fn current() -> Option<Intervention> {
    CURRENT.lock().unwrap().clone()
}

pub fn start(client: &str, ticket: &str, tech: &str) {
    let now = Local::now();
    let i = Intervention {
        id: now.format("%Y%m%d-%H%M%S").to_string(),
        client: client.trim().to_string(),
        ticket: ticket.trim().to_string(),
        tech: tech.trim().to_string(),
        pc: util::hostname(),
        started: now.to_rfc3339(),
        ..Default::default()
    };
    save(&i);
    *CURRENT.lock().unwrap() = Some(i);
    util::log(format!("Intervention démarrée : {}.", current().map(|i| i.title()).unwrap_or_default()), Level::Info);
}

/// Modifie les champs de l'intervention en cours (notes, client…).
pub fn edit(f: impl FnOnce(&mut Intervention)) {
    let mut g = CURRENT.lock().unwrap();
    if let Some(i) = g.as_mut() {
        f(i);
        save(i);
    }
}

/// Ajoute une ligne au journal de l'intervention (appelé par `util::log`).
pub fn record(text: &str, level: Level) {
    let lv = match level {
        Level::Success => "ok",
        Level::Warn => "warn",
        Level::Error => "err",
        _ => return,
    };
    // Lignes de détail (indentées) et messages propres à la fiche : pas dans le journal.
    if text.starts_with(' ') {
        return;
    }
    let text = text.trim();
    // Messages de l'application elle-même (démarrage, catalogue, rapport déjà joint) : pas des travaux réalisés.
    const SKIP: [&str; 5] = ["Intervention ", "RGA Tools v", "Catalogue ", "Rapport enregistré", "QR code"];
    if text.is_empty() || SKIP.iter().any(|p| text.starts_with(p)) {
        return;
    }
    let mut g = match CURRENT.try_lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    if let Some(i) = g.as_mut() {
        i.entries.push(Entry { t: Local::now().to_rfc3339(), text: text.to_string(), level: lv.into() });
        save(i);
    }
}

/// Joint un rapport de diagnostic à l'intervention en cours.
pub fn attach_diag(file: &std::path::Path, r: &crate::diag::DiagResult) {
    let m = Metrics::of(r);
    edit(|i| i.diags.push(DiagRef { t: Local::now().to_rfc3339(), profile: r.profile_name.clone(), score: r.score, file: file.to_string_lossy().into(), m }));
}

/// Termine l'intervention en cours et renvoie la fiche HTML générée.
pub fn finish() -> Option<PathBuf> {
    let i = {
        let mut g = CURRENT.lock().unwrap();
        let mut i = g.take()?;
        i.ended = Some(Local::now().to_rfc3339());
        save(&i);
        i
    };
    util::log(format!("Intervention terminée : {} ({}).", i.title(), i.duration()), Level::Info);
    export(&i).ok()
}

pub fn fmt_mb(mb: i64) -> String {
    if mb >= 1024 { format!("{:.1} Go", mb as f64 / 1024.0).replace('.', ",") } else { format!("{mb} Mo") }
}

fn fr_time(iso: &str, fmt: &str) -> String {
    DateTime::parse_from_rfc3339(iso).map(|d| d.with_timezone(&Local).format(fmt).to_string()).unwrap_or_default()
}

/// Matériel du PC pour l'en-tête de la fiche (lu une fois, quelques secondes).
fn machine() -> Vec<(String, String)> {
    let hw = crate::gaming::hardware();
    let sys = crate::sysinfo::sys_info();
    let mut rows = vec![("Ordinateur".to_string(), util::hostname())];
    let model = if hw.model.trim().is_empty() || hw.model.to_lowercase().contains("to be filled") { String::new() } else { format!("{} {}", hw.sys_maker, hw.model) };
    if !model.trim().is_empty() {
        rows.push(("Modèle".into(), model.trim().to_string()));
    }
    if !hw.board.is_empty() {
        rows.push(("Carte mère".into(), hw.support().0));
    }
    rows.push(("Processeur".into(), sys.cpu.clone()));
    rows.push(("Mémoire".into(), format!("{} Go", (crate::sysinfo::total_ram() as f64 / 1_073_741_824.0).round())));
    for g in hw.gpus.iter().filter(|g| g.vendor != "autre") {
        rows.push(("Carte graphique".into(), g.name.clone()));
    }
    if !hw.serial.is_empty() && !hw.serial.to_lowercase().contains("default") && !hw.serial.to_lowercase().contains("filled") {
        rows.push(("N° de série".into(), hw.serial.clone()));
    }
    rows
}

/// Fiche HTML imprimable (Ctrl+P → PDF), enregistrée dans le dossier des rapports.
pub fn export(i: &Intervention) -> std::io::Result<PathBuf> {
    let html = render(i, &machine());
    let dir = util::reports_dir().join("Interventions");
    std::fs::create_dir_all(&dir)?;
    let safe: String = i.title().chars().map(|c| if c.is_alphanumeric() || c == '-' || c == ' ' { c } else { '_' }).collect();
    let f = dir.join(format!("Intervention {} - {}.html", i.id, safe.trim()));
    std::fs::write(&f, html)?;
    Ok(f)
}

pub fn render(i: &Intervention, machine: &[(String, String)]) -> String {
    let logo = format!("data:image/png;base64,{}", encode(LOGO_PNG));
    let date = fr_time(&i.started, "%d/%m/%Y");
    let hours = match &i.ended {
        Some(e) => format!("{} → {}", fr_time(&i.started, "%H:%M"), fr_time(e, "%H:%M")),
        None => format!("depuis {}", fr_time(&i.started, "%H:%M")),
    };
    let mut info = String::new();
    for (k, v) in [("Client", i.title()), ("N° de dossier", i.ticket.clone()), ("Technicien", i.tech.clone()), ("Date", date.clone()), ("Horaires", hours), ("Durée", i.duration())] {
        if !v.trim().is_empty() {
            info.push_str(&format!("<tr><th>{}</th><td>{}</td></tr>", k, esc(&v)));
        }
    }
    let mut pc = String::new();
    for (k, v) in machine {
        pc.push_str(&format!("<tr><th>{}</th><td>{}</td></tr>", esc(k), esc(v)));
    }
    let (ok, warn, err) = i.entries.iter().fold((0, 0, 0), |(a, b, c), e| match e.level.as_str() {
        "ok" => (a + 1, b, c),
        "warn" => (a, b + 1, c),
        _ => (a, b, c + 1),
    });
    let mut work = String::new();
    for e in &i.entries {
        let (lbl, col) = match e.level.as_str() {
            "ok" => ("Fait", "#30a46c"),
            "warn" => ("À noter", "#f5a524"),
            _ => ("Échec", "#e5484d"),
        };
        work.push_str(&format!(
            r#"<div class="e"><span class="h">{}</span><span class="tag" style="background:{col}">{lbl}</span><span class="x">{}</span></div>"#,
            fr_time(&e.t, "%H:%M"),
            esc(&e.text)
        ));
    }
    if work.is_empty() {
        work = r#"<p class="mut">Aucune action enregistrée.</p>"#.into();
    }
    let mut diags = String::new();
    for d in &i.diags {
        let col = if d.score >= 85 { "#30a46c" } else if d.score >= 60 { "#f5a524" } else { "#e5484d" };
        let name = std::path::Path::new(&d.file).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let href = format!("../{}", name.replace(' ', "%20"));
        diags.push_str(&format!(
            r#"<div class="e"><span class="h">{}</span><span class="tag" style="background:{col}">{}/100</span><span class="x">{} — <a href="{}">{}</a></span></div>"#,
            fr_time(&d.t, "%H:%M"),
            d.score,
            esc(&d.profile),
            esc(&href),
            esc(&name)
        ));
    }
    let diag_block = if diags.is_empty() { String::new() } else { format!(r#"<h2>Diagnostics</h2><div class="card">{diags}</div>"#) };
    let mut cmp_block = String::new();
    if let Some(rows) = i.compare() {
        let mut t = String::new();
        for r in &rows {
            let (sym, col) = match r.trend {
                1 => ("▲ mieux", "#30a46c"),
                -1 => ("▼ moins bien", "#e5484d"),
                _ => ("= stable", "#6b6f76"),
            };
            t.push_str(&format!(r#"<tr><th>{}</th><td>{}</td><td><b>{}</b></td><td style="color:{col};font-weight:600">{sym}</td></tr>"#, r.label, esc(&r.before), esc(&r.after)));
        }
        if i.freed_mb > 0 {
            t.push_str(&format!(r#"<tr><th>Espace libéré par le nettoyage</th><td></td><td><b>{}</b></td><td></td></tr>"#, fmt_mb(i.freed_mb)));
        }
        cmp_block = format!(r#"<h2>Avant / après</h2><div class="card"><table class="cmp"><tr class="hd"><th></th><td>Avant</td><td>Après</td><td></td></tr>{t}</table></div>"#);
    } else if i.freed_mb > 0 {
        cmp_block = format!(r#"<h2>Résultat</h2><div class="card"><table><tr><th>Espace libéré par le nettoyage</th><td>{}</td></tr></table></div>"#, fmt_mb(i.freed_mb));
    }
    let notes_block = if i.notes.trim().is_empty() {
        String::new()
    } else {
        format!(r#"<h2>Observations et conseils</h2><div class="card notes">{}</div>"#, esc(i.notes.trim()).replace('\n', "<br>"))
    };
    let summary = format!("{ok} action(s) réalisée(s){}{}", if warn > 0 { format!(", {warn} point(s) à noter") } else { String::new() }, if err > 0 { format!(", {err} échec(s)") } else { String::new() });
    format!(
        r#"<!DOCTYPE html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Fiche d'intervention — {title}</title>
<style>
:root{{--red:#c31a24;--bg:#f6f6f7;--card:#fff;--b:#e6e6e9;--t:#17181a;--m:#6b6f76}}
*{{box-sizing:border-box}}body{{margin:0;background:var(--bg);color:var(--t);font:14px/1.5 "Segoe UI",system-ui,sans-serif}}
.wrap{{max-width:900px;margin:0 auto;padding:28px 20px 60px}}
header{{display:flex;align-items:center;justify-content:space-between;gap:20px;flex-wrap:wrap;margin-bottom:22px}}
header img{{height:60px}}header .meta{{text-align:right;color:var(--m)}}header h1{{margin:0;font-size:22px;color:var(--t)}}
.grid{{display:grid;grid-template-columns:1fr 1fr;gap:16px}}
.card{{background:var(--card);border:1px solid var(--b);border-radius:12px;padding:16px 18px}}
.card h3{{margin:0 0 8px;font-size:15px;display:flex;align-items:center;gap:8px}}.card h3:before{{content:"";width:4px;height:16px;border-radius:2px;background:var(--red)}}
table{{width:100%;border-collapse:collapse}}th{{text-align:left;color:var(--m);font-weight:500;width:38%;padding:4px 8px 4px 0;vertical-align:top}}td{{padding:4px 0;font-weight:500;word-break:break-word}}
h2{{font-size:13px;text-transform:uppercase;letter-spacing:.8px;color:var(--m);margin:26px 0 10px}}
.sum{{color:var(--m);margin:-4px 0 10px}}
.e{{display:flex;gap:12px;align-items:flex-start;padding:8px 0;border-top:1px solid var(--b)}}.e:first-child{{border-top:0}}
.h{{flex:none;width:44px;color:var(--m);font-variant-numeric:tabular-nums}}
.tag{{flex:none;font-size:11px;font-weight:700;padding:2px 8px;border-radius:5px;color:#fff;min-width:64px;text-align:center;margin-top:1px}}
.x{{word-break:break-word}}.mut{{color:var(--m)}}a{{color:var(--red)}}
.notes{{white-space:normal}}
.cmp th{{width:40%}}.cmp td{{width:20%}}.cmp tr{{border-top:1px solid var(--b)}}.cmp tr.hd{{border-top:0}}.cmp tr.hd td{{color:var(--m);font-weight:500;font-size:12px;text-transform:uppercase;letter-spacing:.6px}}
.sign{{display:grid;grid-template-columns:1fr 1fr;gap:16px;margin-top:26px}}.sign div{{border:1px dashed #c9cbd0;border-radius:10px;height:110px;padding:10px 14px;color:var(--m)}}
.print{{position:fixed;right:20px;bottom:20px;background:var(--red);color:#fff;border:0;border-radius:8px;padding:10px 16px;font:600 14px "Segoe UI";cursor:pointer}}
footer{{margin-top:30px;color:var(--m);font-size:12px;text-align:center}}
@media print{{body{{background:#fff}}.print{{display:none}}.wrap{{padding:0}}.card{{break-inside:avoid}}}}
@media(max-width:640px){{.grid,.sign{{grid-template-columns:1fr}}header .meta{{text-align:left}}}}
</style></head><body><div class="wrap">
<header><img src="{logo}" alt="RGA Informatique"><div class="meta"><h1>Fiche d'intervention</h1>{date}{ticket}</div></header>
<div class="grid"><div class="card"><h3>Intervention</h3><table>{info}</table></div><div class="card"><h3>Ordinateur</h3><table>{pc}</table></div></div>
<h2>Travaux réalisés</h2><p class="sum">{summary}</p><div class="card">{work}</div>
{cmp_block}{diag_block}{notes_block}
<div class="sign"><div>Signature du technicien</div><div>Signature du client</div></div>
<footer>RGA Informatique — fiche générée par RGA Tools {ver}</footer>
</div><button class="print" onclick="window.print()">Imprimer / PDF</button></body></html>"#,
        title = esc(&i.title()),
        ticket = if i.ticket.trim().is_empty() { String::new() } else { format!(" · dossier {}", esc(i.ticket.trim())) },
        ver = util::VERSION,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_escapes_and_counts() {
        let i = Intervention {
            id: "20261214-100000".into(),
            client: "Mme <Dupont>".into(),
            started: "2026-12-14T10:00:00+01:00".into(),
            ended: Some("2026-12-14T11:05:00+01:00".into()),
            entries: vec![
                Entry { t: "2026-12-14T10:10:00+01:00".into(), text: "VLC : installé 3.0.24.".into(), level: "ok".into() },
                Entry { t: "2026-12-14T10:20:00+01:00".into(), text: "Chrome : échec.".into(), level: "err".into() },
            ],
            ..Default::default()
        };
        assert_eq!(i.duration(), "1 h 05");
        let h = render(&i, &[]);
        assert!(h.contains("Mme &lt;Dupont&gt;"));
        assert!(h.contains("1 action(s) réalisée(s), 1 échec(s)"));
    }
}
