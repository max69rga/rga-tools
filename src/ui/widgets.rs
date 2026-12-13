//! Composants visuels (boutons, cartes, étiquettes, interrupteurs, graphiques…) dessinés
//! pour reproduire l'apparence de l'ancienne interface.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Image, Layout, Margin, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextureId, Ui, UiBuilder, Vec2, epaint,
    pos2, vec2,
};

use super::icon_paths;
use super::theme::{self, ERR, INFO, OK, RED, WARN, p};

// ───────────────────────── Icônes / images ─────────────────────────

static ICONS: LazyLock<Mutex<HashMap<String, &'static [u8]>>> = LazyLock::new(Default::default);

fn icon_bytes(name: &str, stroke_w: f32) -> &'static [u8] {
    let key = format!("{name}@{stroke_w}");
    let mut m = ICONS.lock().unwrap();
    if let Some(b) = m.get(&key) {
        return b;
    }
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="white" stroke-width="{stroke_w}" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
        icon_paths::path(name)
    );
    let b: &'static [u8] = Box::leak(svg.into_bytes().into_boxed_slice());
    m.insert(key, b);
    b
}

/// Icône SVG teintée.
pub fn icon(name: &str, size: f32, color: Color32) -> Image<'static> {
    icon_w(name, size, color, 1.8)
}

pub fn icon_w(name: &str, size: f32, color: Color32, stroke_w: f32) -> Image<'static> {
    Image::from_bytes(format!("bytes://ic/{name}-{stroke_w}.svg"), icon_bytes(name, stroke_w)).tint(color).fit_to_exact_size(vec2(size, size))
}

pub fn paint_icon(ui: &Ui, name: &str, center: Pos2, size: f32, color: Color32) {
    icon(name, size, color).paint_at(ui, Rect::from_center_size(center, vec2(size, size)));
}

pub const ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
pub const LOGO_PNG: &[u8] = include_bytes!("../../assets/logo-rga.png");
pub const LOGO_WHITE_PNG: &[u8] = include_bytes!("../../assets/logo-rga-white.png");

pub fn img(uri: &'static str, bytes: &'static [u8]) -> Image<'static> {
    Image::from_bytes(uri, bytes)
}

// ───────────────────────── Dégradé rouge ─────────────────────────

static GRAD: OnceLock<egui::TextureHandle> = OnceLock::new();

/// Texture 2×2 lissée : dégradé diagonal #e2343e → #a3121b (comme le CSS d'origine).
pub fn init_gradient(ctx: &egui::Context) {
    GRAD.get_or_init(|| {
        let (a, b) = (theme::RED_GRAD_TOP, theme::RED_2);
        let mid = a.lerp_to_gamma(b, 0.5);
        let img = egui::ColorImage::new([2, 2], vec![a, mid, mid, b]);
        ctx.load_texture("rga-grad", img, egui::TextureOptions::LINEAR)
    });
}

pub fn grad_id() -> Option<TextureId> {
    grad_tex()
}

fn grad_tex() -> Option<TextureId> {
    GRAD.get().map(|t| t.id())
}

pub fn grad_rect(ui: &Ui, rect: Rect, radius: impl Into<CornerRadius>, tint: Color32) {
    let r = radius.into();
    match grad_tex() {
        Some(t) => {
            let shape = epaint::RectShape::filled(rect, r, tint).with_texture(t, Rect::from_min_max(pos2(0.25, 0.25), pos2(0.75, 0.75)));
            ui.painter().add(shape);
        }
        None => {
            ui.painter().rect_filled(rect, r, RED);
        }
    }
}

// ───────────────────────── Boutons ─────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Ghost,
    Danger,
    /// Bouton blanc sur fond rouge (bandeau d'accueil).
    White,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Sm,
    Md,
    Lg,
}

