//! Primitives système partagées : journal, progression, commandes cmd / PowerShell,
//! téléchargements, chemins et lecture souple du JSON produit par PowerShell.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use serde_json::Value;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const UPDATE_REPO: &str = "max69rga/rga-tools";
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;

// ───────────────────────── Journal, progression, statuts ─────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Warn,
    Error,
    Cmd,
    Dim,
}

#[derive(Clone, Debug)]
pub struct LogLine {
    pub t: DateTime<Local>,
    pub msg: String,
    pub level: Level,
}

#[derive(Clone, Debug)]
pub struct Progress {
    /// -1 = indéterminé.
    pub pct: i32,
    pub label: String,
    pub at: Instant,
}

#[derive(Clone, Debug)]
pub struct Status {
    pub text: String,
    pub level: Level,
}

#[derive(Default)]
pub struct Bus {
    pub logs: VecDeque<LogLine>,
    pub log_count: u64,
    pub progress: HashMap<String, Progress>,
    pub status: HashMap<String, Status>,
    pub ctx: Option<eframe::egui::Context>,
}

pub static BUS: LazyLock<Mutex<Bus>> = LazyLock::new(|| Mutex::new(Bus::default()));

pub fn set_ctx(ctx: eframe::egui::Context) {
    BUS.lock().unwrap().ctx = Some(ctx);
}

pub fn ctx() -> Option<eframe::egui::Context> {
    BUS.lock().unwrap().ctx.clone()
}

pub fn repaint() {
    if let Some(c) = BUS.lock().unwrap().ctx.clone() {
        c.request_repaint();
    }
}

pub fn log(msg: impl Into<String>, level: Level) {
    let msg = msg.into();
    let mut b = BUS.lock().unwrap();
    for line in msg.split('\n') {
        b.logs.push_back(LogLine { t: Local::now(), msg: line.to_string(), level });
        b.log_count += 1;
    }
    while b.logs.len() > 2000 {
        b.logs.pop_front();
    }
    if let Some(c) = &b.ctx {
        c.request_repaint();
    }
    drop(b);
    // Résultats d'actions : ajoutés à la fiche d'intervention ouverte.
    if matches!(level, Level::Success | Level::Warn | Level::Error) {
        for line in msg.split('\n') {
            crate::intervention::record(line, level);
        }
    }
}

pub fn info(msg: impl Into<String>) {
    log(msg, Level::Info);
}

pub fn progress(scope: &str, pct: i32, label: &str) {
    let mut b = BUS.lock().unwrap();
    let label = if label.is_empty() {
        b.progress.get(scope).map(|p| p.label.clone()).unwrap_or_default()
    } else {
        label.to_string()
    };
    b.progress.insert(scope.to_string(), Progress { pct, label, at: Instant::now() });
    if let Some(c) = &b.ctx {
        c.request_repaint();
    }
}

pub fn status(scope: &str, text: &str, level: Level) {
    let mut b = BUS.lock().unwrap();
    b.status.insert(scope.to_string(), Status { text: text.to_string(), level });
    if let Some(c) = &b.ctx {
        c.request_repaint();
    }
}

pub fn reset_global() {
    progress("global", 0, "Prêt");
}

// ───────────────────────── Chemins ─────────────────────────

pub fn tmp_dir() -> PathBuf {
    let d = std::env::temp_dir().join("RGATools");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn tmp_file(name: &str) -> PathBuf {
    tmp_dir().join(name)
}

/// Dossier de données de l'application (le même que la version Electron : paramètres et clé de partage conservés).
pub fn data_dir() -> PathBuf {
    let d = dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("RGA Tools");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn desktop_dir() -> PathBuf {
    dirs::desktop_dir().unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join("Desktop"))
}

pub fn reports_dir() -> PathBuf {
    desktop_dir().join("Diagnostics RGA")
}

pub fn safe_rm(p: &Path) {
    if p.is_dir() {
        let _ = std::fs::remove_dir_all(p);
    } else {
        let _ = std::fs::remove_file(p);
    }
}

pub fn hostname() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into())
}

pub fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

// ───────────────────────── Commandes ─────────────────────────

pub struct RunOut {
    pub code: i32,
    pub out: String,
}

fn spawn_reader<R: Read + Send + 'static>(mut r: R, tx: mpsc::Sender<Vec<u8>>) {
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match r.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });
}

