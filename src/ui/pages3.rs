//! Logiciels : panneau Gaming (réglages, pilotes graphiques, carte mère) et recherche winget.

use eframe::egui::{self, Align, Layout, RichText, Ui, vec2};

use super::theme::{self, p};
use super::widgets::{self as w, Kind, Size, Tone};
use super::{App, Msg};
use crate::gaming;
use crate::util::{self, Level};

impl App {
    // ════════════════════ GAMING ════════════════════
    pub(super) fn gaming_panel(&mut self, ui: &mut Ui) {
        let pal = p();
        let busy = self.busy > 0;

        // ── Réglages Windows ──
        w::section(ui, "Optimisations gaming", None);
        let mut toggle = None;
        w::list(ui, |ui| {
            for (i, t) in gaming::TWEAKS.iter().enumerate() {
                let resp = w::row(ui, i == 0, true, |ui| {
                    const ROW_H: f32 = 40.0;
                    w::check_mark_h(ui, self.tweak_sel.contains(t.id), ROW_H);
                    let wd = (ui.available_width() - 230.0).max(120.0);
                    ui.allocate_ui_with_layout(vec2(wd, ROW_H), Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(RichText::new(t.title).font(theme::semibold(14.0)));
                        ui.add(egui::Label::new(RichText::new(t.desc).size(12.5).color(pal.muted)).wrap());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        match self.tweaks.as_ref().and_then(|v| v.iter().find(|(id, _)| *id == t.id)) {
                            Some((_, true)) => w::tag(ui, "Actif", Tone::Ok),
                            Some((_, false)) => w::tag(ui, "Inactif", Tone::Neutral),
                            None => w::tag(ui, "…", Tone::Neutral),
                        };
                        if t.reboot {
                            w::tag(ui, "Redémarrage", Tone::Warn);
                        }
                    });
                });
                if resp.clicked() {
                    toggle = Some(t.id);
                }
            }
        });
        if let Some(id) = toggle {
            if !self.tweak_sel.remove(id) {
                self.tweak_sel.insert(id);
            }
        }
        ui.add_space(10.0);
        let mut action: Option<bool> = None;
        ui.horizontal(|ui| {
            let n = self.tweak_sel.len();
            let can = !busy && n > 0;
            if ui.add_enabled_ui(can, |ui| w::button(ui, Kind::Primary, Size::Sm, Some("zap"), &format!("Appliquer ({n})"))).inner.on_disabled_hover_text(if busy { w::BUSY_TIP } else { "Cochez au moins un réglage." }).clicked() {
                action = Some(true);
            }
            if ui.add_enabled_ui(can, |ui| w::button(ui, Kind::Ghost, Size::Sm, Some("restore"), "Rétablir les réglages Windows")).inner.on_disabled_hover_text(if busy { w::BUSY_TIP } else { "Cochez au moins un réglage." }).clicked() {
                action = Some(false);
            }
        });
        if let Some(gaming) = action {
            let ids: Vec<&'static str> = gaming::TWEAKS.iter().filter(|t| self.tweak_sel.contains(t.id)).map(|t| t.id).collect();
            self.show_console();
            self.job(move |tx| {
                let ok = gaming::apply(&ids, gaming);
                let _ = tx.send(Msg::Tweaks(gaming::tweak_state()));
                let txt = if gaming { "Optimisations gaming appliquées" } else { "Réglages Windows rétablis" };
                let _ = tx.send(Msg::Toast(format!("{txt} : {ok}/{}.", ids.len()), if ok == ids.len() { Level::Success } else { Level::Warn }));
            });
        }
        w::note_text(ui, false, "Mode Jeu, enregistrement et souris s'appliquent au compte Windows ouvert. Le plan d'alimentation n'est pas coché d'office : il augmente la consommation.");

