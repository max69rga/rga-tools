//! Actions système (portage des gestionnaires IPC de l'ancienne version Electron).
//! Toutes les fonctions sont bloquantes : l'interface les exécute dans un thread.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use regex::Regex;

use crate::catalog::{self, Tool, ToolKind};
use crate::util::{self, Level, log, progress, run, run_t, run_with, status};

fn line_logger(prefix: &'static str) -> impl FnMut(&str) {
    move |l: &str| {
        let t = l.replace('\0', "");
        let t = t.trim();
        if !t.is_empty() {
            log(format!("{prefix}{t}"), Level::Dim);
        }
    }
}

// ───────────────────────── Système ─────────────────────────

pub fn relaunch_admin() {
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let _ = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", &format!("Start-Process -FilePath '{}' -Verb RunAs", util::ps_quote(&exe))])
        .creation_flags_hidden()
        .spawn();
}

trait Hidden {
    fn creation_flags_hidden(&mut self) -> &mut Self;
}
impl Hidden for std::process::Command {
    fn creation_flags_hidden(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(util::CREATE_NO_WINDOW)
    }
}

// ───────────────────────── Journaux Windows ─────────────────────────

pub fn events_analyze(days: u32, levels: Vec<u8>, logs: Vec<String>) -> crate::events::Analysis {
    log(format!("Lecture des journaux Windows ({days} jour(s))…"), Level::Info);
    let raw = crate::events::fetch_events(&crate::events::Query { days, levels, logs });
    let res = crate::events::analyze(&raw, days);
    let lvl = if res.problems.iter().any(|p| p.sev == "error") { Level::Warn } else { Level::Success };
    log(format!("{} événement(s) analysé(s) — {}", res.total, res.summary), lvl);
    res
}

pub fn events_tool(tool: &str) {
    match tool {
        "drivers" => {
            run("start \"\" devmgmt.msc");
        }
        "eventvwr" => {
            run("start \"\" eventvwr.msc");
        }
        "wu" => util::open_url("ms-settings:troubleshoot"),
        "minidump" => {
            let dir = util::env_path("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()).join("Minidump");
            if dir.exists() {
                util::open_path(&dir);
            } else {
                log("Aucun dossier Minidump : Windows n'a pas conservé de fichier de vidage.", Level::Warn);
            }
        }
        "chkdsk" => {
            log("> chkdsk C: /scan", Level::Cmd);
            progress("global", -1, "Vérification du disque C:");
            let re = Regex::new(r"(?i)^\d+\s*%|Progression|Progress").unwrap();
            let mut f = |l: &str| {
                let t = l.replace('\0', "");
                let t = t.trim();
                if !t.is_empty() && !re.is_match(t) {
                    log(format!("   {t}"), Level::Dim);
                }
            };
            let r = run_with("chkdsk C: /scan", Some(Duration::from_secs(3600)), Some(&mut f));
            progress("global", 100, "Terminé");
            if r.code == 0 {
                log("Aucun problème trouvé sur C:.", Level::Success);
            } else {
                log(format!("chkdsk terminé (code {}) : des erreurs peuvent nécessiter « chkdsk C: /f » au redémarrage.", r.code), Level::Warn);
            }
        }
        _ => {}
    }
}

pub fn events_export(groups: &[crate::events::Group]) -> Option<PathBuf> {
    let name = format!("Journaux_{}_{}.csv", util::hostname(), chrono::Local::now().format("%Y-%m-%d"));
    let path = rfd::FileDialog::new()
        .set_title("Exporter l'analyse des journaux")
        .set_directory(util::desktop_dir())
        .set_file_name(&name)
        .add_filter("CSV", &["csv"])
        .save_file()?;
    match std::fs::write(&path, crate::events::to_csv(groups)) {
        Ok(_) => {
            log(format!("Analyse exportée : {}", path.display()), Level::Success);
            Some(path)
        }
        Err(e) => {
            log(format!("Export impossible : {e}"), Level::Error);
            None
        }
    }
}

// ───────────────────────── Capteurs / PawnIO ─────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PawnIo {
    Running,
    Stopped,
    Missing,
}

pub fn pawnio_status() -> PawnIo {
    let r = run("sc query PawnIO");
    let up = r.out.to_uppercase();
    if up.contains("RUNNING") {
        PawnIo::Running
    } else if up.contains("SERVICE_NAME") || up.contains("NOM_SERVICE") {
        PawnIo::Stopped
    } else {
        PawnIo::Missing
    }
}

