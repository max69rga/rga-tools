//! Pages : accueil, diagnostic, monitoring, configuration, journaux Windows.

use eframe::egui::{self, Align, Color32, Layout, Margin, RichText, Sense, Stroke, Ui, pos2, vec2};
use serde_json::Value;

use super::theme::{self, ERR, OK, WARN, p};
use super::widgets::{self as w, Kind, Size, Tone};
use super::{App, Msg, Page};
use crate::diag::{self, Finding};
use crate::monitor::Sample;
use crate::util::{self, Level, ja, jb, jf, jp, js};

fn fmt_local(ms: std::time::SystemTime) -> String {
    let d: chrono::DateTime<chrono::Local> = ms.into();
    d.format("%d/%m/%Y %H:%M:%S").to_string()
}

fn fmt_short(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso).map(|d| d.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_else(|_| iso.to_string())
}

struct ProfileUi {
    icon: &'static str,
    desc: &'static str,
    tip: &'static str,
    rec: Option<&'static str>,
    adv: bool,
}

fn profile_ui(id: &str) -> ProfileUi {
    match id {
        "config" => ProfileUi { icon: "file", desc: "Export complet de la configuration matérielle et logicielle, sans test de charge.", tip: "Pour partager rapidement les caractéristiques du PC.", rec: None, adv: false },
        "quick" => ProfileUi { icon: "stetho", desc: "Vérifie rapidement la santé et les performances : CPU, GPU, disques, journaux.", tip: "En cas de doute, lancez celui-ci.", rec: Some("Recommandé"), adv: false },
        "long" => ProfileUi { icon: "clock", desc: "Comme le rapide, avec un test combiné CPU + GPU prolongé.", tip: "Révèle les problèmes qui apparaissent sur la durée (chauffe, instabilité).", rec: None, adv: false },
        _ => ProfileUi { icon: "flame", desc: "Charge maximale CPU + GPU + RAM simultanée, vérification de la mémoire.", tip: "Non représentatif d'un usage réel : stabilité et alimentation uniquement.", rec: Some("Avancé"), adv: true },
    }
}

fn step_name(k: &str) -> &'static str {
    match k {
        "inventory" => "Configuration",
        "health" => "Santé du système",
        "idle" => "Repos",
        "cpu1" => "CPU 1 cœur",
        "cpuN" => "CPU multi-cœurs",
        "gpu" => "GPU 3D",
        "mix" => "CPU + GPU",
        "power" => "CPU + GPU + RAM",
        "disk" => "Stockages",
        _ => "",
    }
}

fn r0(v: Option<f64>) -> String {
    v.map(|x| format!("{}", x.round() as i64)).unwrap_or_else(|| "—".into())
}

