//! Pages : outils de test, logiciels, Office, extensions, nettoyage, réseau & comptes,
//! optimisation, licences, paramètres.

use eframe::egui::{self, Align, Color32, Layout, Margin, RichText, Ui, vec2};

use super::theme::{self, p};
use super::widgets::{self as w, Kind, Size, Tone};
use super::{App, Msg, Page, UpdState};
use crate::actions;
use crate::catalog::{self, Tool, ToolKind};
use crate::util::{self, Level};

impl App {
    // ════════════════════ OUTILS TIERS ════════════════════
    fn tool_grid(&mut self, ui: &mut Ui, list: &'static [Tool], prefix: &'static str) {
        let pal = p();
        let mut run: Option<&'static str> = None;
        w::grid(ui, prefix, 340.0, 12.0, list.len(), |ui, i, h| {
            let t = &list[i];
            let mut nat = 0.0;
            w::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let top = ui.min_rect().top();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    w::tool_ic(ui, if t.icon.is_empty() { "wrench" } else { t.icon }, 40.0);
                    w::row_text(ui, 0.0, RichText::new(t.name).font(theme::semibold(14.5)), Some(RichText::new(t.desc).size(12.5).color(pal.muted)));
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let scope = format!("{prefix}:{}", t.id);
                    let label = match t.kind {
                        ToolKind::Download | ToolKind::Zip => "Télécharger et lancer",
                        ToolKind::Url => "Ouvrir le site",
                        ToolKind::Memtest => "Planifier le test",
                        ToolKind::Defender => t.action,
                    };
                    let ic = match t.kind {
                        ToolKind::Url => "external",
                        ToolKind::Defender | ToolKind::Memtest => "play",
                        _ => "download",
                    };
                    let kind = if t.kind == ToolKind::Url { Kind::Ghost } else { Kind::Primary };
                    let sw = ui.available_width() - 210.0;
                    ui.allocate_ui_with_layout(vec2(sw.max(60.0), 20.0), Layout::left_to_right(Align::Center), |ui| w::status_text(ui, &scope, ""));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if w::button(ui, kind, Size::Sm, Some(ic), label).clicked() {
                            run = Some(t.id);
                        }
                    });
                });
                w::mini_bar(ui, &format!("{prefix}:{}", t.id));
                nat = ui.min_rect().bottom() - top;
                ui.expand_to_include_y(top + h);
            });
            nat
        });
        if let Some(id) = run {
            self.run_tool(prefix, id, false);
        }
    }

    pub(super) fn page_tools(&mut self, ui: &mut Ui) {
        w::page_head(ui, "Outils de test", "Logiciels de référence pour aller plus loin : stress-tests, sondes détaillées, santé des disques et de la mémoire.", |_| {});
        self.tool_grid(ui, catalog::DIAG_TOOLS, "diag");
    }

    pub(super) fn page_clean(&mut self, ui: &mut Ui) {
        w::page_head(ui, "Nettoyage", "Suppression des virus, adwares et logiciels indésirables.", |_| {});
        self.tool_grid(ui, catalog::CLEANERS, "clean");
    }

    // ════════════════════ LOGICIELS ════════════════════
    pub(super) fn page_soft(&mut self, ui: &mut Ui) {
        let pal = p();
        let n = self.soft.len();
        let mut ess = false;
        w::page_head(ui, "Logiciels", "Téléchargement depuis les sites officiels (winget en secours) et installation silencieuse, vérifiée une fois terminée. Cliquez sur une carte pour la sélectionner.", |ui| {
            if n == 0 && w::ghost(ui, "check", "Sélectionner les essentiels").clicked() {
                ess = true;
            }
        });
        if ess {
            self.soft.extend(catalog::programs().iter().filter(|p| p.group == "essentiels").map(|p| p.id));
        }
        for g in &catalog::current().groups {
            let (group, title) = (g.id, g.title);
            let progs: Vec<&'static catalog::Program> = catalog::programs().iter().filter(|p| p.group == group).collect();
            if progs.is_empty() {
                continue;
            }
            w::section(ui, title, Some(progs.len().to_string()));
            let mut toggle = None;
            w::grid(ui, group, 260.0, 12.0, progs.len(), |ui, i, h| {
                let pr = progs[i];
                let sel = self.soft.contains(pr.id);
                let (resp, nat) = w::card_click(ui, sel, false, h, 16, |ui| {
                    let head_top = ui.cursor().top();
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        let (col, ini) = (pr.color, pr.initials);
                        let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 10, Color32::from_rgb((col >> 16) as u8, (col >> 8) as u8, col as u8));
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, ini, theme::bold(15.0), Color32::WHITE);
                        w::row_text(ui, 30.0, RichText::new(pr.name).font(theme::semibold(14.5)), Some(RichText::new(pr.desc).size(12.5).color(pal.muted)));
                        w::check_mark(ui, sel);
                    });
                    // En-tête de hauteur fixe (description sur 2 lignes) : la ligne d'état reste alignée d'une carte à l'autre.
                    let used = ui.cursor().top() - head_top;
                    ui.add_space(14.0 + (44.0 - used).max(0.0));
                    ui.horizontal(|ui| {
                        let scope = format!("soft:{}", pr.id);
                        ui.allocate_ui_with_layout(vec2(ui.available_width() - 100.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                            // État de la session d'installation en cours, sinon état réel du PC.
                            let st = self.soft_state.as_ref().map(|m| m.get(pr.id));
                            match st {
                                Some(Some(f)) => {
                                    let v = if f.version.is_empty() { String::new() } else { format!(" · {}", f.version) };
                                    w::status_text_c(ui, &scope, &format!("Déjà installé{v}"), theme::OK).on_hover_text(format!("Trouvé dans les applications installées : {}", f.name));
                                }
                                Some(None) => {
                                    w::status_text(ui, &scope, "Non installé");
                                }
                                None => {
                                    w::status_text(ui, &scope, "");
                                }
                            }
                        });
                        if pr.x64 != pr.x86 {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let mut x86 = self.arch_x86.contains(pr.id);
                                if w::seg(ui, &mut x86, &[(false, "x64"), (true, "x86")], false) {
                                    if x86 {
                                        self.arch_x86.insert(pr.id);
                                    } else {
                                        self.arch_x86.remove(pr.id);
                                    }
                                }
                            });
                        }
                    });
                    w::mini_bar(ui, &format!("soft:{}", pr.id));
                });
                if resp.clicked() {
                    toggle = Some(pr.id);
                }
                nat
            });
            if let Some(id) = toggle {
                if !self.soft.remove(id) {
                    self.soft.insert(id);
                }
            }
            if group == "gaming" {
                self.gaming_panel(ui);
            }
        }
        self.winget_panel(ui);
    }

    pub(super) fn soft_install_selected(&mut self) {
        if self.soft.is_empty() {
            self.toast("Sélectionnez au moins un logiciel.", Level::Warn);
        } else {
            let items: Vec<(String, bool)> = catalog::programs().iter().filter(|p| self.soft.contains(p.id)).map(|p| (p.id.to_string(), self.arch_x86.contains(p.id))).collect();
            self.show_console();
            self.job(move |tx| {
                let ok = actions::soft_install(&items);
                let n = items.len();
                let msg = if ok == n { format!("{ok}/{n} logiciel(s) installé(s) et vérifié(s).") } else { format!("{ok}/{n} logiciel(s) installé(s) — les autres sont marqués en rouge ou orange, détails dans le journal.") };
                let _ = tx.send(Msg::Toast(msg, if ok == n { Level::Success } else { Level::Warn }));
                let _ = tx.send(Msg::SoftState(crate::install::installed_map()));
            });
        }
    }

    pub(super) fn net_run_selected(&mut self) {
        if self.net.is_empty() {
            self.toast("Sélectionnez au moins une commande.", Level::Warn);
        } else {
            let ids: Vec<&'static str> = catalog::NET_FIXES.iter().filter(|f| self.net.contains(f.id)).map(|f| f.id).collect();
            self.show_console();
            self.job(move |tx| {
                actions::net_fix(&ids);
                let _ = tx.send(Msg::Toast("Corrections réseau appliquées.".into(), Level::Success));
            });
        }
    }

    // ════════════════════ OFFICE ════════════════════
    pub(super) fn page_office(&mut self, ui: &mut Ui) {
        let pal = p();
        let busy = self.busy > 0;
        w::page_head(ui, "Microsoft Office", "Installation de Professional Plus via l'Office Deployment Tool officiel de Microsoft.", |_| {});
        w::section(ui, "Version", None);
        let mut pick = None;
        w::grid(ui, "office", 260.0, 12.0, catalog::OFFICE.len(), |ui, i, h| {
            let o = &catalog::OFFICE[i];
            let sel = self.office == Some(o.id);
            let (resp, nat) = w::card_click(ui, sel, false, h, 16, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 10, Color32::from_rgb(0xd8, 0x3b, 0x01));
                    let ini: String = o.name.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, ini, theme::bold(15.0), Color32::WHITE);
                    w::row_text(ui, 30.0, RichText::new(o.name).font(theme::semibold(14.5)), Some(RichText::new(o.note).size(12.5).color(pal.muted)));
                    w::check_mark(ui, sel);
                });
            });
            if resp.clicked() {
                pick = Some(o.id);
            }
            nat
        });
        if pick.is_some() {
            self.office = pick;
        }
        w::section(ui, "Options", None);
        let mut go = false;
        w::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                ui.vertical(|ui| {
                    w::field_label(ui, "Architecture");
                    ui.add_space(3.0);
                    w::seg(ui, &mut self.office_x86, &[(false, "64 bits"), (true, "32 bits")], true);
                });
                ui.vertical(|ui| {
                    w::field_label(ui, "Langue");
                    let cur = catalog::OFFICE_LANGS.iter().find(|l| l.0 == self.office_lang).map(|l| l.1).unwrap_or("Français");
                    egui::ComboBox::from_id_salt("office-lang").selected_text(cur).width(150.0).height(300.0).show_ui(ui, |ui| {
                        for (code, name) in catalog::OFFICE_LANGS {
                            ui.selectable_value(&mut self.office_lang, *code, *name);
                        }
                    });
                });
                ui.vertical(|ui| {
                    w::field_label(ui, "Clé produit (facultatif — MAK / Retail)");
                    w::input(ui, &mut self.office_key, "XXXXX-XXXXX-XXXXX-XXXXX-XXXXX", true, 330.0);
                });
                ui.vertical(|ui| {
                    ui.add_space(20.0);
                    if ui.add_enabled_ui(!busy, |ui| w::primary(ui, "download", "Installer Office")).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                        go = true;
                    }
                });
            });
            w::note_text(ui, false, "Office est téléchargé depuis les serveurs Microsoft (10 à 30 min selon la connexion). Sans clé, Office s'installe non activé : renseignez la clé de la licence ici ou plus tard dans Licences.");
        });
        if go {
            match self.office {
                None => self.toast("Sélectionnez une version d'Office.", Level::Warn),
                Some(id) => {
                    let (x86, key, lang) = (self.office_x86, self.office_key.clone(), self.office_lang);
                    self.show_console();
                    self.job(move |tx| {
                        let ok = actions::office_install(id, x86, &key, lang);
                        let _ = tx.send(Msg::Toast(
                            if ok { "Office installé.".into() } else { "Installation Office non terminée — voir le journal.".into() },
                            if ok { Level::Success } else { Level::Warn },
                        ));
                    });
                }
            }
        }
        w::section(ui, "Désinstallation", None);
        let mut scrub = false;
        w::card(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                w::tool_ic(ui, "trash", 40.0);
                w::row_text(
                    ui,
                    0.0,
                    RichText::new("Supprimer complètement Office").font(theme::semibold(14.5)),
                    Some(RichText::new("Télécharge et lance l'assistant officiel Microsoft (SetupProd_OffScrub), qui remplace o15-ctrremove.").size(12.5).color(pal.muted)),
                );
            });
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(vec2(ui.available_width() - 200.0, 20.0), Layout::left_to_right(Align::Center), |ui| w::status_text(ui, "office:offscrub", ""));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if w::button(ui, Kind::Danger, Size::Sm, Some("download"), "Télécharger et lancer").clicked() {
                        scrub = true;
                    }
                });
            });
            w::mini_bar(ui, "office:offscrub");
        });
        if scrub {
            self.show_console();
            self.bg(|_| actions::office_offscrub());
        }
    }

    // ════════════════════ EXTENSIONS ════════════════════
    pub(super) fn page_ext(&mut self, ui: &mut Ui) {
        let pal = p();
        w::page_head(ui, "Extensions", "Ouvre directement la page d'Adblock Plus dans le navigateur concerné, et la page de recherche RGA Informatique.", |_| {});
        w::section(ui, "Recherche RGA Informatique", None);
        let mut copied = false;
        w::list(ui, |ui| {
            w::row(ui, true, false, |ui| {
                w::tool_ic(ui, "search", 40.0);
                w::row_text(
                    ui,
                    330.0,
                    RichText::new("Page de recherche RGA Informatique").font(theme::semibold(14.0)),
                    Some(RichText::new("rgainformatique.com/recherche.html — à définir comme page d'accueil du navigateur").size(12.5).color(pal.muted)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if w::button(ui, Kind::Primary, Size::Sm, Some("external"), "Ouvrir la page").clicked() {
                        util::open_url(catalog::RGA_SEARCH_URL);
                    }
                    if w::button(ui, Kind::Ghost, Size::Sm, Some("copy"), "Copier le lien").clicked() {
                        ui.ctx().copy_text(catalog::RGA_SEARCH_URL.to_string());
                        copied = true;
                    }
                });
            });
        });
        if copied {
            self.toast("Lien copié : collez-le dans les paramètres de page d'accueil du navigateur.", Level::Success);
        }
        w::section(ui, "Adblock Plus", None);
        w::list(ui, |ui| {
            for (i, x) in catalog::EXTENSIONS.iter().enumerate() {
                w::row(ui, i == 0, false, |ui| {
                    w::tool_ic(ui, "globe", 40.0);
                    let host = x.url.split('/').nth(2).unwrap_or("");
                    w::row_text(ui, 170.0, RichText::new(format!("Adblock Plus — {}", x.name)).font(theme::semibold(14.0)), Some(RichText::new(host).size(12.5).color(pal.muted)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if w::button(ui, Kind::Ghost, Size::Sm, Some("external"), "Ouvrir la page").clicked() {
                            actions::browser_open(x.exe, x.url);
                        }
                    });
                });
            }
        });
    }

    // ════════════════════ RÉSEAU & COMPTES ════════════════════
    pub(super) fn page_utils(&mut self, ui: &mut Ui) {
        let pal = p();
        w::page_head(ui, "Réseau & comptes", "Test et réparation de la connexion, profils WiFi et identifiants enregistrés.", |_| {});
        // Onglets
        egui::Frame::new().fill(pal.surface).stroke(egui::Stroke::new(1.0, pal.border)).corner_radius(10).inner_margin(4).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (k, (l, ic)) in [("Réseau", "globe"), ("WiFi", "wifi"), ("Outlook", "mail")].iter().enumerate() {
                    let on = self.utils_tab == k as u8;
                    let g = ui.painter().layout_no_wrap(l.to_string(), theme::semibold(13.0), Color32::PLACEHOLDER);
                    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 52.0, 32.0), egui::Sense::click());
                    if on {
                        ui.painter().rect_filled(r, 7, pal.surface3);
                    }
                    let col = if on || resp.hovered() { pal.text } else { pal.muted };
                    w::paint_icon(ui, ic, egui::pos2(r.left() + 22.0, r.center().y), 16.0, col);
                    ui.painter().galley(egui::pos2(r.left() + 38.0, r.center().y - g.size().y / 2.0), g, col);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.utils_tab = k as u8;
                    }
                }
            });
        });
        ui.add_space(16.0);
        match self.utils_tab {
            0 => self.tab_net(ui),
            1 => self.tab_wifi(ui),
            _ => self.tab_outlook(ui),
        }
    }

    fn tab_net(&mut self, ui: &mut Ui) {
        let pal = p();
        let mut test = false;
        w::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                w::tool_ic(ui, "pulse", 40.0);
                w::row_text(ui, 420.0, RichText::new("Test de connectivité").font(theme::semibold(14.5)), Some(RichText::new("Passerelle, accès Internet et résolution DNS.").size(12.5).color(pal.muted)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if ui.add_enabled_ui(!self.reading("net-test"), |ui| w::ghost(ui, "play", if self.reading("net-test") { "Test en cours…" } else { "Tester" })).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                        test = true;
                    }
                    if let Some(t) = &self.net_test {
                        w::tag(ui, if t.dns { "OK" } else { "Échec" }, if t.dns { Tone::Ok } else { Tone::Err });
                        w::tag(ui, "DNS", Tone::Neutral);
                        ping_tag(ui, Some(&t.internet));
                        w::tag(ui, "Internet", Tone::Neutral);
                        ping_tag(ui, t.gateway.as_ref());
                        w::tag(ui, "Passerelle", Tone::Neutral);
                    }
                });
            });
        });
        if test {
            self.show_console();
            self.read("net-test", |tx| {
                let r = actions::net_test();
                let _ = tx.send(Msg::NetTest(r));
            });
        }
        ui.add_space(12.0);
        let mut all = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Cochez les commandes à exécuter :").size(13.0).color(pal.muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.net.len() < catalog::NET_FIXES.len() && w::button(ui, Kind::Ghost, Size::Sm, Some("check"), "Tout sélectionner").clicked() {
                    all = true;
                }
            });
        });
        ui.add_space(4.0);
        if all {
            self.net.extend(catalog::NET_FIXES.iter().map(|f| f.id));
        }
        let mut toggle = None;
        w::list(ui, |ui| {
            for (i, f) in catalog::NET_FIXES.iter().enumerate() {
                let resp = w::row(ui, i == 0, true, |ui| {
                    // Hauteur du bloc commande + description, connue d'avance pour aligner case et étiquettes.
                    const ROW_H: f32 = 46.0;
                    w::check_mark_h(ui, self.net.contains(f.id), ROW_H);
                    let right = if f.reboot { 200.0 } else { 90.0 };
                    let wd = (ui.available_width() - right).max(100.0);
                    ui.allocate_ui_with_layout(vec2(wd, ROW_H), Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        egui::Frame::new().fill(pal.bg).stroke(egui::Stroke::new(1.0, pal.border)).corner_radius(5).inner_margin(Margin::symmetric(7, 2)).show(ui, |ui| {
                            ui.label(RichText::new(f.cmd).font(egui::FontId::monospace(12.5)).color(pal.text));
                        });
                        ui.add(egui::Label::new(RichText::new(f.desc).size(12.5).color(pal.muted)).wrap());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        w::status_text(ui, &format!("net:{}", f.id), "");
                        if f.reboot {
                            w::tag(ui, "Redémarrage", Tone::Warn);
                        }
                    });
                });
                if resp.clicked() {
                    toggle = Some(f.id);
                }
            }
        });
        if let Some(id) = toggle {
            if !self.net.remove(id) {
                self.net.insert(id);
            }
        }
        w::note(ui, true, |ui| {
            ui.add(egui::Label::new(RichText::new("Un redémarrage peut être nécessaire après la réinitialisation de Winsock, IPv4 ou IPv6. « ipconfig /release » coupe la connexion jusqu'au renouvellement.").size(13.0)).wrap());
        });
    }

    fn tab_wifi(&mut self, ui: &mut Ui) {
        let pal = p();
        let (mut list, mut exp, mut imp) = (false, false, false);
        ui.horizontal(|ui| {
            if w::primary(ui, "refresh", "Afficher les réseaux").clicked() {
                list = true;
            }
            if w::ghost(ui, "eye", if self.reveal { "Masquer les mots de passe" } else { "Révéler les mots de passe" }).clicked() {
                self.reveal = !self.reveal;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if w::ghost(ui, "download", "Importer").clicked() {
                    imp = true;
                }
                if w::ghost(ui, "upload", "Exporter (.xml)").clicked() {
                    exp = true;
                }
            });
        });
        ui.add_space(8.0);
        if list {
            self.wifi = Some(None);
            self.bg(|tx| {
                let _ = tx.send(Msg::Wifi(actions::wifi_list()));
            });
        }
        if exp {
            self.show_console();
            self.bg(|_| {
                actions::wifi_export();
            });
        }
        if imp {
            self.show_console();
            self.bg(|_| {
                actions::wifi_import();
            });
        }
        let mut copy: Option<String> = None;
        w::list(ui, |ui| match &self.wifi {
            None => w::empty(ui, "Cliquez sur « Afficher les réseaux » pour lister les profils enregistrés."),
            Some(None) => w::empty(ui, "Récupération des profils WiFi…"),
            Some(Some(v)) if v.is_empty() => w::empty(ui, "Aucun profil WiFi trouvé sur ce poste."),
            Some(Some(v)) => {
                for (i, wf) in v.iter().enumerate() {
                    w::row(ui, i == 0, false, |ui| {
                        w::tool_ic(ui, "wifi", 40.0);
                        w::row_text(ui, 260.0, RichText::new(&wf.ssid).font(theme::semibold(14.0)), Some(RichText::new(&wf.auth).size(12.5).color(pal.muted)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if wf.pass.is_empty() {
                                w::tag(ui, "Aucune clé", Tone::Neutral);
                            } else {
                                if w::icon_button(ui, "copy", "Copier").clicked() {
                                    copy = Some(wf.pass.clone());
                                }
                                let shown = if self.reveal { wf.pass.clone() } else { "•".repeat(wf.pass.chars().count().clamp(8, 16)) };
                                ui.label(RichText::new(shown).font(egui::FontId::monospace(13.0)).color(if self.reveal { pal.text } else { pal.muted }));
                            }
                        });
                    });
                }
            }
        });
        if let Some(pw) = copy {
            ui.ctx().copy_text(pw);
            self.toast("Mot de passe copié.", Level::Success);
        }
        w::note_text(ui, false, "L'export enregistre les profils avec leur clé en clair : conservez ces fichiers en lieu sûr. L'import les ajoute pour tous les utilisateurs du poste.");
    }

    fn tab_outlook(&mut self, ui: &mut Ui) {
        let pal = p();
        let mut list = false;
        ui.horizontal(|ui| {
            if w::primary(ui, "refresh", "Afficher les identifiants").clicked() {
                list = true;
            }
            if w::ghost(ui, "lock", "Gestionnaire d'identification Windows").clicked() {
                std::thread::spawn(actions::creds_manager);
            }
        });
        ui.add_space(8.0);
        if list {
            self.creds = Some(None);
            self.bg(|tx| {
                let _ = tx.send(Msg::Creds(actions::creds_list()));
            });
        }
        w::list(ui, |ui| match &self.creds {
            None => w::empty(ui, "Cliquez sur « Afficher les identifiants »."),
            Some(None) => w::empty(ui, "Lecture du gestionnaire d'identification…"),
            Some(Some(v)) if v.is_empty() => w::empty(ui, "Aucun identifiant enregistré. Ouvrez Outlook et connectez-vous pour qu'ils apparaissent."),
            Some(Some(v)) => {
                let mut v = v.clone();
                v.sort_by_key(|c| !c.outlook);
                for (i, c) in v.iter().enumerate() {
                    w::row(ui, i == 0, false, |ui| {
                        w::tool_ic(ui, if c.outlook { "mail" } else { "lock" }, 40.0);
                        w::row_text(
                            ui,
                            if c.outlook { 140.0 } else { 10.0 },
                            RichText::new(&c.target).font(theme::semibold(14.0)),
                            Some(RichText::new(format!("{} · {}", if c.user.is_empty() { "—" } else { &c.user }, c.kind)).size(12.5).color(pal.muted)),
                        );
                        if c.outlook {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                w::tag(ui, "Outlook / Office", Tone::Ok);
                            });
                        }
                    });
                }
            }
        });
        w::note_text(ui, false, "Liste les comptes Outlook / Exchange / Microsoft 365 du Gestionnaire d'identification Windows. Les mots de passe sont chiffrés par Windows (DPAPI) et ne sont pas affichés.");
    }

    // ════════════════════ OPTIMISATION ════════════════════
    pub(super) fn page_optim(&mut self, ui: &mut Ui) {
        let pal = p();
        let busy = self.busy > 0;
        w::page_head(ui, "Optimisation & réparation", "Nettoyage, réparation de Windows et réglages avancés.", |_| {});
        let cards: [(&str, &str, &str, &str, &str, &str, Kind); 5] = [
            ("restore", "restore", "Point de restauration", "Crée un point de restauration système avant toute modification importante.", "restore", "Créer", Kind::Ghost),
            ("temp", "broom", "Fichiers temporaires", "Vide les dossiers temporaires, le cache Windows Update, le cache Internet et la corbeille.", "trash", "Nettoyer", Kind::Primary),
            ("sfc", "shield", "Vérifier les fichiers système (SFC)", "Analyse et répare les fichiers système Windows corrompus. 5 à 15 minutes.", "play", "Lancer SFC", Kind::Primary),
            ("dism", "wrench", "Réparer l'image Windows (DISM)", "Restaure le magasin de composants depuis Windows Update. À lancer si SFC échoue. 10 à 30 minutes.", "play", "Lancer DISM", Kind::Primary),
            ("winutil", "zap", "Chris Titus Tech — WinUtil", "Outil open source tout-en-un : télémétrie, bloatwares, réglages de performance. S'ouvre dans PowerShell (connexion Internet requise).", "play", "Lancer WinUtil", Kind::Primary),
        ];
        let mut run: Option<&str> = None;
        w::grid(ui, "optim", 340.0, 12.0, cards.len(), |ui, i, h| {
            let (id, ic, title, desc, bic, btn, kind) = cards[i];
            let mut nat = 0.0;
            w::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let top = ui.min_rect().top();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    w::tool_ic(ui, ic, 40.0);
                    w::row_text(ui, 0.0, RichText::new(title).font(theme::semibold(14.5)), Some(RichText::new(desc).size(12.5).color(pal.muted)));
                });
                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled_ui(!busy || id == "winutil", |ui| w::button(ui, kind, Size::Sm, Some(bic), btn)).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                        run = Some(id);
                    }
                });
                nat = ui.min_rect().bottom() - top;
                ui.expand_to_include_y(top + h);
            });
            nat
        });
        if let Some(id) = run {
            self.show_console();
            match id {
                "winutil" => actions::winutil(),
                "restore" => self.job(|tx| {
                    let ok = actions::restore_point();
                    let _ = tx.send(Msg::Toast(if ok { "Point de restauration créé.".into() } else { "Point de restauration non créé — voir le journal.".into() }, Level::Info));
                    util::progress("global", 0, "Prêt");
                }),
                "temp" => self.job(|tx| {
                    let mb = actions::clean_temp();
                    let _ = tx.send(Msg::Toast(format!("{mb} Mo libérés."), Level::Success));
                    util::progress("global", 0, "Prêt");
                }),
                other => {
                    let w = other.to_string();
                    self.job(move |_| {
                        actions::repair(&w);
                        util::progress("global", 0, "Prêt");
                    });
                }
            }
        }
        w::note_text(ui, true, "Créez un point de restauration avant d'appliquer des réglages avec WinUtil. SFC et DISM nécessitent les droits administrateur.");
    }

    // ════════════════════ LICENCES ════════════════════
    pub(super) fn page_lic(&mut self, ui: &mut Ui) {
        let busy = self.busy > 0;
        let mut status = false;
        w::page_head(ui, "Licences", "Vérifiez l'état d'activation et installez les clés produit Windows et Office.", |ui| {
            if ui.add_enabled_ui(!self.reading("lic"), |ui| w::primary(ui, "refresh", if self.reading("lic") { "Vérification…" } else { "Vérifier le statut" })).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                status = true;
            }
            if w::ghost(ui, "settings", "Paramètres d'activation").clicked() {
                util::open_url("ms-settings:activation");
            }
        });
        if status {
            self.show_console();
            self.read("lic", |tx| {
                let _ = tx.send(Msg::Lic(actions::lic_status()));
            });
        }
        let (mut win, mut off) = (false, false);
        let lic = self.lic.clone();
        w::grid(ui, "lic", 380.0, 12.0, 2, |ui, i, h| {
            let mut nat = 0.0;
            w::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let top = ui.min_rect().top();
                ui.label(RichText::new(if i == 0 { "Windows" } else { "Office" }).font(theme::semibold(14.5)));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.vertical(|ui| {
                        w::field_label(ui, if i == 0 { "Clé produit Windows" } else { "Clé produit Office (MAK / Retail)" });
                        let wd = (ui.available_width() - 120.0).max(220.0);
                        let key = if i == 0 { &mut self.win_key } else { &mut self.off_key };
                        w::input(ui, key, "XXXXX-XXXXX-XXXXX-XXXXX-XXXXX", true, wd);
                    });
                    ui.vertical(|ui| {
                        ui.add_space(20.0);
                        if ui.add_enabled_ui(!busy, |ui| w::primary(ui, "key", "Activer")).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                            if i == 0 {
                                win = true;
                            } else {
                                off = true;
                            }
                        }
                    });
                });
                if let Some(l) = &lic {
                    let txt = if i == 0 {
                        if l.windows.is_empty() { "—".to_string() } else { l.windows.clone() }
                    } else {
                        l.office.clone().unwrap_or("Office (OSPP.VBS) introuvable sur ce poste.".into())
                    };
                    w::pre(ui, &txt);
                }
                nat = ui.min_rect().bottom() - top;
                ui.expand_to_include_y(top + h);
            });
            nat
        });
        if win {
            let k = self.win_key.clone();
            self.show_console();
            self.job(move |_| {
                actions::lic_windows_key(&k);
            });
        }
        if off {
            let k = self.off_key.clone();
            self.show_console();
            self.job(move |_| {
                actions::lic_office_key(&k);
            });
        }
        w::note_text(ui, false, "Utilise les outils Microsoft intégrés (slmgr pour Windows, OSPP pour Office). Une clé valide issue de la licence est nécessaire.");
    }

    // ════════════════════ PARAMÈTRES ════════════════════
    pub(super) fn page_settings(&mut self, ui: &mut Ui) {
        let pal = p();
        let busy = self.busy > 0;
        w::page_head(ui, "Paramètres", "Préférences de RGA Tools.", |_| {});
        let mut changed = false;
        let mut theme_change: Option<bool> = None;
        let (mut pawn, mut dump, mut reports) = (false, false, false);
        let mut share_toggled = false;
        w::list(ui, |ui| {
            let light = self.settings.light();
            w::row(ui, true, false, |ui| {
                w::tool_ic(ui, if light { "sun" } else { "moon" }, 40.0);
                w::row_text(ui, 160.0, RichText::new("Thème").font(theme::semibold(14.0)), Some(RichText::new("Apparence de l'application.").size(12.5).color(pal.muted)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut l = light;
                    if w::seg(ui, &mut l, &[(false, "Sombre"), (true, "Clair")], false) {
                        theme_change = Some(l);
                    }
                });
            });
            w::row(ui, false, false, |ui| {
                w::tool_ic(ui, "temp", 40.0);
                w::row_text(
                    ui,
                    160.0,
                    RichText::new("Limite de température").font(theme::semibold(14.0)),
                    Some(RichText::new("Interrompt les tests de charge si la température du processeur ou de la carte graphique dépasse cette valeur.").size(12.5).color(pal.muted)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = |t: u32| if t == 0 { "Désactivée".to_string() } else { format!("{t} °C") };
                    egui::ComboBox::from_id_salt("temp-limit").selected_text(label(self.settings.temp_limit)).width(120.0).show_ui(ui, |ui| {
                        for t in [80, 85, 90, 95, 100, 0] {
                            if ui.selectable_value(&mut self.settings.temp_limit, t, label(t)).changed() {
                                changed = true;
                            }
                        }
                    });
                });
            });
            let sw_row = |ui: &mut Ui, ic: &str, title: &str, sub: &str, v: &mut bool| -> bool {
                let mut ch = false;
                w::row(ui, false, false, |ui| {
                    w::tool_ic(ui, ic, 40.0);
                    w::row_text(ui, 70.0, RichText::new(title).font(theme::semibold(14.0)), Some(RichText::new(sub).size(12.5).color(pal.muted)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if w::switch(ui, v).changed() {
                            ch = true;
                        }
                    });
                });
                ch
            };
            changed |= sw_row(
                ui,
                "monitor",
                "Overlay pendant les tests",
                "Affiche températures et charge en haut à droite de l'écran, au-dessus de toutes les fenêtres, pendant les tests de charge.",
                &mut self.settings.overlay,
            );
            let sens = self.sens;
            w::row(ui, false, false, |ui| {
                w::tool_ic(ui, "temp", 40.0);
                w::row_text(
                    ui,
                    200.0,
                    RichText::new("Pilote de capteurs (PawnIO)").font(theme::semibold(14.0)),
                    Some(RichText::new("Pilote signé et open source utilisé par LibreHardwareMonitor pour lire la température et la consommation du processeur. À installer une fois par PC.").size(12.5).color(pal.muted)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| match sens {
                    None => {}
                    Some(actions::PawnIo::Running) => {
                        w::tag(ui, "Installé", Tone::Ok);
                    }
                    Some(s) => {
                        if ui.add_enabled_ui(!busy, |ui| w::button(ui, Kind::Primary, Size::Sm, Some("download"), "Installer")).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                            pawn = true;
                        }
                        w::tag(ui, if s == actions::PawnIo::Stopped { "Arrêté" } else { "Absent" }, Tone::Warn);
                    }
                });
            });
            w::row(ui, false, false, |ui| {
                w::tool_ic(ui, "list", 40.0);
                w::row_text(
                    ui,
                    170.0,
                    RichText::new("Relevé des capteurs").font(theme::semibold(14.0)),
                    Some(RichText::new("Enregistre la liste complète des capteurs détectés (processeur, pilote PawnIO, zones thermiques) dans un fichier texte. Utile quand une température n'apparaît pas.").size(12.5).color(pal.muted)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled_ui(!self.reading("dump"), |ui| w::button(ui, Kind::Ghost, Size::Sm, Some("list"), if self.reading("dump") { "Relevé en cours…" } else { "Créer le relevé" })).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                        dump = true;
                    }
                });
            });
            changed |= sw_row(ui, "gpu", "Ignorer le test 3D", "Utile sur les PC sans carte graphique compatible ou en bureau à distance.", &mut self.settings.skip_gpu);
            changed |= sw_row(ui, "cloud", "Vérifier les mises à jour au démarrage", "Propose automatiquement les nouvelles versions publiées sur GitHub.", &mut self.settings.auto_update);
            if sw_row(
                ui,
                "wifi",
                "QR code sur les rapports",
                "Ajoute au rapport un QR code pour l'ouvrir et l'imprimer depuis un smartphone connecté au même Wi-Fi, tant que RGA Tools est ouvert. Rien ne sort du réseau local.",
                &mut self.settings.share_qr,
            ) {
                changed = true;
                share_toggled = true;
            }
            w::row(ui, false, false, |ui| {
                w::tool_ic(ui, "folder", 40.0);
                w::row_text(ui, 170.0, RichText::new("Rapports de diagnostic").font(theme::semibold(14.0)), Some(RichText::new("Bureau\\Diagnostics RGA").size(12.5).color(pal.muted)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if w::button(ui, Kind::Ghost, Size::Sm, Some("folder"), "Ouvrir le dossier").clicked() {
                        reports = true;
                    }
                });
            });
        });
        if let Some(l) = theme_change {
            let ctx = ui.ctx().clone();
            self.set_theme(&ctx, l);
        }
        if changed {
            self.settings.save();
        }
        if share_toggled && self.settings.share_qr {
            std::thread::spawn(|| {
                crate::share::start();
            });
        }
        if pawn {
            self.install_pawnio(true);
        }
        if dump {
            self.read("dump", |tx| {
                if actions::sensors_dump().is_some() {
                    let _ = tx.send(Msg::Toast("Relevé des capteurs enregistré dans Diagnostics RGA.".into(), Level::Success));
                }
            });
        }
        if reports {
            let dir = util::reports_dir();
            if dir.exists() {
                util::open_path(&dir);
            } else {
                self.toast("Aucun rapport pour le moment.", Level::Info);
            }
        }

        // Mises à jour
        w::section(ui, "Mises à jour", None);
        self.update_card(ui);

        w::section(ui, "Raccourcis clavier", None);
        w::list(ui, |ui| {
            let keys: [(&str, &str); 7] = [
                ("Ctrl+1 … Ctrl+9, Ctrl+0", "Aller aux dix premières pages du menu (dans l'ordre)"),
                ("Ctrl+Tab / Ctrl+Maj+Tab", "Page suivante / précédente"),
                ("F5", "Actualiser la configuration, relancer l'analyse des journaux ou recharger les rapports"),
                ("Ctrl+I", "Fiche d'intervention"),
                ("Ctrl+J", "Afficher / masquer le journal"),
                ("Échap", "Fermer le journal ou annuler une confirmation"),
                ("Entrée", "Valider une confirmation ; lancer le diagnostic depuis le champ de description"),
            ];
            for (i, (k, d)) in keys.iter().enumerate() {
                w::row(ui, i == 0, false, |ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(210.0, 22.0), egui::Sense::hover());
                    ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, *k, egui::FontId::monospace(12.5), pal.text);
                    ui.add(egui::Label::new(RichText::new(*d).size(13.0).color(pal.muted)).wrap());
                });
            }
        });

        w::section(ui, "À propos", None);
        w::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                ui.add(w::img("bytes://logo-rga.png", w::LOGO_PNG).fit_to_exact_size(vec2(220.0, 110.0)).maintain_aspect_ratio(true));
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("RGA Tools v{}", util::VERSION)).font(theme::semibold(14.5)));
                    ui.add(
                        egui::Label::new(
                            RichText::new("Boîte à outils technicien de RGA Informatique : diagnostic matériel, monitoring, installation de logiciels et d'Office, nettoyage, réparation réseau et système.\nToutes les analyses sont réalisées localement ; aucune donnée n'est transmise hors du réseau local.")
                                .size(12.5)
                                .color(pal.muted),
                        )
                        .wrap(),
                    );
                });
            });
        });
    }

    fn update_card(&mut self, ui: &mut Ui) {
        let pal = p();
        let mode = crate::updater::mode();
        let flash = self.upd_flash.map(|t| t.elapsed().as_secs_f32()).filter(|t| *t < 1.6);
        let (mut check, mut dl, mut inst) = (false, false, false);
        let fr = egui::Frame::new()
            .fill(pal.surface)
            .stroke(egui::Stroke::new(if flash.is_some() { 2.0 } else { 1.0 }, if flash.is_some() { theme::RED } else { pal.border }))
            .corner_radius(12)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    w::tool_ic(ui, "cloud", 40.0);
                    let d = self.upd_data.clone();
                    ui.allocate_ui_with_layout(vec2((ui.available_width() - 300.0).max(240.0), 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(RichText::new(format!("RGA Tools v{}", util::VERSION)).font(theme::semibold(14.5)));
                            ui.label(RichText::new(format!("· version {}", mode.label())).size(12.5).color(pal.muted));
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let muted = |t: String| RichText::new(t).size(12.5).color(pal.muted);
                            match self.upd {
                                UpdState::Idle => {
                                    ui.label(muted("Les nouvelles versions sont publiées sur GitHub.".into()));
                                }
                                UpdState::Checking => {
                                    ui.label(muted("Recherche en cours…".into()));
                                }
                                UpdState::None => {
                                    w::tag(ui, "À jour", Tone::Ok);
                                    ui.label(muted(format!("Aucune version plus récente que {}.", util::VERSION)));
                                }
                                UpdState::Error => {
                                    w::tag(ui, "Erreur", Tone::Err);
                                    ui.label(muted(self.upd_error.clone()));
                                }
                                UpdState::Available => {
                                    let d = d.clone().unwrap_or_default();
                                    w::tag(ui, &format!("Version {} disponible", d.version), Tone::Warn);
                                    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(&d.published_at) {
                                        ui.label(muted(format!("publiée le {}", t.with_timezone(&chrono::Local).format("%d/%m/%Y"))));
                                    }
                                }
                                UpdState::Downloading => {
                                    ui.label(muted(format!("Téléchargement de la version {}…", d.clone().unwrap_or_default().version)));
                                    if self.upd_pct >= 0 {
                                        ui.label(RichText::new(format!("{} %", self.upd_pct)).font(theme::bold(12.5)));
                                    }
                                }
                                UpdState::Ready => {
                                    w::tag(ui, &format!("Version {} prête", d.clone().unwrap_or_default().version), Tone::Ok);
                                    ui.label(muted("RGA Tools va se fermer, se mettre à jour puis se relancer.".into()));
                                }
                            }
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.upd == UpdState::Ready {
                            if w::primary(ui, "restore", "Installer et redémarrer").clicked() {
                                inst = true;
                            }
                        } else {
                            if self.upd == UpdState::Available && mode != crate::updater::Mode::Dev && w::primary(ui, "download", "Télécharger").clicked() {
                                dl = true;
                            }
                            let can = !matches!(self.upd, UpdState::Checking | UpdState::Downloading);
                            if ui.add_enabled_ui(can, |ui| w::ghost(ui, "refresh", "Rechercher")).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                                check = true;
                            }
                        }
                    });
                });
                if self.upd == UpdState::Downloading {
                    ui.add_space(8.0);
                    w::bar(ui, Some(self.upd_pct.max(0) as f32), 8.0, ui.available_width());
                }
                if matches!(self.upd, UpdState::Available | UpdState::Ready) {
                    if let Some(d) = &self.upd_data {
                        if !d.notes.trim().is_empty() {
                            w::pre(ui, &d.notes.replace('\r', ""));
                        }
                    }
                }
            });
        if flash.is_some() {
            ui.scroll_to_rect(fr.response.rect, Some(Align::Center));
            ui.ctx().request_repaint();
        }
        if check {
            self.check_update();
        }
        if dl {
            self.download_update();
        }
        if inst {
            let ctx = ui.ctx().clone();
            self.install_update(&ctx);
        }
        let _ = Page::Settings;
    }
}

fn ping_tag(ui: &mut Ui, p: Option<&actions::Ping>) {
    match p {
        None => {
            w::tag(ui, "Absente", Tone::Err);
        }
        Some(p) if p.ms.is_none() => {
            w::tag(ui, "Injoignable", Tone::Err);
        }
        Some(p) => {
            let t = if p.loss > 0 { format!("{} ms · {} % perte", p.ms.unwrap(), p.loss) } else { format!("{} ms", p.ms.unwrap()) };
            w::tag(ui, &t, if p.loss > 0 { Tone::Warn } else { Tone::Ok });
        }
    }
}
