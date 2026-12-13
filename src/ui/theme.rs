//! Couleurs RGA Informatique (rouge #d0202b) et palettes sombre / claire.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals};

pub const RED: Color32 = Color32::from_rgb(0xd0, 0x20, 0x2b);
pub const RED_2: Color32 = Color32::from_rgb(0xa3, 0x12, 0x1b);
pub const RED_HI: Color32 = Color32::from_rgb(0xff, 0x4a, 0x54);
pub const RED_GRAD_TOP: Color32 = Color32::from_rgb(0xe2, 0x34, 0x3e);
pub const OK: Color32 = Color32::from_rgb(0x30, 0xa4, 0x6c);
pub const WARN: Color32 = Color32::from_rgb(0xf5, 0xa5, 0x24);
pub const ERR: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);
pub const INFO: Color32 = Color32::from_rgb(0x3b, 0x9e, 0xff);

#[derive(Clone, Copy, Debug)]
pub struct Pal {
    pub light: bool,
    pub bg: Color32,
    pub bg2: Color32,
    pub surface: Color32,
    pub surface2: Color32,
    pub surface3: Color32,
    pub border: Color32,
    pub border2: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub red_soft: Color32,
    pub chart_grid: Color32,
}

pub const DARK: Pal = Pal {
    light: false,
    bg: Color32::from_rgb(0x0e, 0x0f, 0x11),
    bg2: Color32::from_rgb(0x12, 0x13, 0x16),
    surface: Color32::from_rgb(0x17, 0x18, 0x1b),
    surface2: Color32::from_rgb(0x1d, 0x1f, 0x23),
    surface3: Color32::from_rgb(0x25, 0x27, 0x2c),
    border: Color32::from_rgb(0x26, 0x28, 0x2d),
    border2: Color32::from_rgb(0x33, 0x36, 0x3d),
    text: Color32::from_rgb(0xec, 0xec, 0xee),
    muted: Color32::from_rgb(0x9a, 0x9c, 0xa3),
    faint: Color32::from_rgb(0x64, 0x66, 0x6d),
    red_soft: Color32::from_rgba_premultiplied(25, 4, 5, 31),
    chart_grid: Color32::from_rgba_premultiplied(13, 13, 13, 13),
};

pub const LIGHT: Pal = Pal {
    light: true,
    bg: Color32::from_rgb(0xf4, 0xf4, 0xf5),
    bg2: Color32::from_rgb(0xff, 0xff, 0xff),
    surface: Color32::from_rgb(0xff, 0xff, 0xff),
    surface2: Color32::from_rgb(0xf7, 0xf7, 0xf8),
    surface3: Color32::from_rgb(0xec, 0xec, 0xee),
    border: Color32::from_rgb(0xe4, 0xe4, 0xe7),
    border2: Color32::from_rgb(0xd4, 0xd4, 0xd8),
    text: Color32::from_rgb(0x18, 0x18, 0x1b),
    muted: Color32::from_rgb(0x5f, 0x60, 0x68),
    faint: Color32::from_rgb(0x9a, 0x9b, 0xa3),
    red_soft: Color32::from_rgba_premultiplied(16, 2, 3, 20),
    chart_grid: Color32::from_rgba_premultiplied(0, 0, 0, 15),
};

pub fn pal(light: bool) -> Pal {
    if light { LIGHT } else { DARK }
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0) as u8)
}

/// Couleur de fond légère d'un niveau (tags, badges).
pub fn soft(c: Color32) -> Color32 {
    alpha(c, 0.13)
}

/// Polices Windows (Segoe UI / Segoe UI Semibold / Bold / Cascadia Mono) si présentes.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = crate::util::env_path("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()).join("Fonts");
    let mut add = |name: &str, files: &[&str]| -> bool {
        for f in files {
            if let Ok(b) = std::fs::read(dir.join(f)) {
                fonts.font_data.insert(name.to_string(), std::sync::Arc::new(FontData::from_owned(b)));
                return true;
            }
        }
        false
    };
    let regular = add("segoe", &["segoeui.ttf"]);
    let semibold = add("segoe-sb", &["seguisb.ttf", "segoeuib.ttf"]);
    let bold = add("segoe-b", &["segoeuib.ttf"]);
    let mono = add("mono", &["CascadiaMono.ttf", "consola.ttf"]);
    let symbols = add("symbols", &["seguisym.ttf"]);
    if regular {
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "segoe".into());
    }
    if symbols {
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().push("symbols".into());
    }
    if mono {
        fonts.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "mono".into());
    }
    let fallback: Vec<String> = fonts.families[&FontFamily::Proportional].clone();
    let mut fam = |name: &str, first: Option<&str>| {
        let mut v: Vec<String> = first.map(|f| vec![f.to_string()]).unwrap_or_default();
        v.extend(fallback.iter().cloned());
        fonts.families.insert(FontFamily::Name(name.into()), v);
    };
    fam("semibold", if semibold { Some("segoe-sb") } else { None });
    fam("bold", if bold { Some("segoe-b") } else if semibold { Some("segoe-sb") } else { None });
    ctx.set_fonts(fonts);
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn apply(ctx: &egui::Context, light: bool) {
    let p = pal(light);
    let mut v = if light { Visuals::light() } else { Visuals::dark() };
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.extreme_bg_color = p.surface2;
    v.faint_bg_color = p.surface2;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = RED_HI;
    v.selection.bg_fill = alpha(RED, 0.35);
    v.selection.stroke = Stroke::new(1.0, p.text);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] {
        w.corner_radius = CornerRadius::same(8);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.inactive.bg_fill = p.surface2;
    v.widgets.inactive.weak_bg_fill = p.surface2;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.hovered.bg_fill = p.surface3;
    v.widgets.hovered.weak_bg_fill = p.surface3;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border2);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.active.bg_fill = p.surface3;
    v.widgets.active.weak_bg_fill = p.surface3;
    v.widgets.active.bg_stroke = Stroke::new(1.0, RED);
    v.widgets.active.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.open.bg_fill = p.surface3;
    v.widgets.open.weak_bg_fill = p.surface3;
    v.text_cursor.stroke = Stroke::new(2.0, RED);
    let theme = if light { egui::Theme::Light } else { egui::Theme::Dark };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.scroll.floating = true;
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(13.5));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.5));
        s.text_styles.insert(TextStyle::Heading, FontId::new(25.0, FontFamily::Name("bold".into())));
        s.interaction.tooltip_delay = 0.3;
    });
}

static LIGHT_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Palette du thème actif.
pub fn p() -> Pal {
    pal(LIGHT_MODE.load(std::sync::atomic::Ordering::Relaxed))
}

pub fn set_light(light: bool) {
    LIGHT_MODE.store(light, std::sync::atomic::Ordering::Relaxed);
}

/// Rouge des icônes : plus vif en thème sombre.
pub fn accent() -> Color32 {
    if p().light { RED } else { RED_HI }
}
