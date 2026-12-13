//! RGA Tools — boîte à outils technicien de RGA Informatique (version native Rust).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod catalog;
mod diag;
mod events;
mod gpu;
mod install;
mod lhm;
mod monitor;
mod overlay;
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
    #[cfg(debug_assertions)]
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        selftest(args.get(i + 1).map(String::as_str).unwrap_or("all"), args.get(i + 2).cloned());
        return;
    }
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
        let found = catalog::PROGRAMS.iter().find(|p| p.id == id).and_then(install::installed);
        println!("[install] vérification registre : {found:?}");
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