        // ── Pilotes graphiques ──
        w::section(ui, "Pilotes graphiques", None);
        let mut open: Option<String> = None;
        let mut copy: Option<String> = None;
        match &self.hw {
            None => w::empty_card(ui, "Détection des cartes graphiques…"),
            Some(hw) if hw.gpus.is_empty() => w::empty_card(ui, "Aucune carte graphique détectée."),
            Some(hw) => {
                w::list(ui, |ui| {
                    for (i, g) in hw.gpus.iter().enumerate() {
                        w::row(ui, i == 0, false, |ui| {
                            w::tool_ic(ui, "gpu", 40.0);
                            let ver = match (g.vendor, gaming::nvidia_version(&g.driver)) {
                                ("nvidia", Some(v)) => format!("Pilote {v} ({})", g.driver),
                                _ => format!("Pilote {}", g.driver),
                            };
                            let date = if g.date.is_empty() { String::new() } else { format!(" · du {}", gaming::fr_date(&g.date)) };
                            w::row_text(ui, 330.0, RichText::new(&g.name).font(theme::semibold(14.0)), Some(RichText::new(format!("{ver}{date}")).size(12.5).color(pal.muted)));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if w::button(ui, Kind::Primary, Size::Sm, Some("external"), "Mettre à jour").on_hover_text(gaming::driver_page(g.vendor)).clicked() {
                                    open = Some(gaming::driver_page(g.vendor).to_string());
                                }
                                if g.age_days > 180 {
                                    w::tag(ui, &format!("{} mois", g.age_days / 30), Tone::Warn).on_hover_text("Pilote de plus de 6 mois : une mise à jour est conseillée pour les jeux récents.");
                                } else if !g.date.is_empty() {
                                    w::tag(ui, "Récent", Tone::Ok);
                                }
                            });
                        });
                    }
                });
            }
        }
        w::note_text(ui, false, "NVIDIA : l'application NVIDIA installe et tient le pilote à jour. AMD et Intel : l'outil de détection automatique de la page choisit le bon pilote. En cas de problème d'affichage, désinstallez d'abord l'ancien pilote avec Display Driver Uninstaller.");

        // ── Carte mère ──
        w::section(ui, "Carte mère et BIOS", None);
        match &self.hw {
            None => w::empty_card(ui, "Détection de la carte mère…"),
            Some(hw) => {
                let (label, url) = hw.support();
                w::list(ui, |ui| {
                    w::row(ui, true, false, |ui| {
                        w::tool_ic(ui, if hw.laptop { "pc" } else { "board" }, 40.0);
                        let bios = match (hw.bios.is_empty(), hw.bios_date.is_empty()) {
                            (false, false) => format!("BIOS {} du {}", hw.bios, gaming::fr_date(&hw.bios_date)),
                            (false, true) => format!("BIOS {}", hw.bios),
                            _ => "Version du BIOS inconnue".into(),
                        };
                        let title = if label.trim().is_empty() { "Modèle non communiqué par le fabricant".to_string() } else { label.clone() };
                        w::row_text(ui, 340.0, RichText::new(title).font(theme::semibold(14.0)), Some(RichText::new(bios).size(12.5).color(pal.muted)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if w::button(ui, Kind::Primary, Size::Sm, Some("external"), "Site du fabricant").on_hover_text(&url).clicked() {
                                open = Some(url.clone());
                            }
                            if w::button(ui, Kind::Ghost, Size::Sm, Some("copy"), "Copier le modèle").clicked() {
                                copy = Some(label.clone());
                            }
                        });
                    });
                });
            }
        }
        w::note_text(ui, false, "La page de support du fabricant propose les pilotes (puce, audio, réseau) et les mises à jour du BIOS. Ne mettez le BIOS à jour que si nécessaire, sur secteur, sans couper le PC.");
        if let Some(u) = open {
            util::open_url(&u);
        }
        if let Some(c) = copy {
            ui.ctx().copy_text(c);
            self.toast("Modèle copié.", Level::Success);
        }
    }

    // ════════════════════ RECHERCHE WINGET ════════════════════
    pub(super) fn winget_panel(&mut self, ui: &mut Ui) {
        let pal = p();
        w::section(ui, "Autres logiciels", Some("winget".into()));
        if crate::install::winget_exe().is_none() {
            w::empty_card(ui, "winget (gestionnaire de paquets de Windows) n'est pas présent sur ce PC : installez « App Installer » depuis le Microsoft Store pour rechercher d'autres logiciels.");
            return;
        }
        let searching = self.reading("winget-search");
        let mut go = false;
        ui.horizontal(|ui| {
            let r = w::input(ui, &mut self.wg_q, "Nom du logiciel (ex. 7-Zip, Notepad++, Zoom)", false, 360.0);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            let label = if searching { "Recherche…" } else { "Rechercher" };
            if ui.add_enabled_ui(!searching, |ui| w::button(ui, Kind::Ghost, Size::Sm, Some("search"), label)).inner.clicked() {
                go = true;
            }
        });
        if go && !searching {
            let q = self.wg_q.clone();
            self.wg_hits = None;
            self.read("winget-search", move |tx| {
                let _ = tx.send(Msg::WingetHits(crate::install::winget_search(&q)));
            });
        }
        ui.add_space(8.0);
        let busy = self.busy > 0;
        let mut install: Option<crate::install::WingetHit> = None;
        match &self.wg_hits {
            None => {}
            Some(Err(e)) => w::empty_card(ui, &format!("Recherche impossible : {e}.")),
            Some(Ok(v)) if v.is_empty() => w::empty_card(ui, "Aucun logiciel trouvé."),
            Some(Ok(v)) => {
                w::list(ui, |ui| {
                    for (i, h) in v.iter().enumerate() {
                        w::row(ui, i == 0, false, |ui| {
                            w::tool_ic(ui, "box", 36.0);
                            w::row_text(ui, 300.0, RichText::new(&h.name).font(theme::semibold(14.0)), Some(RichText::new(format!("{} · {}", h.id, h.version)).size(12.5).color(pal.muted)));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled_ui(!busy, |ui| w::button(ui, Kind::Ghost, Size::Sm, Some("download"), "Installer")).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                                    install = Some(h.clone());
                                }
                                w::status_text(ui, &format!("winget:{}", h.id), "");
                            });
                        });
                    }
                });
            }
        }
        if let Some(h) = install {
            self.show_console();
            self.job(move |tx| {
                let ok = crate::install::winget_install_hit(&h);
                let _ = tx.send(Msg::Toast(format!("{} : {}", h.name, if ok { "installé." } else { "échec — voir le journal." }), if ok { Level::Success } else { Level::Error }));
            });
        }
        w::note_text(ui, false, "Recherche dans le dépôt officiel winget de Microsoft. L'installation est silencieuse ; vérifiez l'éditeur (colonne identifiant) avant d'installer.");
    }
}