pub fn sensors_dump() -> Option<PathBuf> {
    log("Relevé des capteurs en cours…", Level::Info);
    let dll = crate::lhm::dir().join("LibreHardwareMonitorLib.dll");
    let script = include_str!("ps/sensors_dump.ps1").replace("{{DLL}}", &util::ps_quote(&dll.to_string_lossy()));
    let r = util::ps(&script, 90, "releve-capteurs");
    let dir = util::reports_dir();
    let _ = std::fs::create_dir_all(&dir);
    let host: String = util::hostname().chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-').collect();
    let file = dir.join(format!("capteurs_{host}_{}.txt", chrono::Utc::now().format("%Y-%m-%d-%H-%M")));
    let mut body = format!("Relevé des capteurs — RGA Tools v{}\r\n{}", util::VERSION, r.out);
    if !r.err.trim().is_empty() {
        body.push_str(&format!("\r\n==== Erreurs PowerShell ====\r\n{}", r.err));
    }
    if std::fs::write(&file, body).is_err() {
        log("Impossible d'enregistrer le relevé.", Level::Error);
        return None;
    }
    log(format!("Relevé enregistré : {}", file.display()), Level::Success);
    util::open_path(&file);
    Some(file)
}

/// Attend la fin de l'assistant PawnIO, puis relance la lecture des capteurs pour prendre en compte le pilote.
pub fn wait_pawnio() -> PawnIo {
    let setup_running = || run("tasklist /FI \"IMAGENAME eq PawnIO_setup.exe\" /NH").out.to_lowercase().contains("pawnio_setup");
    for i in 0..300 {
        let st = pawnio_status();
        if st == PawnIo::Running {
            crate::monitor::restart();
            log("Pilote PawnIO actif : lecture des températures relancée.", Level::Success);
            return st;
        }
        if i >= 3 && !setup_running() {
            return st;
        }
        util::sleep_ms(2000);
    }
    pawnio_status()
}

/// Télécharge l'installeur officiel de PawnIO et contrôle son empreinte SHA-256 publiée par GitHub.
pub fn fetch_pawnio() -> Result<PathBuf, String> {
    log("Recherche de la dernière version de PawnIO…", Level::Info);
    let resp = util::agent()
        .get("https://api.github.com/repos/namazso/PawnIO.Setup/releases/latest")
        .header("User-Agent", "RGA-Tools")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?;
    let st = resp.status().as_u16();
    if !(200..300).contains(&st) {
        return Err(format!("GitHub a répondu {st}"));
    }
    let txt = resp.into_body().read_to_string().map_err(|e| e.to_string())?;
    let rel: serde_json::Value = serde_json::from_str(&txt).map_err(|e| e.to_string())?;
    let asset = util::ja(util::jp(&rel, "assets"))
        .into_iter()
        .find(|a| util::js(util::jp(a, "name")).to_lowercase().ends_with("pawnio_setup.exe"))
        .ok_or("Installeur PawnIO introuvable dans la dernière version")?;
    let digest = util::js(util::jp(asset, "digest"));
    let want = digest.strip_prefix("sha256:").ok_or("empreinte SHA-256 de l'installeur absente")?.to_lowercase();
    let file = util::tmp_file("PawnIO_setup.exe");
    log(format!("Téléchargement de PawnIO {}…", util::js(util::jp(&rel, "tag_name"))), Level::Info);
    crate::install::download_verified(&util::js(util::jp(asset, "browser_download_url")), &file, false, |p| progress("global", p, "Téléchargement de PawnIO"))?;
    if crate::updater::sha256_file(&file)? != want {
        util::safe_rm(&file);
        return Err("le fichier téléchargé ne correspond pas à l'empreinte officielle".into());
    }
    Ok(file)
}

/// Installe le pilote PawnIO sans assistant : installeur officiel, téléchargé depuis son GitHub et contrôlé
/// (empreinte SHA-256 publiée). Sans effet si le pilote est déjà actif.
pub fn install_pawnio() -> bool {
    if pawnio_status() == PawnIo::Running {
        log("Pilote PawnIO déjà installé.", Level::Info);
        return true;
    }
    let go = || -> Result<(), String> {
        let file = fetch_pawnio()?;
        progress("global", -1, "Installation de PawnIO…");
        log("Installation silencieuse du pilote PawnIO…", Level::Info);
        let r = crate::install::run_tracked(&file.to_string_lossy(), "-install -silent", &file, "pawnio");
        util::safe_rm(&file);
        match r.code {
            0 => log("Pilote PawnIO installé.", Level::Success),
            3010 => log("Pilote PawnIO installé : redémarrez le PC pour l'activer.", Level::Warn),
            740 => return Err("droits administrateur nécessaires".into()),
            c => return Err(format!("l'installeur a échoué (code {c})")),
        }
        Ok(())
    };
    match go() {
        Ok(()) => true,
        Err(e) => {
            log(format!("PawnIO : {e}"), Level::Error);
            false
        }
    }
}

