use serde::{Deserialize, Serialize};

use super::types::{FitMode, GlobalSettings, WallpaperItem};

#[derive(Debug, Clone)]
pub enum EngineCommand {
    ApplyWallpaper {
        monitor_idx: usize,
        item: WallpaperItem,
    },
    StopMonitor {
        monitor_idx: usize,
    },
    UpdateParams {
        monitor_idx: usize,
        speed: f32,
        fit_mode: FitMode,
        loop_playback: bool,
        volume: f32,
    },
    SetGlobalPaused(bool),
    UpdatePowerSettings(GlobalSettings),
    Shutdown,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EngineTelemetry {
    pub actual_fps: f32,
    pub backend_name: String,
    pub auto_pause_reason: Option<String>,
    pub notice: Option<String>,
}