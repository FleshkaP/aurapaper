use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::config::settings::{self, SavedAppState};
use crate::core::commands::EngineTelemetry;
use crate::core::ipc::{self, IpcRequest, IpcResponse};
use crate::core::types::{FitMode, GlobalSettings, MonitorInfo, WallpaperItem, WallpaperKind};
use crate::library::thumbnail::ThumbnailCache;
use crate::platform::autostart;
use crate::platform::monitors::detect_monitors;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryFilter {
    All,
    Favorites,
    Video,
    Image,
    Shader,
    Web,
}

impl CategoryFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Все обои",
            Self::Favorites => "Избранное",
            Self::Video => "Видео",
            Self::Image => "Фото / GIF",
            Self::Shader => "Шейдеры",
            Self::Web => "Web-сцены",
        }
    }
}

pub struct UiState {
    pub wallpapers: Vec<WallpaperItem>,
    pub monitors: Vec<MonitorInfo>,
    pub selected_monitor_idx: usize,
    pub selected_wallpaper_id: Option<u64>,
    pub active_category: CategoryFilter,
    pub search_query: String,
    pub is_global_paused: bool,
    pub show_settings_modal: bool,
    pub settings: GlobalSettings,
    pub autostart_error: Option<String>,
    pub telemetry: EngineTelemetry,
    pub daemon_port: u16,
    pub last_status_poll: Instant,
    pub thumbs: ThumbnailCache,
    pub next_id: u64,
}

impl UiState {
    pub fn init(daemon_port: u16) -> Self {
        let detected = detect_monitors();
        let mut monitors: Vec<MonitorInfo> = detected.into_iter().map(|(m, _)| m).collect();

        let saved = settings::load_state();
        let (mut settings, wallpapers, selected_wallpaper_id, next_id, assignments) =
            if let Some(s) = saved {
                let list = if s.wallpapers.is_empty() {
                    default_wallpapers()
                } else {
                    s.wallpapers
                };
                let max_id = list.iter().map(|w| w.id).max().unwrap_or(0) + 1;
                (
                    s.settings,
                    list,
                    s.selected_wallpaper_id.or(Some(1)),
                    s.next_id.max(max_id),
                    s.monitor_assignments,
                )
            } else {
                (
                    GlobalSettings::default(),
                    default_wallpapers(),
                    Some(1),
                    3,
                    BTreeMap::new(),
                )
            };

        settings.autostart = autostart::is_enabled();

        for mon in &mut monitors {
            if let Some(&wall_id) = assignments.get(&mon.id) {
                if wallpapers.iter().any(|w| w.id == wall_id) {
                    mon.active_wallpaper_id = Some(wall_id);
                }
            }
        }

        let mut state = Self {
            wallpapers,
            monitors,
            selected_monitor_idx: 0,
            selected_wallpaper_id,
            active_category: CategoryFilter::All,
            search_query: String::new(),
            is_global_paused: false,
            show_settings_modal: false,
            settings,
            autostart_error: None,
            telemetry: EngineTelemetry::default(),
            daemon_port,
            last_status_poll: Instant::now() - Duration::from_secs(5),
            thumbs: ThumbnailCache::new(),
            next_id,
        };
        state.poll_daemon();
        state
    }

    pub fn poll_daemon(&mut self) {
        if self.daemon_port == 0 || self.last_status_poll.elapsed() < Duration::from_millis(800) {
            return;
        }
        self.last_status_poll = Instant::now();
        if let Ok(IpcResponse::Status {
            telemetry,
            is_global_paused,
        }) = ipc::send_request(self.daemon_port, &IpcRequest::GetStatus)
        {
            self.telemetry = telemetry;
            self.is_global_paused = is_global_paused;
        }
    }

    fn send_ipc(&self, req: IpcRequest) {
        if self.daemon_port != 0 {
            let _ = ipc::send_request(self.daemon_port, &req);
        }
    }