impl App {
    // ════════════════════ ACCUEIL ════════════════════
    pub(super) fn page_home(&mut self, ui: &mut Ui) {
        let pal = p();
        // Bandeau (fond peint après mesure du contenu, sous celui-ci).
        let shadow_idx = ui.painter().add(egui::Shape::Noop);
        let bg_idx = ui.painter().add(egui::Shape::Noop);
        let fr = egui::Frame::new().inner_margin(Margin::symmetric(30, 26)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 28.0;
                ui.add(w::img("bytes://logo-rga-white.png", w::LOGO_WHITE_PNG).fit_to_exact_size(vec2(200.0, 74.0)).maintain_aspect_ratio(true));
                let bw = 230.0;
                let tw = (ui.available_width() - bw - 28.0).max(200.0);
                ui.allocate_ui_with_layout(vec2(tw, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(RichText::new("Boîte à outils technicien").font(theme::bold(24.0)).color(Color32::WHITE));
                    ui.add(egui::Label::new(RichText::new("Diagnostic, installation, nettoyage et réparation d'un PC Windows, depuis une seule application.").color(Color32::from_white_alpha(217))).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if w::button(ui, Kind::White, Size::Lg, Some("stetho"), "Lancer un diagnostic").clicked() {
                        self.go(Page::Diag);
                    }
                });
            });
        });
        let r = fr.response.rect;
        ui.painter().set(
            shadow_idx,
            egui::epaint::Shadow { offset: [0, 20], blur: 40, spread: 0, color: Color32::from_black_alpha(if pal.light { 60 } else { 200 }) }.as_shape(r, 16),
        );
        let mut bg: Vec<egui::Shape> = vec![];
        match w::grad_id() {
            Some(t) => bg.push(egui::epaint::RectShape::filled(r, 16, Color32::WHITE).with_texture(t, egui::Rect::from_min_max(pos2(0.25, 0.25), pos2(0.75, 0.75))).into()),
            None => bg.push(egui::epaint::RectShape::filled(r, 16, theme::RED).into()),
        }
        let c = pos2(r.right() + 80.0 - 210.0, r.top() - 120.0 + 210.0);
        for i in 0..14 {
            let f = i as f32 / 14.0;
            bg.push(egui::Shape::circle_filled(c, 210.0 * 0.65 * (1.0 - f), Color32::from_white_alpha(3)));
        }
        ui.painter().with_clip_rect(r).set(bg_idx, egui::Shape::Vec(bg));
        ui.add_space(20.0);

        let last = self.reports.first().cloned();
        let s = &self.sys;
        let cpu = regex::Regex::new(r"(?i)\s+\d+-Core Processor|\(R\)|\(TM\)|CPU").unwrap().replace_all(&s.cpu, "").trim().to_string();
        let stats: Vec<(&str, String, String)> = vec![
            ("Poste", s.host.clone(), if s.is64 { "Windows 64 bits".into() } else { "Windows 32 bits".into() }),
            ("Processeur", cpu, format!("{} threads", s.threads)),
            ("Mémoire", format!("{} Go", s.ram_gb), "RAM installée".into()),
            (
                "Dernier diagnostic",
                last.as_ref().and_then(|l| l.score).map(|s| format!("{s}/100")).unwrap_or("—".into()),
                last.as_ref().map(|l| fmt_local(l.mtime)).unwrap_or("Aucun rapport".into()),
            ),
        ];
        w::grid(ui, "home-stats", 170.0, 12.0, stats.len(), |ui, i, h| w::stat(ui, stats[i].0, &stats[i].1, Some(&stats[i].2), None, h));
        // Profils « en un clic ».
        w::section(ui, "Profils en un clic", None);
        let mut launch: Option<&'static str> = None;
        let busy = self.busy > 0 || self.diag.as_ref().is_some_and(|d| d.running);
        let profs = crate::profiles::PROFILES;
        w::grid(ui, "profiles", 300.0, 12.0, profs.len(), |ui, i, h| {
            let pr = &profs[i];
            let mut nat = 0.0;
            w::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let top = ui.min_rect().top();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    w::tool_ic(ui, pr.icon, 40.0);
                    w::row_text(ui, 0.0, RichText::new(pr.name).font(theme::semibold(14.5)), Some(RichText::new(pr.desc).size(12.5).color(pal.muted)));
                });
                ui.add_space(10.0);
                for (k, s) in pr.steps.iter().enumerate() {
                    ui.label(RichText::new(format!("{}. {}", k + 1, s.label())).size(12.5).color(pal.text));
                }
                ui.add_space(12.0);
                // Pied de carte calé en bas : boutons alignés d'une carte à l'autre.
                let natural = ui.cursor().top() + 30.0 - top;
                if h > natural {
                    ui.add_space(h - natural);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(pr.duration).size(12.5).color(pal.muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add_enabled_ui(!busy, |ui| w::button(ui, Kind::Primary, Size::Sm, Some("play"), "Lancer")).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                            launch = Some(pr.id);
                        }
                    });
                });
                nat = natural.max(ui.min_rect().bottom() - top - (h - natural).max(0.0));
                ui.expand_to_include_y(top + h);
            });
            nat
        });
        if let Some(id) = launch {
            self.ask_profile(id);
        }
        w::section(ui, "Accès rapide", None);
        let tiles: [(Page, &str, &str, &str); 10] = [
            (Page::Diag, "stetho", "Diagnostic PC", "Tests de charge CPU / GPU / RAM / disques + rapport"),
            (Page::Monitor, "monitor", "Monitoring", "Charge, fréquences et débits en temps réel"),
            (Page::Config, "pc", "Configuration PC", "Inventaire matériel et santé du système"),
            (Page::Events, "list", "Journaux Windows", "Erreurs Windows expliquées, avec la marche à suivre"),
            (Page::Soft, "box", "Logiciels", "Installation silencieuse des essentiels"),
            (Page::Office, "office", "Microsoft Office", "Déploiement via Office Deployment Tool"),
            (Page::Clean, "shield", "Nettoyage", "Antimalwares et analyse hors-ligne"),
            (Page::Utils, "wifi", "Réseau & comptes", "Réparation réseau, WiFi, identifiants Outlook"),
            (Page::Optim, "zap", "Optimisation", "Nettoyage disque, réparation système, WinUtil"),
            (Page::Lic, "key", "Licences", "Statut et clés produit Windows / Office"),
        ];
        let mut go = None;
        w::grid(ui, "home-tiles", 260.0, 12.0, tiles.len(), |ui, i, h| {
            let (pg, ic, l, d) = tiles[i];
            let (resp, nat) = w::card_click(ui, false, true, h, 16, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    w::tool_ic(ui, ic, 40.0);
                    w::row_text(ui, 26.0, RichText::new(l).font(theme::semibold(14.5)), Some(RichText::new(d).size(12.5).color(p().muted)));
                    ui.add(w::icon("chevron", 18.0, p().faint));
                });
            });
            if resp.clicked() {
                go = Some(pg);
            }
            nat
        });
        if let Some(pg) = go {
            self.go(pg);
        }
    }

    // ════════════════════ DIAGNOSTIC ════════════════════
    pub(super) fn page_diag(&mut self, ui: &mut Ui) {
        if self.diag.as_ref().is_some_and(|d| d.running) {
            return self.diag_running(ui);
        }
        if self.diag.as_ref().is_some_and(|d| d.result.is_some()) {
            return self.diag_result(ui);
        }
        let pal = p();
        w::page_head(ui, "Diagnostic PC", "Tests de charge et analyse complète du poste. Le rapport HTML est enregistré sur le Bureau, dans « Diagnostics RGA ». Aucune donnée n'est envoyée sur Internet.", |_| {});
        let mut pick = None;
        w::grid(ui, "profiles", 220.0, 12.0, diag::PROFILES.len(), |ui, i, h| {
            let pr = &diag::PROFILES[i];
            let u = profile_ui(pr.id);
            let sel = self.diag_profile == pr.id;
            let (resp, nat) = w::card_click(ui, sel, false, h, 18, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                ui.painter().rect_filled(r, 12, pal.red_soft);
                w::paint_icon(ui, u.icon, r.center(), 22.0, theme::accent());
                ui.add_space(4.0);
                ui.label(RichText::new(pr.name).font(theme::semibold(14.5)));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(w::icon("clock", 14.0, pal.muted));
                    ui.label(RichText::new(w::fmt_dur(diag::step_estimate(pr.steps))).font(theme::semibold(12.5)).color(pal.muted));
                });
                ui.add(egui::Label::new(RichText::new(u.desc).size(12.5).color(pal.muted)).wrap());
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(u.tip).size(12.0).color(pal.faint)).wrap());
            });
            if let Some(rec) = u.rec {
                let g = ui.painter().layout_no_wrap(rec.to_uppercase(), theme::bold(10.5), Color32::WHITE);
                let pill = egui::Rect::from_min_size(pos2(resp.rect.right() - 14.0 - g.size().x - 16.0, resp.rect.top() + 14.0), vec2(g.size().x + 16.0, 19.0));
                ui.painter().rect_filled(pill, 99, if u.adv { pal.surface3 } else { theme::RED });
                ui.painter().galley(pill.center() - g.size() / 2.0, g, if u.adv { WARN } else { Color32::WHITE });
            }
            if resp.clicked() {
                pick = Some(pr.id);
            }
            nat
        });
        if let Some(id) = pick {
            self.diag_profile = id;
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let bw = 250.0;
            let iw = (ui.available_width() - bw).max(260.0);
            let note = w::input(ui, &mut self.diag_note, "Description du problème (facultatif) — ex. : écran noir en jeu, PC lent…", false, iw);
            let enter = note.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if self.diag_note.chars().count() > 300 {
                self.diag_note = self.diag_note.chars().take(300).collect();
            }
            if w::button(ui, Kind::Primary, Size::Lg, Some("play"), "Lancer le diagnostic").on_hover_text("Entrée depuis le champ de description").clicked() || enter {
                self.start_diag();
            }
        });
        ui.add_space(8.0);
        w::note_text(ui, false, "Fermez les applications ouvertes avant de lancer un test, et branchez les portables sur secteur. Pendant les tests GPU, une fenêtre 3D s'ouvre : c'est normal. Un overlay affiche températures et charge pendant les tests. Les températures sont lues par LibreHardwareMonitor ; celle du processeur nécessite le pilote de capteurs PawnIO (voir Paramètres).");
        if !self.reports.is_empty() {
            w::section(ui, "Rapports récents", Some(self.reports.len().to_string()));
            let reps: Vec<_> = self.reports.iter().take(8).cloned().collect();
            w::list(ui, |ui| {
                for (i, r) in reps.iter().enumerate() {
                    let resp = w::row(ui, i == 0, true, |ui| {
                        w::tool_ic(ui, "file", 40.0);
                        let right = if r.score.is_some() { 90.0 } else { 30.0 };
                        w::row_text(
                            ui,
                            right,
                            RichText::new(r.profile_name.clone().unwrap_or(r.name.clone())).font(theme::semibold(14.0)),
                            Some(RichText::new(format!("{} · {}", r.host.clone().unwrap_or_default(), fmt_local(r.mtime))).size(12.5).color(pal.muted)),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(w::icon("external", 18.0, pal.muted));
                            if let Some(s) = r.score {
                                w::tag(ui, &format!("{s}/100"), if s >= 85 { Tone::Ok } else if s >= 60 { Tone::Warn } else { Tone::Err });
                            }
                        });
                    });
                    if resp.clicked() {
                        util::open_path(&r.file);
                    }
                }
            });
        }
    }

    fn diag_running(&mut self, ui: &mut Ui) {
        let pal = p();
        let d = self.diag.as_ref().unwrap();
        let prof = diag::profile(d.profile);
        let live = diag::LIVE.lock().unwrap().clone();
        let sub = if d.note.is_empty() { "Ne lancez pas d'autres applications pendant les tests.".to_string() } else { format!("« {} »", d.note) };
        w::page_head(ui, &format!("{} en cours", prof.name), &sub, |ui| {
            if w::button(ui, Kind::Danger, Size::Md, Some("stop"), "Annuler").clicked() {
                diag::cancel();
            }
        });
        let s = crate::monitor::last().unwrap_or_default();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.allocate_ui_with_layout(vec2(330.0, 0.0), Layout::top_down(Align::Min), |ui| {
                w::card(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (i, st) in prof.steps.iter().enumerate() {
                        let (k, dur) = diag::split_step(st);
                        let state = if !live.running && live.cur == 0 && i == 0 { 1 } else if i < live.cur { 2 } else if i == live.cur { 1 } else { 0 };
                        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                        let c = pos2(rect.left() + 15.0, rect.center().y);
                        match state {
                            2 => {
                                ui.painter().circle_filled(c, 11.0, OK);
                                w::icon_w("check", 12.0, Color32::WHITE, 3.0).paint_at(ui, egui::Rect::from_center_size(c, vec2(12.0, 12.0)));
                            }
                            1 => {
                                ui.painter().circle_stroke(c, 10.0, Stroke::new(1.5, pal.border2));
                                let t = ui.input(|i| i.time) as f32 * std::f32::consts::TAU / 0.9;
                                let pts: Vec<_> = (0..=24).map(|j| {
                                    let a = t + j as f32 / 24.0 * std::f32::consts::PI * 1.5;
                                    c + vec2(a.cos(), a.sin()) * 10.0
                                }).collect();
                                ui.painter().add(egui::Shape::line(pts, Stroke::new(1.8, theme::RED)));
                                ui.ctx().request_repaint();
                            }
                            _ => {
                                ui.painter().circle_stroke(c, 10.0, Stroke::new(1.5, pal.border2));
                            }
                        }
                        let (col, font) = match state {
                            1 => (pal.text, theme::semibold(13.0)),
                            2 => (pal.muted, theme::regular(13.0)),
                            _ => (pal.faint, theme::regular(13.0)),
                        };
                        ui.painter().text(pos2(rect.left() + 38.0, rect.center().y), egui::Align2::LEFT_CENTER, step_name(k), font, col);
                        if let Some(sec) = dur {
                            ui.painter().text(pos2(rect.right() - 4.0, rect.center().y), egui::Align2::RIGHT_CENTER, w::fmt_dur(sec).replace('~', ""), theme::regular(11.5), pal.faint);
                        }
                    }
                });
            });
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 0.0), Layout::top_down(Align::Min), |ui| {
                w::card(ui, |ui| {
                    ui.label(RichText::new(if live.label.is_empty() { "Préparation…" } else { &live.label }).font(theme::semibold(17.0)));
                    ui.label(
                        RichText::new(if live.total > 0 { format!("{} s / {} s", live.elapsed, live.total) } else { "Collecte des informations…".into() })
                            .size(12.5)
                            .color(pal.muted),
                    );
                    ui.add_space(4.0);
                    w::bar(ui, Some(live.pct as f32), 8.0, ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new("Progression globale :").size(12.5).color(pal.muted));
                        ui.label(RichText::new(format!("{} %", live.pct)).font(theme::bold(12.5)));
                    });
                    ui.add_space(8.0);
                    let gauges: [(&str, String, &str, Option<f64>); 6] = [
                        ("CPU", r0(s.cpu), "%", s.cpu),
                        ("Fréquence", r0(s.mhz), "MHz", None),
                        ("GPU", r0(s.gpu), "%", s.gpu),
                        ("RAM", r0(Some(s.ram)), "%", Some(s.ram)),
                        ("Temp. CPU", r0(s.cpu_temp), "°C", None),
                        ("Temp. GPU", r0(s.gpu_temp), "°C", None),
                    ];
                    w::grid(ui, "gauges", 140.0, 10.0, gauges.len(), |ui, i, h| {
                        let (k, v, unit, pct) = &gauges[i];
                        let mut nat = 0.0;
                        egui::Frame::new().fill(pal.surface2).stroke(Stroke::new(1.0, pal.border)).corner_radius(10).inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let top = ui.min_rect().top();
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new(k.to_uppercase()).font(theme::bold(11.0)).color(pal.faint));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                ui.label(RichText::new(v).font(theme::bold(22.0)));
                                ui.label(RichText::new(*unit).size(12.0).color(pal.muted));
                            });
                            if let Some(pc) = pct {
                                ui.add_space(4.0);
                                w::bar(ui, Some(*pc as f32), 6.0, ui.available_width());
                            }
                            nat = ui.min_rect().bottom() - top;
                            ui.expand_to_include_y(top + h);
                        });
                        nat
                    });
                });
            });
        });
    }

    fn diag_result(&mut self, ui: &mut Ui) {
        let pal = p();
        let r = self.diag.as_ref().and_then(|d| d.result.clone()).unwrap();
        let host = js(jp(&r.inventory, "host"));
        let mut new = false;
        w::page_head(ui, &format!("{} terminé", r.profile_name), &format!("{host} · {}", util::fmt_datetime_fr(&r.started_at)), |ui| {
            let file = r.report_file.clone().map(std::path::PathBuf::from);
            if w::primary(ui, "external", "Ouvrir le rapport").clicked() {
                if let Some(f) = &file {
                    util::open_path(f);
                }
            }
            if w::ghost(ui, "refresh", "Nouveau diagnostic").clicked() {
                new = true;
            }
            if w::ghost(ui, "folder", "Dossier").clicked() {
                if let Some(f) = file.as_ref().and_then(|f| f.parent()) {
                    util::open_path(f);
                }
            }
        });
        if new {
            self.diag = None;
            return;
        }
        let count = |l: &str| r.findings.iter().filter(|f| f.level == l).count();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.allocate_ui_with_layout(vec2(240.0, 0.0), Layout::top_down(Align::Center), |ui| {
                w::card(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(6.0);
                        w::score_ring(ui, r.score, 150.0);
                        ui.add_space(4.0);
                        ui.label(RichText::new("Note globale / 100").size(12.5).color(pal.muted));
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                            w::tag(ui, &format!("{} problème(s)", count("error")), Tone::Err);
                            w::tag(ui, &format!("{} attention", count("warn")), Tone::Warn);
                            w::tag(ui, &format!("{} conseil(s)", count("info")), Tone::Neutral);
                        });
                    });
                });
            });
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 0.0), Layout::top_down(Align::Min), |ui| {
                w::card(ui, |ui| {
                    ui.label(RichText::new("Résumé").font(theme::semibold(14.5)));
                    ui.add_space(2.0);
                    findings(ui, &r.findings);
                });
            });
        });
        if !r.tests.is_empty() {
            w::section(ui, "Tests de charge", None);
            w::list(ui, |ui| {
                for (i, t) in r.tests.iter().enumerate() {
                    w::row(ui, i == 0, false, |ui| {
                        w::row_text(
                            ui,
                            ui.available_width() * 0.62,
                            RichText::new(step_name(&t.kind)).font(theme::semibold(14.0)),
                            Some(RichText::new(format!("{} s{}", t.seconds, if t.completed { "" } else { " · interrompu" })).size(12.5).color(pal.muted)),
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                            let s = &t.sensors;
                            w::tag(ui, &format!("CPU {} %", r0(s.cpu_avg)), Tone::Neutral);
                            w::tag(ui, &format!("{} MHz", r0(s.mhz_avg)), Tone::Neutral);
                            if let Some(v) = s.cpu_temp_max.filter(|v| *v > 0.0) {
                                w::tag(ui, &format!("CPU {} °C", v.round()), Tone::Neutral);
                            }
                            if let Some(v) = s.gpu_temp_max.filter(|v| *v > 0.0) {
                                w::tag(ui, &format!("GPU {} °C", v.round()), Tone::Neutral);
                            }
                            if let Some(c) = t.cpu_score.filter(|c| *c > 0) {
                                w::tag(ui, &format!("Score {}", util::fmt_thousands(c)), Tone::Neutral);
                            }
                            if let Some(g) = &t.gpu {
                                if g.score > 0 {
                                    w::tag(ui, &format!("GPU {} passes/s", g.score), Tone::Neutral);
                                }
                                if g.error.is_some() {
                                    w::tag(ui, "Échec 3D", Tone::Err);
                                }
                            }
                            if let Some(m) = &t.mem {
                                w::tag(ui, &format!("RAM {} err.", m.errors), if m.errors > 0 { Tone::Err } else { Tone::Ok });
                            }
                        });
                    });
                }
            });
        }
        if !r.disk.is_empty() {
            w::section(ui, "Stockages", None);
            w::list(ui, |ui| {
                for (i, d) in r.disk.iter().enumerate() {
                    w::row(ui, i == 0, false, |ui| {
                        w::tool_ic(ui, "disk", 40.0);
                        w::row_text(
                            ui,
                            380.0,
                            RichText::new(format!("Lecteur {}:", d.drive)).font(theme::semibold(14.0)),
                            if d.need_admin { Some(RichText::new("Droits administrateur requis pour mesurer le débit.").size(12.5).color(pal.muted)) } else { None },
                        );
                        let v = |x: Option<i64>| x.map(|n| n.to_string()).unwrap_or("—".into());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            w::tag(ui, &format!("Aléatoire {} Mo/s", v(d.ran_read)), Tone::Neutral);
                            w::tag(ui, &format!("Écriture {} Mo/s", v(d.seq_write)), Tone::Neutral);
                            w::tag(ui, &format!("Lecture {} Mo/s", v(d.seq_read)), Tone::Neutral);
                        });
                    });
                }
            });
        }
    }

    // ════════════════════ MONITORING ════════════════════
    pub(super) fn page_monitor(&mut self, ui: &mut Ui) {
        let pal = p();
        let on = self.mon_guard.is_some();
        let ov = crate::overlay::visible();
        let pawn_missing = self.sens.is_some_and(|s| s != crate::actions::PawnIo::Running);
        let mut toggle = false;
        let mut toggle_ov = false;
        let mut hw = false;
        let busy = self.busy > 0;
        w::page_head(ui, "Monitoring", "Charge, fréquences et débits en temps réel (rafraîchi chaque seconde, 2 dernières minutes affichées).", |ui| {
            if w::button(ui, if on { Kind::Danger } else { Kind::Primary }, Size::Md, Some(if on { "stop" } else { "play" }), if on { "Arrêter" } else { "Démarrer" }).clicked() {
                toggle = true;
            }
            if w::ghost(ui, "monitor", if ov { "Masquer l’overlay" } else { "Afficher l’overlay" }).clicked() {
                toggle_ov = true;
            }
            if pawn_missing && ui.add_enabled_ui(!busy, |ui| w::ghost(ui, "temp", "Installer le pilote de capteurs")).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                hw = true;
            }
        });
        if toggle {
            self.mon_guard = if on { None } else { Some(crate::monitor::acquire()) };
        }
        if toggle_ov {
            if ov { crate::overlay::hide() } else { crate::overlay::show(true) }
        }
        if hw {
            self.install_pawnio(true);
        }
        let hist: Vec<Sample> = if self.mon_guard.is_some() { crate::monitor::history(120) } else { vec![] };
        let last = hist.last().cloned();
        let hint = if !self.sys.admin {
            "Droits administrateur requis"
        } else if pawn_missing {
            "Pilote de capteurs PawnIO requis"
        } else {
            "Capteur non disponible sur ce PC"
        };
        struct M {
            label: &'static str,
            icon: &'static str,
            unit: &'static str,
            max: Option<f64>,
            val: fn(&Sample) -> Option<f64>,
            bytes: bool,
        }
        let ms: [M; 8] = [
            M { label: "Processeur", icon: "cpu", unit: "%", max: Some(100.0), val: |s| s.cpu, bytes: false },
            M { label: "Fréquence CPU", icon: "bolt2", unit: "MHz", max: None, val: |s| s.mhz, bytes: false },
            M { label: "Mémoire", icon: "memory", unit: "%", max: Some(100.0), val: |s| Some(s.ram), bytes: false },
            M { label: "Carte graphique", icon: "gpu", unit: "%", max: Some(100.0), val: |s| s.gpu, bytes: false },
            M { label: "Disques", icon: "disk", unit: "", max: None, val: |s| Some(s.disk_r + s.disk_w), bytes: true },
            M { label: "Réseau", icon: "net", unit: "", max: None, val: |s| Some(s.rx + s.tx), bytes: true },
            M { label: "Température CPU", icon: "temp", unit: "°C", max: Some(110.0), val: |s| s.cpu_temp, bytes: false },
            M { label: "Température GPU", icon: "temp", unit: "°C", max: Some(110.0), val: |s| s.gpu_temp, bytes: false },
        ];
        let sub = |i: usize, s: &Sample| -> String {
            match i {
                0 => format!("{} MHz", r0(s.mhz)),
                1 => format!("{} % de la fréquence de base", r0(s.perf)),
                2 => format!("{} / {} Go", util::fmt_num(s.ram_used_gb), util::fmt_num(s.ram_total_gb)),
                3 => "Moteur le plus chargé".into(),
                4 => format!("Lecture {} · Écriture {}", w::fmt_bytes(s.disk_r), w::fmt_bytes(s.disk_w)),
                5 => format!("↓ {} · ↑ {}", w::fmt_bytes(s.rx), w::fmt_bytes(s.tx)),
                6 => {
                    if s.cpu_temp.is_none() {
                        hint.to_string()
                    } else {
                        let src = match s.cpu_temp_src.as_deref() {
                            Some("lhm") => "Capteur du processeur",
                            Some("cores") => "Capteur des cœurs",
                            Some("mb") => "Estimée : sonde CPU de la carte mère",
                            Some("acpi") => "Estimée : zone thermique ACPI",
                            _ => "",
                        };
                        let mut t = src.to_string();
                        if let Some(pw) = s.cpu_power {
                            t.push_str(&format!(" · {} W", pw.round()));
                        }
                        if let Some(v) = s.vrm_temp {
                            t.push_str(&format!(" · VRM {} °C", v.round()));
                        }
                        t
                    }
                }
                _ => {
                    if s.gpu_temp.is_none() {
                        "Non disponible".into()
                    } else {
                        let v: Vec<String> = [
                            match s.gpu_temp_src.as_deref() {
                                Some("cpu") => Some("Estimée : GPU intégré (temp. du processeur)".to_string()),
                                Some("hotspot") => Some("Estimée : point chaud du GPU".to_string()),
                                _ => None,
                            },
                            s.gpu_hotspot.map(|h| format!("Point chaud {} °C", h.round())),
                            s.gpu_power.map(|w| format!("{} W", w.round())),
                        ]
                        .into_iter()
                        .flatten()
                        .collect();
                        if v.is_empty() { "Pilote graphique".into() } else { v.join(" · ") }
                    }
                }
            }
        };
        w::grid(ui, "mon", 300.0, 12.0, ms.len(), |ui, i, h| {
            let m = &ms[i];
            let mut nat = 0.0;
            egui::Frame::new().fill(pal.surface).stroke(Stroke::new(1.0, pal.border)).corner_radius(12).inner_margin(Margin { left: 16, right: 16, top: 14, bottom: 10 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let top = ui.min_rect().top();
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add(w::icon(m.icon, 15.0, theme::RED));
                    ui.label(RichText::new(m.label).font(theme::semibold(12.0)).color(pal.muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let v = last.as_ref().and_then(|s| (m.val)(s));
                        match v {
                            None => {
                                ui.label(RichText::new("—").font(theme::bold(26.0)));
                            }
                            Some(v) if m.bytes => {
                                ui.label(RichText::new(w::fmt_bytes(v)).font(theme::bold(26.0)));
                            }
                            Some(v) => {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                ui.label(RichText::new(m.unit).size(13.0).color(pal.muted));
                                ui.label(RichText::new(format!("{}", v.round() as i64)).font(theme::bold(26.0)));
                            }
                        }
                    });
                });
                ui.add(egui::Label::new(RichText::new(last.as_ref().map(|s| sub(i, s)).unwrap_or_default()).size(12.0).color(pal.faint)).truncate());
                ui.add_space(6.0);
                let vals: Vec<f64> = hist.iter().filter_map(|s| (m.val)(s)).collect();
                w::line_chart(ui, &vals, m.max, 90.0, 120);
                nat = ui.min_rect().bottom() - top;
                ui.expand_to_include_y(top + h);
            });
            nat
        });
        if self.mon_guard.is_none() {
            ui.add_space(8.0);
            w::empty(ui, "Monitoring arrêté. Cliquez sur « Démarrer » pour relancer la lecture des capteurs.");
        }
    }

    // ════════════════════ CONFIGURATION ════════════════════
    pub(super) fn page_config(&mut self, ui: &mut Ui) {
        let pal = p();
        let busy = self.busy > 0 || self.config_loading;
        let mut refresh = std::mem::take(&mut self.kbd_refresh);
        let mut export = false;
        let sub = match &self.config {
            Some((i, _)) => format!("{} {} · {}", js(jp(i, "system.maker")), js(jp(i, "system.model")), js(jp(i, "host"))),
            None => "Inventaire matériel et logiciel du poste, lu localement via WMI.".into(),
        };
        w::page_head(ui, "Configuration PC", &sub, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                if w::primary(ui, "file", "Exporter le rapport").clicked() {
                    export = true;
                }
                if w::ghost(ui, "refresh", "Actualiser").clicked() {
                    refresh = true;
                }
            });
        });
        if refresh {
            self.load_config();
        }
        if export {
            self.diag_profile = "config";
            self.go(Page::Diag);
            self.start_diag();
            return;
        }
        let Some((i, h)) = self.config.clone() else {
            w::empty_card(ui, if self.config_loading { "Lecture de la configuration… (20 à 60 secondes)" } else { "Cliquez sur « Actualiser » pour lire la configuration." });
            return;
        };
        let t = |s: String| vec![(s, pal.text)];
        let tm = |s: String, m: String| vec![(s, pal.text), (m, pal.faint)];
        let e = |path: &str| js(jp(&i, path));
        let yes = |b: Option<bool>| match b {
            None => "—".to_string(),
            Some(true) => "Oui".into(),
            Some(false) => "Non".into(),
        };
        type Rows = Vec<(String, Vec<(String, Color32)>)>;
        let mut cards: Vec<(&str, String, Rows)> = vec![];
        cards.push((
            "pc",
            "Système".into(),
            vec![
                ("Windows".into(), t(format!("{} {}", e("os.name"), e("os.version")))),
                ("Build".into(), t(e("os.build"))),
                ("Architecture".into(), t(e("os.arch"))),
                ("Installé le".into(), t(e("os.installed"))),
                ("Allumé depuis".into(), tm(format!("{} h", e("os.uptimeH")), format!("({})", e("os.boot")))),
                ("Utilisateur".into(), t(e("user"))),
                ("Mode d'alimentation".into(), t(e("powerPlan"))),
                ("Antivirus".into(), t(ja(jp(&i, "security.antivirus")).into_iter().map(js).collect::<Vec<_>>().join(", "))),
            ],
        ));
        let tpm = e("board.tpm");
        cards.push((
            "board",
            "Carte mère".into(),
            vec![
                ("Fabricant".into(), t(e("board.maker"))),
                ("Modèle".into(), t(e("board.model"))),
                ("BIOS".into(), tm(e("board.bios"), format!("({})", e("board.biosDate")))),
                ("Firmware".into(), t(e("board.uefi"))),
                ("Secure Boot".into(), t(yes(jb(jp(&i, "board.secureBoot"))))),
                ("TPM".into(), t(if tpm.is_empty() { "—".into() } else { tpm })),
                ("N° de série PC".into(), t(e("system.serial"))),
            ],
        ));
        for c in ja(jp(&i, "cpu")) {
            cards.push((
                "cpu",
                "Processeur".into(),
                vec![
                    ("Modèle".into(), t(js(jp(c, "name")))),
                    ("Cœurs / threads".into(), t(format!("{} / {}", js(jp(c, "cores")), js(jp(c, "threads"))))),
                    ("Fréquence de base".into(), t(format!("{} MHz", js(jp(c, "maxMHz"))))),
                    (
                        "Cache L2 / L3".into(),
                        t(format!("{} / {} Mo", (jf(jp(c, "l2KB")).unwrap_or(0.0) / 1024.0).round(), (jf(jp(c, "l3KB")).unwrap_or(0.0) / 1024.0).round())),
                    ),
                    ("Socket".into(), t(js(jp(c, "socket")))),
                    ("Virtualisation".into(), t(yes(jb(jp(c, "virt"))))),
                ],
            ));
        }
        let mods = ja(jp(&i, "ram.modules"));
        let slots = e("ram.slots");
        let mut ram: Rows = vec![("Emplacements".into(), t(format!("{} / {} utilisés", mods.len(), if slots.is_empty() { "?".into() } else { slots })))];
        for m in &mods {
            let c = js(jp(m, "configured"));
            let sp = if c.is_empty() || c == "0" { js(jp(m, "speed")) } else { c };
            ram.push((js(jp(m, "slot")), vec![(format!("{} Go · {sp} MHz", js(jp(m, "sizeGB"))), pal.text), (format!("\n{} {}", js(jp(m, "maker")), js(jp(m, "part"))), pal.faint)]));
        }
        cards.push(("memory", format!("Mémoire — {} Go", e("ram.totalGB")), ram));
        for g in ja(jp(&i, "gpu")) {
            let vram = jf(jp(g, "vramMB")).filter(|v| *v > 0.0).map(|v| format!("{} Mo", util::fmt_num(v))).unwrap_or("—".into());
            let res = js(jp(g, "res"));
            cards.push((
                "gpu",
                "Carte graphique".into(),
                vec![
                    ("Modèle".into(), t(js(jp(g, "name")))),
                    ("Mémoire".into(), t(vram)),
                    ("Pilote".into(), tm(js(jp(g, "driver")), format!("({})", js(jp(g, "driverDate"))))),
                    ("Affichage".into(), t(if res.is_empty() { "—".into() } else { res })),
                ],
            ));
        }
        for d in ja(jp(&i, "disks")) {
            let health = js(jp(d, "health"));
            let opt = |k: &str, unit: &str| jp(d, k).as_f64().map(|v| format!("{}{unit}", util::fmt_num(v))).unwrap_or_default();
            cards.push((
                "disk",
                js(jp(d, "name")),
                vec![
                    ("Type".into(), t(format!("{} · {}", js(jp(d, "media")), js(jp(d, "bus"))))),
                    ("Capacité".into(), t(format!("{} Go", js(jp(d, "sizeGB"))))),
                    ("État".into(), vec![(if health == "Healthy" { "Sain".into() } else { health.clone() }, if health == "Healthy" { OK } else { ERR })]),
                    ("Température".into(), t(opt("temp", " °C"))),
                    ("Usure".into(), t(opt("wear", " %"))),
                    ("Heures d'utilisation".into(), t(opt("hours", " h"))),
                ],
            ));
        }
        let vols: Rows = ja(jp(&i, "volumes"))
            .into_iter()
            .map(|v| {
                let (free, size) = (jf(jp(v, "freeGB")).unwrap_or(0.0), jf(jp(v, "sizeGB")).unwrap_or(0.0));
                let pct = if size > 0.0 { (100.0 - free / size * 100.0).round() } else { 0.0 };
                (
                    format!("{}: {}", js(jp(v, "letter")), js(jp(v, "label"))),
                    vec![(format!("{} Go libres / {} Go", js(jp(v, "freeGB")), js(jp(v, "sizeGB"))), pal.text), (format!("\n{pct} % utilisés"), if pct > 90.0 { ERR } else { pal.faint })],
                )
            })
            .collect();
        cards.push(("folder", "Volumes".into(), vols));
        let mut net: Rows = vec![
            ("Adresse IPv4".into(), t(e("network.ipv4"))),
            ("Passerelle".into(), t(e("network.gateway"))),
            ("DNS".into(), t(ja(jp(&i, "network.dns")).into_iter().map(js).collect::<Vec<_>>().join(", "))),
        ];
        for a in ja(jp(&i, "network.adapters")) {
            net.push((js(jp(a, "name")), vec![(js(jp(a, "desc")), pal.text), (format!("\n{} · {} · {}", js(jp(a, "status")), js(jp(a, "speed")), js(jp(a, "mac"))), pal.faint)]));
        }
        cards.push(("net", "Réseau".into(), net));
        if !jp(&i, "battery").is_null() {
            let b = |k: &str, unit: &str| jf(jp(&i, &format!("battery.{k}"))).filter(|v| *v > 0.0).map(|v| format!("{}{unit}", util::fmt_num(v))).unwrap_or_default();
            cards.push((
                "battery",
                "Batterie".into(),
                vec![
                    ("Modèle".into(), t(e("battery.name"))),
                    ("Charge".into(), t(format!("{} %", e("battery.charge")))),
                    ("Capacité d'origine".into(), t(b("design", " mWh"))),
                    ("Capacité actuelle".into(), t(b("full", " mWh"))),
                    ("Santé".into(), t(b("health", " %"))),
                ],
            ));
        }
        let hv = |k: &str| jf(jp(&h, k)).unwrap_or(0.0);
        let cnt = |k: &str, c: Color32| -> Vec<(String, Color32)> {
            let v = hv(k);
            if v > 0.0 { vec![(if k == "diskErrors" && v >= 1000.0 { "1000+".into() } else { util::fmt_num(v) }, c)] } else { vec![("0".into(), pal.text)] }
        };
        let bad: Vec<String> = ja(jp(&h, "badDevices")).into_iter().map(|d| format!("{} (code {})", js(jp(d, "name")), js(jp(d, "code")))).collect();
        cards.push((
            "heart",
            "Santé (30 derniers jours)".into(),
            vec![
                ("Erreurs matérielles WHEA".into(), cnt("whea", ERR)),
                ("Écrans bleus".into(), cnt("bsod", ERR)),
                ("Arrêts inattendus".into(), cnt("unexpectedShutdown", WARN)),
                ("Erreurs disque".into(), cnt("diskErrors", WARN)),
                ("Plantages d'applications".into(), t(js(jp(&h, "appCrashes")))),
                ("Périphériques en erreur".into(), if bad.is_empty() { t("Aucun".into()) } else { vec![(bad.join("\n"), WARN)] }),
                ("Windows activé".into(), t(yes(jb(jp(&h, "activated"))))),
                ("Dernière mise à jour".into(), t(js(jp(&h, "lastUpdate")))),
                ("Programmes au démarrage".into(), t(js(jp(&h, "startupCount")))),
                ("Antivirus temps réel".into(), t(if jp(&h, "defender").is_null() { "—".into() } else { yes(jb(jp(&h, "defender.realtime"))) })),
            ],
        ));
        w::grid(ui, "spec", 360.0, 12.0, cards.len(), |ui, k, hmin| {
            let (ic, title, rows) = &cards[k];
            let mut nat = 0.0;
            w::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let top = ui.min_rect().top();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    w::tool_ic(ui, ic, 32.0);
                    ui.label(RichText::new(title).font(theme::semibold(14.5)));
                });
                ui.add_space(4.0);
                w::kv(ui, &format!("kv{k}"), rows);
                nat = ui.min_rect().bottom() - top;
                ui.expand_to_include_y(top + hmin);
            });
            nat
        });
    }

    // ════════════════════ JOURNAUX WINDOWS ════════════════════
    pub(super) fn page_events(&mut self, ui: &mut Ui) {
        let pal = p();
        let busy = self.ev.loading;
        let has = self.ev.res.is_some();
        let (mut go, mut export) = (std::mem::take(&mut self.kbd_refresh) && !busy, false);
        w::page_head(ui, "Journaux Windows", "Lit les journaux d'événements de Windows et explique les erreurs connues, avec la marche à suivre.", |ui| {
            if ui.add_enabled_ui(!busy, |ui| w::primary(ui, "scan", "Analyser")).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                go = true;
            }
            if ui.add_enabled_ui(has, |ui| w::ghost(ui, "download", "Exporter (.csv)")).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                export = true;
            }
            if w::ghost(ui, "external", "Observateur d'événements").clicked() {
                std::thread::spawn(|| crate::actions::events_tool("eventvwr"));
            }
        });
        if export {
            if let Some(r) = &self.ev.res {
                let groups = r.groups.clone();
                self.bg(move |_| {
                    crate::actions::events_export(&groups);
                });
            }
        }
        // Filtres
        w::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 22.0;
                ui.vertical(|ui| {
                    w::field_label(ui, "Période");
                    w::seg(ui, &mut self.ev.days, &[(1, "24 h"), (7, "7 jours"), (30, "30 jours"), (90, "90 jours")], true);
                });
                ui.vertical(|ui| {
                    w::field_label(ui, "Niveaux");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (k, l) in ["Critique", "Erreur", "Avertissement"].iter().enumerate() {
                            chip(ui, l, &mut self.ev.levels[k]);
                        }
                    });
                });
                ui.vertical(|ui| {
                    w::field_label(ui, "Journaux");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (k, l) in ["Système", "Application", "Defender"].iter().enumerate() {
                            chip(ui, l, &mut self.ev.logs[k]);
                        }
                    });
                });
            });
        });
        if go {
            let levels: Vec<u8> = (0..3).filter(|k| self.ev.levels[*k]).map(|k| k as u8 + 1).collect();
            let logs: Vec<String> = ["System", "Application", "Defender"].iter().enumerate().filter(|(k, _)| self.ev.logs[*k]).map(|(_, l)| l.to_string()).collect();
            if levels.is_empty() || logs.is_empty() {
                self.toast("Sélectionnez au moins un niveau et un journal.", Level::Warn);
            } else {
                self.ev.loading = true;
                self.ev.open.clear();
                let days = self.ev.days;
                self.read("events", move |tx| {
                    let r = crate::actions::events_analyze(days, levels, logs);
                    let _ = tx.send(Msg::Events(Some(r)));
                });
            }
        }
        ui.add_space(16.0);
        if self.ev.loading {
            return w::empty_card(ui, "Lecture et analyse des journaux…");
        }
        let Some(r) = self.ev.res.clone() else {
            return w::empty_card(ui, "Choisissez la période puis cliquez sur « Analyser ». Les erreurs connues (écrans bleus, disques, pilotes, mises à jour, réseau…) sont expliquées avec la marche à suivre.");
        };
        let crit = r.problems.iter().filter(|p| p.sev == "error").count();
        let stats: [(&str, String, Option<Color32>); 4] = [
            ("Critiques", r.totals.critical.to_string(), (r.totals.critical > 0).then_some(ERR)),
            ("Erreurs", r.totals.error.to_string(), (r.totals.error > 0).then_some(ERR)),
            ("Avertissements", r.totals.warning.to_string(), None),
            ("Problèmes identifiés", r.problems.len().to_string(), Some(if crit > 0 { ERR } else if !r.problems.is_empty() { WARN } else { OK })),
        ];
        w::grid(ui, "ev-stats", 170.0, 12.0, 4, |ui, i, h| w::stat(ui, stats[i].0, &stats[i].1, None, stats[i].2, h));
        w::note(ui, crit > 0, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(&r.summary).font(theme::semibold(13.0)));
                ui.label(RichText::new(format!("{} événement(s) analysé(s).", r.total)).size(13.0));
            });
        });
        w::card(ui, |ui| day_chart(ui, &r));
        w::section(ui, "Diagnostic", Some(r.problems.len().to_string()));
        let mut toggle: Option<String> = None;
        let mut tool: Option<String> = None;
        if r.problems.is_empty() {
            w::empty_card(ui, "✓ Aucun problème connu n'a été détecté sur cette période.");
        } else {
            w::list(ui, |ui| {
                for (i, g) in r.problems.iter().enumerate() {
                    let open = self.ev.open.contains(&g.key);
                    let resp = w::row(ui, i == 0, true, |ui| {
                        w::level_badge(ui, &g.sev);
                        let right = 200.0;
                        w::row_text_area(ui, right, &g.cat, &g.title, &g.cause);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            chevron(ui, open);
                            w::tag(ui, &format!("Dernier : {}", fmt_short(&g.last)), Tone::Neutral);
                            w::tag(ui, &format!("{}×", g.count), sev_tone(&g.sev));
                        });
                    });
                    if resp.clicked() {
                        toggle = Some(g.key.clone());
                    }
                    if open {
                        if let Some(t) = ev_detail(ui, g) {
                            tool = Some(t);
                        }
                    }
                }
            });
        }
        let q = self.ev.q.to_lowercase();
        let shown: Vec<&crate::events::Group> =
            r.groups.iter().filter(|g| (self.ev.show_all || g.sev != "ignore") && (q.is_empty() || format!("{} {} {} {}", g.title, g.provider, g.id, g.cat).to_lowercase().contains(&q))).collect();
        w::section(ui, "Tous les événements", Some(format!("{} groupe(s)", shown.len())));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let wq = (ui.available_width() - 330.0).max(240.0);
            w::input(ui, &mut self.ev.q, "Filtrer (source, ID, texte…)", false, wq);
            w::switch(ui, &mut self.ev.show_all);
            ui.label(RichText::new("Afficher les événements sans gravité").size(12.5).color(pal.muted));
        });
        ui.add_space(4.0);
        w::list(ui, |ui| {
            if shown.is_empty() {
                w::empty(ui, "Aucun événement.");
            }
            for (i, g) in shown.iter().enumerate() {
                let key = format!("all:{}", g.key);
                let open = self.ev.open.contains(&key);
                let resp = w::row(ui, i == 0, true, |ui| {
                    let (label, tone) = match g.sev.as_str() {
                        "error" => ("Problème", Tone::Err),
                        "warn" => ("Attention", Tone::Warn),
                        "info" => ("Info", Tone::Neutral),
                        "unknown" => ("Non reconnu", Tone::Neutral),
                        _ => ("Sans gravité", Tone::Neutral),
                    };
                    ui.allocate_ui_with_layout(vec2(90.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                        w::tag(ui, label, tone);
                    });
                    w::row_text(
                        ui,
                        190.0,
                        RichText::new(&g.title).font(theme::semibold(14.0)),
                        Some(RichText::new(format!("{} · ID {} · {}", g.provider, g.id, g.log)).size(12.5).color(pal.muted)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        chevron(ui, open);
                        w::tag(ui, &fmt_short(&g.last), Tone::Neutral);
                        w::tag(ui, &format!("{}×", g.count), Tone::Neutral);
                    });
                });
                if resp.clicked() {
                    toggle = Some(key.clone());
                }
                if open {
                    if let Some(t) = ev_detail(ui, g) {
                        tool = Some(t);
                    }
                }
            }
        });
        if let Some(k) = toggle {
            if !self.ev.open.remove(&k) {
                self.ev.open.insert(k);
            }
        }
        if let Some(t) = tool {
            self.ev_tool(&t);
        }
    }

    fn ev_tool(&mut self, t: &str) {
        match t {
            "chkdsk" | "sfc" | "dism" => {
                self.show_console();
                let t = t.to_string();
                self.job(move |_| {
                    if t == "chkdsk" { crate::actions::events_tool("chkdsk") } else { crate::actions::repair(&t) }
                    util::progress("global", 0, "Prêt");
                });
            }
            "drivers" | "wu" | "minidump" => {
                let t = t.to_string();
                std::thread::spawn(move || crate::actions::events_tool(&t));
            }
            "diag" => self.go(Page::Diag),
            "net" => {
                self.utils_tab = 0;
                self.go(Page::Utils);
            }
            "clean" => self.go(Page::Clean),
            _ => {}
        }
    }
}

