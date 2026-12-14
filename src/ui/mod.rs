//! Interface native egui : structure de la fenêtre (barre du haut, navigation, journal),
//! notifications, confirmations et tâches de fond.

pub mod icon_paths;
mod pages;
mod pages2;
mod pages3;
mod pages4;
pub mod theme;
pub mod widgets;

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, Layout, Margin, RichText, Sense, Stroke, Ui, vec2};
use serde_json::Value;

use crate::actions::{self, Cred, LicStatus, NetTest, PawnIo, Wifi};
use crate::diag::DiagResult;
use crate::events::Analysis;
use crate::report::ReportInfo;
use crate::settings::Settings;
use crate::sysinfo::SysInfo;
use crate::updater;
use crate::util::{self, Level};
use theme::p;
use widgets as w;

pub fn app_icon() -> egui::IconData {
    match image::load_from_memory(widgets::ICON_PNG) {
        Ok(img) => {
            let img = img.into_rgba8();
            let (width, height) = img.dimensions();
            egui::IconData { rgba: img.into_raw(), width, height }
        }
        Err(_) => egui::IconData::default(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    Diag,
    Monitor,
    Config,
    Events,
    Tools,
    Soft,
    Office,
    Ext,
    Clean,
    Utils,
    Optim,
    Lic,
    Settings,
    /// Fiche d'intervention (ouverte depuis la barre du haut ou Ctrl+I).
    Interv,
}

enum Nav {
    Item(Page, &'static str, &'static str),
    Sec(&'static str),
}

const NAV: &[Nav] = &[
    Nav::Item(Page::Home, "Accueil", "home"),
    Nav::Sec("Diagnostic"),
    Nav::Item(Page::Diag, "Diagnostic PC", "stetho"),
    Nav::Item(Page::Monitor, "Monitoring", "monitor"),
    Nav::Item(Page::Config, "Configuration PC", "pc"),
    Nav::Item(Page::Events, "Journaux Windows", "list"),
    Nav::Item(Page::Tools, "Outils de test", "pulse"),
    Nav::Sec("Installation"),
    Nav::Item(Page::Soft, "Logiciels", "box"),
    Nav::Item(Page::Office, "Microsoft Office", "office"),
    Nav::Item(Page::Ext, "Extensions", "puzzle"),
    Nav::Sec("Maintenance"),
    Nav::Item(Page::Clean, "Nettoyage", "shield"),
    Nav::Item(Page::Utils, "Réseau & comptes", "wifi"),
    Nav::Item(Page::Optim, "Optimisation", "zap"),
    Nav::Item(Page::Lic, "Licences", "key"),
    Nav::Sec("RGA Tools"),
    Nav::Item(Page::Settings, "Paramètres", "settings"),
];

/// Résultats renvoyés par les tâches de fond.
pub enum Msg {
    Idle,
    /// Fin d'une lecture en arrière-plan (clé de `App::read`).
    Done(&'static str),
    SoftState(HashMap<&'static str, crate::install::Found>),
    /// Nouveau catalogue de logiciels chargé depuis GitHub (révision).
    Catalog(u32),
    Hardware(crate::gaming::Hardware),
    Tweaks(Vec<(&'static str, bool)>),
    WingetHits(Result<Vec<crate::install::WingetHit>, String>),
    IvHist(Vec<crate::intervention::Intervention>),
    /// Un profil lance un diagnostic (la page Diagnostic l'affiche en cours).
    DiagStarted,
    Toast(String, Level),
    Config(Value, Value),
    Events(Option<Analysis>),
    Diag(Result<Option<DiagResult>, String>),
    Reports(Vec<ReportInfo>),
    Sens(PawnIo),
    NetTest(NetTest),
    Wifi(Vec<Wifi>),
    Creds(Vec<Cred>),
    Lic(LicStatus),
    UpdCheck(updater::Check, bool),
    UpdPct(i32),
    UpdDone(Result<(), String>),
}

/// Actions déclenchées par une confirmation.
#[derive(Clone)]
pub enum Act {
    None,
    DiagFlow(u8, bool),
    InstallPawnIo,
    RunTool(&'static str, &'static str),
    RunProfile(&'static str),
    UpdateInstall,
}

pub struct Confirm {
    pub title: String,
    pub text: String,
    pub ok: String,
    pub cancel: String,
    pub on_ok: Act,
    pub on_cancel: Act,
}

struct Toast {
    text: String,
    level: Level,
    at: Instant,
    ms: u64,
    action: Option<(String, Page)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UpdState {
    Idle,
    Checking,
    None,
    Error,
    Available,
    Downloading,
    Ready,
}

pub struct DiagUi {
    pub profile: &'static str,
    pub note: String,
    pub result: Option<DiagResult>,
    pub running: bool,
}

pub struct EvUi {
    pub days: u32,
    pub levels: [bool; 3],
    pub logs: [bool; 3],
    pub res: Option<Analysis>,
    pub loading: bool,
    pub open: HashSet<String>,
    pub q: String,
    pub show_all: bool,
}

pub struct App {
    pub tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub page: Page,
    pub sys: SysInfo,
    pub settings: Settings,
    pub busy: u32,
    pub console_open: bool,
    toasts: Vec<Toast>,
    pub confirm: Option<Confirm>,
    pub sens: Option<PawnIo>,
    pub reports: Vec<ReportInfo>,
    // Diagnostic
    pub diag_profile: &'static str,
    pub diag_note: String,
    pub diag: Option<DiagUi>,
    // Monitoring
    pub mon_guard: Option<crate::monitor::Guard>,
    // Configuration
    pub config: Option<(Value, Value)>,
    pub config_loading: bool,
    // Journaux
    pub ev: EvUi,
    // Logiciels / Office / réseau
    pub soft: HashSet<&'static str>,
    /// Logiciels du catalogue déjà présents sur le PC (nom affiché, version), lus dans le registre.
    pub soft_state: Option<HashMap<&'static str, crate::install::Found>>,
    pub arch_x86: HashSet<&'static str>,
    // Gaming
    pub hw: Option<crate::gaming::Hardware>,
    pub tweaks: Option<Vec<(&'static str, bool)>>,
    pub tweak_sel: HashSet<&'static str>,
    // Recherche winget
    pub wg_q: String,
    // Fiche d'intervention
    pub iv_client: String,
    pub iv_ticket: String,
    pub iv_hist: Option<Vec<crate::intervention::Intervention>>,
    pub wg_hits: Option<Result<Vec<crate::install::WingetHit>, String>>,
    pub office: Option<&'static str>,
    pub office_x86: bool,
    pub office_lang: &'static str,
    pub office_key: String,
    pub utils_tab: u8,
    pub net: HashSet<&'static str>,
    pub net_test: Option<NetTest>,
    pub wifi: Option<Option<Vec<Wifi>>>,
    pub creds: Option<Option<Vec<Cred>>>,
    pub reveal: bool,
    pub win_key: String,
    pub off_key: String,
    pub lic: Option<LicStatus>,
    // Mises à jour
    pub upd: UpdState,
    pub upd_data: Option<updater::Check>,
    pub upd_pct: i32,
    pub upd_error: String,
    pub upd_flash: Option<Instant>,
    scroll_top: bool,
    /// Lectures en cours (configuration, journaux, test réseau…) : elles ne bloquent pas les autres boutons.
    pub reading: HashSet<&'static str>,
    /// F5 : demande d'actualisation de la page affichée.
    pub kbd_refresh: bool,
    snap: Option<Snap>,
    seen_logs: u64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        let ctx = &cc.egui_ctx;
        util::set_ctx(ctx.clone());
        egui_extras::install_image_loaders(ctx);
        theme::install_fonts(ctx);
        w::init_gradient(ctx);
        let settings = Settings::load();
        theme::set_light(settings.light());
        theme::apply(ctx, settings.light());
        let (tx, rx) = channel();
        let sys = crate::sysinfo::sys_info();
        let soft = crate::catalog::programs().iter().filter(|p| p.group == "essentiels").map(|p| p.id).collect();
        let net = crate::catalog::NET_FIXES.iter().map(|f| f.id).collect();
        let mut app = App {
            tx,
            rx,
            page: Page::Home,
            sys,
            busy: 0,
            reading: HashSet::new(),
            kbd_refresh: false,
            console_open: false,
            toasts: vec![],
            confirm: None,
            sens: None,
            reports: crate::report::list(),
            diag_profile: "quick",
            diag_note: String::new(),
            diag: None,
            mon_guard: None,
            config: None,
            config_loading: false,
            ev: EvUi { days: 7, levels: [true; 3], logs: [true; 3], res: None, loading: false, open: HashSet::new(), q: String::new(), show_all: false },
            soft,
            soft_state: None,
            arch_x86: HashSet::new(),
            hw: None,
            tweaks: None,
            tweak_sel: crate::gaming::TWEAKS.iter().map(|t| t.id).filter(|id| *id != "power").collect(),
            wg_q: String::new(),
            iv_client: String::new(),
            iv_ticket: String::new(),
            iv_hist: None,
            wg_hits: None,
            office: None,
            office_x86: false,
            office_lang: "fr-fr",
            office_key: String::new(),
            utils_tab: 0,
            net,
            net_test: None,
            wifi: None,
            creds: None,
            reveal: false,
            win_key: String::new(),
            off_key: String::new(),
            lic: None,
            upd: UpdState::Idle,
            upd_data: None,
            upd_pct: 0,
            upd_error: String::new(),
            upd_flash: None,
            scroll_top: false,
            seen_logs: 0,
            snap: Snap::from_env(),
            settings,
        };
        if let Some(t) = std::env::var("RGA_SNAP_THEME").ok() {
            theme::set_light(t == "light");
            theme::apply(ctx, t == "light");
        }
        if !app.sys.is64 {
            app.arch_x86 = crate::catalog::programs().iter().map(|p| p.id).collect();
        }
        util::log(
            format!(
                "RGA Tools v{} prêt — {} ({}, {}).",
                util::VERSION,
                app.sys.host,
                if app.sys.is64 { "x64" } else { "x86" },
                if app.sys.admin { "administrateur" } else { "standard" }
            ),
            Level::Success,
        );
        // Statut du pilote de capteurs, partage des rapports, mises à jour au démarrage.
        app.bg(|tx| {
            let _ = tx.send(Msg::Sens(actions::pawnio_status()));
        });
        // Catalogue de logiciels publié sur GitHub (ajouts et liens corrigés sans nouvelle version).
        app.bg(|tx| {
            if let Some(rev) = crate::catalog::refresh_remote() {
                let _ = tx.send(Msg::Catalog(rev));
            }
        });
        if app.settings.share_qr {
            std::thread::spawn(|| {
                crate::share::start();
            });
        }
        if app.settings.auto_update && updater::mode() != updater::Mode::Dev {
            app.bg(|tx| {
                util::sleep_ms(4000);
                let r = updater::check();
                if r.available {
                    util::log(format!("Mise à jour disponible : version {}.", r.version), Level::Success);
                    let _ = tx.send(Msg::UpdCheck(r, true));
                }
            });
        }
        app
    }

    /// Tâche de fond sans état « occupé ».
    pub fn bg(&self, f: impl FnOnce(&Sender<Msg>) + Send + 'static) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            f(&tx);
            util::repaint();
        });
    }

    /// Tâche de fond qui désactive les boutons d'action pendant son exécution.
    pub fn job(&mut self, f: impl FnOnce(&Sender<Msg>) + Send + 'static) {
        self.busy += 1;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            f(&tx);
            let _ = tx.send(Msg::Idle);
            util::repaint();
        });
    }

    /// Lecture en arrière-plan (sans effet sur le système) : n'empêche pas les autres actions.
    pub fn read(&mut self, key: &'static str, f: impl FnOnce(&Sender<Msg>) + Send + 'static) {
        if !self.reading.insert(key) {
            return;
        }
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            f(&tx);
            let _ = tx.send(Msg::Done(key));
            util::repaint();
        });
    }

    /// Relit les logiciels installés (registre, quelques millisecondes).
    pub fn refresh_soft_state(&mut self) {
        self.read("soft-state", |tx| {
            let _ = tx.send(Msg::SoftState(crate::install::installed_map()));
        });
        self.refresh_tweaks();
        if self.hw.is_none() {
            self.read("hardware", |tx| {
                let _ = tx.send(Msg::Hardware(crate::gaming::hardware()));
            });
        }
    }

    pub fn refresh_tweaks(&mut self) {
        self.read("tweaks", |tx| {
            let _ = tx.send(Msg::Tweaks(crate::gaming::tweak_state()));
        });
    }

    pub fn reading(&self, key: &str) -> bool {
        self.reading.contains(key)
    }

    pub fn show_console(&mut self) {
        self.console_open = true;
    }

    pub fn toast(&mut self, text: impl Into<String>, level: Level) {
        self.toasts.push(Toast { text: text.into(), level, at: Instant::now(), ms: 4500, action: None });
    }

    pub fn ask(&mut self, title: &str, text: &str, ok: &str, cancel: &str, on_ok: Act, on_cancel: Act) {
        self.confirm = Some(Confirm { title: title.into(), text: text.into(), ok: ok.into(), cancel: cancel.into(), on_ok, on_cancel });
    }

    pub fn go(&mut self, page: Page) {
        if self.page == Page::Monitor && page != Page::Monitor {
            self.mon_guard = None;
        }
        if page == Page::Monitor && self.mon_guard.is_none() {
            self.mon_guard = Some(crate::monitor::acquire());
        }
        if page == Page::Config && self.config.is_none() && !self.config_loading {
            self.load_config();
        }
        if page == Page::Soft {
            self.refresh_soft_state();
        }
        if page == Page::Interv {
            self.iv_hist = Some(crate::intervention::list().into_iter().filter(|i| i.ended.is_some()).collect());
        }
        if page == Page::Diag || page == Page::Home {
            self.reports = crate::report::list();
        }
        self.page = page;
        self.scroll_top = true;
    }

    pub fn set_theme(&mut self, ctx: &egui::Context, light: bool) {
        self.settings.theme = if light { "light".into() } else { "dark".into() };
        self.settings.save();
        theme::set_light(light);
        theme::apply(ctx, light);
    }

    pub fn load_config(&mut self) {
        self.config_loading = true;
        self.read("config", |tx| {
            util::info("Lecture de la configuration du PC…");
            let (a, b) = std::thread::scope(|s| {
                let h = s.spawn(crate::sysinfo::get_health);
                let i = crate::sysinfo::get_inventory();
                (i, h.join().unwrap_or(Value::Null))
            });
            util::log("Configuration lue.", Level::Success);
            let _ = tx.send(Msg::Config(a, b));
        });
    }

    fn handle(&mut self, m: Msg) {
        match m {
            Msg::Idle => {
                self.busy = self.busy.saturating_sub(1);
            }
            Msg::SoftState(m) => self.soft_state = Some(m),
            Msg::Catalog(rev) => {
                util::log(format!("Catalogue de logiciels mis à jour (révision {rev})."), Level::Info);
                self.soft.retain(|id| crate::catalog::program(id).is_some());
                self.soft_state = None;
                if self.page == Page::Soft {
                    self.refresh_soft_state();
                }
            }
            Msg::Hardware(h) => self.hw = Some(h),
            Msg::Tweaks(t) => self.tweaks = Some(t),
            Msg::WingetHits(r) => self.wg_hits = Some(r),
            Msg::IvHist(h) => self.iv_hist = Some(h),
            Msg::DiagStarted => self.diag = Some(DiagUi { profile: "quick", note: String::new(), result: None, running: true }),
            Msg::Done(k) => {
                self.reading.remove(k);
            }
            Msg::Toast(t, l) => self.toast(t, l),
            Msg::Config(i, h) => {
                self.config = Some((i, h));
                self.config_loading = false;
            }
            Msg::Events(r) => {
                self.ev.loading = false;
                if r.is_some() {
                    self.ev.res = r;
                }
            }
            Msg::Diag(r) => {
                self.reports = crate::report::list();
                let running = self.diag.take();
                match r {
                    Ok(None) => self.toast("Diagnostic annulé.", Level::Warn),
                    Err(e) => self.toast(format!("Erreur : {e}"), Level::Error),
                    Ok(Some(r)) => {
                        self.toast(format!("Diagnostic terminé — {}/100. Rapport enregistré sur le Bureau.", r.score), Level::Success);
                        let profile = running.map(|d| d.profile).unwrap_or("quick");
                        self.diag = Some(DiagUi { profile, note: String::new(), result: Some(r), running: false });
                        if self.page != Page::Diag {
                            self.go(Page::Diag);
                        }
                    }
                }
                util::progress("global", 0, "Prêt");
            }
            Msg::Reports(r) => self.reports = r,
            Msg::Sens(s) => self.sens = Some(s),
            Msg::NetTest(n) => self.net_test = Some(n),
            Msg::Wifi(v) => self.wifi = Some(Some(v)),
            Msg::Creds(v) => self.creds = Some(Some(v)),
            Msg::Lic(l) => self.lic = Some(l),
            Msg::UpdCheck(c, auto) => {
                if let Some(e) = &c.error {
                    self.upd = UpdState::Error;
                    self.upd_error = e.clone();
                } else {
                    self.upd = if c.available { UpdState::Available } else { UpdState::None };
                }
                if auto && c.available {
                    self.toasts.push(Toast {
                        text: format!("Version {} de RGA Tools disponible.", c.version),
                        level: Level::Info,
                        at: Instant::now(),
                        ms: 20000,
                        action: Some(("Mettre à jour →".into(), Page::Settings)),
                    });
                }
                self.upd_data = Some(c);
            }
            Msg::UpdPct(p) => self.upd_pct = p,
            Msg::UpdDone(r) => match r {
                Ok(()) => self.upd = UpdState::Ready,
                Err(e) => {
                    self.upd = UpdState::Error;
                    self.upd_error = e;
                }
            },
        }
    }

    /// Exécute l'action liée à un bouton de confirmation.
    pub fn act(&mut self, a: Act, ctx: &egui::Context) {
        match a {
            Act::None => {}
            Act::DiagFlow(stage, pawn) => self.diag_flow(stage, pawn),
            Act::InstallPawnIo => self.install_pawnio(false),
            Act::RunTool(scope, id) => self.run_tool(scope, id, true),
            Act::RunProfile(id) => self.run_profile(id),
            Act::UpdateInstall => {
                crate::diag::cancel();
                match updater::install() {
                    Ok(()) => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(e) => self.toast(e, Level::Error),
                }
            }
        }
    }

    // ───────── Diagnostic ─────────

    pub fn start_diag(&mut self) {
        self.diag_flow(0, false);
    }

    /// Enchaîne les confirmations avant de lancer le diagnostic.
    fn diag_flow(&mut self, stage: u8, pawn: bool) {
        let id = self.diag_profile;
        match stage {
            0 if id == "extreme" => self.ask(
                "Diagnostic extrême",
                "Ce test pousse le CPU, la carte graphique, la RAM et l'alimentation au maximum pendant ~15 minutes.\n\nIl n'est PAS représentatif d'un usage réel et n'est pas plus complet que les autres : il sert à vérifier la stabilité et l'alimentation.\n\nDes températures élevées sont normales. Le test s'arrête automatiquement si la limite de température est atteinte.",
                "Lancer le test extrême",
                "Annuler",
                Act::DiagFlow(1, false),
                Act::None,
            ),
            0 | 1 if !self.sys.admin && id != "config" => self.ask(
                "Droits administrateur",
                "Sans droits administrateur, le débit des disques et certaines données SMART ne pourront pas être mesurés.\n\nContinuer quand même ?",
                "Continuer",
                "Annuler",
                Act::DiagFlow(2, false),
                Act::None,
            ),
            0..=2 if id != "config" && self.sys.admin && self.sens.is_some_and(|s| s != PawnIo::Running) => self.ask(
                "Pilote de capteurs absent",
                "Le pilote PawnIO n’est pas installé sur ce PC : sans lui, la température du processeur ne peut pas être lue pendant les tests, ni les arrêter en cas de surchauffe.\n\nL’installer maintenant ? C’est un pilote signé et open source, téléchargé depuis son GitHub officiel. Suivez l’assistant : le diagnostic démarre ensuite automatiquement.",
                "Installer puis lancer",
                "Continuer sans",
                Act::DiagFlow(3, true),
                Act::DiagFlow(3, false),
            ),
            _ => self.launch_diag(pawn),
        }
    }

    fn launch_diag(&mut self, install_pawn: bool) {
        let id = self.diag_profile;
        let note = self.diag_note.trim().to_string();
        self.diag = Some(DiagUi { profile: id, note: note.clone(), result: None, running: true });
        self.show_console();
        self.scroll_top = true;
        let s = self.settings.clone();
        self.bg(move |tx| {
            if install_pawn && actions::install_pawnio() {
                util::progress("global", -1, "En attente de la fin de l’installation de PawnIO…");
                let st = actions::wait_pawnio();
                let _ = tx.send(Msg::Sens(st));
            }
            let r = crate::diag::run_and_save(id, note, &s);
            let _ = tx.send(Msg::Diag(r));
        });
    }

    /// Profil « en un clic » : demande confirmation (étapes, durée) puis lance tout en arrière-plan.
    pub fn ask_profile(&mut self, id: &'static str) {
        let Some(p) = crate::profiles::get(id) else { return };
        let mut text = String::new();
        for (k, s) in p.steps.iter().enumerate() {
            text.push_str(&format!("{}. {}\n", k + 1, s.label()));
        }
        text.push_str(&format!("\nDurée indicative : {}. Le PC est sollicité pendant les diagnostics ; évitez de l'utiliser.", p.duration));
        if crate::intervention::current().is_none() {
            text.push_str("\n\nAstuce : démarrez d'abord une fiche d'intervention (en haut) pour que tout y soit noté.");
        }
        if !self.sys.admin {
            text.push_str("\n\nAttention : sans droits administrateur, plusieurs étapes échoueront.");
        }
        self.ask(&format!("Profil « {} »", p.name), &text, "Lancer", "Annuler", Act::RunProfile(id), Act::None);
    }

    fn run_profile(&mut self, id: &'static str) {
        let Some(p) = crate::profiles::get(id) else { return };
        if self.busy > 0 || self.diag.as_ref().is_some_and(|d| d.running) {
            self.toast("Une opération est déjà en cours.", Level::Warn);
            return;
        }
        self.show_console();
        let s = self.settings.clone();
        let is64 = self.sys.is64;
        self.job(move |tx| {
            let t2 = tx.clone();
            let (ok, n) = crate::profiles::run(p, &s, is64, |ev| {
                let _ = t2.send(match ev {
                    None => Msg::DiagStarted,
                    Some(r) => Msg::Diag(r),
                });
            });
            let _ = tx.send(Msg::Toast(format!("Profil « {} » terminé : {ok}/{n} étape(s) réussie(s).", p.name), if ok == n { Level::Success } else { Level::Warn }));
            let _ = tx.send(Msg::SoftState(crate::install::installed_map()));
            let _ = tx.send(Msg::Tweaks(crate::gaming::tweak_state()));
        });
    }

    // ───────── Capteurs ─────────

    pub fn install_pawnio(&mut self, ask: bool) {
        if ask {
            self.ask(
                "Pilote de capteurs PawnIO",
                "RGA Tools va télécharger l’installeur officiel de PawnIO (GitHub, pilote signé et open source) et le lancer.\n\nSuivez l’assistant : la température du processeur apparaît dès la fin de l’installation.",
                "Télécharger et installer",
                "Annuler",
                Act::InstallPawnIo,
                Act::None,
            );
            return;
        }
        self.show_console();
        self.job(|tx| {
            if actions::install_pawnio() {
                util::progress("global", -1, "En attente de la fin de l’installation de PawnIO…");
                let st = actions::wait_pawnio();
                let _ = tx.send(Msg::Sens(st));
                let (t, l) = match st {
                    PawnIo::Running => ("Pilote PawnIO installé : température du processeur disponible.", Level::Success),
                    PawnIo::Stopped => ("PawnIO est installé mais pas démarré : redémarrez le PC.", Level::Warn),
                    PawnIo::Missing => ("Installation de PawnIO non terminée.", Level::Warn),
                };
                let _ = tx.send(Msg::Toast(t.into(), l));
            }
            util::progress("global", 0, "Prêt");
        });
    }

    // ───────── Outils tiers ─────────

    pub fn run_tool(&mut self, scope: &'static str, id: &'static str, confirmed: bool) {
        let Some(t) = crate::catalog::CLEANERS.iter().chain(crate::catalog::DIAG_TOOLS.iter()).find(|t| t.id == id) else { return };
        if t.kind == crate::catalog::ToolKind::Defender && !confirmed {
            self.ask(
                "Windows Defender Offline",
                "L'analyse hors-ligne redémarre immédiatement le PC.\nEnregistrez votre travail avant de continuer.",
                "Redémarrer et analyser",
                "Annuler",
                Act::RunTool(scope, id),
                Act::None,
            );
            return;
        }
        let key = format!("{scope}:{}", t.id);
        self.bg(move |_| actions::tool_run(&key, t));
    }

    // ───────── Mises à jour ─────────

    pub fn check_update(&mut self) {
        self.upd = UpdState::Checking;
        self.bg(|tx| {
            let r = updater::check();
            let _ = tx.send(Msg::UpdCheck(r, false));
        });
    }

    pub fn download_update(&mut self) {
        self.upd = UpdState::Downloading;
        self.upd_pct = 0;
        self.bg(|tx| {
            let tx2 = tx.clone();
            let r = updater::download(move |p| {
                let _ = tx2.send(Msg::UpdPct(p));
                util::repaint();
            });
            if let Err(e) = &r {
                util::log(format!("Mise à jour : {e}"), Level::Error);
            }
            let _ = tx.send(Msg::UpdDone(r.map(|_| ())));
        });
    }

    pub fn install_update(&mut self, ctx: &egui::Context) {
        if crate::diag::running() {
            self.ask("Diagnostic en cours", "Le diagnostic en cours sera annulé.", "Mettre à jour", "Annuler", Act::UpdateInstall, Act::None);
        } else {
            self.act(Act::UpdateInstall, ctx);
        }
    }

    // ───────── Structure de la fenêtre ─────────

    fn top_bar(&mut self, ui: &mut Ui) {
        let pal = p();
        egui::Panel::top("topbar")
            .exact_size(40.0)
            .frame(egui::Frame::new().fill(pal.bg2).stroke(Stroke::NONE).inner_margin(Margin::symmetric(12, 0)))
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, pal.border));
                ui.horizontal_centered(|ui| {
                    ui.add(w::img("bytes://icon.png", w::ICON_PNG).fit_to_exact_size(vec2(20.0, 20.0)).corner_radius(5));
                    ui.label(RichText::new("RGA Tools").font(theme::semibold(13.0)));
                    ui.label(RichText::new(format!("v{}", util::VERSION)).size(11.5).color(pal.faint));
                    // Centre : droits + mise à jour.
                    let center_w = ui.available_width();
                    ui.allocate_ui_with_layout(vec2(center_w - 60.0, 30.0), Layout::left_to_right(Align::Center).with_main_justify(false), |ui| {
                        ui.add_space((center_w / 2.0 - 260.0).max(10.0));
                        if self.sys.admin {
                            badge(ui, "Administrateur", theme::OK, false);
                        } else if badge(ui, "Mode standard — relancer en administrateur", theme::WARN, true).on_hover_text("Relancer en administrateur").clicked() {
                            actions::relaunch_admin();
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        // Fiche d'intervention : en cours (rouge, durée) ou à démarrer.
                        match crate::intervention::current() {
                            Some(iv) => {
                                if badge(ui, &format!("Intervention : {} · {}", iv.title(), iv.duration()), theme::RED_HI, true).on_hover_text("Ouvrir la fiche d'intervention (Ctrl+I)").clicked() {
                                    self.go(Page::Interv);
                                }
                            }
                            None => {
                                if badge(ui, "Démarrer une intervention", pal.muted, true).on_hover_text("Fiche d'intervention : les actions réalisées sont notées automatiquement (Ctrl+I)").clicked() {
                                    self.go(Page::Interv);
                                }
                            }
                        }
                        if matches!(self.upd, UpdState::Available | UpdState::Downloading | UpdState::Ready) {
                            let txt = if self.upd == UpdState::Ready {
                                "Redémarrer pour mettre à jour".to_string()
                            } else {
                                format!("Mise à jour {}", self.upd_data.as_ref().map(|d| d.version.clone()).unwrap_or_default())
                            };
                            if badge(ui, &txt, theme::RED_HI, true).clicked() {
                                self.go(Page::Settings);
                            }
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let light = self.settings.light();
                        if w::flat_button(ui, Some(if light { "moon" } else { "sun" }), "", vec2(40.0, 32.0), pal.muted, pal.surface3).on_hover_text("Thème clair / sombre").clicked() {
                            let ctx = ui.ctx().clone();
                            self.set_theme(&ctx, !light);
                        }
                    });
                });
            });
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let pal = p();
        egui::Panel::left("sidebar")
            .exact_size(250.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(pal.bg2))
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().vline(r.right(), r.y_range(), Stroke::new(1.0, pal.border));
                ui.spacing_mut().item_spacing.y = 0.0;
                // Logo
                egui::Frame::new().inner_margin(Margin { left: 54, right: 54, top: 12, bottom: 10 }).show(ui, |ui| {
                    let wd = ui.available_width();
                    ui.add(w::img("bytes://logo-rga.png", w::LOGO_PNG).fit_to_exact_size(vec2(wd, wd * 0.5)).maintain_aspect_ratio(true));
                });
                let lr = ui.min_rect();
                ui.painter().hline(lr.x_range(), lr.bottom(), Stroke::new(1.0, pal.border));
                // Pied
                egui::Panel::bottom("side-foot").frame(egui::Frame::new().inner_margin(Margin { left: 18, right: 18, top: 12, bottom: 14 })).show_inside(ui, |ui| {
                    let r = ui.max_rect();
                    ui.painter().hline(r.x_range(), r.top() - 12.0, Stroke::new(1.0, pal.border));
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(egui::Label::new(RichText::new(&self.sys.host).size(11.5).color(pal.faint)).truncate());
                    ui.add(egui::Label::new(RichText::new(&self.sys.cpu).size(11.5).color(pal.faint)).truncate());
                });
                egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                    egui::Frame::new().inner_margin(Margin { left: 10, right: 10, top: 4, bottom: 8 }).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 1.0;
                        for n in NAV {
                            match n {
                                Nav::Sec(s) => {
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        ui.add_space(12.0);
                                        ui.label(RichText::new(s.to_uppercase()).font(theme::bold(10.5)).color(pal.faint).extra_letter_spacing(1.0));
                                    });
                                    ui.add_space(3.0);
                                }
                                Nav::Item(pg, label, ic) => {
                                    let running = *pg == Page::Diag && self.diag.as_ref().is_some_and(|d| d.running);
                                    let k = NAV.iter().filter_map(|n| if let Nav::Item(p, ..) = n { Some(*p) } else { None }).position(|p| p == *pg).unwrap_or(0);
                                    let tip = if k < 9 { format!("Ctrl+{}", k + 1) } else if k == 9 { "Ctrl+0".into() } else { "Ctrl+Tab : page suivante".into() };
                                    if nav_item(ui, *label, ic, self.page == *pg, running).on_hover_text(tip).clicked() {
                                        self.go(*pg);
                                    }
                                }
                            }
                        }
                    });
                });
            });
    }

    fn console(&mut self, ui: &mut Ui) {
        let pal = p();
        let (logs, count, gp) = {
            let b = util::BUS.lock().unwrap();
            (if self.console_open { b.logs.iter().cloned().collect::<Vec<_>>() } else { vec![] }, b.log_count, b.progress.get("global").cloned())
        };
        egui::Panel::bottom("console")
            .exact_size(if self.console_open { 220.0 } else { 44.0 })
            .resizable(false)
            .frame(egui::Frame::new().fill(pal.bg2))
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, pal.border));
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 44.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(10.0);
                    let label_w = 70.0 + count.to_string().len() as f32 * 7.0 + 16.0;
                    if w::flat_button(ui, Some("chevron"), "Journal", vec2(label_w + 20.0, 32.0), pal.muted, pal.surface).on_hover_text("Afficher / masquer le journal (Ctrl+J)").clicked() {
                        self.console_open = !self.console_open;
                    }
                    // compteur
                    let cr = ui.min_rect();
                    let g = ui.painter().layout_no_wrap(count.to_string(), theme::semibold(11.0), pal.muted);
                    let pill = egui::Rect::from_min_size(egui::pos2(cr.right() - g.size().x - 22.0, cr.center().y - 9.0), vec2(g.size().x + 14.0, 18.0));
                    ui.painter().rect_filled(pill, 99, pal.surface3);
                    ui.painter().galley(pill.center() - g.size() / 2.0, g, pal.muted);
                    ui.add_space(12.0);
                    // progression globale
                    let (label, pct) = gp.map(|g| (g.label, g.pct)).unwrap_or(("Prêt".into(), 0));
                    let avail = ui.available_width() - 90.0;
                    let lw = (avail * 0.4).min(ui.painter().layout_no_wrap(label.clone(), egui::FontId::proportional(12.5), pal.muted).size().x + 4.0);
                    ui.allocate_ui_with_layout(vec2(lw, 20.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(&label).size(12.5).color(pal.muted)).truncate());
                    });
                    let bw = (ui.available_width() - 130.0).max(40.0);
                    w::bar(ui, if pct < 0 { None } else { Some(pct as f32) }, 6.0, bw);
                    ui.allocate_ui_with_layout(vec2(36.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                        if pct >= 0 {
                            ui.label(RichText::new(format!("{pct}%")).size(12.0).color(pal.muted));
                        }
                    });
                    if w::button(ui, w::Kind::Ghost, w::Size::Sm, None, "Effacer").clicked() {
                        let mut b = util::BUS.lock().unwrap();
                        b.logs.clear();
                        b.log_count = 0;
                        b.progress.insert("global".into(), util::Progress { pct: 0, label: "Prêt".into(), at: Instant::now() });
                    }
                });
                if self.console_open {
                    egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false; 2]).show(ui, |ui| {
                        egui::Frame::new().inner_margin(Margin { left: 16, right: 16, top: 2, bottom: 10 }).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            for l in &logs {
                                let col = match l.level {
                                    Level::Success => theme::OK,
                                    Level::Warn => theme::WARN,
                                    Level::Error => theme::ERR,
                                    Level::Cmd => theme::accent(),
                                    Level::Dim => pal.faint,
                                    Level::Info => pal.text,
                                };
                                let mut job = egui::text::LayoutJob::default();
                                job.append(&l.t.format("%H:%M:%S").to_string(), 0.0, egui::TextFormat { font_id: egui::FontId::monospace(12.0), color: pal.faint, ..Default::default() });
                                job.append(if l.msg.is_empty() { " " } else { &l.msg }, 12.0, egui::TextFormat { font_id: egui::FontId::monospace(12.0), color: col, ..Default::default() });
                                job.wrap.max_width = ui.available_width();
                                ui.add(egui::Label::new(job).wrap().selectable(true));
                            }
                        });
                    });
                }
            });
    }

    fn toasts_ui(&mut self, ctx: &egui::Context) {
        let pal = p();
        self.toasts.retain(|t| t.at.elapsed() < Duration::from_millis(t.ms));
        if self.toasts.is_empty() {
            return;
        }
        let mut clicked: Option<(usize, Page)> = None;
        egui::Area::new(egui::Id::new("toasts")).anchor(egui::Align2::RIGHT_BOTTOM, vec2(-20.0, -64.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            ui.set_max_width(380.0);
            for (i, t) in self.toasts.iter().enumerate() {
                let c = match t.level {
                    Level::Success => theme::OK,
                    Level::Warn => theme::WARN,
                    Level::Error => theme::ERR,
                    _ => theme::INFO,
                };
                let resp = egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.border2))
                    .corner_radius(10)
                    .inner_margin(Margin { left: 16, right: 14, top: 11, bottom: 11 })
                    .shadow(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(if pal.light { 40 } else { 140 }) })
                    .show(ui, |ui| {
                        ui.set_max_width(350.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&t.text).size(13.0).color(pal.text));
                            if let Some((a, _)) = &t.action {
                                ui.label(RichText::new(a).font(theme::bold(13.0)).color(theme::accent()));
                            }
                        });
                    })
                    .response;
                ui.painter().rect_filled(egui::Rect::from_min_size(resp.rect.min + vec2(0.0, 8.0), vec2(3.0, resp.rect.height() - 16.0)), 2, c);
                if let Some((_, pg)) = &t.action {
                    if ui.interact(resp.rect, egui::Id::new(("toast", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        clicked = Some((i, *pg));
                    }
                }
                ui.add_space(8.0);
            }
        });
        if let Some((i, pg)) = clicked {
            self.toasts.remove(i);
            self.go(pg);
            if pg == Page::Settings {
                self.upd_flash = Some(Instant::now());
            }
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn confirm_ui(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.confirm else { return };
        let pal = p();
        let mut result: Option<bool> = None;
        let modal = egui::Modal::new(egui::Id::new("confirm"))
            .backdrop_color(Color32::from_black_alpha(140))
            .frame(egui::Frame::new().fill(pal.surface).stroke(Stroke::new(1.0, pal.border2)).corner_radius(14).inner_margin(24))
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.label(RichText::new(&c.title).font(theme::bold(18.0)));
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(&c.text).size(13.5).color(pal.muted)).wrap());
                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if w::button(ui, w::Kind::Primary, w::Size::Md, None, &c.ok).clicked() {
                        result = Some(true);
                    }
                    if w::button(ui, w::Kind::Ghost, w::Size::Md, None, &c.cancel).clicked() {
                        result = Some(false);
                    }
                });
            });
        if modal.should_close() && result.is_none() {
            result = Some(false);
        }
        if let Some(ok) = result {
            let c = self.confirm.take().unwrap();
            self.act(if ok { c.on_ok } else { c.on_cancel }, ctx);
        }
    }
}

