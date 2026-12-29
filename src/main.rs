//! RGA Tools — boîte à outils technicien de RGA Informatique (version native Rust).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod catalog;
mod diag;
mod events;
mod gaming;
mod gpu;
mod install;
mod intervention;
mod lhm;
mod monitor;
mod overlay;
mod profiles;
mod report;
mod settings;
mod share;
mod stress;
mod sysinfo;
mod ui;
mod updater;
mod util;

use eframe::egui;

/// Une seule instance : si l'application est déjà ouverte, on ramène sa fenêtre au premier plan.
fn single_instance() -> bool {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SW_RESTORE, SetForegroundWindow, ShowWindow};
    use windows::core::w;
    unsafe {
        let h = CreateMutexW(None, true, w!("Local\\RGA.Tools.Instance"));
        if h.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(hwnd) = FindWindowW(None, w!("RGA Tools")) {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
            return false;
        }
        // La poignée reste ouverte jusqu'à la fin du processus.
        std::mem::forget(h);
    }
    true
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--gpu-test") {
        gpu::run_window();
        return;
    }
    // Appelé par l'installeur (case « Pilote de capteurs ») : installe PawnIO puis quitte, sans fenêtre.
    if args.iter().any(|a| a == "--install-pawnio") {
        std::process::exit(if actions::install_pawnio() { 0 } else { 1 });
    }
    #[cfg(debug_assertions)]
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        selftest(args.get(i + 1).map(String::as_str).unwrap_or("all"), args.get(i + 2).cloned());
        return;
    }
    updater::finish_update(&args);
    if !single_instance() {
        return;
    }
    std::thread::spawn(lhm::extract);
    let light = settings::Settings::load().light();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RGA Tools")
            .with_app_id("RGA.Tools")
            .with_inner_size([1320.0, 860.0])
            .with_min_inner_size([1020.0, 660.0])
            .with_icon(ui::app_icon()),
        centered: true,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    let _ = light;
    if let Err(e) = eframe::run_native("RGA Tools", options, Box::new(|cc| Ok(Box::new(ui::App::new(cc))))) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("RGA Tools")
            .set_description(format!("Impossible de démarrer l'interface graphique :\n{e}"))
            .show();
    }
}

