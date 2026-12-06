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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub tools: Tools,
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