fn badge(ui: &mut Ui, text: &str, c: Color32, clickable: bool) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), theme::semibold(12.0), c);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 33.0, 24.0), if clickable { Sense::click() } else { Sense::hover() });
    let a = if clickable && resp.hovered() { 0.2 } else { 0.12 };
    ui.painter().rect_filled(rect, 99, theme::alpha(c, a));
    let pulse = if c == theme::RED_HI { 0.3 + 0.7 * ((ui.input(|i| i.time) * 2.6).sin() as f32 * 0.5 + 0.5) } else { 1.0 };
    if c == theme::RED_HI {
        ui.ctx().request_repaint_after(Duration::from_millis(60));
    }
    ui.painter().circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), 3.5, theme::alpha(c, pulse));
    ui.painter().galley(egui::pos2(rect.left() + 23.0, rect.center().y - g.size().y / 2.0), g, c);
    if clickable { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

fn nav_item(ui: &mut Ui, label: &str, ic: &str, active: bool, running: bool) -> egui::Response {
    let pal = p();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let hov = resp.hovered();
    if active {
        ui.painter().rect_filled(rect, 8, pal.red_soft);
        ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(rect.left() - 10.0, rect.top() + 7.0), vec2(3.0, rect.height() - 14.0)), egui::CornerRadius { nw: 0, sw: 0, ne: 3, se: 3 }, theme::RED);
    } else if hov {
        ui.painter().rect_filled(rect, 8, pal.surface2);
    }
    let col = if active || hov { pal.text } else { pal.muted };
    w::paint_icon(ui, ic, egui::pos2(rect.left() + 21.0, rect.center().y), 18.0, if active { theme::RED } else { col });
    let font = if active { theme::semibold(14.0) } else { theme::regular(14.0) };
    ui.painter().text(egui::pos2(rect.left() + 42.0, rect.center().y), egui::Align2::LEFT_CENTER, label, font, col);
    if running {
        let g = ui.painter().layout_no_wrap("EN COURS".into(), theme::bold(10.0), Color32::WHITE);
        let pill = egui::Rect::from_min_size(egui::pos2(rect.right() - g.size().x - 20.0, rect.center().y - 8.0), vec2(g.size().x + 12.0, 16.0));
        ui.painter().rect_filled(pill, 99, theme::RED);
        ui.painter().galley(pill.center() - g.size() / 2.0, g, Color32::WHITE);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.snap_step(ctx);
        while let Ok(m) = self.rx.try_recv() {
            self.handle(m);
        }
        // Ouvre le journal quand une commande écrit dedans pendant une action.
        let n = util::BUS.lock().unwrap().log_count;
        if n != self.seen_logs {
            self.seen_logs = n;
        }
        if self.diag.as_ref().is_some_and(|d| d.running) || self.page == Page::Monitor || self.busy > 0 || !self.reading.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        crate::overlay::ui(&ctx, Some(egui::ImageSource::Bytes { uri: "bytes://icon.png".into(), bytes: w::ICON_PNG.into() }));
        self.shortcuts(&ctx);
        self.top_bar(ui);
        self.sidebar(ui);
        self.console(ui);
        let pal = p();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal.bg)).show(ui, |ui| {
            self.action_bar(ui);
            let mut sa = egui::ScrollArea::vertical().auto_shrink([false; 2]).id_salt(("page", self.page as u8));
            if self.scroll_top {
                // Mode capture : RGA_SNAP_SCROLL décale la page (sections du bas).
                let off = if self.snap.is_some() { std::env::var("RGA_SNAP_SCROLL").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0) } else { 0.0 };
                sa = sa.vertical_scroll_offset(off);
                self.scroll_top = false;
            }
            sa.show(ui, |ui| {
                egui::Frame::new().inner_margin(Margin { left: 34, right: 34, top: 28, bottom: 36 }).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.page_ui(ui);
                });
            });
        });
        self.toasts_ui(&ctx);
        self.confirm_ui(&ctx);
    }

    fn on_exit(&mut self) {
        crate::diag::cancel();
        crate::overlay::hide();
    }
}