pub fn button(ui: &mut Ui, kind: Kind, size: Size, icon_name: Option<&str>, text: &str) -> Response {
    let pal = p();
    let (h, pad, fs, isz) = match size {
        Size::Sm => (30.0, 12.0, 12.5, 15.0),
        Size::Md => (36.0, 16.0, 13.5, 17.0),
        Size::Lg => (44.0, 22.0, 14.5, 18.0),
    };
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::semibold(fs), Color32::PLACEHOLDER);
    let iw = if icon_name.is_some() { isz + if text.is_empty() { 0.0 } else { 8.0 } } else { 0.0 };
    let w = pad * 2.0 + galley.size().x + iw;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let enabled = ui.is_enabled();
    if ui.is_rect_visible(rect) {
        let hov = resp.hovered() && enabled;
        let down = resp.is_pointer_button_down_on() && enabled;
        let rect = if down { rect.translate(vec2(0.0, 1.0)) } else { rect };
        let fg = match kind {
            Kind::Primary => Color32::WHITE,
            Kind::Ghost => pal.text,
            Kind::Danger => ERR,
            Kind::White => theme::RED_2,
        };
        match kind {
            Kind::Primary => {
                if enabled {
                    ui.painter().add(epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: theme::alpha(RED, if pal.light { 0.35 } else { 0.5 }) }.as_shape(rect.shrink2(vec2(6.0, 6.0)), 8));
                }
                grad_rect(ui, rect, 8, if hov { Color32::from_gray(255) } else { Color32::from_gray(232) });
                if hov {
                    ui.painter().rect_filled(rect, 8, Color32::from_white_alpha(18));
                }
            }
            Kind::Ghost => {
                ui.painter().rect(rect, 8, if hov { pal.surface3 } else { pal.surface2 }, Stroke::new(1.0, if hov { pal.border2 } else { pal.border }), StrokeKind::Inside);
            }
            Kind::Danger => {
                ui.painter().rect(rect, 8, theme::alpha(ERR, if hov { 0.18 } else { 0.10 }), Stroke::new(1.0, theme::alpha(ERR, 0.3)), StrokeKind::Inside);
            }
            Kind::White => {
                ui.painter().rect_filled(rect, 8, if hov { Color32::from_gray(245) } else { Color32::WHITE });
            }
        }
        let mut x = rect.left() + pad;
        if let Some(n) = icon_name {
            paint_icon(ui, n, pos2(x + isz / 2.0, rect.center().y), isz, fg);
            x += iw;
        }
        let gpos = pos2(x, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(gpos, galley, fg);
        if !enabled {
            ui.painter().rect_filled(rect, 8, theme::alpha(pal.bg, 0.55));
        }
    }
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

pub fn primary(ui: &mut Ui, icon_name: &str, text: &str) -> Response {
    button(ui, Kind::Primary, Size::Md, Some(icon_name), text)
}

pub fn ghost(ui: &mut Ui, icon_name: &str, text: &str) -> Response {
    button(ui, Kind::Ghost, Size::Md, if icon_name.is_empty() { None } else { Some(icon_name) }, text)
}

pub fn icon_button(ui: &mut Ui, icon_name: &str, tip: &str) -> Response {
    let pal = p();
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let hov = resp.hovered();
    ui.painter().rect(rect, 7, pal.surface2, Stroke::new(1.0, if hov { pal.border2 } else { pal.border }), StrokeKind::Inside);
    paint_icon(ui, icon_name, rect.center(), 15.0, if hov { pal.text } else { pal.muted });
    resp.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand)
}

/// Bouton plat (barre de titre, console).
pub fn flat_button(ui: &mut Ui, icon_name: Option<&str>, text: &str, size: Vec2, color: Color32, hover_bg: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hov = resp.hovered();
    if hov {
        ui.painter().rect_filled(rect, 6, hover_bg);
    }
    let col = if hov { p().text } else { color };
    let mut x = rect.left() + if text.is_empty() { rect.width() / 2.0 } else { 9.0 };
    if let Some(n) = icon_name {
        if text.is_empty() {
            paint_icon(ui, n, rect.center(), 16.0, col);
        } else {
            paint_icon(ui, n, pos2(x + 8.0, rect.center().y), 16.0, col);
            x += 24.0;
        }
    }
    if !text.is_empty() {
        ui.painter().text(pos2(x, rect.center().y), Align2::LEFT_CENTER, text, theme::semibold(13.0), col);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

// ───────────────────────── Cartes ─────────────────────────

pub fn card_frame() -> Frame {
    let pal = p();
    Frame::new().fill(pal.surface).stroke(Stroke::new(1.0, pal.border)).corner_radius(12).inner_margin(16)
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    })
    .inner
}