fn sev_tone(s: &str) -> Tone {
    match s {
        "error" => Tone::Err,
        "warn" => Tone::Warn,
        _ => Tone::Neutral,
    }
}

fn chevron(ui: &mut Ui, open: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
    let img = w::icon("chevron", 18.0, p().faint).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }, vec2(0.5, 0.5));
    img.paint_at(ui, r);
}

fn chip(ui: &mut Ui, label: &str, on: &mut bool) {
    let pal = p();
    let g = ui.painter().layout_no_wrap(label.to_string(), theme::semibold(12.5), Color32::PLACEHOLDER);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 26.0, 30.0), Sense::click());
    let hov = resp.hovered();
    let (bg, stroke, fg) = if *on { (pal.red_soft, theme::alpha(theme::RED, 0.45), pal.text) } else { (pal.surface2, if hov { pal.border2 } else { pal.border }, pal.muted) };
    ui.painter().rect(rect, 99, bg, Stroke::new(1.0, stroke), egui::StrokeKind::Inside);
    ui.painter().galley(pos2(rect.left() + 13.0, rect.center().y - g.size().y / 2.0), g, fg);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *on = !*on;
    }
}

fn day_chart(ui: &mut Ui, r: &crate::events::Analysis) {
    let pal = p();
    let days = r.days.max(1) as i64;
    let max = r.per_day.values().map(|d| d.c + d.e + d.w).max().unwrap_or(0).max(1) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 90.0), Sense::hover());
    let gap = if days > 40 { 2.0 } else { 4.0 };
    let bw = (rect.width() - gap * (days as f32 - 1.0)) / days as f32;
    let today = chrono::Utc::now().date_naive();
    for i in 0..days {
        let day = today - chrono::Duration::days(days - 1 - i);
        let key = day.format("%Y-%m-%d").to_string();
        let v = r.per_day.get(&key).copied().unwrap_or_default();
        let x = rect.left() + i as f32 * (bw + gap);
        let col = egui::Rect::from_min_max(pos2(x, rect.top()), pos2(x + bw, rect.bottom()));
        ui.painter().rect_filled(col, 3, pal.surface2);
        let mut y = rect.bottom();
        for (n, c) in [(v.w, WARN), (v.e, ERR), (v.c, Color32::from_rgb(0x9b, 0x1c, 0x25))] {
            if n == 0 {
                continue;
            }
            let hgt = n as f32 / max * rect.height();
            ui.painter().rect_filled(egui::Rect::from_min_max(pos2(x, y - hgt), pos2(x + bw, y)), 2, c);
            y -= hgt;
        }
        let resp = ui.interact(col, ui.scope_id().with(("day", i)), Sense::hover());
        resp.on_hover_text(format!("{} : {} critique(s), {} erreur(s), {} avertissement(s)", day.format("%d/%m/%Y"), v.c, v.e, v.w));
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        for (l, c) in [("Critique", Color32::from_rgb(0x9b, 0x1c, 0x25)), ("Erreur", ERR), ("Avertissement", WARN)] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().rect_filled(r, 3, c);
                ui.label(RichText::new(l).size(12.0).color(pal.muted));
            });
        }
        ui.label(RichText::new(format!("{days} derniers jours")).size(12.0).color(pal.faint));
    });
}

