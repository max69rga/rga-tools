//! Overlay : températures et charge en temps réel, au-dessus de toutes les fenêtres
//! (fenêtre transparente, sans bordure, qui laisse passer la souris).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Margin, RichText, Stroke, ViewportBuilder, ViewportId};

use crate::monitor;
use crate::util;

const W: f32 = 262.0;
const H: f32 = 222.0;

static VISIBLE: AtomicBool = AtomicBool::new(false);
static MANUAL: AtomicBool = AtomicBool::new(false);
static GUARD: LazyLock<Mutex<Option<monitor::Guard>>> = LazyLock::new(|| Mutex::new(None));

fn id() -> ViewportId {
    ViewportId::from_hash_of("rga-overlay")
}

pub fn visible() -> bool {
    VISIBLE.load(Ordering::Relaxed)
}

pub fn manual() -> bool {
    MANUAL.load(Ordering::Relaxed)
}

pub fn show(manual: bool) {
    if manual {
        MANUAL.store(true, Ordering::Relaxed);
    }
    let mut g = GUARD.lock().unwrap();
    if g.is_none() {
        *g = Some(monitor::acquire());
    }
    VISIBLE.store(true, Ordering::Relaxed);
    util::repaint();
}

pub fn hide() {
    MANUAL.store(false, Ordering::Relaxed);
    VISIBLE.store(false, Ordering::Relaxed);
    GUARD.lock().unwrap().take();
    util::repaint();
}

/// Masque l'overlay ouvert automatiquement pour un diagnostic, sauf s'il a été demandé à la main.
pub fn hide_auto() {
    if !manual() {
        hide();
    }
}

pub fn repaint() {
    if visible() {
        if let Some(c) = util::ctx() {
            c.request_repaint_of(id());
        }
    }
}