/// Commande cmd en UTF-8, sortie ligne par ligne. `timeout` : arrêt forcé passé ce délai.
pub fn run_with(command: &str, timeout: Option<Duration>, mut on_line: Option<&mut dyn FnMut(&str)>) -> RunOut {
    let mut cmd = Command::new("cmd.exe");
    cmd.raw_arg(format!("/d /s /c chcp 65001 >nul & {command}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return RunOut { code: -1, out: e.to_string() },
    };
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    if let Some(o) = child.stdout.take() {
        spawn_reader(o, tx.clone());
    }
    if let Some(e) = child.stderr.take() {
        spawn_reader(e, tx.clone());
    }
    drop(tx);
    let start = Instant::now();
    let mut raw: Vec<u8> = Vec::new();
    let mut pending: Vec<u8> = Vec::new();
    let mut killed = false;
    let mut feed_lines = |pending: &mut Vec<u8>, flush: bool, on_line: &mut Option<&mut dyn FnMut(&str)>| {
        loop {
            let pos = pending.iter().position(|&c| c == b'\n' || c == b'\r');
            match pos {
                Some(i) => {
                    let line: Vec<u8> = pending.drain(..=i).collect();
                    let s = clean_text(&line[..line.len() - 1]);
                    if !s.trim().is_empty() {
                        if let Some(f) = on_line.as_mut() {
                            f(&s);
                        }
                    }
                }
                None => break,
            }
        }
        if flush && !pending.is_empty() {
            let s = clean_text(pending);
            pending.clear();
            if !s.trim().is_empty() {
                if let Some(f) = on_line.as_mut() {
                    f(&s);
                }
            }
        }
    };
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(chunk) => {
                raw.extend_from_slice(&chunk);
                pending.extend_from_slice(&chunk);
                feed_lines(&mut pending, false, &mut on_line);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(t) = timeout {
            if !killed && start.elapsed() > t {
                let _ = child.kill();
                killed = true;
            }
        }
    }
    feed_lines(&mut pending, true, &mut on_line);
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
    RunOut { code, out: clean_text(&raw) }
}

/// Texte UTF-8 (ou UTF-16 de certains outils système, d'où le retrait des octets nuls).
fn clean_text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace('\0', "")
}

pub fn run(command: &str) -> RunOut {
    run_with(command, None, None)
}

pub fn run_t(command: &str, secs: u64) -> RunOut {
    run_with(command, Some(Duration::from_secs(secs)), None)
}

/// Lance un fichier / programme sans attendre (équivalent de `start "" "fichier"`).
pub fn launch(file: &str, args: &str) {
    let _ = Command::new("cmd.exe")
        .raw_arg(format!("/d /s /c start \"\" \"{file}\" {args}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn();
}

/// Lance un exécutable avec ses arguments, détaché.
pub fn spawn_detached(exe: &Path, args: &[&str]) -> bool {
    Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS)
        .spawn()
        .is_ok()
}

// ───────────────────────── PowerShell ─────────────────────────
// Scripts écrits en clair dans %TEMP%\RGATools\ps (lisibles, nommés selon leur rôle) puis exécutés
// avec -File. Pas de commande encodée : plus transparent pour les antivirus.

const PS_HEADER: &str = "# Script généré par RGA Tools (RGA Informatique) : https://github.com/max69rga/rga-tools\r\n\
$ProgressPreference = 'SilentlyContinue'\r\n\
$ErrorActionPreference = 'SilentlyContinue'\r\n\
[Console]::OutputEncoding = [Text.Encoding]::UTF8\r\n\r\n";

pub fn ps_file(script: &str, name: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    let dir = tmp_dir().join("ps");
    let _ = std::fs::create_dir_all(&dir);
    let body = format!("{PS_HEADER}{}", script.replace("\r\n", "\n").replace('\n', "\r\n"));
    let hash = Sha256::digest(body.as_bytes());
    let hex: String = hash.iter().take(5).map(|b| format!("{b:02x}")).collect();
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let file = dir.join(format!("{safe}-{hex}.ps1"));
    if !file.exists() {
        // BOM : accents lus correctement par PowerShell 5.1.
        if let Ok(mut f) = std::fs::File::create(&file) {
            let _ = f.write_all(b"\xEF\xBB\xBF");
            let _ = f.write_all(body.as_bytes());
        }
    }
    file
}

pub fn ps_command(file: &Path) -> Command {
    let mut c = Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-File"])
        .arg(file)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    c
}

pub struct PsOut {
    pub code: i32,
    pub out: String,
    pub err: String,
}

/// Exécute un script PowerShell et renvoie sa sortie texte UTF-8.
pub fn ps(script: &str, timeout_secs: u64, name: &str) -> PsOut {
    let file = ps_file(script, name);
    let mut child = match ps_command(&file).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return PsOut { code: -1, out: String::new(), err: e.to_string() },
    };
    let (txo, rxo) = mpsc::channel();
    let (txe, rxe) = mpsc::channel();
    if let Some(o) = child.stdout.take() {
        spawn_reader(o, txo);
    }
    if let Some(e) = child.stderr.take() {
        spawn_reader(e, txe);
    }
    let start = Instant::now();
    let deadline = Duration::from_secs(timeout_secs);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() > deadline {
                    let _ = child.kill();
                    break;
                }
                sleep_ms(50);
            }
            Err(_) => break,
        }
    }
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
    // Laisse les lecteurs vider les tubes.
    let collect = |rx: mpsc::Receiver<Vec<u8>>| {
        let mut v = Vec::new();
        while let Ok(c) = rx.recv_timeout(Duration::from_millis(500)) {
            v.extend(c);
        }
        String::from_utf8_lossy(&v).to_string()
    };
    PsOut { code, out: collect(rxo), err: collect(rxe) }
}

