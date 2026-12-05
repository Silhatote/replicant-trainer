//! What the user chose, saved as JSON in the app's data folder.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::game::cheats::CheatId;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub animated: bool,
    pub hotkeys: bool,
    pub auto_fish_on: bool,
    /// Land a hooked fish without the struggle.
    pub fish_land: bool,
    /// Close the results box and cast the same bait again until it runs out.
    pub fish_recast: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            animated: true,
            hotkeys: true,
            auto_fish_on: false,
            fish_land: true,
            fish_recast: true,
        }
    }
}

impl Settings {
    pub fn enabled(&self, id: CheatId) -> bool {
        match id {
            CheatId::AutoFish => self.auto_fish_on,
        }
    }

    pub fn set_enabled(&mut self, id: CheatId, on: bool) {
        match id {
            CheatId::AutoFish => self.auto_fish_on = on,
        }
    }

    pub fn load() -> Self {
        let Some(path) = file() else {
            return Self::default();
        };
        // (Notepad and PowerShell may save with a BOM, which serde_json rejects.)
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = file() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }
}

fn file() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "replicant-trainer")
        .map(|d| d.config_dir().join("settings.json"))
}
