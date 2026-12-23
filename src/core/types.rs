use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WallpaperKind {
    Video,
    Image,
    Shader,
    Web,
}

impl WallpaperKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Video => "Видео",
            Self::Image => "Фото / GIF",
            Self::Shader => "Шейдер",
            Self::Web => "Web-сцена",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FitMode {
    Fill,
    Fit,
    FitBlur,
    Stretch,
    Center,
}

impl FitMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fill => "Заполнить (Fill)",
            Self::Fit => "Вписать (Fit)",
            Self::FitBlur => "Вписать + размытый фон",
            Self::Stretch => "Растянуть",
            Self::Center => "По центру",
        }
    }

    pub fn as_u32(self) -> u32 {
        match self {
            Self::Fill => 0,
            Self::Fit => 1,
            Self::Stretch => 2,
            Self::Center => 3,
            Self::FitBlur => 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WallpaperItem {
    pub id: u64,
    pub title: String,
    pub author: String,
    pub kind: WallpaperKind,
    pub resolution: String,
    pub file_path: String,
    pub favorite: bool,
    pub accent_rgb: [u8; 3],
    pub volume: f32,
    pub speed: f32,
    pub fit_mode: FitMode,
    pub loop_playback: bool,
}

#[derive(Debug, Clone)]
pub struct MonitorInfo {
    pub id: usize,
    pub name: String,
    pub resolution: String,
    pub active_wallpaper_id: Option<u64>,
}

fn default_shader_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalSettings {
    pub target_fps: u32,
    #[serde(default = "default_shader_scale")]
    pub shader_scale: f32,
    #[serde(default)]
    pub prefer_nv12: bool,
    pub pause_on_fullscreen: bool,
    pub pause_on_maximized: bool,
    pub pause_on_battery: bool,
    pub mute_when_other_audio: bool,
    pub autostart: bool,
    pub library_dir: String,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            target_fps: 24,
            shader_scale: 1.0,
            prefer_nv12: false,
            pause_on_fullscreen: true,
            pause_on_maximized: true,
            pause_on_battery: true,
            mute_when_other_audio: true,
            autostart: false,
            library_dir: "./wallpapers".into(),
        }
    }
}