    pub fn persist(&self) {
        let mut assignments = BTreeMap::new();
        for mon in &self.monitors {
            if let Some(wid) = mon.active_wallpaper_id {
                assignments.insert(mon.id, wid);
            }
        }
        let saved = SavedAppState {
            settings: self.settings.clone(),
            wallpapers: self.wallpapers.clone(),
            monitor_assignments: assignments,
            selected_wallpaper_id: self.selected_wallpaper_id,
            next_id: self.next_id,
        };
        settings::save_state(&saved);
    }

    pub fn active_monitor(&self) -> &MonitorInfo {
        let idx = self
            .selected_monitor_idx
            .min(self.monitors.len().saturating_sub(1));
        &self.monitors[idx]
    }

    pub fn find_wallpaper(&self, id: u64) -> Option<&WallpaperItem> {
        self.wallpapers.iter().find(|w| w.id == id)
    }

    pub fn apply_to_active_monitor(&mut self, wallpaper_id: u64) {
        let Some(item) = self.find_wallpaper(wallpaper_id).cloned() else {
            return;
        };
        let mon_idx = self.selected_monitor_idx;
        if let Some(monitor) = self.monitors.get_mut(mon_idx) {
            monitor.active_wallpaper_id = Some(wallpaper_id);
        }
        self.send_ipc(IpcRequest::ApplyWallpaper {
            monitor_idx: mon_idx,
            item,
        });
        self.persist();
    }

    pub fn stop_active_monitor(&mut self) {
        let mon_idx = self.selected_monitor_idx;
        if let Some(monitor) = self.monitors.get_mut(mon_idx) {
            monitor.active_wallpaper_id = None;
        }
        self.send_ipc(IpcRequest::StopMonitor {
            monitor_idx: mon_idx,
        });
        self.persist();
    }

    pub fn sync_params_for_wallpaper(&self, wallpaper_id: u64) {
        let Some(item) = self.find_wallpaper(wallpaper_id) else {
            return;
        };
        for (mon_idx, monitor) in self.monitors.iter().enumerate() {
            if monitor.active_wallpaper_id == Some(wallpaper_id) {
                self.send_ipc(IpcRequest::UpdateParams {
                    monitor_idx: mon_idx,
                    speed: item.speed,
                    fit_mode: item.fit_mode,
                    loop_playback: item.loop_playback,
                    volume: item.volume,
                });
            }
        }
        self.persist();
    }

    pub fn toggle_global_pause(&mut self) {
        self.is_global_paused = !self.is_global_paused;
        self.send_ipc(IpcRequest::SetGlobalPaused(self.is_global_paused));
    }

    pub fn sync_power_settings(&self) {
        self.send_ipc(IpcRequest::UpdatePowerSettings(self.settings.clone()));
        self.persist();
    }

    pub fn reapply_active_videos(&self) {
        for (mon_idx, mon) in self.monitors.iter().enumerate() {
            if let Some(wid) = mon.active_wallpaper_id {
                if let Some(item) = self.find_wallpaper(wid).cloned() {
                    if item.kind == WallpaperKind::Video {
                        self.send_ipc(IpcRequest::ApplyWallpaper {
                            monitor_idx: mon_idx,
                            item,
                        });
                    }
                }
            }
        }
    }

    pub fn shutdown_daemon(&self) {
        self.persist();
        self.send_ipc(IpcRequest::ShutdownDaemon);
    }

    pub fn toggle_autostart(&mut self) {
        match autostart::set_enabled(self.settings.autostart) {
            Ok(()) => self.autostart_error = None,
            Err(e) => {
                self.autostart_error = Some(e);
                self.settings.autostart = !self.settings.autostart;
            }
        }
        self.persist();
    }