impl App {
    /// Raccourcis clavier : Ctrl+1…9/0 et Ctrl+Tab (pages), F5 (actualiser), Ctrl+J et Échap (journal).
    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        if self.confirm.is_some() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                if let Some(c) = self.confirm.take() {
                    self.act(c.on_ok, ctx);
                }
            }
            return;
        }
        let pages: Vec<Page> = NAV.iter().filter_map(|n| if let Nav::Item(p, ..) = n { Some(*p) } else { None }).collect();
        let digits = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9, Key::Num0];
        let mut target = None;
        ctx.input_mut(|i| {
            for (k, key) in digits.iter().enumerate() {
                if i.consume_key(Modifiers::COMMAND, *key) {
                    target = pages.get(k).copied();
                }
            }
            let cur = pages.iter().position(|p| *p == self.page).unwrap_or(0);
            if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab) {
                target = Some(pages[(cur + pages.len() - 1) % pages.len()]);
            } else if i.consume_key(Modifiers::COMMAND, Key::Tab) {
                target = Some(pages[(cur + 1) % pages.len()]);
            }
            if i.consume_key(Modifiers::COMMAND, Key::I) {
                target = Some(Page::Interv);
            }
            if i.consume_key(Modifiers::COMMAND, Key::J) {
                self.console_open = !self.console_open;
            }
            if self.console_open && i.consume_key(Modifiers::NONE, Key::Escape) {
                self.console_open = false;
            }
            if i.consume_key(Modifiers::NONE, Key::F5) {
                self.kbd_refresh = true;
            }
        });
        if let Some(pg) = target {
            self.go(pg);
        }
        if self.kbd_refresh {
            match self.page {
                Page::Config | Page::Events => {}
                Page::Diag => {
                    self.reports = crate::report::list();
                    self.kbd_refresh = false;
                }
                _ => self.kbd_refresh = false,
            }
        }
    }

    /// Barre fixe en bas des pages à sélection multiple : l'action reste visible quand on fait défiler la liste.
    fn action_bar(&mut self, ui: &mut Ui) {
        let pal = p();
        let (n, what, label, icon) = match self.page {
            Page::Soft if !self.soft.is_empty() => (self.soft.len(), "logiciel(s) sélectionné(s)", format!("Installer ({})", self.soft.len()), "download"),
            Page::Utils if self.utils_tab == 0 && !self.net.is_empty() => (self.net.len(), "commande(s) sélectionnée(s)", "Exécuter la sélection".to_string(), "play"),
            _ => return,
        };
        let names: Vec<&str> = match self.page {
            Page::Soft => crate::catalog::programs().iter().filter(|p| self.soft.contains(p.id)).map(|p| p.name).collect(),
            _ => crate::catalog::NET_FIXES.iter().filter(|f| self.net.contains(f.id)).map(|f| f.cmd).collect(),
        };
        let busy = self.busy > 0;
        let (mut go, mut clear) = (false, false);
        egui::Panel::bottom("action-bar")
            .exact_size(58.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(pal.surface).inner_margin(Margin::symmetric(34, 0)))
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, pal.border));
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.label(RichText::new(n.to_string()).font(theme::bold(16.0)).color(theme::accent()));
                    ui.label(RichText::new(what).font(theme::semibold(13.5)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add_enabled_ui(!busy, |ui| w::primary(ui, icon, &label)).inner.on_disabled_hover_text(w::BUSY_TIP).clicked() {
                            go = true;
                        }
                        if w::ghost(ui, "", "Tout désélectionner").clicked() {
                            clear = true;
                        }
                        ui.add(egui::Label::new(RichText::new(names.join(" · ")).size(12.5).color(pal.muted)).truncate());
                    });
                });
            });
        if clear {
            match self.page {
                Page::Soft => self.soft.clear(),
                _ => self.net.clear(),
            }
        }
        if go {
            match self.page {
                Page::Soft => self.soft_install_selected(),
                _ => self.net_run_selected(),
            }
        }
    }

    fn page_ui(&mut self, ui: &mut Ui) {
        match self.page {
            Page::Home => self.page_home(ui),
            Page::Diag => self.page_diag(ui),
            Page::Monitor => self.page_monitor(ui),
            Page::Config => self.page_config(ui),
            Page::Events => self.page_events(ui),
            Page::Tools => self.page_tools(ui),
            Page::Soft => self.page_soft(ui),
            Page::Office => self.page_office(ui),
            Page::Ext => self.page_ext(ui),
            Page::Clean => self.page_clean(ui),
            Page::Utils => self.page_utils(ui),
            Page::Optim => self.page_optim(ui),
            Page::Lic => self.page_lic(ui),
            Page::Settings => self.page_settings(ui),
            Page::Interv => self.page_interv(ui),
        }
    }
}

