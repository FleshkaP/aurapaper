use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui_wgpu::wgpu;

use crate::engines::{self, D3D11DeviceInfo, EngineFrame, PixelFormat, WallpaperEngine};
use crate::platform;
use crate::platform::fullscreen::{self, OcclusionReason};
use crate::platform::monitors::MonitorRect;
use crate::platform::windows::DesktopWindow;
use crate::render::context::{GpuContext, MonitorSurface};
use crate::render::pipeline::{BlitPipeline, ShaderPipeline};

use super::commands::{EngineCommand, EngineTelemetry};
use super::types::{GlobalSettings, WallpaperKind};

#[cfg(windows)]
use crate::render::d3d11::D3D11Presenter;
#[cfg(windows)]
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;

enum SlotRenderer {
    None,
    #[cfg(windows)]
    D3D11 {
        presenter: D3D11Presenter,
        dyn_tex: Option<(u32, u32, PixelFormat, ID3D11Texture2D)>,
    },
    Wgpu {
        gpu: GpuContext,
        surface: MonitorSurface,
        blit: BlitPipeline,
        shader_cache: HashMap<String, ShaderPipeline>,
    },
}

struct MonitorSlot {
    rect: MonitorRect,
    window: DesktopWindow,
    renderer: SlotRenderer,
    engine: Option<Box<dyn WallpaperEngine>>,
    visible: bool,
    force_redraw: bool,
}

impl MonitorSlot {
    fn ensure_renderer_for(
        &mut self,
        kind: WallpaperKind,
        telemetry: &Arc<Mutex<EngineTelemetry>>,
    ) -> Result<D3D11DeviceInfo, String> {
        let want_wgpu = kind == WallpaperKind::Shader;

        let already_matches = match &self.renderer {
            #[cfg(windows)]
            SlotRenderer::D3D11 { .. } => !want_wgpu,
            SlotRenderer::Wgpu { .. } => want_wgpu,
            SlotRenderer::None => false,
        };

        if already_matches {
            #[cfg(windows)]
            if let SlotRenderer::D3D11 {
                presenter,
                dyn_tex,
            } = &mut self.renderer
            {
                *dyn_tex = None;
                return Ok(Some(presenter.dxgi_manager()));
            }
            return Ok(None);
        }

        // Если на этом HWND уже была другая графическая система (D3D11 <-> wgpu), пересоздаём окно
        let had_renderer = !matches!(self.renderer, SlotRenderer::None);
        self.renderer = SlotRenderer::None;
        if had_renderer {
            self.visible = false;
            self.window = DesktopWindow::create(self.rect)?;
        }

        if want_wgpu {
            let (gpu, mut surfaces) = GpuContext::init(&[(
                self.window.hwnd_isize(),
                self.window.hinstance_isize(),
                self.rect.width,
                self.rect.height,
            )])?;
            let surface = surfaces
                .pop()
                .ok_or_else(|| "Не удалось создать поверхность wgpu".to_string())?;
            let blit = BlitPipeline::new(&gpu.device, surface.config.format);
            if let Ok(mut t) = telemetry.lock() {
                t.backend_name = gpu.backend_name.clone();
            }
            self.renderer = SlotRenderer::Wgpu {
                gpu,
                surface,
                blit,
                shader_cache: HashMap::new(),
            };
            Ok(None)
        } else {
            #[cfg(windows)]
            {
                let presenter = D3D11Presenter::new(
                    self.window.hwnd_isize(),
                    self.rect.width,
                    self.rect.height,
                )?;
                if let Ok(mut t) = telemetry.lock() {
                    t.backend_name = presenter.adapter_desc.clone();
                }
                let mgr = presenter.dxgi_manager();
                self.renderer = SlotRenderer::D3D11 {
                    presenter,
                    dyn_tex: None,
                };
                Ok(Some(mgr))
            }
            #[cfg(not(windows))]
            {
                let (gpu, mut surfaces) = GpuContext::init(&[(
                    self.window.hwnd_isize(),
                    self.window.hinstance_isize(),
                    self.rect.width,
                    self.rect.height,
                )])?;
                let surface = surfaces
                    .pop()
                    .ok_or_else(|| "Не удалось создать поверхность wgpu".to_string())?;
                let blit = BlitPipeline::new(&gpu.device, surface.config.format);
                self.renderer = SlotRenderer::Wgpu {
                    gpu,
                    surface,
                    blit,
                    shader_cache: HashMap::new(),
                };
                Ok(None)
            }
        }
    }
}

