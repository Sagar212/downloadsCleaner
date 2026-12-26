use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const CONFIG_FILE_NAME: &str = "beecleaner.config.json";
const LEGACY_CONFIG_FILE_NAME: &str = "glass-clean.config.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GlassTheme {
    #[serde(alias = "Light", alias = "FluentLight")]
    WhiteGlass,
    #[default]
    #[serde(alias = "Dark", alias = "FluentDark")]
    BlackGlass,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Optional user-selected default folder. If None, uses the folder where BeeCleaner.exe is kept.
    pub default_folder: Option<PathBuf>,
    /// Put files into Category\ext\ (true) or flat Category\ (false).
    #[serde(default = "default_true")]
    pub group_by_extension_subfolder: bool,
    /// Also move existing extension/other folders into their parent category or Folders\.
    #[serde(default = "default_true")]
    pub organize_subfolders: bool,
    /// Selected UI Fluent Mica theme (Light or Dark).
    #[serde(default)]
    pub theme: GlassTheme,
    /// Automatically analyze per-drive category breakdown (Apps, Videos, Music, Photos, Docs) on startup.
    #[serde(default = "default_true")]
    pub auto_analyze_drives: bool,
    /// Skip protected Windows system directories ($Recycle.Bin, WinSxS, System Volume Information) during drive scans.
    #[serde(default = "default_true")]
    pub skip_system_dirs: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            default_folder: None,
            group_by_extension_subfolder: true,
            organize_subfolders: true,
            theme: GlassTheme::BlackGlass,
            auto_analyze_drives: true,
            skip_system_dirs: true,
        }
    }
}

impl AppConfig {
    pub fn exe_dir() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }

    pub fn config_path() -> PathBuf {
        Self::exe_dir().join(CONFIG_FILE_NAME)
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<Self>(&raw) {
                return cfg;
            }
        }
        let legacy = Self::exe_dir().join(LEGACY_CONFIG_FILE_NAME);
        if let Ok(raw) = fs::read_to_string(&legacy) {
            if let Ok(cfg) = serde_json::from_str::<Self>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;
        fs::write(&path, json).map_err(|e| format!("Failed to write {}: {e}", path.display()))
    }

    pub fn resolve_target_dir(&self) -> (PathBuf, bool) {
        if let Some(ref dir) = self.default_folder {
            if dir.is_dir() {
                return (dir.clone(), true);
            }
        }
        (Self::exe_dir(), false)
    }

    pub fn is_protected_file(path: &Path) -> bool {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        if name.eq_ignore_ascii_case(CONFIG_FILE_NAME)
            || name.eq_ignore_ascii_case(LEGACY_CONFIG_FILE_NAME)
            || name.eq_ignore_ascii_case("BeeCleaner.exe")
            || name.eq_ignore_ascii_case("glass-clean.exe")
        {
            return true;
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_name) = exe.file_name().and_then(|n| n.to_str()) {
                if name.eq_ignore_ascii_case(exe_name) {
                    return true;
                }
            }
        }
        false
    }
}
