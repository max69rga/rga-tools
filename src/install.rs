//! Installation silencieuse des logiciels, en mode fiable.
//!
//! Causes d'installations incomplètes corrigées par ce module :
//! - téléchargement tronqué ou page HTML à la place de l'installeur → taille et signature vérifiées,
//!   3 tentatives, fichier `.part` renommé seulement quand il est complet ;
//! - installeur « lanceur » qui rend la main avant la fin (Adobe Reader, AnyDesk…) → l'installeur
//!   tourne dans un objet de tâche Windows (job) et on attend la fin de tous ses sous-processus
//!   d'installation, pas seulement du premier ;
//! - installation suivante démarrée alors que Windows Installer est encore occupé (erreur 1618) →
//!   attente que Windows Installer soit libre avant chaque logiciel, nouvel essai si 1618 ;
//! - installeur supprimé pendant qu'un sous-processus le lit encore → suppression après la fin réelle ;
//! - installeur bloqué sur une fenêtre cachée → arrêt de toute l'arborescence au bout du délai ;
//! - code de retour 0 sans rien d'installé → vérification dans la liste des programmes installés
//!   (registre), avec un second essai si le logiciel n'y apparaît pas.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::catalog::{self, Program};
use crate::util::{self, Level, log, progress, status};

/// Durée maximale d'une installation avant arrêt forcé (installeur bloqué).
const INSTALL_TIMEOUT: Duration = Duration::from_secs(25 * 60);
/// Attente maximale des sous-processus après la fin de l'installeur principal.
const CHILDREN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Attente maximale que Windows Installer se libère.
const MSI_BUSY_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Téléchargements menés en parallèle pendant que les installations s'enchaînent.
const PARALLEL_DOWNLOADS: usize = 3;

// ───────────────────────── Programmes installés (registre) ─────────────────────────

/// Programme trouvé dans « Applications installées ».
#[derive(Clone, Debug)]
pub struct Found {
    pub name: String,
    pub version: String,
}

/// Parcourt les clés de désinstallation (machine 64 / 32 bits et utilisateur).
fn uninstall_entries() -> Vec<Found> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
    const PATH: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut out = vec![];
    let roots = [
        (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_64KEY),
        (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_32KEY),
        (HKEY_CURRENT_USER, KEY_READ),
    ];
    for (hive, flags) in roots {
        let Ok(k) = RegKey::predef(hive).open_subkey_with_flags(PATH, flags) else { continue };
        for sub in k.enum_keys().flatten() {
            let Ok(e) = k.open_subkey_with_flags(&sub, flags) else { continue };
            let name: String = e.get_value("DisplayName").unwrap_or_default();
            if name.trim().is_empty() {
                continue;
            }
            let version: String = e.get_value("DisplayVersion").unwrap_or_default();
            out.push(Found { name: name.trim().to_string(), version: version.trim().to_string() });
        }
    }
    out
}

fn find_in(entries: &[Found], p: &Program) -> Option<Found> {
    let re = regex::Regex::new(p.detect).ok()?;
    entries.iter().filter(|e| re.is_match(&e.name)).max_by(|a, b| crate::updater::cmp(&a.version, &b.version).cmp(&0)).cloned()
}

/// Version installée de chaque logiciel du catalogue (absent = non installé).
pub fn installed_map() -> HashMap<&'static str, Found> {
    let entries = uninstall_entries();
    catalog::programs().iter().filter_map(|p| find_in(&entries, p).map(|f| (p.id, f))).collect()
}

pub fn installed(p: &Program) -> Option<Found> {
    find_in(&uninstall_entries(), p)
}

// ───────────────────────── Téléchargement vérifié ─────────────────────────

fn download_agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_recv_body(Some(Duration::from_secs(30 * 60)))
        .build()
        .new_agent()
}

