// settings.json: the theme and the column orders. The window position is kept by eframe.
use eframe::egui::ThemePreference;
use serde::{Deserialize, Serialize};
use simmodel::csv_util::write_atomic;
use std::path::Path;

const SETTINGS_FILE: &str = "settings.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    // "light" or "dark"; anything else follows Windows.
    theme: String,
    pub simulator_columns: Option<Vec<usize>>,
    pub augmentation_columns: Option<Vec<usize>>,
    pub myset_columns: Option<Vec<usize>>,
}

impl Settings {
    pub fn theme(&self) -> ThemePreference {
        match self.theme.as_str() {
            "light" => ThemePreference::Light,
            "dark" => ThemePreference::Dark,
            _ => ThemePreference::System,
        }
    }

    pub fn set_theme(&mut self, theme: ThemePreference) {
        self.theme = match theme {
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
            ThemePreference::System => "system",
        }
        .to_string();
    }
}

// A broken file only costs the settings, so it counts as empty.
pub fn load(data_dir: &Path) -> Settings {
    match std::fs::read_to_string(data_dir.join(SETTINGS_FILE)) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => Settings::default(),
    }
}

pub fn save(data_dir: &Path, settings: &Settings) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    write_atomic(&data_dir.join(SETTINGS_FILE), &bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::tests::temp_dir;

    #[test]
    fn settings_come_back_and_broken_files_are_empty() {
        let dir = temp_dir();
        assert_eq!(load(&dir.0), Settings::default());
        assert_eq!(load(&dir.0).theme(), ThemePreference::System);
        let mut settings = Settings {
            simulator_columns: Some(vec![1, 0, 2]),
            ..Default::default()
        };
        settings.set_theme(ThemePreference::Dark);
        save(&dir.0, &settings).unwrap();
        assert_eq!(load(&dir.0), settings);
        assert_eq!(load(&dir.0).theme(), ThemePreference::Dark);
        std::fs::write(dir.0.join(SETTINGS_FILE), "{").unwrap();
        assert_eq!(load(&dir.0), Settings::default());
    }
}