/// Détail d'un groupe d'événements ; renvoie l'outil cliqué.
fn ev_detail(ui: &mut Ui, g: &crate::events::Group) -> Option<String> {
    let pal = p();
    let mut out = None;
    egui::Frame::new().fill(pal.surface2).inner_margin(Margin { left: 56, right: 16, top: 6, bottom: 14 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        let para = |ui: &mut Ui, b: &str, t: &str| {
            let mut job = egui::text::LayoutJob::default();
            job.append(b, 0.0, egui::TextFormat { font_id: theme::semibold(13.0), color: pal.text, ..Default::default() });
            job.append(t, 4.0, egui::TextFormat { font_id: theme::regular(13.0), color: pal.text, ..Default::default() });
            job.wrap.max_width = ui.available_width();
            ui.add(egui::Label::new(job).wrap());
        };
        if !g.cause.is_empty() {
            para(ui, "Cause probable :", &g.cause);
        }
        if !g.details.is_empty() {
            for d in &g.details {
                ui.add(egui::Label::new(RichText::new(format!("•  {d}")).size(12.5)).wrap());
            }
        }
        if let Some(b) = &g.before {
            para(ui, "Juste avant l’arrêt :", &if b.is_empty() { "aucune erreur ni avertissement dans les 15 minutes précédentes.".to_string() } else { b.join(" ; ") });
        }
        if !g.trend.is_empty() {
            ui.label(RichText::new(format!("{} · première fois le {}", g.trend, fmt_short(&g.first))).size(12.5).color(pal.muted));
        }
        if !g.action.is_empty() {
            para(ui, "Que faire :", &g.action);
        }
        egui::Frame::new().fill(pal.bg).stroke(Stroke::new(1.0, pal.border)).corner_radius(8).inner_margin(10).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            for s in &g.samples {
                let mut job = egui::text::LayoutJob::default();
                job.append(&fmt_short(&s.t), 0.0, egui::TextFormat { font_id: egui::FontId::monospace(12.0), color: pal.faint, ..Default::default() });
                job.append(&s.m, 10.0, egui::TextFormat { font_id: egui::FontId::proportional(12.5), color: pal.text, ..Default::default() });
                job.wrap.max_width = ui.available_width();
                ui.add(egui::Label::new(job).wrap().selectable(true));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if let Some(t) = g.tool.as_deref().and_then(ev_tool_info) {
                if w::button(ui, Kind::Primary, Size::Sm, Some(t.1), t.0).clicked() {
                    out = g.tool.clone();
                }
            }
            if w::button(ui, Kind::Ghost, Size::Sm, Some("external"), "Rechercher en ligne").clicked() {
                let q = format!("\"{}\" event ID {}", g.provider, g.id);
                let enc: String = q.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                util::open_url(&format!("https://www.google.com/search?q={enc}"));
            }
            ui.label(RichText::new(format!("{} · ID {} · {}", g.provider, g.id, g.log)).size(12.0).color(pal.muted));
        });
    });
    out
}

