use bytemuck::{Pod, Zeroable};
use eframe::egui_wgpu::wgpu;
use wgpu::util::DeviceExt;

use crate::core::types::FitMode;

use super::texture::GpuTexture;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct BlitUniforms {
    pub src_w: f32,
    pub src_h: f32,
    pub dst_w: f32,
    pub dst_h: f32,
    pub fit_mode: u32,
    pub is_nv12: u32,
    pub target_is_srgb: u32,
    pub _pad0: u32,
}

pub struct BlitPipeline {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    uniform_buf: wgpu::Buffer,
    bgra_tex: GpuTexture,
    y_tex: GpuTexture,
    uv_tex: GpuTexture,
    bind_group: wgpu::BindGroup,
    shader_rt: GpuTexture,
    shader_rt_bg: wgpu::BindGroup,
    target_is_srgb: bool,
    src_w: u32,
    src_h: u32,
}

impl BlitPipeline {
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blit_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../assets/shaders/blit.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blit_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blit_layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blit_pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(target_format.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("blit_uniforms"),
            contents: bytemuck::bytes_of(&BlitUniforms {
                src_w: 1.0,
                src_h: 1.0,
                dst_w: 1.0,
                dst_h: 1.0,
                fit_mode: 0,
                is_nv12: 0,
                target_is_srgb: target_format.is_srgb() as u32,
                _pad0: 0,
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bgra_tex = GpuTexture::new(device, 2, 2, target_format.is_srgb());
        let y_tex = GpuTexture::new_with_format(
            device,
            2,
            2,
            wgpu::TextureFormat::R8Unorm,
            wgpu::TextureUsages::empty(),
        );
        let uv_tex = GpuTexture::new_with_format(
            device,
            2,
            2,
            wgpu::TextureFormat::Rg8Unorm,
            wgpu::TextureUsages::empty(),
        );
        let bind_group = Self::make_bind_group(
            device,
            &bind_group_layout,
            &uniform_buf,
            &bgra_tex,
            &y_tex,
            &uv_tex,
        );

        let shader_rt = GpuTexture::new_with_format(
            device,
            2,
            2,
            target_format,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let shader_rt_bg = Self::make_bind_group(
            device,
            &bind_group_layout,
            &uniform_buf,
            &shader_rt,
            &y_tex,
            &uv_tex,
        );

        Self {
            pipeline,
            bind_group_layout,
            uniform_buf,
            bgra_tex,
            y_tex,
            uv_tex,
            bind_group,
            shader_rt,
            shader_rt_bg,
            target_is_srgb: target_format.is_srgb(),
            src_w: 2,
            src_h: 2,
        }
    }

    fn make_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniform_buf: &wgpu::Buffer,
        color_tex: &GpuTexture,
        y_tex: &GpuTexture,
        uv_tex: &GpuTexture,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blit_bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&color_tex.view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&color_tex.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&y_tex.view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&uv_tex.view),
                },
            ],
        })
    }

    fn rebuild_main_bg(&mut self, device: &wgpu::Device) {
        self.bind_group = Self::make_bind_group(
            device,
            &self.bind_group_layout,
            &self.uniform_buf,
            &self.bgra_tex,
            &self.y_tex,
            &self.uv_tex,
        );
    }

    pub fn upload_bgra(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        bgra: &[u8],
    ) {
        self.src_w = width.max(1);
        self.src_h = height.max(1);
        if self.bgra_tex.ensure_size(device, width, height) {
            self.rebuild_main_bg(device);
        }
        self.bgra_tex.upload_bytes(queue, bgra, 4);
    }

    pub fn upload_nv12(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        nv12: &[u8],
    ) {
        let w = width.max(2);
        let h = height.max(2);
        let uv_w = w.div_ceil(2);
        let uv_h = h.div_ceil(2);
        let y_len = (w * h) as usize;
        let uv_len = (uv_w * uv_h * 2) as usize;
        if nv12.len() < y_len + uv_len {
            return;
        }

        self.src_w = w;
        self.src_h = h;
        let y_resized = self.y_tex.ensure_size(device, w, h);
        let uv_resized = self.uv_tex.ensure_size(device, uv_w, uv_h);
        if y_resized || uv_resized {
            self.rebuild_main_bg(device);
        }

        self.y_tex.upload_bytes(queue, &nv12[..y_len], 1);
        self.uv_tex
            .upload_bytes(queue, &nv12[y_len..y_len + uv_len], 2);
    }

    pub fn prepare_shader_rt(
        &mut self,
        device: &wgpu::Device,
        rt_w: u32,
        rt_h: u32,
    ) -> (&wgpu::TextureView, u32, u32) {
        if self.shader_rt.ensure_size(device, rt_w, rt_h) {
            self.shader_rt_bg = Self::make_bind_group(
                device,
                &self.bind_group_layout,
                &self.uniform_buf,
                &self.shader_rt,
                &self.y_tex,
                &self.uv_tex,
            );
        }
        (&self.shader_rt.view, self.shader_rt.width, self.shader_rt.height)
    }

    pub fn render_shader_rt(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        dst_w: u32,
        dst_h: u32,
    ) {
        self.render_internal(
            device,
            queue,
            &self.shader_rt_bg,
            self.shader_rt.width,
            self.shader_rt.height,
            target_view,
            dst_w,
            dst_h,
            FitMode::Stretch,
            false,
        );
    }

    pub fn render(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        dst_w: u32,
        dst_h: u32,
        fit_mode: FitMode,
        is_nv12: bool,
    ) {
        self.render_internal(
            device,
            queue,
            &self.bind_group,
            self.src_w,
            self.src_h,
            target_view,
            dst_w,
            dst_h,
            fit_mode,
            is_nv12,
        );
    }

    fn render_internal(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bg: &wgpu::BindGroup,
        src_w: u32,
        src_h: u32,
        target_view: &wgpu::TextureView,
        dst_w: u32,
        dst_h: u32,
        fit_mode: FitMode,
        is_nv12: bool,
    ) {
        let uniforms = BlitUniforms {
            src_w: src_w.max(1) as f32,
            src_h: src_h.max(1) as f32,
            dst_w: dst_w.max(1) as f32,
            dst_h: dst_h.max(1) as f32,
            fit_mode: fit_mode.as_u32(),
            is_nv12: is_nv12 as u32,
            target_is_srgb: self.target_is_srgb as u32,
            _pad0: 0,
        };
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("blit_encoder"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blit_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, bg, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit(Some(encoder.finish()));
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ShaderUniforms {
    pub time: f32,
    pub speed: f32,
    pub width: f32,
    pub height: f32,
}

pub struct ShaderPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl ShaderPipeline {
    pub fn from_wgsl(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        wgsl_src: &str,
    ) -> Result<Self, String> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("wallpaper_wgsl"),
            source: wgpu::ShaderSource::Wgsl(wgsl_src.into()),
        });
        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(format!("Ошибка WGSL-шейдера: {err}"));
        }

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shader_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shader_layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shader_pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(target_format.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(format!("Несовместимый пайплайн шейдера: {err}"));
        }

        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("shader_uniforms"),
            contents: bytemuck::bytes_of(&ShaderUniforms {
                time: 0.0,
                speed: 1.0,
                width: 1920.0,
                height: 1080.0,
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shader_bg"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });

        Ok(Self {
            pipeline,
            uniform_buf,
            bind_group,
        })
    }

    pub fn render(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        dst_w: u32,
        dst_h: u32,
        time: f32,
        speed: f32,
    ) {
        let uniforms = ShaderUniforms {
            time,
            speed,
            width: dst_w.max(1) as f32,
            height: dst_h.max(1) as f32,
        };
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("shader_encoder"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shader_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit(Some(encoder.finish()));
    }
}