// ───────────────────────── Captures d'écran de contrôle (développement) ─────────────────────────
// RGA_SNAP=<dossier> : parcourt les pages, enregistre <page>.png puis ferme l'application.
// RGA_SNAP_PAGES=home,diag,… · RGA_SNAP_THEME=light|dark · RGA_SNAP_WAIT=<ms> · RGA_SNAP_CONSOLE=1

struct Snap {
    dir: std::path::PathBuf,
    pages: Vec<(String, Page)>,
    idx: usize,
    at: Instant,
    wait: Duration,
    state: std::sync::Arc<std::sync::atomic::AtomicU8>,
}

impl Snap {
    fn from_env() -> Option<Snap> {
        let dir = std::env::var("RGA_SNAP").ok()?;
        let names = std::env::var("RGA_SNAP_PAGES").unwrap_or("home,diag,monitor,config,events,tools,soft,office,ext,clean,utils,optim,lic,settings".into());
        let pages = names
            .split(',')
            .filter_map(|n| {
                let pg = match n.trim() {
                    "home" => Page::Home,
                    "diag" => Page::Diag,
                    "monitor" => Page::Monitor,
                    "config" => Page::Config,
                    "events" => Page::Events,
                    "tools" => Page::Tools,
                    "soft" => Page::Soft,
                    "office" => Page::Office,
                    "ext" => Page::Ext,
                    "clean" => Page::Clean,
                    "utils" => Page::Utils,
                    "optim" => Page::Optim,
                    "lic" => Page::Lic,
                    "settings" => Page::Settings,
                    "interv" => Page::Interv,
                    _ => return None,
                };
                Some((n.trim().to_string(), pg))
            })
            .collect();
        let wait = Duration::from_millis(std::env::var("RGA_SNAP_WAIT").ok().and_then(|v| v.parse().ok()).unwrap_or(1500));
        Some(Snap { dir: dir.into(), pages, idx: 0, at: Instant::now() + Duration::from_millis(2500), wait, state: Default::default() })
    }
}