fn download_once(url: &str, part: &Path, on_pct: &mut dyn FnMut(i32)) -> Result<u64, String> {
    let resp = download_agent()
        .get(url)
        .header("User-Agent", util::UA)
        .header("Accept", "application/octet-stream,*/*")
        .header("Accept-Language", "fr-FR,fr;q=0.9")
        .call()
        .map_err(|e| e.to_string())?;
    let st = resp.status().as_u16();
    if !(200..300).contains(&st) {
        return Err(format!("le serveur a répondu HTTP {st}"));
    }
    let total: u64 = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut reader = resp.into_body().into_with_config().limit(u64::MAX).reader();
    let mut out = std::fs::File::create(part).map_err(|e| format!("écriture impossible ({e})"))?;
    let mut buf = vec![0u8; 256 * 1024];
    let (mut got, mut last) = (0u64, -2i32);
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("connexion interrompue ({e})"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| format!("écriture impossible ({e})"))?;
        got += n as u64;
        let pct = if total > 0 { ((got * 100) / total) as i32 } else { -1 };
        if pct != last {
            last = pct;
            on_pct(pct);
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    drop(out);
    if total > 0 && got != total {
        return Err(format!("fichier incomplet ({} sur {} Mo)", got / 1_048_576, total / 1_048_576));
    }
    Ok(got)
}

/// Vérifie que le fichier est bien un installeur (et pas une page d'erreur HTML).
fn check_signature(file: &Path, msi: bool) -> Result<(), String> {
    let mut head = [0u8; 8];
    let mut f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let n = f.read(&mut head).map_err(|e| e.to_string())?;
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    if size < 100 * 1024 {
        return Err(format!("fichier trop petit ({} Ko) : le lien de téléchargement a probablement changé", size / 1024));
    }
    let ok = if msi { n >= 8 && head == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] } else { n >= 2 && &head[..2] == b"MZ" };
    if ok { Ok(()) } else { Err("le fichier reçu n'est pas un installeur (page web à la place ?)".into()) }
}

/// Téléchargement avec 3 tentatives ; le fichier final n'existe que s'il est complet et valide.
pub fn download_verified(url: &str, dest: &Path, msi: bool, mut on_pct: impl FnMut(i32)) -> Result<(), String> {
    let part = dest.with_extension(format!("{}.part", dest.extension().and_then(|e| e.to_str()).unwrap_or("bin")));
    let mut last_err = String::new();
    for attempt in 1..=3 {
        if attempt > 1 {
            std::thread::sleep(Duration::from_secs(if attempt == 2 { 3 } else { 10 }));
        }
        let r = download_once(url, &part, &mut on_pct).and_then(|_| check_signature(&part, msi));
        match r {
            Ok(()) => {
                let _ = std::fs::remove_file(dest);
                return std::fs::rename(&part, dest).map_err(|e| e.to_string());
            }
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                last_err = e;
            }
        }
    }
    Err(last_err)
}

// ───────────────────────── Windows Installer ─────────────────────────

/// Vrai si Windows Installer exécute déjà une installation (verrou global `_MSIExecute`).
fn msi_busy() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    use windows::core::w;
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Global\\_MSIExecute")) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}

/// Attend que Windows Installer soit libre. Renvoie faux si le délai est dépassé.
fn wait_msi_free(scope: &str) -> bool {
    if !msi_busy() {
        return true;
    }
    status(scope, "En attente de Windows Installer…", Level::Info);
    log("Windows Installer est occupé par une autre installation (Windows Update ?) : attente…", Level::Info);
    let t = Instant::now();
    while t.elapsed() < MSI_BUSY_TIMEOUT {
        std::thread::sleep(Duration::from_secs(2));
        if !msi_busy() {
            std::thread::sleep(Duration::from_secs(2));
            if !msi_busy() {
                return true;
            }
        }
    }
    false
}

// ───────────────────────── Exécution suivie (objet de tâche) ─────────────────────────

struct Job(windows::Win32::Foundation::HANDLE);

impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

impl Job {
    fn new() -> Option<Job> {
        unsafe { windows::Win32::System::JobObjects::CreateJobObjectW(None, windows::core::PCWSTR::null()).ok().map(Job) }
    }

    fn assign(&self, child: &std::process::Child) -> bool {
        let h = windows::Win32::Foundation::HANDLE(child.as_raw_handle());
        unsafe { windows::Win32::System::JobObjects::AssignProcessToJobObject(self.0, h).is_ok() }
    }

    fn pids(&self) -> Vec<u32> {
        use windows::Win32::System::JobObjects::{JOBOBJECT_BASIC_PROCESS_ID_LIST, JobObjectBasicProcessIdList, QueryInformationJobObject};
        // En-tête (2 × u32) puis jusqu'à 256 identifiants.
        #[repr(C)]
        struct List {
            head: JOBOBJECT_BASIC_PROCESS_ID_LIST,
            more: [usize; 255],
        }
        let mut l = List { head: JOBOBJECT_BASIC_PROCESS_ID_LIST::default(), more: [0; 255] };
        let ok = unsafe { QueryInformationJobObject(Some(self.0), JobObjectBasicProcessIdList, &mut l as *mut List as *mut _, std::mem::size_of::<List>() as u32, None).is_ok() };
        if !ok {
            return vec![];
        }
        let n = (l.head.NumberOfProcessIdsInList as usize).min(256);
        let base = std::ptr::addr_of!(l.head.ProcessIdList) as *const usize;
        (0..n).map(|i| unsafe { *base.add(i) } as u32).collect()
    }

