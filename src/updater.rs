//! Mises à jour via les releases GitHub.
//! - Version installée (NSIS) : télécharge le setup et le lance en silencieux, puis relance l'application.
//! - Version portable : télécharge le nouvel exe, prend la place de l'ancien (renommé) et le relance.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::util::{self, Level};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Installed,
    Portable,
    Dev,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Installed => "installée",
            Mode::Portable => "portable",
            Mode::Dev => "développement",
        }
    }
}

/// Installée = un désinstalleur NSIS se trouve à côté de l'exe. Dev = exe dans un dossier target\ de cargo.
pub fn mode() -> Mode {
    let Ok(exe) = std::env::current_exe() else { return Mode::Dev };
    let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    if dir.join("uninstall.exe").exists() || dir.join("Uninstall RGA Tools.exe").exists() {
        return Mode::Installed;
    }
    let s = dir.to_string_lossy().to_lowercase();
    if s.contains("\\target\\debug") || s.contains("\\target\\release") {
        return Mode::Dev;
    }
    Mode::Portable
}

/// Compare deux versions "x.y.z" (préfixe v toléré). >0 si a > b.
pub fn cmp(a: &str, b: &str) -> i64 {
    let parse = |s: &str| -> Vec<i64> {
        s.trim_start_matches(['v', 'V']).split(['.', '-']).map(|n| n.trim().chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0)).collect()
    };
    let (pa, pb) = (parse(a), parse(b));
    for i in 0..3 {
        let (x, y) = (pa.get(i).copied().unwrap_or(0), pb.get(i).copied().unwrap_or(0));
        if x != y {
            return x - y;
        }
    }
    0
}

#[derive(Clone, Debug, Default)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub api_url: String,
    pub digest: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Check {
    pub current: String,
    pub available: bool,
    pub version: String,
    pub notes: String,
    pub url: String,
    pub published_at: String,
    pub asset: Option<Asset>,
    pub error: Option<String>,
    pub downloaded: bool,
}

struct State {
    latest: Option<Check>,
    downloaded: Option<(PathBuf, String, Mode)>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State { latest: None, downloaded: None }));

fn ua() -> String {
    format!("RGA-Tools/{}", util::VERSION)
}

pub fn repo() -> String {
    std::env::var("RGA_UPDATE_REPO").unwrap_or_else(|_| util::UPDATE_REPO.to_string())
}

pub fn check() -> Check {
    let current = util::VERSION.to_string();
    let err = |e: &str| Check { current: current.clone(), error: Some(e.to_string()), ..Default::default() };
    let repo = repo();
    if repo.is_empty() {
        return err("Aucun dépôt de mises à jour configuré.");
    }
    let resp = match util::agent()
        .get(&format!("https://api.github.com/repos/{repo}/releases/latest"))
        .header("User-Agent", &ua())
        .header("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(r) => r,
        Err(e) => return err(&format!("Connexion à GitHub impossible : {e}")),
    };
    let st = resp.status().as_u16();
    if st == 404 {
        return err("Aucune version publiée pour le moment.");
    }
    if st == 403 || st == 429 {
        return err("Limite de requêtes GitHub atteinte, réessayez dans une heure.");
    }
    if !(200..300).contains(&st) {
        return err(&format!("GitHub a répondu {st}"));
    }
    let r: Value = match resp.into_body().read_to_string().map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => return err(&format!("Réponse GitHub illisible : {e}")),
    };
    let version = util::js(util::jp(&r, "tag_name")).trim_start_matches(['v', 'V']).to_string();
    let suffix = if mode() == Mode::Portable { "portable.exe" } else { "setup.exe" };
    let asset = util::ja(util::jp(&r, "assets")).into_iter().find(|a| util::js(util::jp(a, "name")).to_lowercase().ends_with(suffix)).map(|a| Asset {
        name: util::js(util::jp(a, "name")),
        size: util::jf(util::jp(a, "size")).unwrap_or(0.0) as u64,
        api_url: util::js(util::jp(a, "url")),
        digest: Some(util::js(util::jp(a, "digest"))).filter(|d| !d.is_empty()),
    });
    let st = STATE.lock().unwrap();
    let downloaded = st.downloaded.as_ref().is_some_and(|d| d.1 == version);
    drop(st);
    let c = Check {
        available: cmp(&version, &current) > 0,
        current,
        notes: util::js(util::jp(&r, "body")),
        url: util::js(util::jp(&r, "html_url")),
        published_at: util::js(util::jp(&r, "published_at")),
        version,
        asset,
        error: None,
        downloaded,
    };
    STATE.lock().unwrap().latest = Some(c.clone());
    c
}

