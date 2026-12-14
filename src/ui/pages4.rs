//! Fiche d'intervention.

use eframe::egui::{self, Align, Layout, Margin, RichText, Ui, vec2};

use super::theme::{self, p};
use super::widgets::{self as w, Kind, Size, Tone};
use super::{App, Msg};
use crate::intervention as iv;
use crate::util::{self, Level};

impl App {
    pub(super) fn page_interv(&mut self, ui: &mut Ui) {
        let pal = p();
        w::page_head(
            ui,
            "Fiche d'intervention",
            "Renseignez le client avant de commencer : chaque action réalisée ensuite dans RGA Tools (installations, nettoyage, réparations, diagnostics) est notée automatiquement, puis la fiche se génère pour le client.",
            |_| {},
        );
        match iv::current() {
            None => self.interv_start(ui),
            Some(cur) => self.interv_current(ui, &cur),
        }

        // ── Historique ──
        let hist = self.iv_hist.clone().unwrap_or_default();
        w::section(ui, "Interventions terminées", Some(hist.len().to_string()));
        if hist.is_empty() {
            w::empty_card(ui, "Aucune intervention terminée pour l'instant.");
            return;
        }
        let mut open: Option<iv::Intervention> = None;
        w::list(ui, |ui| {
            for (i, it) in hist.iter().take(30).enumerate() {
                w::row(ui, i == 0, false, |ui| {
                    w::tool_ic(ui, "file", 36.0);
                    let date = it.started_at().map(|d| d.format("%d/%m/%Y à %H:%M").to_string()).unwrap_or_default();
                    let ticket = if it.ticket.is_empty() { String::new() } else { format!(" · dossier {}", it.ticket) };
                    let sub = format!("{date} · {} · {} action(s){ticket} · {}", it.duration(), it.entries.len(), it.pc);
                    w::row_text(ui, 170.0, RichText::new(it.title()).font(theme::semibold(14.0)), Some(RichText::new(sub).size(12.5).color(pal.muted)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if w::button(ui, Kind::Ghost, Size::Sm, Some("external"), "Ouvrir la fiche").clicked() {
                            open = Some(it.clone());
                        }
                    });
                });
            }
        });
        if let Some(it) = open {
            self.read("iv-open", move |tx| match iv::export(&it) {
                Ok(f) => util::open_path(&f),
                Err(e) => {
                    let _ = tx.send(Msg::Toast(format!("Fiche non générée : {e}"), Level::Error));
                }
            });
        }
    }

