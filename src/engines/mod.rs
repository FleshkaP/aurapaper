pub mod image;
pub mod shader;
pub mod video;

use std::sync::{Arc, Mutex};

use crate::core::commands::EngineTelemetry;
use crate::core::types::{FitMode, WallpaperItem, WallpaperKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Bgra,
    Nv12,
}

#[cfg(windows)]
pub struct D3D11FrameRef {
    pub texture: crate::render::d3d11::SendableCom<
        windows::Win32::Graphics::Direct3D11::ID3D11Texture2D,
    >,
    pub _sample: crate::render::d3d11::SendableCom<
        windows::Win32::Media::MediaFoundation::IMFSample,
    >,
    pub subresource: u32,
    pub width: u32,
    pub height: u32,
    pub is_yuv: bool,
    pub yuv_bt601: bool,
    pub full_range: bool,
}

pub enum EngineFrame<'a> {
    Texture {
        width: u32,
        height: u32,
        data: &'a [u8],
        format: PixelFormat,
        dirty: bool,
        fit_mode: FitMode,
    },
    #[cfg(windows)]
    GpuTexture {
        frame: Option<&'a D3D11FrameRef>,
        dirty: bool,
        fit_mode: FitMode,
    },
    Shader {
        wgsl_source: &'a str,
        time: f32,
        speed: f32,
    },
}

pub trait WallpaperEngine: Send {
    fn update(&mut self, dt: f32, paused: bool) -> EngineFrame<'_>;
    fn update_params(&mut self, speed: f32, fit_mode: FitMode, loop_playback: bool, volume: f32);
    fn set_paused(&mut self, paused: bool);
    fn set_target_fps(&mut self, _fps: u32) {}
}

#[cfg(windows)]
pub type D3D11DeviceInfo = Option<
    crate::render::d3d11::SendableCom<
        windows::Win32::Media::MediaFoundation::IMFDXGIDeviceManager,
    >,
>;

#[cfg(not(windows))]
pub type D3D11DeviceInfo = Option<()>;

pub fn create_engine(
    item: &WallpaperItem,
    max_size: (u32, u32),
    target_fps: u32,
    prefer_nv12: bool,
    dxgi_mgr: D3D11DeviceInfo,
    telemetry: Arc<Mutex<EngineTelemetry>>,
) -> Result<Box<dyn WallpaperEngine>, String> {
    match item.kind {
        WallpaperKind::Image => Ok(Box::new(image::ImageEngine::new(
            &item.file_path,
            item.speed,
            item.fit_mode,
        )?)),
        WallpaperKind::Shader => Ok(Box::new(shader::ShaderEngine::new(
            &item.file_path,
            item.speed,
        )?)),
        WallpaperKind::Video => Ok(Box::new(video::VideoEngine::new(
            &item.file_path,
            item.speed,
            item.fit_mode,
            item.loop_playback,
            item.volume,
            max_size,
            target_fps,
            prefer_nv12,
            dxgi_mgr,
            telemetry,
        )?)),
        WallpaperKind::Web => Err(
            "Web-движок (HTML/CSS/JS) будет добавлен в следующем обновлении".into(),
        ),
    }
}