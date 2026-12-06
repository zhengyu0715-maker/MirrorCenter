use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Tools {
    #[serde(default)]
    pub scrcpy: String,
    #[serde(default)]
    pub adb: String,
    #[serde(default)]
    pub hnscrcpy: String,
    #[serde(default)]
    pub hdc: String,
    #[serde(default)]
    pub iphone_link: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub tools: Tools,
    /// UI theme: "dark" (default) or "light".
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Show the scrcpy console window when launching (default: hidden).
    #[serde(default)]
    pub show_scrcpy_console: bool,
}

fn default_theme() -> String {
    "dark".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Config {
            tools: Tools::default(),
            theme: default_theme(),
            show_scrcpy_console: false,
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        crate::util::exe_dir().join("mirrorcenter.toml")
    }

    pub fn load() -> Config {
        let p = Self::path();
        if let Ok(text) = std::fs::read_to_string(&p) {
            if let Ok(cfg) = toml::from_str(&text) {
                return cfg;
            }
        }
        Config::default()
    }

    pub fn save(&self) {
        if let Ok(text) = toml::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), text);
        }
    }
}
