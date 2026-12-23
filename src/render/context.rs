use std::num::NonZeroIsize;

use eframe::egui_wgpu::wgpu;

pub struct MonitorSurface {
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
}

pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub backend_name: String,
}

impl GpuContext {
    pub fn init(windows: &[(isize, isize, u32, u32)]) -> Result<(Self, Vec<MonitorSurface>), String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());

        let mut raw_surfaces = Vec::with_capacity(windows.len());
        for &(hwnd_isize, hinst_isize, w, h) in windows {
            let hwnd_nz = NonZeroIsize::new(hwnd_isize)
                .ok_or_else(|| "Пустой HWND для поверхности рендера".to_string())?;
            let mut win_handle = wgpu::rwh::Win32WindowHandle::new(hwnd_nz);
            win_handle.hinstance = NonZeroIsize::new(hinst_isize);

            let target = wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(wgpu::rwh::RawDisplayHandle::Windows(
                    wgpu::rwh::WindowsDisplayHandle::new(),
                )),
                raw_window_handle: wgpu::rwh::RawWindowHandle::Win32(win_handle),
            };

            let surface = unsafe { instance.create_surface_unsafe(target) }
                .map_err(|e| format!("Ошибка создания wgpu Surface: {e}"))?;
            raw_surfaces.push((surface, w.max(1), h.max(1)));
        }

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: raw_surfaces.first().map(|(s, _, _)| s),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("Не найден GPU-адаптер: {e}"))?;

        let backend_name = format!("{:?}", adapter.get_info().backend);

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|e| format!("Не удалось открыть GPU-устройство: {e}"))?;

        let mut monitor_surfaces = Vec::with_capacity(raw_surfaces.len());
        for (surface, w, h) in raw_surfaces {
            let mut config = surface
                .get_default_config(&adapter, w, h)
                .ok_or_else(|| "Поверхность несовместима с GPU-адаптером".to_string())?;
            config.desired_maximum_frame_latency = 1;
            surface.configure(&device, &config);
            monitor_surfaces.push(MonitorSurface { surface, config });
        }

        Ok((
            Self {
                device,
                queue,
                backend_name,
            },
            monitor_surfaces,
        ))
    }
}

impl MonitorSurface {
    pub fn acquire_frame(&self, device: &wgpu::Device) -> Option<wgpu::SurfaceTexture> {
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex)
            | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => Some(tex),
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(device, &self.config);
                None
            }
            wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Lost
            | wgpu::CurrentSurfaceTexture::Validation => None,
        }
    }
}