/// Carte cliquable / sélectionnable. `min_h` : hauteur minimale du contenu (cartes alignées en grille).
/// Renvoie (réponse du clic, hauteur naturelle du contenu).
pub fn card_click(ui: &mut Ui, selected: bool, hover_bg: bool, min_h: f32, margin: i8, add: impl FnOnce(&mut Ui)) -> (Response, f32) {
    let pal = p();
    let r = ui.scope_builder(UiBuilder::new().sense(Sense::click()), |ui| {
        let hov = ui.response().hovered();
        let fill = if selected {
            pal.surface
        } else if hov && hover_bg {
            pal.surface2
        } else {
            pal.surface
        };
        let stroke = if selected { theme::alpha(RED, 0.45) } else if hov { pal.border2 } else { pal.border };
        let mut nat = 0.0;
        let fr = Frame::new().fill(fill).stroke(Stroke::new(1.0, stroke)).corner_radius(12).inner_margin(margin).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let top = ui.min_rect().top();
            add(ui);
            nat = ui.min_rect().bottom() - top;
            ui.expand_to_include_y(top + min_h);
        });
        if selected {
            // Reflet rouge en haut de la carte sélectionnée.
            let r = fr.response.rect.shrink(1.0);
            let h = (r.height() * 0.7).max(1.0);
            let mut mesh = epaint::Mesh::default();
            let top = theme::alpha(RED, if pal.light { 0.07 } else { 0.11 });
            let rr = Rect::from_min_size(r.min + vec2(0.0, 6.0), vec2(r.width(), h - 6.0));
            mesh.colored_vertex(rr.left_top(), top);
            mesh.colored_vertex(rr.right_top(), top);
            mesh.colored_vertex(rr.right_bottom(), Color32::TRANSPARENT);
            mesh.colored_vertex(rr.left_bottom(), Color32::TRANSPARENT);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width(), 6.0)), CornerRadius { nw: 11, ne: 11, sw: 0, se: 0 }, top);
            ui.painter().add(Shape::mesh(mesh));
        }
        nat
    });
    (r.response.on_hover_cursor(CursorIcon::PointingHand), r.inner)
}

/// Grille responsive de cartes à hauteur égale par rangée.
pub fn grid(ui: &mut Ui, id: &str, min_w: f32, gap: f32, n: usize, mut f: impl FnMut(&mut Ui, usize, f32) -> f32) {
    if n == 0 {
        return;
    }
    let avail = ui.available_width();
    let cols = (((avail + gap) / (min_w + gap)).floor() as usize).clamp(1, n.max(1));
    let col_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let gid = ui.scope_id().with(id).with(cols);
    let mut heights: Vec<f32> = ui.data(|d| d.get_temp(gid)).unwrap_or_default();
    heights.resize(n.div_ceil(cols), 0.0);
    let mut new_h = vec![0.0f32; heights.len()];
    for (row, chunk) in (0..n).collect::<Vec<_>>().chunks(cols).enumerate() {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &i in chunk {
                ui.allocate_ui_with_layout(vec2(col_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(col_w);
                    let nat = f(ui, i, heights[row]);
                    new_h[row] = new_h[row].max(nat);
                });
            }
        });
        ui.add_space(gap - ui.spacing().item_spacing.y);
    }
    if new_h != heights {
        if std::env::var("RGA_DEBUG_GRID").is_ok() {
            eprintln!("grid {id}: {heights:?} -> {new_h:?}");
        }
        ui.data_mut(|d| d.insert_temp(gid, new_h));
        ui.ctx().request_repaint();
    }
}

// ───────────────────────── Textes / étiquettes ─────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Ok,
    Warn,
    Err,
    Info,
}

pub fn tone_color(t: Tone) -> Color32 {
    match t {
        Tone::Ok => OK,
        Tone::Warn => WARN,
        Tone::Err => ERR,
        Tone::Info => INFO,
        Tone::Neutral => p().muted,
    }
}

pub fn tag(ui: &mut Ui, text: &str, t: Tone) -> Response {
    let pal = p();
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::semibold(11.0), Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 16.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let (bg, fg) = match t {
        Tone::Neutral => (pal.surface3, pal.muted),
        _ => (theme::alpha(tone_color(t), 0.14), tone_color(t)),
    };
    ui.painter().rect_filled(rect, 99, bg);
    ui.painter().galley(pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0), galley, fg);
    resp
}