fn ev_tool_info(t: &str) -> Option<(&'static str, &'static str)> {
    Some(match t {
        "chkdsk" => ("Vérifier le disque C:", "disk"),
        "drivers" => ("Gestionnaire de périphériques", "settings"),
        "wu" => ("Résolution des problèmes", "wrench"),
        "minidump" => ("Fichiers de vidage", "folder"),
        "diag" => ("Diagnostic PC", "stetho"),
        "sfc" => ("Lancer SFC", "shield"),
        "dism" => ("Lancer DISM", "wrench"),
        "net" => ("Réparation réseau", "globe"),
        "clean" => ("Nettoyage", "virus"),
        _ => return None,
    })
}

fn findings(ui: &mut Ui, f: &[Finding]) {
    let pal = p();
    let order = ["error", "warn", "info", "ok"];
    let mut v: Vec<&Finding> = f.iter().collect();
    v.sort_by_key(|x| order.iter().position(|o| *o == x.level).unwrap_or(4));
    if v.is_empty() {
        return w::empty(ui, "Aucune remarque.");
    }
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(r, 0, pal.border);
        }
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            w::level_badge(ui, &x.level);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(x.area.to_uppercase()).font(theme::semibold(11.5)).color(pal.faint));
                ui.add(egui::Label::new(RichText::new(&x.title).font(theme::semibold(14.0))).wrap());
                if !x.detail.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&x.detail).size(12.5).color(pal.muted)).wrap());
                }
                for e in &x.extra {
                    ui.add(egui::Label::new(RichText::new(format!("•  {e}")).size(12.5)).wrap());
                }
            });
        });
        ui.add_space(8.0);
    }
}

#[allow(dead_code)]
fn unused(_: &Value) {}
