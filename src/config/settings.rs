use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::core::types::{GlobalSettings, WallpaperItem};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SavedAppState {
    pub settings: GlobalSettings,
    pub wallpapers: Vec<WallpaperItem>,
    pub monitor_assignments: BTreeMap<usize, u64>,
    pub selected_wallpaper_id: Option<u64>,
    pub next_id: u64,
}

pub fn app_data_dir() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("AuraPaper");
        let _ = fs::create_dir_all(&dir);
        return dir;
    }
    let dir = PathBuf::from(".aurapaper");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn thumb_cache_dir() -> PathBuf {
    let dir = app_data_dir().join("cache").join("thumbs");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn state_file_path() -> PathBuf {
    app_data_dir().join("state.json")
}

pub fn load_state() -> Option<SavedAppState> {
    let path = state_file_path();
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_state(state: &SavedAppState) {
    let path = state_file_path();
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, &json).is_ok() {
            if fs::rename(&tmp, &path).is_err() {
                let _ = fs::write(&path, json);
            }
        } else {
            let _ = fs::write(&path, json);
        }
    }
}