pub fn tool_ic(ui: &mut Ui, name: &str, size: f32) -> Response {
    let pal = p();
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    ui.painter().rect_filled(rect, (size / 4.0) as u8, pal.red_soft);
    paint_icon(ui, name, rect.center(), size / 2.0, theme::accent());
    resp
}

/// Pastille de niveau (erreur / attention / info / ok).
pub fn level_badge(ui: &mut Ui, level: &str) {
    let (c, n) = match level {
        "error" => (ERR, "x"),
        "warn" => (WARN, "alert"),
        "ok" => (OK, "check"),
        _ => (INFO, "info"),
    };
    let (rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
    ui.painter().rect_filled(rect, 8, theme::alpha(c, 0.14));
    icon_w(n, 15.0, c, 2.2).paint_at(ui, Rect::from_center_size(rect.center(), vec2(15.0, 15.0)));
}

pub fn section(ui: &mut Ui, title: &str, count: Option<String>) {
    let pal = p();
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title.to_uppercase()).font(theme::bold(12.0)).color(pal.muted).extra_letter_spacing(0.9));
        if let Some(c) = count {
            ui.label(RichText::new(c).size(12.0).color(pal.faint));
        }
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
        ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, pal.border));
    });
    ui.add_space(4.0);
}

/// En-tête de page : titre + sous-titre à gauche, actions à droite (ajoutées de droite à gauche).
/// Infobulle des boutons désactivés pendant une action.
pub const BUSY_TIP: &str = "Une action est en cours : patientez ou suivez-la dans le journal, en bas de la fenêtre.";

pub fn page_head(ui: &mut Ui, title: &str, sub: &str, actions: impl FnOnce(&mut Ui)) {
    let pal = p();
    let w = ui.available_width();
    // Largeur des boutons mesurée à l'image précédente : le texte ne passe jamais dessous.
    let aid = ui.scope_id().with(("page-head-actions", title));
    let act_w: f32 = ui.data(|d| d.get_temp(aid)).unwrap_or(0.0);
    let gap = if act_w > 0.0 { 24.0 } else { 0.0 };
    let left_w = (w - act_w - gap).clamp(240.0_f32.min(w), w);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(left_w);
            ui.label(RichText::new(title).font(theme::bold(25.0)).color(pal.text));
            if !sub.is_empty() {
                ui.add_space(-2.0);
                ui.add(egui::Label::new(RichText::new(sub).color(pal.muted).size(14.0)).wrap());
            }
        });
        let r = ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            ui.add_space(0.0);
            ui.spacing_mut().item_spacing.x = 8.0;
            let x0 = ui.cursor().right();
            actions(ui);
            x0 - ui.min_rect().left()
        });
        let used = r.inner.max(0.0);
        if (used - act_w).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(aid, used));
            ui.ctx().request_repaint();
        }
    });
    ui.add_space(14.0);
}

pub fn note(ui: &mut Ui, warn: bool, add: impl FnOnce(&mut Ui)) {
    let pal = p();
    let c = if warn { WARN } else { INFO };
    ui.add_space(6.0);
    Frame::new()
        .fill(theme::alpha(c, 0.07))
        .stroke(Stroke::new(1.0, theme::alpha(c, if warn { 0.25 } else { 0.2 })))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.add(icon(if warn { "alert" } else { "info" }, 18.0, c));
                ui.vertical(|ui| {
                    ui.style_mut().override_text_style = Some(egui::TextStyle::Body);
                    ui.visuals_mut().override_text_color = Some(pal.text);
                    add(ui);
                });
            });
        });
    ui.add_space(6.0);
}

pub fn note_text(ui: &mut Ui, warn: bool, text: &str) {
    note(ui, warn, |ui| {
        ui.add(egui::Label::new(RichText::new(text).size(13.0)).wrap());
    });
}

pub fn empty(ui: &mut Ui, text: &str) {
    ui.add_space(14.0);
    ui.vertical_centered(|ui| {
        ui.add(egui::Label::new(RichText::new(text).color(p().faint)).wrap());
    });
    ui.add_space(14.0);
}

