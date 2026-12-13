//! Application-wide settings stored in the OS config dir (not in projects).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppSettings {
    /// "auto", "en" or "tr".
    pub language: String,
    /// "system", "light" or "dark".
    pub theme: String,
    pub timeout_ms: u64,
    /// e.g. `http://proxy:8080`; empty = system/none.
    pub proxy: String,
    pub accept_invalid_certs: bool,
    pub sample_include_optional: bool,
    pub sample_comments: bool,
    /// Also append HTTP traffic to a daily file in the app log directory.
    pub log_to_file: bool,
    pub recent_projects: Vec<String>,
    pub editor_font_size: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            language: "auto".into(),
            theme: "system".into(),
            timeout_ms: 60_000,
            proxy: String::new(),
            accept_invalid_certs: false,
            sample_include_optional: true,
            sample_comments: true,
            log_to_file: false,
            recent_projects: Vec::new(),
            editor_font_size: 13,
        }
    }
}

impl AppSettings {
    pub fn load(path: &Path) -> AppSettings {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    pub fn push_recent(&mut self, dir: &Path) {
        let s = dir.display().to_string();
        self.recent_projects.retain(|p| p != &s);
        self.recent_projects.insert(0, s);
        self.recent_projects.truncate(10);
    }

    pub fn sample_options(&self) -> soap_core::SampleOptions {
        soap_core::SampleOptions {
            comments: self.sample_comments,
            include_optional: self.sample_include_optional,
            ..Default::default()
        }
    }
}

pub fn settings_path(config_dir: PathBuf) -> PathBuf {
    config_dir.join("settings.json")
}