// ───────────────────────── Logiciels ─────────────────────────

fn ensure_windows_update() {
    let r = run("sc query wuauserv");
    let up = r.out.to_uppercase();
    if up.contains("STOPPED") || up.contains("ARRÊT") || up.contains("ARRET") {
        log("Service Windows Update arrêté — démarrage…", Level::Warn);
        run("net start wuauserv");
        run("net start bits");
        log("Service Windows Update redémarré.", Level::Success);
    }
}

/// items : (id, x86). Renvoie le nombre de logiciels installés et vérifiés.
pub fn soft_install(items: &[(String, bool)]) -> usize {
    ensure_windows_update();
    crate::install::install_all(items).iter().filter(|(_, o)| o.ok()).count()
}

// ───────────────────────── Office ─────────────────────────

const ODT_STEPS: &[(&str, i32)] = &[
    ("Beginning Office installation", 5),
    ("Determining install SKU", 10),
    ("Beginning downloads", 15),
    ("Downloading file", 25),
    ("Download complete", 50),
    ("Beginning installation", 55),
    ("Applying package", 65),
    ("Installing Office", 70),
    ("Registering components", 80),
    ("Configuring Office", 88),
    ("Finalizing Office installation", 94),
    ("Office installation completed", 100),
];

pub fn key_ok(key: &str) -> bool {
    Regex::new(r"(?i)^[A-Z0-9]{5}(-[A-Z0-9]{5}){4}$").unwrap().is_match(key.trim())
}

/// Fichiers prêts pour l'installation d'Office : l'outil Microsoft et sa configuration.
pub struct OfficeSetup {
    pub dir: PathBuf,
    pub setup: PathBuf,
    pub cfg: PathBuf,
}