pub fn empty_card(ui: &mut Ui, text: &str) {
    card(ui, |ui| empty(ui, text));
}

/// Comme `status_text`, avec une couleur pour le texte par défaut. Renvoie la réponse du libellé.
pub fn status_text_c(ui: &mut Ui, scope: &str, default: &str, default_color: Color32) -> Response {
    let st = crate::util::BUS.lock().unwrap().status.get(scope).cloned();
    let (text, col) = match st {
        Some(s) => (
            s.text,
            match s.level {
                crate::util::Level::Success => OK,
                crate::util::Level::Warn => WARN,
                crate::util::Level::Error => ERR,
                _ => p().muted,
            },
        ),
        None => (default.to_string(), default_color),
    };
    ui.label(RichText::new(text).size(12.0).color(col))
}

pub fn status_text(ui: &mut Ui, scope: &str, default: &str) {
    let st = crate::util::BUS.lock().unwrap().status.get(scope).cloned();
    let (text, col) = match st {
        Some(s) => (
            s.text,
            match s.level {
                crate::util::Level::Success => OK,
                crate::util::Level::Warn => WARN,
                crate::util::Level::Error => ERR,
                _ => p().muted,
            },
        ),
        None => (default.to_string(), p().muted),
    };
    ui.label(RichText::new(text).size(12.0).color(col));
}

// ───────────────────────── Contrôles ─────────────────────────

/// Contrôle segmenté. Renvoie true si la valeur a changé.
pub fn seg<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, opts: &[(T, &str)], big: bool) -> bool {
    let pal = p();
    let font = theme::semibold(if big { 13.0 } else { 11.5 });
    let pad = if big { 14.0 } else { 9.0 };
    let h = if big { 30.0 } else { 22.0 };
    let galleys: Vec<_> = opts.iter().map(|(_, l)| ui.painter().layout_no_wrap(l.to_string(), font.clone(), Color32::PLACEHOLDER)).collect();
    let w: f32 = galleys.iter().map(|g| g.size().x + pad * 2.0).sum::<f32>() + 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h + 4.0), Sense::hover());
    ui.painter().rect(rect, 7, pal.bg, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    let mut x = rect.left() + 2.0;
    let mut changed = false;
    for ((v, _), g) in opts.iter().zip(galleys) {
        let bw = g.size().x + pad * 2.0;
        let r = Rect::from_min_size(pos2(x, rect.top() + 2.0), vec2(bw, h));
        let id = ui.scope_id().with(("seg", x as i32, rect.top() as i32));
        let resp = ui.interact(r, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let on = *value == *v;
        if on {
            ui.painter().rect_filled(r, 5, pal.surface3);
        }
        let col = if on || resp.hovered() { pal.text } else { pal.muted };
        ui.painter().galley(pos2(r.left() + pad, r.center().y - g.size().y / 2.0), g, col);
        if resp.clicked() && !on {
            *value = *v;
            changed = true;
        }
        x += bw;
    }
    changed
}

pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let pal = p();
    let (rect, mut resp) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let bg = if *on { RED } else { pal.surface3 };
    ui.painter().rect(rect, 99, bg, Stroke::new(1.0, if *on { Color32::TRANSPARENT } else { pal.border2 }), StrokeKind::Inside);
    let cx = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    ui.painter().circle_filled(pos2(cx, rect.center().y + 1.0), 8.0, Color32::from_black_alpha(50));
    ui.painter().circle_filled(pos2(cx, rect.center().y), 8.0, Color32::WHITE);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Case à cocher ronde-carrée de l'ancienne interface.
pub fn check_mark(ui: &mut Ui, on: bool) {
    check_mark_h(ui, on, 20.0);
}

/// Case à cocher centrée verticalement dans une zone de hauteur `h` (lignes de liste sur deux niveaux).
pub fn check_mark_h(ui: &mut Ui, on: bool, h: f32) {
    let pal = p();
    let (zone, _) = ui.allocate_exact_size(vec2(20.0, h.max(20.0)), Sense::hover());
    let rect = Rect::from_center_size(zone.center(), vec2(20.0, 20.0));
    if on {
        ui.painter().rect_filled(rect, 6, RED);
        icon_w("check", 12.0, Color32::WHITE, 3.0).paint_at(ui, Rect::from_center_size(rect.center(), vec2(12.0, 12.0)));
    } else {
        ui.painter().rect_stroke(rect, 6, Stroke::new(1.5, pal.border2), StrokeKind::Inside);
    }
}

pub fn input(ui: &mut Ui, text: &mut String, hint: &str, mono: bool, width: f32) -> Response {
    let pal = p();
    let id = ui.scope_id().with(("input", hint));
    let focused = ui.memory(|m| m.has_focus(id));
    let fr = Frame::new()
        .fill(pal.bg)
        .stroke(Stroke::new(1.0, if focused { theme::alpha(RED, 0.45) } else { pal.border }))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            let font = if mono { FontId::monospace(13.5) } else { FontId::proportional(14.0) };
            ui.add(
                egui::TextEdit::singleline(text)
                    .id(id)
                    .frame(Frame::NONE)
                    .hint_text(RichText::new(hint).color(pal.faint))
                    .font(font)
                    .text_color(pal.text)
                    .desired_width(width - 26.0)
                    .margin(Margin::ZERO),
            )
        });
    fr.inner
}