/// À appeler à chaque image de la fenêtre principale.
pub fn ui(ctx: &egui::Context, icon: Option<egui::ImageSource<'static>>) {
    if !visible() {
        return;
    }
    let (pos, scale) = ctx.input(|i| (i.viewport().monitor_size, i.pixels_per_point));
    let _ = scale;
    // Coin supérieur droit de l'écran principal (zone de travail approchée).
    let x = pos.map(|s| s.x - W - 12.0).unwrap_or(1200.0);
    let builder = ViewportBuilder::default()
        .with_title("RGA Tools — Overlay")
        .with_inner_size([W, H])
        .with_position([x, 12.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top()
        .with_mouse_passthrough(true)
        .with_taskbar(false)
        .with_active(false);
    ctx.show_viewport_deferred(id(), builder, move |ui, _class| {
        draw(ui, icon.clone());
    });
}

fn temp_color(t: Option<f64>, warm: f64, hot: f64) -> Color32 {
    match t {
        Some(t) if t >= hot => Color32::from_rgb(0xff, 0x5c, 0x63),
        Some(t) if t >= warm => Color32::from_rgb(0xf5, 0xa5, 0x24),
        Some(_) => Color32::from_rgb(0x3f, 0xd6, 0x8a),
        None => Color32::from_rgb(0xf2, 0xf2, 0xf3),
    }
}

fn fmt_time(s: u64) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}

fn draw(ui: &mut egui::Ui, icon: Option<egui::ImageSource<'static>>) {
    let s = monitor::last().unwrap_or_default();
    let live = crate::diag::LIVE.lock().unwrap().clone();
    let muted = Color32::from_rgb(0x9a, 0x9c, 0xa3);
    let text = Color32::from_rgb(0xf2, 0xf2, 0xf3);
    let red = crate::ui::theme::RED;
    ui.ctx().set_visuals(egui::Visuals { panel_fill: Color32::TRANSPARENT, window_fill: Color32::TRANSPARENT, ..egui::Visuals::dark() });

    let frame = egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(14, 15, 17, 225))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 23)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin { left: 13, right: 12, top: 10, bottom: 10 })
        .outer_margin(Margin::same(6));
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
        let resp = frame.show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
            // En-tête : libellé de l'étape + temps.
            ui.horizontal(|ui| {
                if let Some(ic) = icon.clone() {
                    ui.add(egui::Image::new(ic).fit_to_exact_size(egui::vec2(18.0, 18.0)).corner_radius(4));
                }
                let label = if live.running && !live.label.is_empty() { live.label.clone() } else { "Monitoring".into() };
                ui.label(RichText::new(label).strong().color(text).size(12.0));
                if live.running && live.total > 0 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("{} / {}", fmt_time(live.elapsed), fmt_time(live.total))).color(muted).size(12.0));
                    });
                }
            });
            if live.running && live.total > 0 {
                let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 3.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 2, Color32::from_rgba_unmultiplied(255, 255, 255, 26));
                let f = (live.elapsed as f32 / live.total as f32).clamp(0.0, 1.0);
                let mut rr = r;
                rr.set_width(r.width() * f);
                ui.painter().rect_filled(rr, 2, Color32::from_rgb(0xe2, 0x34, 0x3e));
                ui.add_space(2.0);
            }
            // Températures.
            ui.columns(2, |c| {
                let cpu_sub = [s.mhz.map(|m| format!("{m:.0} MHz")), s.cpu_power.map(|w| format!("{w:.0} W"))].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                let gpu_sub = [s.gpu_hotspot.map(|h| format!("Hotspot {h:.0}°")), s.gpu_power.map(|w| format!("{w:.0} W"))].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                tile(&mut c[0], "CPU", s.cpu_temp, s.cpu_temp_approx, temp_color(s.cpu_temp, 80.0, 92.0), &cpu_sub);
                tile(&mut c[1], "GPU", s.gpu_temp, s.gpu_temp_approx, temp_color(s.gpu_temp, 80.0, 88.0), &gpu_sub);
            });
            // Charges.
            for (k, v) in [("CPU", s.cpu), ("GPU", s.gpu), ("RAM", Some(s.ram))] {
                ui.horizontal(|ui| {
                    ui.add_sized([30.0, 14.0], egui::Label::new(RichText::new(k).color(muted).size(12.0)));
                    let w = ui.available_width() - 44.0;
                    let (r, _) = ui.allocate_exact_size(egui::vec2(w.max(10.0), 4.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 2, Color32::from_rgba_unmultiplied(255, 255, 255, 20));
                    let mut rr = r;
                    rr.set_width(r.width() * (v.unwrap_or(0.0) as f32 / 100.0).clamp(0.0, 1.0));
                    ui.painter().rect_filled(rr, 2, red);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(v.map(|v| format!("{v:.0} %")).unwrap_or("—".into())).strong().color(text).size(12.0));
                    });
                });
            }
            // Indication sur l'origine des températures.
            let hint = if s.cpu_temp.is_none() && s.t > 0 {
                Some("Temp. CPU : pilote PawnIO ou droits administrateur requis.".to_string())
            } else if s.cpu_temp_approx || s.gpu_temp_approx {
                let parts: Vec<&str> = [
                    match s.cpu_temp_src.as_deref() {
                        Some("mb") => "CPU via carte mère",
                        Some("acpi") => "CPU via zone ACPI",
                        _ => "",
                    },
                    match s.gpu_temp_src.as_deref() {
                        Some("hotspot") => "GPU via point chaud",
                        Some("cpu") => "GPU intégré = temp. CPU",
                        _ => "",
                    },
                ]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect();
                Some(format!("~ estimé : {}", parts.join(" · ")))
            } else {
                None
            };
            if let Some(h) = hint {
                ui.label(RichText::new(h).color(Color32::from_rgb(0x8a, 0x8c, 0x93)).size(10.5));
            }
        });
        // Liseré rouge à gauche.
        let r = resp.response.rect;
        ui.painter().rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(0.0, 6.0), egui::vec2(3.0, r.height() - 12.0)), 2, red);
    });
}

fn tile(ui: &mut egui::Ui, k: &str, t: Option<f64>, approx: bool, color: Color32, sub: &str) {
    let muted = Color32::from_rgb(0x9a, 0x9c, 0xa3);
    egui::Frame::new().fill(Color32::from_rgba_unmultiplied(255, 255, 255, 13)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(k).color(muted).size(10.5).strong());
        let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::hover());
        let txt = t.map(|t| format!("{}{:.0}", if approx { "~" } else { "" }, t)).unwrap_or("—".into());
        let g = ui.painter().layout_no_wrap(txt, FontId::proportional(22.0), color);
        let w = g.size().x;
        ui.painter().galley(r.left_center() - egui::vec2(0.0, g.size().y / 2.0), g, color);
        if t.is_some() {
            ui.painter().text(r.left_center() + egui::vec2(w + 2.0, 2.0), Align2::LEFT_CENTER, "°C", FontId::proportional(12.0), muted);
        }
        ui.label(RichText::new(sub).color(muted).size(10.5));
    });
}