    fn terminate(&self) {
        unsafe {
            let _ = windows::Win32::System::JobObjects::TerminateJobObject(self.0, 1);
        }
    }
}

fn image_path(pid: u32) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Un sous-processus restant fait-il encore partie de l'installation ?
/// (les programmes installés lancés à la fin — AnyDesk, par exemple — ne sont pas attendus).
fn is_installer_process(path: &str, installer: &Path) -> bool {
    let p = path.to_lowercase();
    let name = p.rsplit('\\').next().unwrap_or(&p).to_string();
    let temp = std::env::temp_dir().to_string_lossy().to_lowercase();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase();
    let inst = installer.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    name == inst
        || p.starts_with(&temp)
        || p.starts_with(&format!(r"{windir}\installer"))
        || ["msiexec", "setup", "install", "unins", "_is", ".tmp"].iter().any(|k| name.contains(k))
}

pub struct RunResult {
    pub code: i32,
    pub timed_out: bool,
}

/// Lance l'installeur et attend la fin réelle de l'installation (sous-processus compris).
pub fn run_tracked(exe: &str, args: &str, installer: &Path, scope: &str) -> RunResult {
    let job = Job::new();
    let mut child = match Command::new(exe).raw_arg(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(c) => c,
        Err(e) => {
            if e.raw_os_error() == Some(740) {
                log("Impossible de lancer l'installeur : droits administrateur nécessaires (relancez RGA Tools en administrateur).", Level::Error);
                return RunResult { code: 740, timed_out: false };
            }
            log(format!("Impossible de lancer l'installeur : {e}"), Level::Error);
            return RunResult { code: -1, timed_out: false };
        }
    };
    let tracked = job.as_ref().is_some_and(|j| j.assign(&child));
    let start = Instant::now();
    let mut code: Option<i32> = None;
    let mut main_done_at: Option<Instant> = None;
    let mut said_wait = false;
    loop {
        if code.is_none() {
            if let Ok(Some(st)) = child.try_wait() {
                code = Some(st.code().unwrap_or(-1));
                main_done_at = Some(Instant::now());
            }
        }
        if let Some(c) = code {
            // Installeur principal terminé : reste-t-il des sous-processus d'installation ?
            let pending: Vec<String> = match (&job, tracked) {
                (Some(j), true) => j.pids().into_iter().filter_map(image_path).filter(|p| is_installer_process(p, installer)).collect(),
                _ => vec![],
            };
            if pending.is_empty() {
                return RunResult { code: c, timed_out: false };
            }
            if !said_wait {
                said_wait = true;
                let names: Vec<&str> = pending.iter().map(|p| p.rsplit('\\').next().unwrap_or(p)).collect();
                log(format!("   L'installeur a rendu la main, fin de l'installation en cours ({})…", names.join(", ")), Level::Info);
                status(scope, "Finalisation…", Level::Info);
            }
            if main_done_at.is_some_and(|t| t.elapsed() > CHILDREN_TIMEOUT) {
                log("   Des processus d'installation tournent encore : on passe à la suite sans les attendre.", Level::Warn);
                return RunResult { code: c, timed_out: true };
            }
        } else if start.elapsed() > INSTALL_TIMEOUT {
            log(format!("   Installation bloquée depuis {} min : arrêt de l'installeur.", INSTALL_TIMEOUT.as_secs() / 60), Level::Error);
            match (&job, tracked) {
                (Some(j), true) => j.terminate(),
                _ => {
                    let _ = child.kill();
                }
            }
            let _ = child.wait();
            return RunResult { code: -1, timed_out: true };
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Lien de téléchargement de la dernière version (repli : lien du catalogue).
fn resolve_url(p: &Program, x86: bool) -> String {
    let fixed = if x86 { p.x86 } else { p.x64 }.to_string();
    let page = |url: &str| download_agent().get(url).header("User-Agent", util::UA).call().ok().and_then(|r| r.into_body().read_to_string().ok()).unwrap_or_default();
    // Plus haut numéro de version parmi les fichiers qui correspondent au motif (groupe 1 = version).
    let latest = |html: &str, pat: &str| -> Option<String> {
        let re = regex::Regex::new(pat).ok()?;
        re.captures_iter(html).max_by(|a, b| crate::updater::cmp(&a[1], &b[1]).cmp(&0)).map(|c| c[0].to_string())
    };
    let found = match p.id {
        // Le dossier « last » de VideoLAN ne contient que la dernière version : un nom figé finit
        // par installer une version plus ancienne que celle du PC, puis par une erreur 404.
        "vlc" => {
            let dir = if x86 { "win32" } else { "win64" };
            let base = format!("https://download.videolan.org/pub/videolan/vlc/last/{dir}/");
            latest(&page(&base), &format!(r"vlc-([\d.]+)-{dir}\.exe")).map(|f| format!("{base}{f}"))
        }
        // WinRAR : dernière version publiée, en français quand elle existe.
        "winrar" => {
            let html = page("https://www.rarlab.com/download.htm");
            let (fr, en) = if x86 { (r"wrar(\d+)fr\.exe", r"wrar(\d+)\.exe") } else { (r"winrar-x64-(\d+)fr\.exe", r"winrar-x64-(\d+)\.exe") };
            latest(&html, fr).or_else(|| latest(&html, en)).map(|f| format!("https://www.rarlab.com/rar/{f}"))
        }
        _ => None,
    };
    found.unwrap_or(fixed)
}

// ───────────────────────── Installation d'un logiciel ─────────────────────────

#[derive(Clone, Debug)]
pub enum Outcome {
    /// Installé (ou mis à jour) et vérifié dans les programmes installés.
    Ok { version: String, before: Option<String> },
    /// L'installeur dit « réussi » mais le logiciel n'apparaît pas dans les programmes installés.
    Unverified(String),
    Failed(String),
}

impl Outcome {
    pub fn ok(&self) -> bool {
        matches!(self, Outcome::Ok { .. })
    }
}

fn exit_meaning(code: i32) -> String {
    match code {
        1602 | 1223 => "installation annulée".into(),
        1603 => "erreur fatale de Windows Installer (1603)".into(),
        1618 => "une autre installation était en cours (1618)".into(),
        1619 | 1620 => "paquet d'installation illisible (fichier corrompu)".into(),
        1625 | 1643 => "installation bloquée par une stratégie de sécurité".into(),
        1638 => "une autre version est déjà installée (1638)".into(),
        -1 => "l'installeur n'a pas pu s'exécuter ou a été arrêté".into(),
        740 => "droits administrateur nécessaires".into(),
        c => format!("code de retour {c}"),
    }
}

fn file_name(p: &Program, x86: bool) -> PathBuf {
    let arch = if x86 { "x86" } else { "x64" };
    let stamp = std::process::id();
    util::tmp_file(&format!("SilentInstall_{}_{arch}_{stamp}{}", p.id, if p.msi { ".msi" } else { ".exe" }))
}

/// Exécute l'installeur déjà téléchargé, vérifie le résultat ; un second essai si nécessaire.
fn install_file(p: &Program, file: &Path) -> Outcome {
    let scope = format!("soft:{}", p.id);
    let before = installed(p).map(|f| f.version);
    if let Some(g) = p.uninstall_guid {
        if wait_msi_free(&scope) {
            log(format!("Désinstallation de l'ancienne version de {} (si présente)…", p.name), Level::Info);
            let _ = run_tracked("msiexec.exe", &format!("/x {g} /qn /norestart"), file, &scope);
        }
    }
    let logs = util::tmp_dir().join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let msi_log = logs.join(format!("{}.log", p.id));
    let mut last = Outcome::Failed("non exécuté".into());
    for attempt in 1..=2 {
        if !wait_msi_free(&scope) {
            last = Outcome::Failed("Windows Installer est resté occupé plus de 10 minutes".into());
            break;
        }
        status(&scope, if attempt == 1 { "Installation…" } else { "Nouvel essai…" }, Level::Info);
        progress(&scope, -1, "");
        log(format!("Installation silencieuse de {}{}…", p.name, if attempt > 1 { " (2e essai)" } else { "" }), Level::Info);
        let f = file.display();
        let r = if p.msi {
            run_tracked("msiexec.exe", &format!("/i \"{f}\" {} /L*v \"{}\"", p.args, msi_log.display()), file, &scope)
        } else {
            run_tracked(&f.to_string(), p.args, file, &scope)
        };
        let code_ok = [0, 3010, 1641].contains(&r.code);
        // Le registre peut être mis à jour juste après la fin des processus.
        let mut found = installed(p);
        for _ in 0..6 {
            if found.as_ref().is_some_and(|f| Some(&f.version) != before.as_ref() || before.is_none() || code_ok) {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
            found = installed(p);
        }
        if r.code == 3010 || r.code == 1641 {
            log(format!("   {} demande un redémarrage du PC pour terminer.", p.name), Level::Warn);
        }
        match found {
            // Réussite : code de succès (ou « version déjà installée ») et logiciel bien présent.
            Some(f) if code_ok || r.code == 1638 => return Outcome::Ok { version: f.version, before },
            None if code_ok => {
                last = Outcome::Unverified("l'installeur a terminé sans erreur mais le logiciel n'apparaît pas dans les programmes installés".into());
            }
            _ => {
                let mut why = exit_meaning(r.code);
                if r.timed_out {
                    why = format!("{why} — délai dépassé");
                }
                if p.msi && msi_log.exists() {
                    why = format!("{why} — journal : {}", msi_log.display());
                }
                last = Outcome::Failed(why);
                // Annulation ou stratégie : un nouvel essai ne changera rien.
                if [1602, 1223, 1625, 1643, 740].contains(&r.code) {
                    break;
                }
            }
        }
        if attempt == 1 {
            log(format!("   {} : {} — nouvel essai…", p.name, describe(&last)), Level::Warn);
            std::thread::sleep(Duration::from_secs(3));
        }
    }
    last
}

// ───────────────────────── winget ─────────────────────────

/// Chemin de winget (gestionnaire de paquets de Windows), s'il est présent.
pub fn winget_exe() -> Option<PathBuf> {
    static W: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    W.get_or_init(|| {
        let local = util::env_path("LOCALAPPDATA").map(|d| d.join(r"Microsoft\WindowsApps\winget.exe"));
        if let Some(p) = local.filter(|p| p.exists()) {
            return Some(p);
        }
        let out = util::run_t("where winget.exe", 10);
        out.out.lines().map(str::trim).find(|l| l.to_lowercase().ends_with("winget.exe")).map(PathBuf::from)
    })
    .clone()
}

/// Codes winget qui signifient « déjà installé / rien à mettre à jour ».
const WINGET_ALREADY: [i32; 2] = [0x8A15_002Bu32 as i32, 0x8A15_0061u32 as i32];

fn winget_meaning(code: i32) -> String {
    match code as u32 {
        0x8A15_0014 => "winget : aucun paquet ne correspond".into(),
        0x8A15_0007 | 0x8A15_0008 => "winget : téléchargement impossible (connexion ?)".into(),
        0x8A15_0010 | 0x8A15_002E => "winget : installation refusée par l'installeur".into(),
        0x8A15_0101..=0x8A15_01FF => format!("winget : erreur de l'installeur (0x{:08X})", code as u32),
        _ if code > 0 && code < 0x10000 => exit_meaning(code),
        _ => format!("winget : code 0x{:08X}", code as u32),
    }
}

/// Lance `winget install` pour un paquet (silencieux, accords acceptés). Renvoie le code de retour.
pub fn winget_install(id: &str, x86: bool, scope: &str) -> RunResult {
    let Some(exe) = winget_exe() else {
        return RunResult { code: -1, timed_out: false };
    };
    let arch = if x86 { " --architecture x86" } else { "" };
    let args = format!("install --id {id} --exact --silent --accept-package-agreements --accept-source-agreements --disable-interactivity{arch}");
    run_tracked(&exe.to_string_lossy(), &args, &exe, scope)
}

/// Installe un logiciel du catalogue avec winget, puis vérifie sa présence.
fn install_winget(p: &Program, x86: bool) -> Outcome {
    let scope = format!("soft:{}", p.id);
    let id = p.winget_id(x86);
    if id.is_empty() {
        return Outcome::Failed("pas d'identifiant winget".into());
    }
    if winget_exe().is_none() {
        return Outcome::Failed("winget n'est pas disponible sur ce PC".into());
    }
    let before = installed(p).map(|f| f.version);
    if !wait_msi_free(&scope) {
        return Outcome::Failed("Windows Installer est resté occupé plus de 10 minutes".into());
    }
    status(&scope, "Installation via winget…", Level::Info);
    progress(&scope, -1, "");
    log(format!("Installation de {} via winget ({id})…", p.name), Level::Info);
    let r = winget_install(id, x86, &scope);
    let code_ok = r.code == 0 || WINGET_ALREADY.contains(&r.code) || [3010, 1641].contains(&r.code);
    let mut found = installed(p);
    for _ in 0..10 {
        if found.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
        found = installed(p);
    }
    match found {
        Some(f) if code_ok => Outcome::Ok { version: f.version, before },
        None if code_ok => Outcome::Unverified("winget a terminé sans erreur mais le logiciel n'apparaît pas dans les programmes installés".into()),
        _ => Outcome::Failed(if r.timed_out { "winget : délai dépassé".into() } else { winget_meaning(r.code) }),
    }
}

/// Résultat de recherche winget.
#[derive(Clone, Debug)]
pub struct WingetHit {
    pub name: String,
    pub id: String,
    pub version: String,
}

/// Recherche dans le dépôt winget (tableau texte : colonnes repérées sur la ligne d'en-tête).
pub fn winget_search(query: &str) -> Result<Vec<WingetHit>, String> {
    let exe = winget_exe().ok_or("winget n'est pas disponible sur ce PC")?;
    let q: String = query.chars().filter(|c| c.is_alphanumeric() || " .-+_".contains(*c)).collect();
    let q = q.trim();
    if q.len() < 2 {
        return Err("saisissez au moins 2 caractères".into());
    }
    let out = util::run_t(&format!("\"{}\" search \"{q}\" --source winget --count 40 --accept-source-agreements --disable-interactivity", exe.display()), 90);
    let lines: Vec<&str> = out.out.lines().map(|l| l.rsplit('\r').next().unwrap_or(l)).collect();
    let Some(dash) = lines.iter().position(|l| l.trim_start().starts_with("---")) else {
        return Ok(vec![]);
    };
    if dash == 0 {
        return Ok(vec![]);
    }
    // En-tête : Nom/Name, ID/Id, Version, … : début de chaque colonne (en caractères).
    let header: Vec<char> = lines[dash - 1].trim_start_matches(|c: char| !c.is_alphanumeric()).chars().collect();
    let skip = lines[dash - 1].chars().count() - header.len();
    let mut starts = vec![];
    for i in 0..header.len() {
        if header[i] != ' ' && (i == 0 || header[i - 1] == ' ') {
            starts.push(i + skip);
        }
    }
    if starts.len() < 3 {
        return Ok(vec![]);
    }
    let col = |row: &Vec<char>, k: usize| -> String {
        let a = starts[k].min(row.len());
        let b = starts.get(k + 1).copied().unwrap_or(row.len()).min(row.len());
        row[a..b].iter().collect::<String>().trim().to_string()
    };
    Ok(lines[dash + 1..]
        .iter()
        .map(|l| l.chars().collect::<Vec<char>>())
        .filter(|r| r.len() > starts[2])
        .map(|r| WingetHit { name: col(&r, 0), id: col(&r, 1), version: col(&r, 2) })
        .filter(|h| !h.id.is_empty() && !h.id.contains(' '))
        .collect())
}

/// Installe un paquet trouvé par la recherche winget (pas de vérification par le registre).
pub fn winget_install_hit(h: &WingetHit) -> bool {
    let scope = format!("winget:{}", h.id);
    if !wait_msi_free(&scope) {
        log("Windows Installer est resté occupé plus de 10 minutes.", Level::Error);
        return false;
    }
    log(format!("Installation de {} via winget ({})…", h.name, h.id), Level::Info);
    status(&scope, "Installation…", Level::Info);
    let r = winget_install(&h.id, false, &scope);
    if r.code == 0 || WINGET_ALREADY.contains(&r.code) {
        let txt = if r.code == 0 { "installé" } else { "déjà installé" };
        log(format!("{} : {txt}.", h.name), Level::Success);
        status(&scope, if r.code == 0 { "Installé" } else { "Déjà installé" }, Level::Success);
        true
    } else {
        log(format!("{} : échec — {}.", h.name, winget_meaning(r.code)), Level::Error);
        status(&scope, "Échec — voir le journal", Level::Error);
        false
    }
}

fn describe(o: &Outcome) -> String {
    match o {
        Outcome::Ok { version, .. } => format!("installé (version {version})"),
        Outcome::Unverified(w) | Outcome::Failed(w) => w.clone(),
    }
}

// ───────────────────────── File d'installation ─────────────────────────

/// Ok(None) : rien à télécharger (installation par winget).
type Slot = Mutex<Option<Result<Option<PathBuf>, String>>>;

/// Installe la sélection : téléchargements en parallèle (3 à la fois), installations une par une,
/// dans l'ordre, chacune vérifiée. items : (id, x86).
pub fn install_all(items: &[(String, bool)]) -> Vec<(&'static Program, Outcome)> {
    let progs: Vec<(&'static Program, bool)> = items.iter().filter_map(|(id, x86)| catalog::program(id).map(|p| (p, *x86))).collect();
    let n = progs.len();
    if n == 0 {
        return vec![];
    }
    cleanup_old_files();
    for (p, _) in &progs {
        status(&format!("soft:{}", p.id), "En attente…", Level::Info);
        progress(&format!("soft:{}", p.id), 0, "");
    }
    let slots: Arc<Vec<Slot>> = Arc::new((0..n).map(|_| Mutex::new(None)).collect());
    let ready = Arc::new(Condvar::new());
    let next = Arc::new(Mutex::new(0usize));
    let mut workers = vec![];
    for _ in 0..PARALLEL_DOWNLOADS.min(n) {
        let (slots, ready, next, progs) = (slots.clone(), ready.clone(), next.clone(), progs.clone());
        workers.push(std::thread::spawn(move || {
            loop {
                let i = {
                    let mut k = next.lock().unwrap();
                    if *k >= progs.len() {
                        break;
                    }
                    *k += 1;
                    *k - 1
                };
                let (p, x86) = progs[i];
                let scope = format!("soft:{}", p.id);
                if !p.direct() || (p.winget_first && winget_exe().is_some()) {
                    status(&scope, "En attente d'installation (winget)", Level::Info);
                    *slots[i].lock().unwrap() = Some(Ok(None));
                    ready.notify_all();
                    continue;
                }
                let url = resolve_url(p, x86);
                let file = file_name(p, x86);
                status(&scope, "Téléchargement…", Level::Info);
                log(format!("Téléchargement de {} ({})…", p.name, if x86 { "x86" } else { "x64" }), Level::Info);
                let r = download_verified(&url, &file, p.msi, |pct| progress(&scope, pct, "")).map(|_| Some(file));
                match &r {
                    Ok(_) => status(&scope, "Téléchargé — en attente d'installation", Level::Info),
                    Err(e) => {
                        log(format!("Téléchargement de {} impossible : {e}", p.name), Level::Error);
                        status(&scope, "Échec du téléchargement", Level::Error);
                    }
                }
                *slots[i].lock().unwrap() = Some(r);
                ready.notify_all();
            }
        }));
    }

    let mut results = vec![];
    for (i, (p, x86)) in progs.iter().enumerate() {
        let scope = format!("soft:{}", p.id);
        progress("global", (i * 100 / n) as i32, &format!("{} ({}/{n})", p.name, i + 1));
        let dl = {
            let mut s = slots[i].lock().unwrap();
            while s.is_none() {
                s = ready.wait(s).unwrap();
            }
            s.take().unwrap()
        };
        let can_winget = !p.winget.is_empty() && winget_exe().is_some();
        let mut outcome = match dl {
            Err(e) if can_winget => {
                log(format!("   {} : téléchargement direct impossible, passage par winget.", p.name), Level::Warn);
                let _ = e;
                install_winget(p, *x86)
            }
            Err(e) => Outcome::Failed(format!("téléchargement : {e}")),
            Ok(None) => install_winget(p, *x86),
            Ok(Some(file)) => {
                let o = install_file(p, &file);
                util::safe_rm(&file);
                if !o.ok() && can_winget {
                    log(format!("   {} : {} — nouvel essai via winget…", p.name, describe(&o)), Level::Warn);
                    install_winget(p, *x86)
                } else {
                    o
                }
            }
        };
        // winget d'abord (ex. Adobe) : en cas d'échec, lien direct du catalogue.
        if !outcome.ok() && p.winget_first && p.direct() {
            log(format!("   {} : {} — essai avec le lien direct…", p.name, describe(&outcome)), Level::Warn);
            let file = file_name(p, *x86);
            status(&scope, "Téléchargement…", Level::Info);
            outcome = match download_verified(&resolve_url(p, *x86), &file, p.msi, |pct| progress(&scope, pct, "")) {
                Ok(()) => {
                    let o = install_file(p, &file);
                    util::safe_rm(&file);
                    o
                }
                Err(e) => Outcome::Failed(format!("téléchargement : {e}")),
            };
        }
        progress(&scope, 100, "");
        match &outcome {
            Outcome::Ok { version, before } => {
                let v = if version.is_empty() { String::new() } else { format!(" {version}") };
                let txt = match before {
                    Some(b) if b == version => format!("Déjà à jour{v}"),
                    Some(b) if !b.is_empty() => format!("Mis à jour {b} → {}", version),
                    _ => format!("Installé{v}"),
                };
                log(format!("{} : {}.", p.name, txt.to_lowercase()), Level::Success);
                status(&scope, &txt, Level::Success);
            }
            Outcome::Unverified(w) => {
                log(format!("{} : à vérifier — {w}.", p.name), Level::Warn);
                status(&scope, "Terminé, non détecté — à vérifier", Level::Warn);
            }
            Outcome::Failed(w) => {
                log(format!("{} : échec — {w}.", p.name), Level::Error);
                status(&scope, "Échec — voir le journal", Level::Error);
            }
        }
        results.push((*p, outcome));
    }
    for w in workers {
        let _ = w.join();
    }
    progress("global", 100, "Terminé");
    let ok = results.iter().filter(|(_, o)| o.ok()).count();
    let failed: Vec<&str> = results.iter().filter(|(_, o)| !o.ok()).map(|(p, _)| p.name).collect();
    if failed.is_empty() {
        log(format!("Installations terminées : {ok}/{n} réussie(s), toutes vérifiées."), Level::Success);
    } else {
        log(format!("Installations terminées : {ok}/{n} réussie(s). À reprendre : {}.", failed.join(", ")), Level::Warn);
    }
    results
}

/// Supprime les installeurs laissés par une session précédente interrompue.
fn cleanup_old_files() {
    let Ok(rd) = std::fs::read_dir(util::tmp_dir()) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("SilentInstall_") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Autotest sans rien installer : détection, téléchargements vérifiés, suivi d'un « lanceur ».
#[cfg(debug_assertions)]
pub fn selftest(out: &Path) {
    println!("[soft] logiciels détectés :");
    for (id, f) in installed_map() {
        println!("   {id:12} {} — {}", f.name, f.version);
    }
    for id in ["winrar", "vlc", "firefox", "chrome"] {
        let p = catalog::program(id).unwrap();
        let url = resolve_url(p, false);
        let dest = out.join(format!("dl_{id}{}", if p.msi { ".msi" } else { ".exe" }));
        let t = Instant::now();
        let r = download_verified(&url, &dest, p.msi, |_| {});
        let size = std::fs::metadata(&dest).map(|m| m.len() / 1_048_576).unwrap_or(0);
        println!("[soft] {id:8} {:?} en {:.1}s, {size} Mo — {url}", r, t.elapsed().as_secs_f32());
        let _ = std::fs::remove_file(&dest);
    }
    // Faux installeur : un « lanceur » (copie de cmd.exe dans %TEMP%) qui démarre un sous-processus
    // d'installation de 6 s puis rend la main immédiatement. L'attente doit durer ~6 s, pas 0.
    let sys = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let cmd = PathBuf::from(&sys).join(r"System32\cmd.exe");
    let launcher = util::tmp_file("SilentInstall_selftest.exe");
    let child = util::tmp_file("selftest_setup_child.exe");
    let _ = std::fs::copy(&cmd, &launcher);
    let _ = std::fs::copy(&cmd, &child);
    let args = format!("/d /c start \"\" /b \"{}\" /d /c ping -n 7 127.0.0.1 >nul", child.display());
    let t = Instant::now();
    let r = run_tracked(&launcher.to_string_lossy(), &args, &launcher, "soft:selftest");
    println!("[soft] lanceur suivi : code={} timed_out={} attente={:.1}s (attendu ≈ 6 s)", r.code, r.timed_out, t.elapsed().as_secs_f32());
    println!("[soft] Windows Installer occupé : {}", msi_busy());
    std::thread::sleep(Duration::from_millis(500));
    let _ = std::fs::remove_file(&launcher);
    let _ = std::fs::remove_file(&child);
}