pub fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::semibold(12.0)).color(p().muted));
}

/// Barre de progression. `pct` None = indéterminée (animée).
pub fn bar(ui: &mut Ui, pct: Option<f32>, h: f32, width: f32) {
    let pal = p();
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    paint_bar(ui, rect, pct, pal.surface3);
}

pub fn paint_bar(ui: &Ui, rect: Rect, pct: Option<f32>, bg: Color32) {
    let r = (rect.height() / 2.0) as u8;
    ui.painter().rect_filled(rect, r, bg);
    match pct {
        Some(p) => {
            let p = p.clamp(0.0, 100.0);
            if p > 0.0 {
                let fill = Rect::from_min_size(rect.min, vec2((rect.width() * p / 100.0).max(rect.height()), rect.height()));
                grad_rect(ui, fill, r, Color32::WHITE);
            }
        }
        None => {
            let t = ui.input(|i| i.time) as f32;
            let w = rect.width() * 0.35;
            let x = rect.left() - w + ((t / 1.2).fract()) * (rect.width() + w);
            let fill = Rect::from_min_max(pos2(x.max(rect.left()), rect.top()), pos2((x + w).min(rect.right()), rect.bottom()));
            if fill.width() > 0.0 {
                grad_rect(ui, fill, r, Color32::WHITE);
            }
            ui.ctx().request_repaint();
        }
    }
}

/// Mini barre de progression liée à un « scope » du journal (téléchargements…).
pub fn mini_bar(ui: &mut Ui, scope: &str) {
    let pr = crate::util::BUS.lock().unwrap().progress.get(scope).cloned();
    let pal = p();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
    if let Some(pr) = pr {
        let age = pr.at.elapsed().as_secs_f32();
        if pr.pct < 100 || age < 1.2 {
            paint_bar(ui, rect, if pr.pct < 0 { None } else { Some(pr.pct as f32) }, pal.surface3);
            if pr.pct >= 100 {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(1300));
            }
        }
    }
}

// ───────────────────────── Listes ─────────────────────────

pub fn list<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = p();
    Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui)
        })
        .inner
}

/// Ligne d'une liste. `first` : pas de séparateur au-dessus.
pub fn row(ui: &mut Ui, first: bool, clickable: bool, add: impl FnOnce(&mut Ui)) -> Response {
    let pal = p();
    if !first {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(r, 0, pal.border);
    }
    let sense = if clickable { Sense::click() } else { Sense::hover() };
    let r = ui.scope_builder(UiBuilder::new().sense(sense), |ui| {
        let hov = clickable && ui.response().hovered();
        Frame::new().fill(if hov { pal.surface2 } else { Color32::TRANSPARENT }).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(14.0, 4.0);
            ui.horizontal(|ui| add(ui));
        });
    });
    if clickable { r.response.on_hover_cursor(CursorIcon::PointingHand) } else { r.response }
}

