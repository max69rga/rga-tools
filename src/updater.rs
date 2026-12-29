//! Mises à jour via les releases GitHub.
//! - Version installée (NSIS) : télécharge le setup et le lance en silencieux, puis relance l'application.
//! - Version portable : télécharge le nouvel exe et remplace l'ancien après fermeture.

use std::io::{Read, Write};
use std::path::PathBuf;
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
            let script = util::tmp_file("rga-update.cmd");
            let body = [
                "@echo off".to_string(),
                "setlocal".into(),
                format!("set \"NEW={}\"", file.display()),
                format!("set \"TARGET={}\"", target.display()),
                // Attendre la fermeture de l'application (jusqu'à ~60 s) puis remplacer l'exe.
                "for /l %%i in (1,1,60) do (".into(),
                "  move /y \"%NEW%\" \"%TARGET%\" >nul 2>&1 && goto ok".into(),
                "  timeout /t 1 /nobreak >nul".into(),
                ")".into(),
                "exit /b 1".into(),
                ":ok".into(),
                "start \"\" \"%TARGET%\"".into(),
                "(goto) 2>nul & del \"%~f0\"".into(),
                String::new(),
            ]
            .join("\r\n");
            // cmd.exe lit le script dans la page de code OEM : on évite les accents dans les chemins quand c'est possible.
            std::fs::write(&script, body).map_err(|e| e.to_string())?;
            let ok = std::process::Command::new("cmd.exe")
                .args(["/d", "/c"])
                .arg(&script)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .creation_flags_no_window()
                .spawn()
                .is_ok();
            if !ok {
                return Err("Impossible de lancer le script de remplacement.".into());
            }
        }
        Mode::Dev => return Err("Installation automatique indisponible en mode développement.".into()),
    }
    Ok(())
}

trait NoWindow {
    fn creation_flags_no_window(&mut self) -> &mut Self;
}

impl NoWindow for std::process::Command {
    fn creation_flags_no_window(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000 | 0x0000_0008)
    }
}