/// Récupère en ligne le setup.exe officiel (signature vérifiée) et écrit la configuration.
/// Le dossier est recréé vide à chaque fois : l'outil Microsoft cherche d'abord des fichiers Office
/// à côté de lui et ne télécharge que s'il n'en trouve pas.
pub fn office_prepare(o: &catalog::Office, x86: bool, key: &str, lang: &str) -> Result<OfficeSetup, String> {
    let dir = util::tmp_file("ODT");
    util::safe_rm(&dir);
    if dir.exists() {
        return Err(format!("dossier {} encore utilisé : une installation d'Office est peut-être déjà en cours", dir.display()));
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let setup = dir.join("setup.exe");
    log("Téléchargement de l'outil d'installation Office (serveurs Microsoft)…", Level::Info);
    crate::install::download_verified(catalog::ODT_URL, &setup, false, |p| {
        progress("global", (p.max(0) as f64 * 0.05).round() as i32, "Téléchargement de l'outil Office")
    })?;
    let bits = if x86 { "32" } else { "64" };
    let pid = if key_ok(key) { format!(" PIDKEY=\"{}\"", key.trim().to_uppercase()) } else { String::new() };
    let lang = if lang.is_empty() { "fr-fr" } else { lang };
    let xml = format!(
        r#"<Configuration>
  <Add OfficeClientEdition="{bits}" Channel="{}">
    <Product ID="{}"{pid}>
      <Language ID="{lang}" />
      <ExcludeApp ID="Groove" />
      <ExcludeApp ID="Lync" />
    </Product>
  </Add>
  <RemoveMSI />
  <Updates Enabled="FALSE" />
  <Display Level="None" AcceptEULA="TRUE" />
  <Logging Level="Standard" Path="{}" />
  <Property Name="AUTOACTIVATE" Value="{}" />
</Configuration>"#,
        o.channel,
        o.product,
        dir.display(),
        if pid.is_empty() { 0 } else { 1 }
    );
    let cfg = dir.join("config.xml");
    std::fs::write(&cfg, xml).map_err(|e| e.to_string())?;
    Ok(OfficeSetup { dir, setup, cfg })
}

pub fn office_install(id: &str, x86: bool, key: &str, lang: &str) -> bool {
    let Some(o) = catalog::OFFICE.iter().find(|o| o.id == id) else { return false };
    progress("global", 0, "Téléchargement de l'outil Office");
    let OfficeSetup { dir: odt_dir, setup, cfg } = match office_prepare(o, x86, key, lang) {
        Ok(s) => s,
        Err(e) => {
            log(format!("Office : {e}"), Level::Error);
            progress("global", 0, "Échec");
            return false;
        }
    };
    log("Nettoyage des tâches planifiées Office…", Level::Info);
    run("schtasks /delete /tn \"\\Microsoft\\Office\" /f");
    let bits = if x86 { "32" } else { "64" };
    log(format!("Installation de {} Professional Plus ({bits} bits) via ODT…", o.name), Level::Info);
    log("Cela peut prendre 10 à 30 minutes selon la connexion.", Level::Info);

    // Suivi de la progression dans les journaux ODT pendant l'installation.
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let last_pct = std::sync::Arc::new(std::sync::atomic::AtomicI32::new(5));
    let watcher = {
        let (done, last_pct, dir) = (done.clone(), last_pct.clone(), odt_dir.clone());
        let started = std::time::SystemTime::now() - Duration::from_secs(5);
        std::thread::spawn(move || {
            let mut seen = std::collections::HashSet::new();
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                if let Ok(rd) = std::fs::read_dir(&dir) {
                    for e in rd.flatten() {
                        let p = e.path();
                        let fresh = e.metadata().and_then(|m| m.modified()).map(|m| m >= started).unwrap_or(false);
                        if !fresh || p.extension().is_none_or(|x| x != "log") {
                            continue;
                        }
                        let txt = std::fs::read(&p).map(|b| String::from_utf8_lossy(&b).to_lowercase()).unwrap_or_default();
                        for (k, pct) in ODT_STEPS {
                            if !seen.contains(k) && txt.contains(&k.to_lowercase()) {
                                seen.insert(*k);
                                if *pct > last_pct.load(std::sync::atomic::Ordering::Relaxed) {
                                    last_pct.store(*pct, std::sync::atomic::Ordering::Relaxed);
                                    progress("global", *pct, k);
                                    log(format!("  {k}…"), Level::Info);
                                }
                            }
                        }
                    }
                }
                util::sleep_ms(1500);
            }
        })
    };
    let r = run_t(&format!("cd /d \"{}\" & \"{}\" /configure \"{}\"", odt_dir.display(), setup.display(), cfg.display()), 3600);
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = watcher.join();
    if [0, 3010].contains(&r.code) {
        progress("global", 100, "Office installé");
        log(format!("{} Professional Plus installé avec succès.", o.name), Level::Success);
        util::safe_rm(&setup);
        true
    } else {
        log(format!("{} — code retour : {}", o.name, r.code), Level::Warn);
        progress("global", last_pct.load(std::sync::atomic::Ordering::Relaxed), "Échec");
        false
    }
}

pub fn office_offscrub() {
    let f = util::tmp_file("SetupProd_OffScrub.exe");
    log("Téléchargement de l'outil de désinstallation Microsoft…", Level::Info);
    match util::download(catalog::OFFSCRUB_URL, &f, |p| progress("office:offscrub", p, "")) {
        Ok(()) => {
            util::launch(&f.to_string_lossy(), "");
            log("Outil lancé — suivez les étapes de l'assistant.", Level::Success);
            status("office:offscrub", "Lancé", Level::Success);
        }
        Err(e) => {
            log(format!("Erreur : {e}"), Level::Error);
            status("office:offscrub", "Erreur", Level::Error);
        }
    }
}

// ───────────────────────── Navigateurs (extensions) ─────────────────────────

pub fn browser_open(exe: &str, url: &str) {
    let e = |v: &str| util::env_path(v);
    let roots: Vec<(Option<PathBuf>, &str)> = match exe {
        "chrome.exe" => vec![
            (e("LOCALAPPDATA"), "Google/Chrome/Application"),
            (e("ProgramFiles"), "Google/Chrome/Application"),
            (e("ProgramFiles(x86)"), "Google/Chrome/Application"),
        ],
        "msedge.exe" => vec![(e("ProgramFiles"), "Microsoft/Edge/Application"), (e("ProgramFiles(x86)"), "Microsoft/Edge/Application")],
        "firefox.exe" => vec![(e("ProgramFiles"), "Mozilla Firefox"), (e("ProgramFiles(x86)"), "Mozilla Firefox")],
        _ => vec![],
    };
    for (base, sub) in roots {
        let Some(base) = base else { continue };
        let p = base.join(sub).join(exe);
        if p.exists() && util::spawn_detached(&p, &[url]) {
            return;
        }
    }
    util::open_url(url);
}

