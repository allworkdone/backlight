//! What the user chose, kept as one JSON file.
use backlight_engine::config::{Config, Rgb};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Screen,
    Color,
    Effect,
    Music,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub config: Config,
    pub display: Option<String>,
    pub controller: Option<String>,
    pub is_on: bool,
    pub source: Source,
    pub fixed_color: Rgb,
    pub setup_done: bool,
    pub check_updates: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            config: Config::default(),
            display: None,
            controller: None,
            is_on: true,
            source: Source::Screen,
            fixed_color: [255, 170, 90],
            setup_done: false,
            check_updates: true,
        }
    }
}

pub struct Store(PathBuf);
impl Store {
    pub fn new(folder: &Path) -> Self {
        Self(folder.join("settings.json"))
    }

    /// Settings that cannot be used are set aside rather than lost.
    pub fn load(&self) -> Settings {
        let Ok(text) = std::fs::read_to_string(&self.0) else { return Settings::default() };
        match serde_json::from_str::<Settings>(&text) {
            Ok(s) if s.config.validate().is_ok() => s,
            _ => {
                let _ = std::fs::rename(&self.0, self.0.with_extension("backup.json"));
                Settings::default()
            }
        }
    }

    /// Replaces the file in one step, so losing power never leaves half of it.
    pub fn save(&self, s: &Settings) -> std::io::Result<()> {
        if let Some(folder) = self.0.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = self.0.with_extension("new");
        std::fs::write(&new, serde_json::to_string_pretty(s)?)?;
        std::fs::rename(&new, &self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_and_recovered() {
        let folder = std::env::temp_dir().join(format!("backlight-test-{}", std::process::id()));
        let store = Store::new(&folder);
        assert_eq!(store.load(), Settings::default());
        let mut s = Settings { source: Source::Music, setup_done: true, ..Settings::default() };
        s.config.layout.off = vec![3];
        store.save(&s).unwrap();
        assert_eq!(store.load(), s);
        std::fs::write(folder.join("settings.json"), r#"{"config":{"device":{"total":0}}}"#).unwrap();
        assert_eq!(store.load(), Settings::default());
        assert!(folder.join("settings.backup.json").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
