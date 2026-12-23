use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Duration;

use image::AnimationDecoder;
use image::codecs::gif::GifDecoder;

use crate::core::types::FitMode;

use super::{EngineFrame, PixelFormat, WallpaperEngine};

struct DecodedFrame {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
    delay_sec: f32,
}

fn rgba_to_bgra_in_place(bytes: &mut [u8]) {
    for px in bytes.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
}

pub struct ImageEngine {
    frames: Vec<DecodedFrame>,
    current_idx: usize,
    elapsed: f32,
    speed: f32,
    fit_mode: FitMode,
    dirty: bool,
}

impl ImageEngine {
    pub fn new(path: &str, speed: f32, fit_mode: FitMode) -> Result<Self, String> {
        let p = Path::new(path);
        if !p.exists() {
            return Err(format!("Файл изображения не найден: {path}"));
        }

        let is_gif = p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"));

        let mut frames = Vec::new();
        if is_gif {
            let file = File::open(p).map_err(|e| format!("Не удалось открыть GIF: {e}"))?;
            let decoder = GifDecoder::new(BufReader::new(file))
                .map_err(|e| format!("Ошибка декодера GIF: {e}"))?;
            let gif_frames = decoder
                .into_frames()
                .collect_frames()
                .map_err(|e| format!("Ошибка чтения кадров GIF: {e}"))?;

            for frame in gif_frames {
                let delay_sec = Duration::from(frame.delay()).as_secs_f32().max(0.016);
                let buf = frame.into_buffer();
                let (width, height) = buf.dimensions();
                let mut raw = buf.into_raw();
                rgba_to_bgra_in_place(&mut raw);
                frames.push(DecodedFrame {
                    width,
                    height,
                    bgra: raw,
                    delay_sec,
                });
            }
        }

        if frames.is_empty() {
            let img = image::open(p)
                .map_err(|e| format!("Не удалось загрузить картинку: {e}"))?
                .to_rgba8();
            let (width, height) = img.dimensions();
            let mut raw = img.into_raw();
            rgba_to_bgra_in_place(&mut raw);
            frames.push(DecodedFrame {
                width,
                height,
                bgra: raw,
                delay_sec: 1.0,
            });
        }

        Ok(Self {
            frames,
            current_idx: 0,
            elapsed: 0.0,
            speed: speed.max(0.1),
            fit_mode,
            dirty: true,
        })
    }
}

impl WallpaperEngine for ImageEngine {
    fn update(&mut self, dt: f32, paused: bool) -> EngineFrame<'_> {
        if !paused && self.frames.len() > 1 {
            self.elapsed += dt * self.speed;
            let delay = self.frames[self.current_idx].delay_sec;
            if self.elapsed >= delay {
                self.elapsed -= delay;
                self.current_idx = (self.current_idx + 1) % self.frames.len();
                self.dirty = true;
            }
        }

        let was_dirty = self.dirty;
        self.dirty = false;
        let f = &self.frames[self.current_idx];

        EngineFrame::Texture {
            width: f.width,
            height: f.height,
            data: &f.bgra,
            format: PixelFormat::Bgra,
            dirty: was_dirty,
            fit_mode: self.fit_mode,
        }
    }

    fn update_params(&mut self, speed: f32, fit_mode: FitMode, _loop_playback: bool, _volume: f32) {
        self.speed = speed.max(0.1);
        self.fit_mode = fit_mode;
    }

    fn set_paused(&mut self, _paused: bool) {}
}