// ───────────────────────── Outils tiers ─────────────────────────

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if e.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
            return Some(p);
        }
    }
    None
}

pub fn tool_run(scope: &str, t: &Tool) {
    match t.kind {
        ToolKind::Url => {
            util::open_url(t.url);
            status(scope, "Page ouverte dans le navigateur", Level::Success);
            return;
        }
        ToolKind::Memtest => {
            util::launch("mdsched.exe", "");
            status(scope, "Choisissez de redémarrer maintenant ou au prochain démarrage", Level::Success);
            return;
        }
        ToolKind::Defender => {
            status(scope, "Planification…", Level::Info);
            let r = util::ps("Start-MpWDOScan -ErrorAction Stop; exit 0", 120, "defender-offline");
            if r.code == 0 {
                status(scope, "Analyse planifiée — le PC va redémarrer", Level::Success);
                log("Analyse Windows Defender Offline planifiée, redémarrage imminent.", Level::Success);
            } else {
                status(scope, &format!("Code retour {}", r.code), Level::Warn);
                log(format!("{}{}", r.out.trim(), r.err.trim()), Level::Warn);
            }
            return;
        }
        _ => {}
    }
    let dest = util::tmp_file(t.file);
    status(scope, "Téléchargement…", Level::Info);
    log(format!("Téléchargement de {}…", t.name), Level::Info);
    if let Err(e) = util::download(t.url, &dest, |p| progress(scope, p, "")) {
        status(scope, &format!("Erreur : {e}"), Level::Error);
        log(format!("{} : {e}", t.name), Level::Error);
        return;
    }
    progress(scope, 100, "");
    if t.kind == ToolKind::Zip {
        let dir = util::tmp_file(t.id);
        util::safe_rm(&dir);
        status(scope, "Extraction…", Level::Info);
        util::ps(
            &format!("Expand-Archive -Force -LiteralPath '{}' -DestinationPath '{}'", util::ps_quote(&dest.to_string_lossy()), util::ps_quote(&dir.to_string_lossy())),
            300,
            "extraction",
        );
        match find_file(&dir, t.launch) {
            Some(exe) => {
                util::launch(&exe.to_string_lossy(), "");
                status(scope, "Extrait et lancé", Level::Success);
            }
            None => {
                util::open_path(&dir);
                status(scope, "Extrait — dossier ouvert", Level::Success);
            }
        }
    } else {
        util::launch(&dest.to_string_lossy(), "");
        status(scope, "Lancé — suivez les instructions", Level::Success);
    }
    log(format!("{} lancé.", t.name), Level::Success);
}

// ───────────────────────── Réseau ─────────────────────────

pub fn net_fix(ids: &[&str]) {
    let fixes: Vec<_> = catalog::NET_FIXES.iter().filter(|f| ids.contains(&f.id)).collect();
    log(format!("Exécution de {} commande(s) réseau…", fixes.len()), Level::Info);
    for (i, f) in fixes.iter().enumerate() {
        progress("global", (i * 100 / fixes.len().max(1)) as i32, f.cmd);
        log(format!("> {}", f.cmd), Level::Cmd);
        let mut lg = line_logger("   ");
        let r = run_with(f.cmd, Some(Duration::from_secs(120)), Some(&mut lg));
        let ok = r.code == 0;
        status(&format!("net:{}", f.id), if ok { "OK" } else { "" }, if ok { Level::Success } else { Level::Warn });
        if !ok {
            status(&format!("net:{}", f.id), &format!("Code {}", r.code), Level::Warn);
        }
    }
    progress("global", 100, "Terminé");
    if fixes.iter().any(|f| f.reboot) {
        log("Redémarrage recommandé pour appliquer les changements.", Level::Warn);
    }
    log("Toutes les corrections sont appliquées.", Level::Success);
}

#[derive(Clone, Debug, Default)]
pub struct Ping {
    pub host: String,
    pub ms: Option<u32>,
    pub loss: u32,
}