/// Script PowerShell dont la dernière expression est convertie en JSON.
pub fn ps_json(script: &str, timeout_secs: u64, name: &str) -> Option<Value> {
    let wrapped = format!("$__r = & {{\n{script}\n}}\n$__r | ConvertTo-Json -Depth 6 -Compress");
    let r = ps(&wrapped, timeout_secs, name);
    let txt = r.out.trim().trim_start_matches('\u{feff}');
    if txt.is_empty() {
        return None;
    }
    serde_json::from_str(txt).ok()
}

pub fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

// ───────────────────────── Téléchargements ─────────────────────────

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";

/// Client HTTP : certificats du magasin Windows (proxys d'entreprise, antivirus qui inspectent HTTPS),
/// codes d'erreur HTTP renvoyés comme réponses.
pub fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(20)))
        .build()
        .new_agent()
}

/// Télécharge `url` dans `dest` ; `on_pct(pct)` avec pct = -1 si la taille est inconnue.
pub fn download(url: &str, dest: &Path, mut on_pct: impl FnMut(i32)) -> Result<(), String> {
    let resp = agent()
        .get(url)
        .header("User-Agent", UA)
        .header("Accept", "application/octet-stream,*/*")
        .header("Accept-Language", "fr-FR,fr;q=0.9")
        .call()
        .map_err(|e| e.to_string())?;
    let st = resp.status().as_u16();
    if !(200..300).contains(&st) {
        return Err(format!("HTTP {st}"));
    }
    let total: u64 = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut reader = resp.into_body().into_with_config().limit(u64::MAX).reader();
    let mut out = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    let (mut got, mut last) = (0u64, -2i32);
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        let pct = if total > 0 { ((got * 100) / total) as i32 } else { -1 };
        if pct != last {
            last = pct;
            on_pct(pct);
        }
    }
    Ok(())
}

// ───────────────────────── Ouverture ─────────────────────────

pub fn open_url(url: &str) {
    let _ = open::that_detached(url);
}

pub fn open_path(p: &Path) {
    let _ = open::that_detached(p);
}

// ───────────────────────── Droits ─────────────────────────

pub fn is_admin() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut el = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut el as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && el.TokenIsElevated != 0
    }
}

pub fn is_64bit_os() -> bool {
    cfg!(target_pointer_width = "64") || std::env::var("PROCESSOR_ARCHITEW6432").map(|v| v == "AMD64").unwrap_or(false)
}

// ───────────────────────── JSON souple (sortie PowerShell) ─────────────────────────

static NULL: Value = Value::Null;

/// Accès par chemin pointé : `jp(&v, "os.name")`.
pub fn jp<'a>(v: &'a Value, path: &str) -> &'a Value {
    let mut cur = v;
    for k in path.split('.') {
        cur = match cur {
            Value::Object(m) => m.get(k).unwrap_or(&NULL),
            Value::Array(a) => k.parse::<usize>().ok().and_then(|i| a.get(i)).unwrap_or(&NULL),
            _ => &NULL,
        };
    }
    cur
}

/// Texte d'une valeur (vide si absente).
pub fn js(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.trim().to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                fmt_num(f)
            } else {
                n.to_string()
            }
        }
        other => other.to_string(),
    }
}

pub fn jf(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().replace(',', ".").parse().ok(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

pub fn jb(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => n.as_f64().map(|x| x != 0.0),
        _ => None,
    }
}

/// Tableau (un objet seul devient un tableau d'un élément, null un tableau vide).
pub fn ja(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        Value::Null => vec![],
        other => vec![other],
    }
}

/// Nombre affiché sans décimales inutiles (12 → "12", 12.5 → "12.5").
pub fn fmt_num(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        let s = format!("{:.2}", f);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Séparateur de milliers à la française (espace insécable fine).
pub fn fmt_thousands(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

pub fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Date ISO -> « 13/12/2026 22:04:05 ».
pub fn fmt_datetime_fr(iso: &str) -> String {
    match DateTime::parse_from_rfc3339(iso) {
        Ok(d) => d.with_timezone(&Local).format("%d/%m/%Y %H:%M:%S").to_string(),
        Err(_) => iso.to_string(),
    }
}

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