/// Titre + sous-titre dans une ligne (prend la place restante moins `right` pixels).
pub fn row_text(ui: &mut Ui, right: f32, title: RichText, sub: Option<RichText>) {
    // `right` = largeur des éléments placés après le texte (l'espacement est ajouté ici).
    let gap = if right > 0.0 { ui.spacing().item_spacing.x } else { 0.0 };
    let w = (ui.available_width() - right - gap).max(80.0);
    // Mesure préalable : le bloc est centré verticalement avec l'icône, ou aligné en haut s'il est plus grand.
    let lay = |ui: &Ui, t: RichText| egui::WidgetText::from(t).into_galley(ui, Some(egui::TextWrapMode::Wrap), w, egui::FontSelection::Default);
    let g1 = lay(ui, title);
    let g2 = sub.map(|s| lay(ui, s));
    let h = g1.size().y + g2.as_ref().map_or(0.0, |g| 2.0 + g.size().y);
    ui.allocate_ui_with_layout(vec2(w, h), Layout::top_down(Align::Min), |ui| {
        ui.set_width(w);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add(egui::Label::new(g1));
        if let Some(g) = g2 {
            ui.add(egui::Label::new(g));
        }
    });
}

/// Texte sur trois niveaux : catégorie (petites capitales), titre, explication.
pub fn row_text_area(ui: &mut Ui, right: f32, area: &str, title: &str, sub: &str) {
    let pal = p();
    let gap = if right > 0.0 { ui.spacing().item_spacing.x } else { 0.0 };
    let w = (ui.available_width() - right - gap).max(80.0);
    let lay = |ui: &Ui, t: RichText| egui::WidgetText::from(t).into_galley(ui, Some(egui::TextWrapMode::Wrap), w, egui::FontSelection::Default);
    let mut gs = vec![lay(ui, RichText::new(area.to_uppercase()).font(theme::semibold(11.5)).color(pal.faint)), lay(ui, RichText::new(title).font(theme::semibold(14.0)))];
    if !sub.is_empty() {
        gs.push(lay(ui, RichText::new(sub).size(12.5).color(pal.muted)));
    }
    let h = gs.iter().map(|g| g.size().y).sum::<f32>() + 2.0 * (gs.len() as f32 - 1.0);
    ui.allocate_ui_with_layout(vec2(w, h), Layout::top_down(Align::Min), |ui| {
        ui.set_width(w);
        ui.spacing_mut().item_spacing.y = 2.0;
        for g in gs {
            ui.add(egui::Label::new(g));
        }
    });
}

pub fn stat(ui: &mut Ui, k: &str, v: &str, s: Option<&str>, color: Option<Color32>, min_h: f32) -> f32 {
    let pal = p();
    let mut nat = 0.0;
    Frame::new().fill(pal.surface).stroke(Stroke::new(1.0, pal.border)).corner_radius(12).inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let top = ui.min_rect().top();
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(k.to_uppercase()).font(theme::bold(11.0)).color(pal.faint).extra_letter_spacing(0.8));
        ui.add(egui::Label::new(RichText::new(v).font(theme::semibold(15.0)).color(color.unwrap_or(pal.text))).truncate());
        if let Some(s) = s {
            ui.add(egui::Label::new(RichText::new(s).size(12.0).color(pal.muted)).truncate());
        }
        nat = ui.min_rect().bottom() - top;
        ui.expand_to_include_y(top + min_h);
    });
    nat
}

/// Tableau clé / valeur (cartes de configuration).
pub fn kv(ui: &mut Ui, id: &str, rows: &[(String, Vec<(String, Color32)>)]) {
    let pal = p();
    let w = ui.available_width();
    egui::Grid::new(ui.scope_id().with(id)).num_columns(2).spacing(vec2(10.0, 6.0)).min_col_width(w * 0.42 - 10.0).max_col_width(w * 0.58).show(ui, |ui| {
        for (k, parts) in rows {
            if parts.is_empty() || parts.iter().all(|p| p.0.trim().is_empty()) {
                continue;
            }
            ui.add(egui::Label::new(RichText::new(k).size(13.0).color(pal.muted)).wrap());
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let mut job = egui::text::LayoutJob::default();
                for (i, (t, c)) in parts.iter().enumerate() {
                    if t.is_empty() {
                        continue;
                    }
                    let font = if *c == pal.faint { FontId::proportional(13.0) } else { theme::semibold(13.0) };
                    let t = if i > 0 && !t.starts_with('\n') { format!(" {t}") } else { t.clone() };
                    job.append(&t, 0.0, egui::TextFormat { font_id: font, color: *c, ..Default::default() });
                }
                job.wrap.max_width = w * 0.58;
                ui.add(egui::Label::new(job).wrap());
            });
            ui.end_row();
        }
    });
}