impl App {
    fn snap_step(&mut self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        let Some(sn) = &mut self.snap else { return };
        ctx.request_repaint_after(Duration::from_millis(100));
        if std::env::var("RGA_SNAP_CONSOLE").is_ok() {
            self.console_open = true;
        }
        match sn.state.load(Ordering::SeqCst) {
            0 if Instant::now() >= sn.at => {
                if sn.idx >= sn.pages.len() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                let pg = sn.pages[sn.idx].1;
                sn.state.store(1, Ordering::SeqCst);
                sn.at = Instant::now() + sn.wait;
                self.go(pg);
            }
            1 if Instant::now() >= sn.at => {
                sn.state.store(2, Ordering::SeqCst);
                let file = sn.dir.join(format!("{}.png", sn.pages[sn.idx].0));
                let st = sn.state.clone();
                let c2 = ctx.clone();
                ctx.request_screenshot(move |img| {
                    let raw: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
                    if let Some(buf) = image::RgbaImage::from_raw(img.size()[0] as u32, img.size()[1] as u32, raw) {
                        let _ = buf.save(&file);
                    }
                    st.store(3, Ordering::SeqCst);
                    c2.request_repaint();
                });
            }
            3 => {
                sn.idx += 1;
                sn.state.store(0, Ordering::SeqCst);
                sn.at = Instant::now();
            }
            _ => {}
        }
    }
}
