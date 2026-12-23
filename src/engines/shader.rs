use crate::core::types::FitMode;

use super::{EngineFrame, WallpaperEngine};

pub struct ShaderEngine {
    wgsl_source: String,
    time: f32,
    speed: f32,
}

impl ShaderEngine {
    pub fn new(path: &str, speed: f32) -> Result<Self, String> {
        let wgsl_source = match path {
            "builtin://neon_horizon" => {
                include_str!("../../assets/shaders/neon_horizon.wgsl").to_owned()
            }
            "builtin://ocean_waves" => {
                include_str!("../../assets/shaders/ocean_waves.wgsl").to_owned()
            }
            custom_path => std::fs::read_to_string(custom_path)
                .map_err(|e| format!("Не удалось прочитать шейдер '{custom_path}': {e}"))?,
        };

        Ok(Self {
            wgsl_source,
            time: 0.0,
            speed,
        })
    }
}

impl WallpaperEngine for ShaderEngine {
    fn update(&mut self, dt: f32, paused: bool) -> EngineFrame<'_> {
        if !paused {
            self.time += dt * self.speed;
        }
        EngineFrame::Shader {
            wgsl_source: &self.wgsl_source,
            time: self.time,
            speed: self.speed,
        }
    }

    fn update_params(&mut self, speed: f32, _fit_mode: FitMode, _loop_playback: bool, _volume: f32) {
        self.speed = speed;
    }

    fn set_paused(&mut self, _paused: bool) {}
}