pub struct EngineManager {
    tx: Sender<EngineCommand>,
    telemetry: Arc<Mutex<EngineTelemetry>>,
    worker: Option<JoinHandle<()>>,
}

impl EngineManager {
    pub fn start(monitor_rects: Vec<MonitorRect>, settings: GlobalSettings) -> Self {
        let (tx, rx) = mpsc::channel();
        let telemetry = Arc::new(Mutex::new(EngineTelemetry::default()));
        let telemetry_bg = Arc::clone(&telemetry);

        let worker = thread::spawn(move || {
            run_engine_loop(monitor_rects, settings, rx, telemetry_bg);
        });

        Self {
            tx,
            telemetry,
            worker: Some(worker),
        }
    }

    pub fn send(&self, cmd: EngineCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn telemetry(&self) -> EngineTelemetry {
        self.telemetry
            .lock()
            .map(|t| t.clone())
            .unwrap_or_default()
    }
}

impl Drop for EngineManager {
    fn drop(&mut self) {
        let _ = self.tx.send(EngineCommand::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn set_notice(telemetry: &Arc<Mutex<EngineTelemetry>>, msg: Option<String>) {
    if let Ok(mut t) = telemetry.lock() {
        t.notice = msg;
    }
}

fn run_engine_loop(
    monitor_rects: Vec<MonitorRect>,
    mut settings: GlobalSettings,
    rx: mpsc::Receiver<EngineCommand>,
    telemetry: Arc<Mutex<EngineTelemetry>>,
) {
    let mut slots = Vec::with_capacity(monitor_rects.len());
    for rect in monitor_rects {
        match DesktopWindow::create(rect) {
            Ok(window) => slots.push(MonitorSlot {
                rect,
                window,
                renderer: SlotRenderer::None,
                engine: None,
                visible: false,
                force_redraw: false,
            }),
            Err(e) => {
                set_notice(&telemetry, Some(e));
                return;
            }
        }
    }

    let mut manual_paused = false;
    let mut auto_paused_reason: Option<&'static str> = None;
    let mut paused_since: Option<Instant> = None;
    let mut trimmed_this_pause = false;

    let mut last_tick = Instant::now();
    let mut last_power_check = Instant::now() - Duration::from_secs(1);
    let mut fps_timer = Instant::now();
    let mut frame_counter: u32 = 0;

    loop {
        DesktopWindow::pump_messages();

        let mut should_exit = false;
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                EngineCommand::ApplyWallpaper { monitor_idx, item } => {
                    if let Some(slot) = slots.get_mut(monitor_idx) {
                        slot.engine = None;
                        let dxgi_mgr = match slot.ensure_renderer_for(item.kind, &telemetry) {
                            Ok(mgr) => mgr,
                            Err(e) => {
                                if slot.visible {
                                    slot.window.set_visible(false);
                                    slot.visible = false;
                                }
                                set_notice(&telemetry, Some(e));
                                continue;
                            }
                        };

                        let max_size = (slot.rect.width.max(1), slot.rect.height.max(1));
                        match engines::create_engine(
                            &item,
                            max_size,
                            settings.target_fps,
                            settings.prefer_nv12,
                            dxgi_mgr,
                            Arc::clone(&telemetry),
                        ) {
                            Ok(mut eng) => {
                                eng.set_paused(manual_paused || auto_paused_reason.is_some());
                                slot.engine = Some(eng);
                                slot.force_redraw = true;
                                if !slot.visible {
                                    slot.window.set_visible(true);
                                    slot.visible = true;
                                }
                                set_notice(&telemetry, None);
                            }
                            Err(e) => {
                                if slot.visible {
                                    slot.window.set_visible(false);
                                    slot.visible = false;
                                }
                                set_notice(&telemetry, Some(e));
                            }
                        }
                    }
                }
                EngineCommand::StopMonitor { monitor_idx } => {
                    if let Some(slot) = slots.get_mut(monitor_idx) {
                        slot.engine = None;
                        slot.force_redraw = false;
                        #[cfg(windows)]
                        if let SlotRenderer::D3D11 { dyn_tex, .. } = &mut slot.renderer {
                            *dyn_tex = None;
                        }
                        if slot.visible {
                            slot.window.set_visible(false);
                            slot.visible = false;
                        }
                        platform::trim_process_memory();
                    }
                }
                EngineCommand::UpdateParams {
                    monitor_idx,
                    speed,
                    fit_mode,
                    loop_playback,
                    volume,
                } => {
                    if let Some(slot) = slots.get_mut(monitor_idx) {
                        if let Some(eng) = slot.engine.as_mut() {
                            eng.update_params(speed, fit_mode, loop_playback, volume);
                            slot.force_redraw = true;
                        }
                    }
                }
                EngineCommand::SetGlobalPaused(paused) => {
                    manual_paused = paused;
                }
                EngineCommand::UpdatePowerSettings(new_settings) => {
                    if new_settings.target_fps != settings.target_fps {
                        for slot in &mut slots {
                            if let Some(eng) = slot.engine.as_mut() {
                                eng.set_target_fps(new_settings.target_fps);
                            }
                        }
                    }
                    settings = new_settings;
                }
                EngineCommand::Shutdown => {
                    should_exit = true;
                }
            }
        }

        if should_exit {
            break;
        }

        let now = Instant::now();

        if now.duration_since(last_power_check) >= Duration::from_millis(300) {
            last_power_check = now;
            let occlusion = fullscreen::detect_occlusion(
                settings.pause_on_fullscreen,
                settings.pause_on_maximized,
                0,
            );
            let reason = match occlusion {
                OcclusionReason::Fullscreen => Some("Автопауза (полноэкранное окно)"),
                OcclusionReason::Maximized => Some("Автопауза (окно поверх экрана)"),
                OcclusionReason::None => {
                    if settings.pause_on_battery && fullscreen::is_on_battery() {
                        Some("Автопауза (питание от батареи)")
                    } else {
                        None
                    }
                }
            };
            if reason != auto_paused_reason {
                auto_paused_reason = reason;
                if let Ok(mut t) = telemetry.lock() {
                    t.auto_pause_reason = reason.map(str::to_owned);
                }
            }
        }

        let effective_paused = manual_paused || auto_paused_reason.is_some();

        if effective_paused {
            let start = *paused_since.get_or_insert(now);
            if !trimmed_this_pause && now.duration_since(start) >= Duration::from_secs(2) {
                platform::trim_process_memory();
                trimmed_this_pause = true;
            }
        } else {
            paused_since = None;
            trimmed_this_pause = false;
        }

        let dt = now.duration_since(last_tick).as_secs_f32().min(0.1);
        last_tick = now;

        let mut any_active = false;
        let mut did_render = false;
        let shader_scale = settings.shader_scale.clamp(0.4, 1.0);

        for slot in &mut slots {
            let Some(eng) = slot.engine.as_mut() else {
                continue;
            };
            any_active = true;
            eng.set_paused(effective_paused);

            let frame_data = eng.update(dt, effective_paused);

            match frame_data {
                #[cfg(windows)]
                EngineFrame::GpuTexture {
                    frame,
                    dirty,
                    fit_mode,
                } => {
                    if dirty {
                        slot.force_redraw = true;
                    }
                    if effective_paused || !slot.force_redraw {
                        continue;
                    }
                    if let (
                        Some(f),
                        SlotRenderer::D3D11 {
                            presenter, ..
                        },
                    ) = (frame, &slot.renderer)
                    {
                        match presenter.render_texture(
                            &f.texture.0,
                            f.subresource,
                            f.width,
                            f.height,
                            fit_mode,
                            f.is_yuv,
                            f.yuv_bt601,
                            f.full_range,
                        ) {
                            Ok(()) => {
                                slot.force_redraw = false;
                                did_render = true;
                            }
                            Err(e) => set_notice(&telemetry, Some(e)),
                        }
                    }
                }
                EngineFrame::Texture {
                    width,
                    height,
                    data,
                    format,
                    dirty,
                    fit_mode,
                } => match &mut slot.renderer {
                    #[cfg(windows)]
                    SlotRenderer::D3D11 { presenter, dyn_tex } => {
                        if dirty {
                            let need_new = !matches!(
                                dyn_tex,
                                Some((tw, th, tf, _)) if *tw == width && *th == height && *tf == format
                            );
                            if need_new {
                                *dyn_tex = presenter
                                    .create_dynamic_texture(
                                        width,
                                        height,
                                        format == PixelFormat::Nv12,
                                    )
                                    .ok()
                                    .map(|t| (width, height, format, t));
                            }
                            if let Some((tw, th, tf, tex)) = dyn_tex {
                                match tf {
                                    PixelFormat::Nv12 => {
                                        presenter.update_dynamic_nv12(tex, *tw, *th, data);
                                    }
                                    PixelFormat::Bgra => {
                                        presenter.update_dynamic_bgra(tex, *tw, *th, data);
                                    }
                                }
                            }
                            slot.force_redraw = true;
                        }
                        if effective_paused || !slot.force_redraw {
                            continue;
                        }
                        if let Some((tw, th, tf, tex)) = dyn_tex {
                            match presenter.render_texture(
                                tex,
                                0,
                                *tw,
                                *th,
                                fit_mode,
                                *tf == PixelFormat::Nv12,
                                false,
                                false,
                            ) {
                                Ok(()) => {
                                    slot.force_redraw = false;
                                    did_render = true;
                                }
                                Err(e) => set_notice(&telemetry, Some(e)),
                            }
                        }
                    }
                    SlotRenderer::Wgpu {
                        gpu,
                        surface,
                        blit,
                        ..
                    } => {
                        if dirty {
                            match format {
                                PixelFormat::Nv12 => {
                                    blit.upload_nv12(&gpu.device, &gpu.queue, width, height, data);
                                }
                                PixelFormat::Bgra => {
                                    blit.upload_bgra(&gpu.device, &gpu.queue, width, height, data);
                                }
                            }
                            slot.force_redraw = true;
                        }
                        if effective_paused || !slot.force_redraw {
                            continue;
                        }
                        let Some(surface_tex) = surface.acquire_frame(&gpu.device) else {
                            continue;
                        };
                        let view = surface_tex
                            .texture
                            .create_view(&wgpu::TextureViewDescriptor::default());
                        let dst_w = surface.config.width;
                        let dst_h = surface.config.height;

                        blit.render(
                            &gpu.device,
                            &gpu.queue,
                            &view,
                            dst_w,
                            dst_h,
                            fit_mode,
                            format == PixelFormat::Nv12,
                        );
                        gpu.queue.present(surface_tex);
                        slot.force_redraw = false;
                        did_render = true;
                    }
                    SlotRenderer::None => {}
                },
                EngineFrame::Shader {
                    wgsl_source,
                    time,
                    speed,
                } => {
                    if effective_paused {
                        continue;
                    }
                    let SlotRenderer::Wgpu {
                        gpu,
                        surface,
                        blit,
                        shader_cache,
                    } = &mut slot.renderer
                    else {
                        continue;
                    };

                    if !shader_cache.contains_key(wgsl_source) {
                        match ShaderPipeline::from_wgsl(
                            &gpu.device,
                            surface.config.format,
                            wgsl_source,
                        ) {
                            Ok(pipe) => {
                                shader_cache.insert(wgsl_source.to_owned(), pipe);
                            }
                            Err(e) => {
                                set_notice(&telemetry, Some(e));
                                slot.engine = None;
                                slot.window.set_visible(false);
                                slot.visible = false;
                                continue;
                            }
                        }
                    }
                    let Some(surface_tex) = surface.acquire_frame(&gpu.device) else {
                        continue;
                    };
                    let view = surface_tex
                        .texture
                        .create_view(&wgpu::TextureViewDescriptor::default());
                    let dst_w = surface.config.width;
                    let dst_h = surface.config.height;

                    if let Some(pipe) = shader_cache.get(wgsl_source) {
                        if shader_scale < 0.99 {
                            let rt_w = ((dst_w as f32 * shader_scale).round() as u32).max(16);
                            let rt_h = ((dst_h as f32 * shader_scale).round() as u32).max(16);
                            let (rt_view, _, _) = blit.prepare_shader_rt(&gpu.device, rt_w, rt_h);
                            pipe.render(&gpu.device, &gpu.queue, rt_view, rt_w, rt_h, time, speed);
                            blit.render_shader_rt(&gpu.device, &gpu.queue, &view, dst_w, dst_h);
                        } else {
                            pipe.render(&gpu.device, &gpu.queue, &view, dst_w, dst_h, time, speed);
                        }
                    }
                    gpu.queue.present(surface_tex);
                    did_render = true;
                }
            }
        }

        if did_render {
            frame_counter += 1;
        }
        let fps_elapsed = now.duration_since(fps_timer).as_secs_f32();
        if fps_elapsed >= 0.5 {
            if let Ok(mut t) = telemetry.lock() {
                t.actual_fps = if any_active && !effective_paused {
                    frame_counter as f32 / fps_elapsed
                } else {
                    0.0
                };
            }
            frame_counter = 0;
            fps_timer = now;
        }

        let target_dt = if !any_active || effective_paused {
            Duration::from_millis(100)
        } else if !did_render {
            Duration::from_millis(12)
        } else {
            Duration::from_secs_f64(1.0 / settings.target_fps.max(10) as f64)
        };
        let spent = now.elapsed();
        if target_dt > spent {
            thread::sleep(target_dt - spent);
        }
    }
}