    fn interv_start(&mut self, ui: &mut Ui) {
        let mut go = false;
        w::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Nouvelle intervention").font(theme::semibold(15.0)));
            ui.add_space(10.0);
            let fw = ((ui.available_width() - 24.0) / 3.0).max(180.0);
            let mut enter = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for (val, hint) in [(&mut self.iv_client, "Client (nom ou société)"), (&mut self.iv_ticket, "N° de dossier (facultatif)"), (&mut self.settings.tech, "Technicien")] {
                    ui.allocate_ui_with_layout(vec2(fw, 50.0), Layout::top_down(Align::Min), |ui| {
                        let r = w::input(ui, val, hint, false, fw);
                        enter |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    });
                }
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let ok = !self.iv_client.trim().is_empty();
                if ui.add_enabled_ui(ok, |ui| w::button(ui, Kind::Primary, Size::Md, Some("play"), "Démarrer l'intervention")).inner.on_disabled_hover_text("Indiquez le nom du client.").clicked() || (enter && ok) {
                    go = true;
                }
                ui.label(RichText::new("Le nom du technicien est retenu pour les prochaines fois.").size(12.5).color(p().muted));
            });
        });
        if go {
            self.settings.save();
            iv::start(&self.iv_client, &self.iv_ticket, &self.settings.tech);
            self.iv_client.clear();
            self.iv_ticket.clear();
            self.toast("Intervention démarrée : les actions sont notées automatiquement.", Level::Success);
        }
    }

    fn interv_current(&mut self, ui: &mut Ui, cur: &iv::Intervention) {
        let pal = p();
        // ── En-tête : client, durée, actions ──
        let mut finish = false;
        let mut preview = false;
        w::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                w::tool_ic(ui, "clock", 44.0);
                let start = cur.started_at().map(|d| d.format("%H:%M").to_string()).unwrap_or_default();
                let mut sub = format!("Démarrée à {start} · {} · {}", cur.duration(), cur.pc);
                if !cur.ticket.is_empty() {
                    sub = format!("Dossier {} · {sub}", cur.ticket);
                }
                if !cur.tech.is_empty() {
                    sub.push_str(&format!(" · {}", cur.tech));
                }
                w::row_text(ui, 420.0, RichText::new(cur.title()).font(theme::semibold(17.0)), Some(RichText::new(sub).size(12.5).color(pal.muted)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if w::button(ui, Kind::Primary, Size::Md, Some("check"), "Terminer et générer la fiche").clicked() {
                        finish = true;
                    }
                    if w::button(ui, Kind::Ghost, Size::Md, Some("eye"), "Aperçu").on_hover_text("Génère la fiche sans terminer l'intervention").clicked() {
                        preview = true;
                    }
                });
            });
        });
        if preview {
            let it = cur.clone();
            self.read("iv-open", move |tx| match iv::export(&it) {
                Ok(f) => util::open_path(&f),
                Err(e) => {
                    let _ = tx.send(Msg::Toast(format!("Fiche non générée : {e}"), Level::Error));
                }
            });
        }
        if finish {
            self.read("iv-finish", |tx| {
                match iv::finish() {
                    Some(f) => {
                        util::open_path(&f);
                        let _ = tx.send(Msg::Toast(format!("Fiche enregistrée : {}", f.display()), Level::Success));
                    }
                    None => {
                        let _ = tx.send(Msg::Toast("Fiche non générée — voir le journal.".into(), Level::Error));
                    }
                }
                let _ = tx.send(Msg::IvHist(iv::list().into_iter().filter(|i| i.ended.is_some()).collect()));
            });
        }

        // ── Notes ──
        w::section(ui, "Observations et conseils au client", None);
        let mut notes = cur.notes.clone();
        let changed = egui::Frame::new()
            .fill(pal.bg)
            .stroke(egui::Stroke::new(1.0, pal.border))
            .corner_radius(8)
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut notes)
                        .hint_text("Ex. : disque dur à surveiller, sauvegarde conseillée, mot de passe WiFi noté au dos…")
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .frame(egui::Frame::NONE)
                        .font(egui::FontId::proportional(14.0)),
                )
                .changed()
            })
            .inner;
        if changed {
            iv::edit(|i| i.notes = notes);
        }

        // ── Journal ──
        let (ok, warn, err) = cur.entries.iter().fold((0, 0, 0), |(a, b, c), e| match e.level.as_str() {
            "ok" => (a + 1, b, c),
            "warn" => (a, b + 1, c),
            _ => (a, b, c + 1),
        });
        w::section(ui, "Actions notées", Some(cur.entries.len().to_string()));
        if cur.entries.is_empty() {
            w::empty_card(ui, "Aucune action pour l'instant. Installez des logiciels, lancez un nettoyage ou un diagnostic : chaque résultat apparaîtra ici.");
        } else {
            ui.horizontal(|ui| {
                w::tag(ui, &format!("{ok} réalisée(s)"), Tone::Ok);
                if warn > 0 {
                    w::tag(ui, &format!("{warn} à noter"), Tone::Warn);
                }
                if err > 0 {
                    w::tag(ui, &format!("{err} échec(s)"), Tone::Err);
                }
            });
            ui.add_space(8.0);
            w::list(ui, |ui| {
                for (i, e) in cur.entries.iter().rev().take(200).enumerate() {
                    w::row(ui, i == 0, false, |ui| {
                        let t = chrono::DateTime::parse_from_rfc3339(&e.t).map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default();
                        ui.label(RichText::new(t).font(egui::FontId::monospace(12.5)).color(pal.muted));
                        let (txt, tone) = match e.level.as_str() {
                            "ok" => ("Fait", Tone::Ok),
                            "warn" => ("À noter", Tone::Warn),
                            _ => ("Échec", Tone::Err),
                        };
                        w::tag(ui, txt, tone);
                        ui.add(egui::Label::new(RichText::new(&e.text).size(13.5)).wrap());
                    });
                }
            });
        }
        // ── Avant / après ──
        if let Some(rows) = cur.compare() {
            w::section(ui, "Avant / après", None);
            w::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::Grid::new("iv-cmp").num_columns(4).spacing(vec2(28.0, 9.0)).show(ui, |ui| {
                    ui.label("");
                    ui.label(RichText::new("AVANT").size(11.5).color(pal.muted));
                    ui.label(RichText::new("APRÈS").size(11.5).color(pal.muted));
                    ui.label("");
                    ui.end_row();
                    for r in &rows {
                        ui.label(RichText::new(r.label).color(pal.muted));
                        ui.label(&r.before);
                        ui.label(RichText::new(&r.after).strong());
                        match r.trend {
                            1 => w::tag(ui, "▲ mieux", Tone::Ok),
                            -1 => w::tag(ui, "▼ moins bien", Tone::Err),
                            _ => w::tag(ui, "= stable", Tone::Neutral),
                        };
                        ui.end_row();
                    }
                    if cur.freed_mb > 0 {
                        ui.label(RichText::new("Espace libéré par le nettoyage").color(pal.muted));
                        ui.label("");
                        ui.label(RichText::new(iv::fmt_mb(cur.freed_mb)).strong());
                        ui.end_row();
                    }
                });
            });
        } else if cur.diags.len() == 1 {
            w::note_text(ui, false, "Lancez un second diagnostic en fin d'intervention : la fiche comparera les deux (note, températures, espace libre…).");
        }
        if !cur.diags.is_empty() {
            w::section(ui, "Diagnostics joints", Some(cur.diags.len().to_string()));
            w::list(ui, |ui| {
                for (i, d) in cur.diags.iter().enumerate() {
                    w::row(ui, i == 0, false, |ui| {
                        w::tool_ic(ui, "stetho", 36.0);
                        let name = std::path::Path::new(&d.file).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        w::row_text(ui, 120.0, RichText::new(format!("{} — {}/100", d.profile, d.score)).font(theme::semibold(14.0)), Some(RichText::new(name).size(12.5).color(pal.muted)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if w::button(ui, Kind::Ghost, Size::Sm, Some("external"), "Ouvrir").clicked() {
                                util::open_path(std::path::Path::new(&d.file));
                            }
                        });
                    });
                }
            });
        }
    }
}