#[derive(Clone, Debug, Default)]
pub struct NetTest {
    pub gateway: Option<Ping>,
    pub internet: Ping,
    pub dns: bool,
}

fn ping(host: &str) -> Ping {
    let r = run_t(&format!("ping -n 4 {host}"), 20);
    let ms = Regex::new(r"(?i)(?:Moyenne|Average)\s*=\s*(\d+)\s*ms").unwrap().captures(&r.out).and_then(|c| c[1].parse().ok());
    let loss = Regex::new(r"\((\d+)\s*%").unwrap().captures(&r.out).and_then(|c| c[1].parse().ok()).unwrap_or(100);
    Ping { host: host.into(), ms, loss }
}

pub fn net_test() -> NetTest {
    log("Test de connectivité…", Level::Info);
    let gw = util::ps("(Get-NetIPConfiguration | Where-Object { $_.IPv4DefaultGateway } | Select-Object -First 1).IPv4DefaultGateway.NextHop", 30, "passerelle");
    let gw = gw.out.trim().to_string();
    let gateway = if gw.is_empty() { None } else { Some(ping(&gw)) };
    let internet = ping("1.1.1.1");
    let d = run_t("nslookup google.com", 15);
    let tail = d.out.lines().skip(2).collect::<Vec<_>>().join("\n");
    let dns = Regex::new(r"(?i)Addresses?:|Adresses?:").unwrap().is_match(&tail);
    let fm = |p: &Ping| p.ms.map(|m| m.to_string()).unwrap_or_else(|| "—".into());
    log(
        format!(
            "Passerelle {} · Internet {} ms ({} % perte) · DNS {}",
            gateway.as_ref().map(|g| format!("{} ms ({} % perte)", fm(g), g.loss)).unwrap_or_else(|| "absente".into()),
            fm(&internet),
            internet.loss,
            if dns { "OK" } else { "en échec" }
        ),
        if internet.ms.is_some() && dns { Level::Success } else { Level::Warn },
    );
    NetTest { gateway, internet, dns }
}

// ───────────────────────── WiFi ─────────────────────────

#[derive(Clone, Debug)]
pub struct Wifi {
    pub ssid: String,
    pub pass: String,
    pub auth: String,
}

fn after_colon(l: &str) -> String {
    l.split_once(':').map(|x| x.1.trim().to_string()).unwrap_or_default()
}

pub fn wifi_list() -> Vec<Wifi> {
    let r = run("netsh wlan show profiles");
    let re = Regex::new(r"(?i)Profil Tous les utilisateurs|All User Profile").unwrap();
    let names: Vec<String> = r.out.lines().filter(|l| re.is_match(l)).map(after_colon).filter(|s| !s.is_empty()).collect();
    let rk = Regex::new(r"(?i)Contenu de la cl|Key Content").unwrap();
    let ra = Regex::new(r"(?i)Authentification|Authentication").unwrap();
    names
        .into_iter()
        .map(|n| {
            let d = run(&format!("netsh wlan show profile name=\"{}\" key=clear", n.replace('"', "")));
            Wifi {
                pass: d.out.lines().find(|l| rk.is_match(l)).map(after_colon).unwrap_or_default(),
                auth: d.out.lines().find(|l| ra.is_match(l)).map(after_colon).unwrap_or_default(),
                ssid: n,
            }
        })
        .collect()
}

pub fn wifi_export() -> Option<PathBuf> {
    let dir = rfd::FileDialog::new().set_title("Dossier de destination des profils WiFi").pick_folder()?;
    log(format!("Export des profils WiFi vers {}…", dir.display()), Level::Info);
    let mut lg = line_logger("   ");
    let x = run_with(&format!("netsh wlan export profile folder=\"{}\" key=clear", dir.display()), None, Some(&mut lg));
    if x.code == 0 {
        log(format!("Profils exportés en XML dans {}", dir.display()), Level::Success);
        util::open_path(&dir);
    } else {
        log(format!("Code retour : {}", x.code), Level::Warn);
    }
    Some(dir)
}

pub fn wifi_import() -> usize {
    let Some(files) = rfd::FileDialog::new().set_title("Profils WiFi à importer (.xml)").add_filter("Profils WiFi", &["xml"]).pick_files() else { return 0 };
    let mut ok = 0;
    log(format!("Import de {} profil(s)…", files.len()), Level::Info);
    for f in &files {
        let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let x = run(&format!("netsh wlan add profile filename=\"{}\" user=all", f.display()));
        if x.code == 0 {
            ok += 1;
            log(format!("Importé : {name}"), Level::Success);
        } else {
            log(format!("Échec : {name} — {}", x.out.trim()), Level::Warn);
        }
    }
    log(format!("{ok}/{} profil(s) importé(s).", files.len()), if ok == files.len() { Level::Success } else { Level::Warn });
    ok
}