/// Texte multi-lignes à fond sombre (sorties de commandes).
pub fn pre(ui: &mut Ui, text: &str) {
    let pal = p();
    ui.add_space(8.0);
    Frame::new().fill(pal.bg).stroke(Stroke::new(1.0, pal.border)).corner_radius(8).inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical().max_height(320.0).id_salt(text.len()).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).font(FontId::monospace(12.5)).color(pal.muted)).wrap().selectable(true));
        });
    });
}

// ───────────────────────── Graphiques ─────────────────────────

/// Courbe temps réel façon moniteur (dégradé rouge sous la courbe). `max` None = auto.
pub fn line_chart(ui: &mut Ui, vals: &[f64], max: Option<f64>, height: f32, capacity: usize) {
    let pal = p();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    for i in 1..4 {
        let y = (rect.top() + rect.height() / 4.0 * i as f32).round() + 0.5;
        painter.hline(rect.x_range(), y, Stroke::new(1.0, pal.chart_grid));
    }
    if vals.len() < 2 {
        return;
    }
    let mx = max.unwrap_or_else(|| vals.iter().cloned().fold(1.0, f64::max) * 1.15) as f32;
    let step = rect.width() / (capacity.max(2) - 1) as f32;
    let off = rect.right() - (vals.len() - 1) as f32 * step;
    let pts: Vec<Pos2> = vals.iter().enumerate().map(|(i, v)| pos2(off + i as f32 * step, rect.bottom() - ((*v as f32).min(mx) / mx) * (rect.height() - 6.0) - 3.0)).collect();
    let mut mesh = epaint::Mesh::default();
    let col = |y: f32| {
        let a = 0.35 * (1.0 - ((y - rect.top()) / rect.height()).clamp(0.0, 1.0));
        theme::alpha(RED, a)
    };
    for w in pts.windows(2) {
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(w[0], col(w[0].y));
        mesh.colored_vertex(w[1], col(w[1].y));
        mesh.colored_vertex(pos2(w[1].x, rect.bottom()), Color32::TRANSPARENT);
        mesh.colored_vertex(pos2(w[0].x, rect.bottom()), Color32::TRANSPARENT);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(pts, Stroke::new(1.8, RED)));
}

/// Anneau de score (dégradé conique de l'ancienne interface).
pub fn score_ring(ui: &mut Ui, score: i64, diameter: f32) {
    let pal = p();
    let col = score_color(score);
    let (rect, _) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::hover());
    let c = rect.center();
    let w = diameter * 0.093;
    let r = diameter / 2.0 - w / 2.0;
    ui.painter().circle_stroke(c, r, Stroke::new(w, pal.surface3));
    let frac = (score as f32 / 100.0).clamp(0.0, 1.0);
    if frac > 0.0 {
        let n = (120.0 * frac).ceil() as usize + 1;
        let pts: Vec<Pos2> = (0..n)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * i as f32 / (n - 1) as f32;
                c + vec2(a.cos(), a.sin()) * r
            })
            .collect();
        ui.painter().add(Shape::line(pts, Stroke::new(w, col)));
    }
    ui.painter().text(c, Align2::CENTER_CENTER, score.to_string(), theme::bold(diameter * 0.27), col);
}

pub fn score_color(s: i64) -> Color32 {
    if s >= 85 {
        OK
    } else if s >= 60 {
        WARN
    } else {
        ERR
    }
}

pub fn fmt_bytes(b: f64) -> String {
    if b >= 1_048_576.0 {
        format!("{:.1} Mo/s", b / 1_048_576.0).replace('.', ",")
    } else if b >= 1024.0 {
        format!("{} Ko/s", (b / 1024.0).round())
    } else {
        format!("{} o/s", b.round())
    }
}

pub fn fmt_dur(s: u64) -> String {
    if s >= 60 { format!("~{} min", (s as f64 / 60.0).round()) } else { format!("~{s} s") }
}