    pub fn filtered_indices(&self) -> Vec<usize> {
        let query = self.search_query.trim().to_lowercase();
        self.wallpapers
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                let matches_cat = match self.active_category {
                    CategoryFilter::All => true,
                    CategoryFilter::Favorites => item.favorite,
                    CategoryFilter::Video => item.kind == WallpaperKind::Video,
                    CategoryFilter::Image => item.kind == WallpaperKind::Image,
                    CategoryFilter::Shader => item.kind == WallpaperKind::Shader,
                    CategoryFilter::Web => item.kind == WallpaperKind::Web,
                };
                if !matches_cat {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                item.title.to_lowercase().contains(&query)
                    || item.author.to_lowercase().contains(&query)
            })
            .map(|(idx, _)| idx)
            .collect()
    }

    pub fn category_count(&self, category: CategoryFilter) -> usize {
        self.wallpapers
            .iter()
            .filter(|item| match category {
                CategoryFilter::All => true,
                CategoryFilter::Favorites => item.favorite,
                CategoryFilter::Video => item.kind == WallpaperKind::Video,
                CategoryFilter::Image => item.kind == WallpaperKind::Image,
                CategoryFilter::Shader => item.kind == WallpaperKind::Shader,
                CategoryFilter::Web => item.kind == WallpaperKind::Web,
            })
            .count()
    }

    pub fn pick_and_add_wallpaper(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Выберите видео, картинку, GIF или WGSL-шейдер")
            .add_filter(
                "Все обои",
                &[
                    "mp4", "mov", "m4v", "wmv", "avi", "png", "jpg", "jpeg", "webp", "bmp", "gif",
                    "wgsl",
                ],
            )
            .add_filter("Видео", &["mp4", "mov", "m4v", "wmv", "avi"])
            .add_filter("Фото и GIF", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
            .add_filter("Шейдеры", &["wgsl"])
            .pick_file();

        let Some(path) = picked else {
            return;
        };

        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();

        let mut default_fit = FitMode::Fill;
        let (kind, accent_rgb, resolution) = match ext.as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" => {
                let dims = image::image_dimensions(&path).ok();
                if let Some((w, h)) = dims {
                    if h > 0 && (w as f32 / h as f32) < 1.25 {
                        default_fit = FitMode::FitBlur;
                    }
                }
                let res = dims
                    .map(|(w, h)| format!("{w}x{h}"))
                    .unwrap_or_else(|| "Изображение".into());
                (WallpaperKind::Image, [16, 185, 129], res)
            }
            "wgsl" => (WallpaperKind::Shader, [236, 72, 153], "Dynamic GPU".into()),
            _ => (WallpaperKind::Video, [99, 102, 241], "Видеофайл".into()),
        };

        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Обои")
            .to_owned();

        let file_path = path.to_string_lossy().into_owned();
        let id = self.next_id;
        self.next_id += 1;

        self.wallpapers.insert(
            0,
            WallpaperItem {
                id,
                title,
                author: "Локальный файл".into(),
                kind,
                resolution,
                file_path,
                favorite: false,
                accent_rgb,
                volume: 0.25,
                speed: 1.0,
                fit_mode: default_fit,
                loop_playback: true,
            },
        );
        self.selected_wallpaper_id = Some(id);
        self.apply_to_active_monitor(id);
    }
}

fn default_wallpapers() -> Vec<WallpaperItem> {
    vec![
        WallpaperItem {
            id: 1,
            title: "Неоновый Горизонт".into(),
            author: "AuraPaper Built-in".into(),
            kind: WallpaperKind::Shader,
            resolution: "Dynamic GPU".into(),
            file_path: "builtin://neon_horizon".into(),
            favorite: true,
            accent_rgb: [236, 72, 153],
            volume: 0.0,
            speed: 1.0,
            fit_mode: FitMode::Fill,
            loop_playback: true,
        },
        WallpaperItem {
            id: 2,
            title: "Спокойный Океан".into(),
            author: "AuraPaper Built-in".into(),
            kind: WallpaperKind::Shader,
            resolution: "Dynamic GPU".into(),
            file_path: "builtin://ocean_waves".into(),
            favorite: true,
            accent_rgb: [20, 184, 166],
            volume: 0.0,
            speed: 1.0,
            fit_mode: FitMode::Fill,
            loop_playback: true,
        },
    ]
}