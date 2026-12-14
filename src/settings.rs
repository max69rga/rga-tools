//! Paramètres de l'application (%APPDATA%\RGA Tools\settings.json, repris de la version Electron).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub temp_limit: u32,
    pub skip_gpu: bool,
    pub auto_update: bool,
    pub overlay: bool,
    pub share_qr: bool,
    /// Nom du technicien, repris sur les fiches d'intervention.
    pub tech: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { theme: "dark".into(), temp_limit: 95, skip_gpu: false, auto_update: true, overlay: true, share_qr: true, tech: String::new() }
    }
}

impl Settings {
    fn path() -> std::path::PathBuf {
        crate::util::data_dir().join("settings.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), s);
        }
    }

    pub fn light(&self) -> bool {
        self.theme == "light"
    }
}