/// Autotest du backend (debug uniquement) : `rga-tools --selftest <config|events|gpu|cpu|all> [dossier]`.
#[cfg(debug_assertions)]
fn selftest(what: &str, out: Option<String>) {
    use std::time::{Duration, Instant};
    let out = std::path::PathBuf::from(out.unwrap_or_else(|| ".".into()));
    let all = what == "all";
    lhm::extract();
    if let Some(id) = what.strip_prefix("install:") {
        println!("[install] administrateur : {}", util::is_admin());
        let t = Instant::now();
        let res = install::install_all(&[(id.to_string(), false)]);
        for (p, o) in &res {
            println!("[install] {} -> {:?} en {:.0}s", p.name, o, t.elapsed().as_secs_f32());
        }
        let found = catalog::program(id).and_then(install::installed);
        println!("[install] vérification registre : {found:?}");
    }
    if let Some(q) = what.strip_prefix("winget:") {
        match install::winget_search(q) {
            Ok(v) => {
                println!("[winget] {} résultat(s)", v.len());
                for h in v.iter().take(8) {
                    println!("   {} | {} | {}", h.name, h.id, h.version);
                }
            }
            Err(e) => println!("[winget] erreur : {e}"),
        }
    }
    if what == "interv" {
        // Fiche de démonstration rendue dans le dossier de test (rien n'est enregistré dans l'historique).
        let now = chrono::Local::now();
        let at = |m: i64| (now - chrono::Duration::minutes(m)).to_rfc3339();
        let e = |m: i64, t: &str, l: &str| intervention::Entry { t: at(m), text: t.into(), level: l.into() };
        let i = intervention::Intervention {
            id: "demo".into(),
            client: "Mme Martin".into(),
            ticket: "2026-1214".into(),
            tech: "Technicien RGA".into(),
            pc: util::hostname(),
            started: at(75),
            ended: Some(at(0)),
            notes: "Disque dur à surveiller.\nSauvegarde des photos conseillée.".into(),
            entries: vec![
                e(70, "Point de restauration créé.", "ok"),
                e(62, "VLC : installé 3.0.24.", "ok"),
                e(58, "Google Chrome : déjà à jour 143.0.7499.41.", "ok"),
                e(51, "Adobe Reader DC : à vérifier — winget a terminé sans erreur mais le logiciel n'apparaît pas.", "warn"),
                e(40, "AdwCleaner : 12 éléments supprimés.", "ok"),
                e(22, "Optimisations gaming appliquées : 4/4.", "ok"),
                e(12, "Thunderbird : échec — téléchargement impossible.", "err"),
            ],
            diags: vec![
                intervention::DiagRef { t: at(72), profile: "Diagnostic rapide".into(), score: 58, file: "C:/demo/Diagnostic avant.html".into(),
                    m: intervention::Metrics { errors: 2, warns: 5, cpu_temp_max: Some(94.0), gpu_temp_max: Some(81.0), cpu_score: Some(8120), gpu_fps: Some(140), free_c_gb: Some(6.2), startup: Some(14) } },
                intervention::DiagRef { t: at(5), profile: "Diagnostic rapide".into(), score: 86, file: "C:/demo/Diagnostic après.html".into(),
                    m: intervention::Metrics { errors: 0, warns: 2, cpu_temp_max: Some(78.0), gpu_temp_max: Some(80.0), cpu_score: Some(9410), gpu_fps: Some(141), free_c_gb: Some(23.8), startup: Some(9) } },
            ],
            freed_mb: 17_920,
        };
        let html = intervention::render(&i, &[("Ordinateur".into(), util::hostname()), ("Processeur".into(), crate::sysinfo::sys_info().cpu)]);
        let f = out.join("fiche.html");
        std::fs::write(&f, html).unwrap();
        println!("[interv] {}", f.display());
    }
    if what == "metrics" {
        match diag::run("config", diag::Opts { note: String::new(), temp_limit: 95, skip_gpu: true }) {
            Ok(Some(r)) => println!("[metrics] {:?}", intervention::Metrics::of(&r)),
            other => println!("[metrics] {other:?}"),
        }
    }
    if let Some(id) = what.strip_prefix("office:") {
        // Prépare l'outil et sa configuration seulement : rien n'est installé.
        let o = catalog::OFFICE.iter().find(|o| o.id == id).expect("version inconnue");
        match actions::office_prepare(o, false, "", "fr-fr") {
            Ok(s) => println!("[office] {} | {}\n{}", s.setup.display(), s.cfg.display(), std::fs::read_to_string(&s.cfg).unwrap_or_default()),
            Err(e) => println!("[office] erreur : {e}"),
        }
    }
    if let Some(new) = what.strip_prefix("swap:") {
        // À lancer depuis une copie de l'exe : se remplace par le fichier donné, le relance puis se ferme.
        let me = std::env::current_exe().unwrap();
        println!("[swap] {:?}", updater::replace_exe(std::path::Path::new(new), &me));
        println!("[swap] relance : {}", util::spawn_detached(&me, &[updater::AFTER_UPDATE, &std::process::id().to_string()]));
        util::sleep_ms(4000);
        println!("[swap] fermeture");
    }
    if what == "pawnio" {
        // Téléchargement et contrôle seulement : rien n'est installé.
        println!("[pawnio] état : {:?}", actions::pawnio_status());
        match actions::fetch_pawnio() {
            Ok(f) => {
                println!("[pawnio] {} : {:?}", f.display(), updater::sha256_file(&f));
                util::safe_rm(&f);
            }
            Err(e) => println!("[pawnio] erreur : {e}"),
        }
    }
    if what == "hw" {
        let hw = gaming::hardware();
        println!("[hw] {hw:#?}\n[hw] support : {:?}\n[hw] réglages : {:?}", hw.support(), gaming::tweak_state());
    }
    if what == "soft" {
        install::selftest(&out);
    }
    if all || what == "update" {
        let c = updater::check();
        println!("[update] disponible={} version={} asset={:?} erreur={:?}", c.available, c.version, c.asset.as_ref().map(|a| &a.name), c.error);
    }
    if all || what == "gpu" {
        let t = Instant::now();
        let run = gpu::start();
        std::thread::sleep(Duration::from_secs(8));
        let s = run.stop();
        let avg = s.fps.iter().sum::<f64>() / s.fps.len().max(1) as f64;
        println!("[gpu] {:?} renderer={:?} samples={} fps_moy={avg:.0} err={:?}", t.elapsed(), s.renderer, s.fps.len(), s.error);
    }
    if all || what == "cpu" {
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        let w = stress::start(n, stress::Mode::Cpu);
        std::thread::sleep(Duration::from_secs(4));
        let r = w.stop();
        println!("[cpu] {n} threads -> ops={} crashed={} alloc_fail={}", r.ops, r.crashed, r.alloc_fail);
    }
    if all || what == "events" {
        let t = Instant::now();
        let a = actions::events_analyze(7, vec![1, 2, 3], vec!["System".into(), "Application".into()]);
        println!("[events] {:?} total={} groupes={} résumé={}", t.elapsed(), a.total, a.problems.len(), a.summary);
        for g in a.problems.iter().take(5) {
            println!("   - [{}] {} ×{} : {}", g.sev, g.title, g.count, g.cat);
        }
    }
    if all || what == "config" || what == "quick" {
        let t = Instant::now();
        let prof = if what == "quick" { "quick" } else { "config" };
        let r = diag::run(prof, diag::Opts { note: "autotest".into(), temp_limit: 95, skip_gpu: false });
        match r {
            Ok(Some(r)) => {
                println!("[diag] {:?} score={:?} findings={} tests={}", t.elapsed(), r.score, r.findings.len(), r.tests.len());
                let html = report::render(&r, Some("http://192.168.1.10:47610/r/test"));
                let f = out.join("rapport-autotest.html");
                std::fs::write(&f, html).unwrap();
                std::fs::write(out.join("rapport-autotest.json"), serde_json::to_string_pretty(&r).unwrap()).unwrap();
                println!("[diag] rapport : {}", f.display());
            }
            other => println!("[diag] {other:?}"),
        }
    }
    for l in util::BUS.lock().unwrap().logs.iter() {
        println!("   log: {:?}", l);
    }
}