// ───────────────────────── Outlook / identifiants ─────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Cred {
    pub target: String,
    pub kind: String,
    pub user: String,
    pub outlook: bool,
}

pub fn creds_list() -> Vec<Cred> {
    let r = run("cmdkey /list");
    let rt = Regex::new(r"(?i)^(Cible|Target|Entrée cible|Nom de la cible)\s*:\s*(.*)$").unwrap();
    let rty = Regex::new(r"(?i)^Type\s*:\s*(.*)$").unwrap();
    let ru = Regex::new(r"(?i)^(Utilisateur|User)\s*:\s*(.*)$").unwrap();
    let mut v: Vec<Cred> = vec![];
    for raw in r.out.lines() {
        let l = raw.trim();
        if let Some(m) = rt.captures(l) {
            v.push(Cred { target: m[2].trim().to_string(), ..Default::default() });
            continue;
        }
        let Some(cur) = v.last_mut() else { continue };
        if let Some(m) = rty.captures(l) {
            cur.kind = m[1].trim().to_string();
        }
        if let Some(m) = ru.captures(l) {
            cur.user = m[2].trim().to_string();
        }
    }
    let kw = ["outlook", "office", "exchange", "msoffice", "microsoftoffice", "live.com", "microsoftaccount", "onedrive", "smtp", "imap", "mail"];
    for c in &mut v {
        let t = c.target.to_lowercase();
        c.outlook = kw.iter().any(|k| t.contains(k));
    }
    v
}

pub fn creds_manager() {
    run("control /name Microsoft.CredentialManager");
}

// ───────────────────────── Optimisation ─────────────────────────

pub fn winutil() {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("cmd.exe")
        .raw_arg("/d /s /c start \"WinUtil\" powershell -NoProfile -ExecutionPolicy Bypass -Command \"irm https://christitus.com/win | iex\"")
        .creation_flags(util::CREATE_NO_WINDOW)
        .spawn();
    log("WinUtil lancé dans une nouvelle fenêtre PowerShell.", Level::Success);
}

pub fn restore_point() -> bool {
    log("Création d'un point de restauration…", Level::Info);
    let r = util::ps(
        "Enable-ComputerRestore -Drive \"$env:SystemDrive\\\"; Checkpoint-Computer -Description 'RGA Tools' -RestorePointType MODIFY_SETTINGS; if ($?) { 'OK' } else { 'KO' }",
        300,
        "point-restauration",
    );
    let ok = r.out.contains("OK");
    if ok {
        log("Point de restauration créé.", Level::Success);
    } else {
        let msg = if r.err.trim().is_empty() { r.out.trim() } else { r.err.trim() };
        let first = msg.lines().next().filter(|s| !s.is_empty()).unwrap_or("un seul point par 24 h est autorisé par défaut");
        log(format!("Point de restauration non créé : {first}"), Level::Warn);
    }
    ok
}

pub fn clean_temp() -> i64 {
    log("Nettoyage des fichiers temporaires…", Level::Info);
    let r = util::ps_json(
        r#"$paths = @($env:TEMP, "$env:SystemRoot\Temp", "$env:SystemRoot\SoftwareDistribution\Download", "$env:LOCALAPPDATA\Microsoft\Windows\INetCache", "$env:LOCALAPPDATA\CrashDumps")
$freed = 0
foreach ($p in $paths) { if (Test-Path $p) { Get-ChildItem $p -Recurse -Force -ErrorAction SilentlyContinue | Where-Object { -not $_.PSIsContainer } | ForEach-Object { $s = $_.Length; try { Remove-Item $_.FullName -Force -ErrorAction Stop; $freed += $s } catch {} } } }
Clear-RecycleBin -Force -ErrorAction SilentlyContinue
[math]::Round($freed/1MB)"#,
        600,
        "nettoyage-temp",
    );
    let mb = r.as_ref().and_then(|v| util::jf(v)).unwrap_or(0.0) as i64;
    log(format!("{mb} Mo libérés (fichiers temporaires, cache Windows Update, corbeille)."), Level::Success);
    crate::intervention::edit(|i| i.freed_mb += mb);
    mb
}