pub fn download(mut on_pct: impl FnMut(i32)) -> Result<PathBuf, String> {
    let latest = STATE.lock().unwrap().latest.clone();
    let Some((a, version)) = latest.and_then(|l| l.asset.map(|a| (a, l.version))) else {
        return Err("Aucun fichier de mise à jour adapté à cette version (portable / installée).".into());
    };
    let dest = util::tmp_file(&format!("update-{version}-{}", a.name));
    let resp = util::agent()
        .get(&a.api_url)
        .header("User-Agent", &ua())
        .header("Accept", "application/octet-stream")
        .call()
        .map_err(|e| e.to_string())?;
    let st = resp.status().as_u16();
    if !(200..300).contains(&st) {
        return Err(format!("Téléchargement refusé (HTTP {st})"));
    }
    let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).unwrap_or(a.size);
    let mut reader = resp.into_body().into_with_config().limit(u64::MAX).reader();
    let mut out = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let (mut got, mut last) = (0u64, -2i32);
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        let pct = if total > 0 { (got * 100 / total) as i32 } else { -1 };
        if pct != last {
            last = pct;
            on_pct(pct);
        }
    }
    drop(out);
    if a.size > 0 && got != a.size {
        util::safe_rm(&dest);
        return Err("Fichier incomplet, réessayez.".into());
    }
    if let Some(d) = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
        let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if !d.eq_ignore_ascii_case(&hex) {
            util::safe_rm(&dest);
            return Err("Empreinte SHA-256 invalide : fichier corrompu.".into());
        }
    }
    STATE.lock().unwrap().downloaded = Some((dest.clone(), version.clone(), mode()));
    util::log(format!("Mise à jour {version} téléchargée."), Level::Success);
    Ok(dest)
}

/// Empreinte SHA-256 d'un fichier, en hexadécimal minuscule.
pub fn sha256_file(p: &std::path::Path) -> Result<String, String> {
    let data = std::fs::read(p).map_err(|e| e.to_string())?;
    Ok(Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect())
}

pub fn is_downloaded() -> bool {
    STATE.lock().unwrap().downloaded.is_some()
}

/// Installe la mise à jour téléchargée ; l'appelant doit ensuite quitter l'application.
pub fn install() -> Result<(), String> {
    let Some((file, _, kind)) = STATE.lock().unwrap().downloaded.clone() else {
        return Err("Aucune mise à jour téléchargée.".into());
    };
    match kind {
        Mode::Installed => {
            // NSIS : /S = silencieux, --force-run = relancer l'application après installation.
            if !util::spawn_detached(&file, &["/S", "--force-run"]) {
                return Err("Impossible de lancer l'installateur.".into());
            }
        }
        Mode::Portable => {
            let target = std::env::current_exe().map_err(|e| e.to_string())?;
            replace_exe(&file, &target)?;
            util::safe_rm(&file);
            // La nouvelle version attend la fermeture de celle-ci avant de s'ouvrir.
            if !util::spawn_detached(&target, &[AFTER_UPDATE, &std::process::id().to_string()]) {
                return Err("Mise à jour en place : fermez puis rouvrez RGA Tools.".into());
            }
        }
        Mode::Dev => return Err("Installation automatique indisponible en mode développement.".into()),
    }
    Ok(())
}

/// Argument passé à la nouvelle version : numéro du processus à attendre.
pub const AFTER_UPDATE: &str = "--after-update";

fn old_exe(target: &Path) -> PathBuf {
    target.with_extension("exe.old")
}

/// Remplace un exe, même en cours d'exécution : Windows interdit de l'écraser mais permet de le renommer.
/// En cas d'échec, l'ancien exe est remis en place.
pub fn replace_exe(new: &Path, target: &Path) -> Result<(), String> {
    let old = old_exe(target);
    util::safe_rm(&old);
    std::fs::rename(target, &old).map_err(|e| format!("Impossible de remplacer {} : {e}", target.display()))?;
    // Copie et non déplacement : l'exe peut être sur une clé USB.
    if let Err(e) = std::fs::copy(new, target) {
        util::safe_rm(target);
        let _ = std::fs::rename(&old, target);
        return Err(format!("Copie de la nouvelle version impossible : {e}"));
    }
    Ok(())
}

/// Au démarrage : attend la fermeture de l'ancienne version s'il y a lieu, puis supprime son exe.
pub fn finish_update(args: &[String]) {
    if let Some(pid) = args.iter().position(|a| a == AFTER_UPDATE).and_then(|i| args.get(i + 1)).and_then(|p| p.parse::<u32>().ok()) {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                WaitForSingleObject(h, 30_000);
                let _ = CloseHandle(h);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let old = old_exe(&exe);
        if old.exists() {
            util::safe_rm(&old);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn replace_and_rollback() {
        let d = std::env::temp_dir().join(format!("rga-maj-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (new, target) = (d.join("new.exe"), d.join("RGA été.exe"));
        std::fs::write(&new, "2").unwrap();
        std::fs::write(&target, "1").unwrap();
        super::replace_exe(&new, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"2");
        // Nouvelle version illisible : l'exe en place est conservé.
        assert!(super::replace_exe(&d.join("absent.exe"), &target).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"2");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