pub fn repair(which: &str) {
    let cmd = match which {
        "sfc" => "sfc /scannow",
        "dism" => "DISM /Online /Cleanup-Image /RestoreHealth",
        _ => return,
    };
    log(format!("> {cmd}"), Level::Cmd);
    progress("global", -1, cmd);
    let re = Regex::new(r"(\d+(?:[.,]\d+)?)\s*%").unwrap();
    let mut last = -1;
    let mut f = |l: &str| {
        let c = l.replace('\0', "");
        let c = c.trim();
        if let Some(m) = re.captures(c) {
            let p = m[1].replace(',', ".").parse::<f64>().map(|x| x.round() as i32).unwrap_or(0);
            if p != last {
                last = p;
                progress("global", p, cmd);
            }
            return;
        }
        if !c.is_empty() {
            log(format!("   {c}"), Level::Dim);
        }
    };
    let r = run_with(cmd, Some(Duration::from_secs(7200)), Some(&mut f));
    progress("global", 100, "Terminé");
    log(format!("{cmd} terminé (code {}).", r.code), if r.code == 0 { Level::Success } else { Level::Warn });
}

// ───────────────────────── Licences ─────────────────────────

const SLMGR: &str = "cscript //nologo \"%windir%\\System32\\slmgr.vbs\"";

fn ospp_path() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(|v| util::env_path(v))
        .flat_map(|b| ["Office16", "Office15"].map(|v| b.join("Microsoft Office").join(v).join("OSPP.VBS")))
        .find(|p| p.exists())
}

#[derive(Clone, Debug, Default)]
pub struct LicStatus {
    pub windows: String,
    pub office: Option<String>,
}

pub fn lic_status() -> LicStatus {
    log("Lecture du statut de licence Windows…", Level::Info);
    let a = run(&format!("{SLMGR} /dli"));
    let b = run(&format!("{SLMGR} /xpr"));
    let office = ospp_path().map(|o| {
        log("Lecture du statut de licence Office…", Level::Info);
        run(&format!("cscript //nologo \"{}\" /dstatus", o.display())).out.trim().to_string()
    });
    LicStatus { windows: format!("{}\n{}", a.out, b.out).trim().to_string(), office }
}

pub fn lic_windows_key(key: &str) -> bool {
    if !key_ok(key) {
        log("Format de clé invalide (XXXXX-XXXXX-XXXXX-XXXXX-XXXXX).", Level::Error);
        return false;
    }
    log("Installation de la clé produit Windows…", Level::Info);
    let mut lg = line_logger("   ");
    let i = run_with(&format!("{SLMGR} /ipk {}", key.trim().to_uppercase()), None, Some(&mut lg));
    if i.code != 0 {
        log("Échec de l'installation de la clé.", Level::Error);
        return false;
    }
    log("Activation en ligne…", Level::Info);
    let a = run_with(&format!("{SLMGR} /ato"), None, Some(&mut lg));
    if a.code == 0 {
        log("Windows activé.", Level::Success);
    } else {
        log("Activation non confirmée — vérifiez le statut.", Level::Warn);
    }
    a.code == 0
}

pub fn lic_office_key(key: &str) -> bool {
    let Some(ospp) = ospp_path() else {
        log("Office (OSPP.VBS) introuvable sur ce poste.", Level::Error);
        return false;
    };
    if !key_ok(key) {
        log("Format de clé invalide.", Level::Error);
        return false;
    }
    log("Installation de la clé produit Office…", Level::Info);
    let mut lg = line_logger("   ");
    run_with(&format!("cscript //nologo \"{}\" /inpkey:{}", ospp.display(), key.trim().to_uppercase()), None, Some(&mut lg));
    let a = run_with(&format!("cscript //nologo \"{}\" /act", ospp.display()), None, Some(&mut lg));
    let l = a.out.to_lowercase();
    let ok = l.contains("successful") || l.contains("réussi");
    if ok {
        log("Office activé.", Level::Success);
    } else {
        log("Activation Office non confirmée — vérifiez le statut.", Level::Warn);
    }
    ok
}

// ───────────────────────── Divers ─────────────────────────

/// Attente utilitaire avec délai maximal (utilisée par l'interface pour des sondages courts).
pub fn wait_until(max: Duration, mut f: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < max {
        if f() {
            return true;
        }
        util::sleep_ms(200);
    }
    false
}
