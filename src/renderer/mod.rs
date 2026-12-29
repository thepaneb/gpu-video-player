pub mod shaders;

use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpscaleMode {
    Nearest,
    Bilinear,
    BicubicCatmullRom,
    BicubicMitchell,
    BicubicBSpline,
    Lanczos2,
    Lanczos3,
    Lanczos4,
    Hermite,
    Spline16,
    Spline36,
    BilinearSharpen, // bilinear + RCAS-like sharpen
    Anime4K,
    XbrLite,
    Fsr1,
}

impl UpscaleMode {
    pub const ALL: [UpscaleMode; 15] = [
        UpscaleMode::Nearest,
        UpscaleMode::Bilinear,
        UpscaleMode::BicubicCatmullRom,
        UpscaleMode::BicubicMitchell,
        UpscaleMode::BicubicBSpline,
        UpscaleMode::Lanczos2,
        UpscaleMode::Lanczos3,
        UpscaleMode::Lanczos4,
        UpscaleMode::Hermite,
        UpscaleMode::Spline16,
        UpscaleMode::Spline36,
        UpscaleMode::BilinearSharpen,
        UpscaleMode::Anime4K,
        UpscaleMode::XbrLite,
        UpscaleMode::Fsr1,
    ];

    pub fn name(self) -> &'static str {
        match self {
            UpscaleMode::Nearest => "Nearest",
            UpscaleMode::Bilinear => "Bilinear",
            UpscaleMode::BicubicCatmullRom => "Bicubic (Catmull-Rom)",
            UpscaleMode::BicubicMitchell => "Bicubic (Mitchell-Netravali)",
            UpscaleMode::BicubicBSpline => "Bicubic (B-Spline)",
            UpscaleMode::Lanczos2 => "Lanczos2",
            UpscaleMode::Lanczos3 => "Lanczos3",
            UpscaleMode::Lanczos4 => "Lanczos4",
            UpscaleMode::Hermite => "Hermite",
            UpscaleMode::Spline16 => "Spline16",
            UpscaleMode::Spline36 => "Spline36",
            UpscaleMode::BilinearSharpen => "Bilinear + Sharpen (CAS)",
            UpscaleMode::Anime4K => "Anime4K (lite)",
            UpscaleMode::XbrLite => "xBR (lite)",
            UpscaleMode::Fsr1 => "FSR 1.0 (EASU+RCAS)",
        }
    }

    pub fn shader_mode(self) -> u32 {
        match self {
            UpscaleMode::Nearest => 0,
            UpscaleMode::Bilinear => 1,
            UpscaleMode::BicubicCatmullRom => 2,
            UpscaleMode::BicubicMitchell => 3,
            UpscaleMode::BicubicBSpline => 4,
            UpscaleMode::Lanczos2 => 5,
            UpscaleMode::Lanczos3 => 6,
            UpscaleMode::Lanczos4 => 7,
            UpscaleMode::Hermite => 8,
            UpscaleMode::Spline16 => 9,
            UpscaleMode::Spline36 => 10,
            UpscaleMode::BilinearSharpen => 11,
            UpscaleMode::Anime4K => 12,
            UpscaleMode::XbrLite => 13,
            UpscaleMode::Fsr1 => 14,
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|m| *m == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|m| *m == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    src_size: [f32; 2],
    dst_size: [f32; 2],
    mode: u32,
    _pad: u32,
}

pub struct Gpu {
    pub surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub config: wgpu::SurfaceConfiguration,
    pub size: (u32, u32),
    pub last_upload_ms: f64,

    video_tex: wgpu::Texture,
    video_view: wgpu::TextureView,
    video_size: (u32, u32),

    sampler_linear: wgpu::Sampler,
    params_buf_left: wgpu::Buffer,
    params_buf_right: wgpu::Buffer,
    bind_group_layout: wgpu::BindGroupLayout,
    bind_group_left: wgpu::BindGroup,
    bind_group_right: wgpu::BindGroup,

    blit_pipeline: wgpu::RenderPipeline,

    fsr_easu_pipeline: wgpu::RenderPipeline,
    fsr_rcas_pipeline: wgpu::RenderPipeline,
    intermediate_tex: wgpu::Texture,
    intermediate_view: wgpu::TextureView,
    fsr_rcas_bg: wgpu::BindGroup,
    fsr_rcas_params_buf: wgpu::Buffer,

    ui_pipeline: wgpu::RenderPipeline,
    ui_bind_group_layout: wgpu::BindGroupLayout,
    ui_params_buf: wgpu::Buffer,
    ui_bind_group: wgpu::BindGroup,
}

impl Gpu {
    pub async fn new(window: std::sync::Arc<winit::window::Window>, width: u32, height: u32, vsync: bool) -> Result<Self> {
        let size = (width.max(1), height.max(1));
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });
        let surface = instance.create_surface(window).context("create surface")?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .context("no suitable GPU adapter")?;

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                    memory_hints: wgpu::MemoryHints::Performance,
                },
                None,
            )
            .await
            .context("request device")?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.0,
            height: size.1,
            present_mode: if vsync { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync },
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let video_size = (16u32, 16u32);
        let (video_tex, video_view) = Self::make_video_texture(&device, video_size.0, video_size.1);

        let sampler_linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let params = Params {
            src_size: [video_size.0 as f32, video_size.1 as f32],
            dst_size: [size.0 as f32, size.1 as f32],
            mode: 1,
            _pad: 0,
        };
        let params_buf_left = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("params_left"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let params_buf_right = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("params_right"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let make_bg = |view: &wgpu::TextureView, samp: &wgpu::Sampler, buf: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bg"),
                layout: &bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(samp) },
                    wgpu::BindGroupEntry { binding: 2, resource: buf.as_entire_binding() },
                ],
            })
        };

        let bind_group_left = make_bg(&video_view, &sampler_linear, &params_buf_left);
        let bind_group_right = make_bg(&video_view, &sampler_linear, &params_buf_right);

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pl"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let blit_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blit"),
            source: wgpu::ShaderSource::Wgsl(shaders::BLIT_WGSL.into()),
        });
        let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blit_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &blit_shader, entry_point: "vs_main", buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &blit_shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState { format: config.format, blend: Some(wgpu::BlendState::REPLACE), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let (intermediate_tex, intermediate_view) = Self::make_intermediate_texture(&device, size.0, size.1, config.format);

        let fsr_easu_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fsr_easu"),
            source: wgpu::ShaderSource::Wgsl(shaders::FSR_EASU_WGSL.into()),
        });
        let fsr_easu_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fsr_easu_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &fsr_easu_shader, entry_point: "vs_main", buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &fsr_easu_shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState { format: config.format, blend: Some(wgpu::BlendState::REPLACE), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let fsr_rcas_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fsr_rcas"),
            source: wgpu::ShaderSource::Wgsl(shaders::FSR_RCAS_WGSL.into()),
        });
        let fsr_rcas_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fsr_rcas_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &fsr_rcas_shader, entry_point: "vs_main", buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &fsr_rcas_shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState { format: config.format, blend: Some(wgpu::BlendState::REPLACE), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let rcas_params = Params { src_size: [size.0 as f32, size.1 as f32], dst_size: [size.0 as f32, size.1 as f32], mode: 0, _pad: 0 };
        let fsr_rcas_params_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rcas_params"),
            contents: bytemuck::bytes_of(&rcas_params),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let fsr_rcas_bg = make_bg(&intermediate_view, &sampler_linear, &fsr_rcas_params_buf);

        // UI pipeline
        let ui_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui"),
            source: wgpu::ShaderSource::Wgsl(shaders::UI_WGSL.into()),
        });
        let ui_bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        #[repr(C)]
        #[derive(Clone, Copy, Pod, Zeroable)]
        struct UiParams { rect: [f32;4], color: [f32;4] }
        let ui_params_init = UiParams { rect: [0.0,0.0,1.0,1.0], color: [0.0,0.0,0.0,1.0] };
        let ui_params_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui_params"),
            contents: bytemuck::bytes_of(&ui_params_init),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let ui_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui_bg"),
            layout: &ui_bind_group_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ui_params_buf.as_entire_binding() }],
        });
        let ui_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui_pl"),
            bind_group_layouts: &[&ui_bind_group_layout],
            push_constant_ranges: &[],
        });
        let ui_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui_pipeline"),
            layout: Some(&ui_pipeline_layout),
            vertex: wgpu::VertexState { module: &ui_shader, entry_point: "vs_main", buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &ui_shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Ok(Self {
            surface, device, queue, config, size,
            last_upload_ms: 0.0,
            video_tex, video_view, video_size,
            sampler_linear, params_buf_left, params_buf_right, bind_group_layout, bind_group_left, bind_group_right,
            blit_pipeline,
            fsr_easu_pipeline, fsr_rcas_pipeline,
            intermediate_tex, intermediate_view,
            fsr_rcas_bg, fsr_rcas_params_buf,
            ui_pipeline, ui_bind_group_layout, ui_params_buf, ui_bind_group,
        })
    }

    fn make_video_texture(device: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("video_tex"),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (tex, view)
    }

    fn make_intermediate_texture(device: &wgpu::Device, w: u32, h: u32, format: wgpu::TextureFormat) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("intermediate"),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (tex, view)
    }

    fn rebuild_bind_groups(&mut self) {
        let make_bg = |view: &wgpu::TextureView, samp: &wgpu::Sampler, buf: &wgpu::Buffer| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bg"),
                layout: &self.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(samp) },
                    wgpu::BindGroupEntry { binding: 2, resource: buf.as_entire_binding() },
                ],
            })
        };
        self.bind_group_left = make_bg(&self.video_view, &self.sampler_linear, &self.params_buf_left);
        self.bind_group_right = make_bg(&self.video_view, &self.sampler_linear, &self.params_buf_right);
        self.fsr_rcas_bg = make_bg(&self.intermediate_view, &self.sampler_linear, &self.fsr_rcas_params_buf);
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 { return; }
        self.size = (width, height);
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        let (t, v) = Self::make_intermediate_texture(&self.device, width, height, self.config.format);
        self.intermediate_tex = t;
        self.intermediate_view = v;
        self.rebuild_bind_groups();
    }

    pub fn upload_frame(&mut self, rgba: &[u8], width: u32, height: u32) {
        if width == 0 || height == 0 { return; }
        if (width, height) != self.video_size {
            let (t, v) = Self::make_video_texture(&self.device, width, height);
            self.video_tex = t;
            self.video_view = v;
            self.video_size = (width, height);
            self.rebuild_bind_groups();
        }
        let t0 = std::time::Instant::now();
        let bytes_per_row = 4 * width;
        let padded_bpr = ((bytes_per_row + 255) / 256) * 256;
        if padded_bpr == bytes_per_row {
            self.queue.write_texture(
                wgpu::ImageCopyTexture { texture: &self.video_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                rgba,
                wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: Some(height) },
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
        } else {
            let mut padded = vec![0u8; (padded_bpr * height) as usize];
            for row in 0..height as usize {
                let src = row * bytes_per_row as usize;
                let dst = row * padded_bpr as usize;
                padded[dst..dst + bytes_per_row as usize].copy_from_slice(&rgba[src..src + bytes_per_row as usize]);
            }
            self.queue.write_texture(
                wgpu::ImageCopyTexture { texture: &self.video_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &padded,
                wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(padded_bpr), rows_per_image: Some(height) },
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.last_upload_ms = ms;
    }

    pub fn render_split(&mut self, left: UpscaleMode, right: UpscaleMode) -> Result<()> {
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost) | Err(wgpu::SurfaceError::Outdated) => { self.resize(self.size.0, self.size.1); return Ok(()); }
            Err(wgpu::SurfaceError::OutOfMemory) => anyhow::bail!("GPU out of memory"),
            Err(wgpu::SurfaceError::Timeout) => { return Ok(()); }
            Err(e) => { log::warn!("surface error: {e:?}"); return Ok(()); }
        };
        let out_view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());

        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let half_w = (self.size.0 / 2).max(1);
        let half_w_f = half_w as f32;
        let right_w_f = (w - half_w_f).max(1.0);

        let left_params = Params {
            src_size: [self.video_size.0 as f32, self.video_size.1 as f32],
            dst_size: [half_w_f, h],
            mode: left.shader_mode(),
            _pad: 0,
        };
        let right_params = Params {
            src_size: [self.video_size.0 as f32, self.video_size.1 as f32],
            dst_size: [right_w_f, h],
            mode: right.shader_mode(),
            _pad: 0,
        };
        self.queue.write_buffer(&self.params_buf_left, 0, bytemuck::bytes_of(&left_params));
        self.queue.write_buffer(&self.params_buf_right, 0, bytemuck::bytes_of(&right_params));

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("encoder") });

        if right == UpscaleMode::Fsr1 {
            {
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("easu"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.intermediate_view,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                rp.set_pipeline(&self.fsr_easu_pipeline);
                rp.set_bind_group(0, &self.bind_group_right, &[]);
                rp.set_viewport(half_w_f, 0.0, right_w_f, h, 0.0, 1.0);
                rp.draw(0..3, 0..1);
            }
            #[repr(C)]
            #[derive(Clone, Copy, Pod, Zeroable)]
            struct RcasParams { src_size: [f32; 2], dst_size: [f32; 2], sharpness: f32, _pad: u32 }
            let rcas = RcasParams { src_size: [w, h], dst_size: [right_w_f, h], sharpness: 0.2, _pad: 0 };
            self.queue.write_buffer(&self.fsr_rcas_params_buf, 0, bytemuck::bytes_of(&rcas));
        }

        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &out_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            // Left: baseline
            rp.set_pipeline(&self.blit_pipeline);
            rp.set_bind_group(0, &self.bind_group_left, &[]);
            rp.set_viewport(0.0, 0.0, half_w_f, h, 0.0, 1.0);
            rp.draw(0..3, 0..1);

            // Right: selected upscaler
            if right == UpscaleMode::Fsr1 {
                rp.set_pipeline(&self.fsr_rcas_pipeline);
                rp.set_bind_group(0, &self.fsr_rcas_bg, &[]);
            } else {
                rp.set_pipeline(&self.blit_pipeline);
                rp.set_bind_group(0, &self.bind_group_right, &[]);
            }
            rp.set_viewport(half_w_f, 0.0, right_w_f, h, 0.0, 1.0);
            rp.draw(0..3, 0..1);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        Ok(())
    }

    pub fn draw_rects(&mut self, rects: &[( [f32;4], [f32;4] )]) -> Result<()> {
        if rects.is_empty() { return Ok(()); }
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost) | Err(wgpu::SurfaceError::Outdated) => { self.resize(self.size.0, self.size.1); return Ok(()); }
            Err(wgpu::SurfaceError::OutOfMemory) => anyhow::bail!("GPU out of memory"),
            Err(wgpu::SurfaceError::Timeout) => { return Ok(()); }
            Err(e) => { log::warn!("surface error: {e:?}"); return Ok(()); }
        };
        let out_view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ui_encoder") });
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &out_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rp.set_pipeline(&self.ui_pipeline);
            #[repr(C)]
            #[derive(Clone, Copy, Pod, Zeroable)]
            struct UiParams { rect: [f32;4], color: [f32;4] }
            for (rect, color) in rects {
                let p = UiParams { rect: *rect, color: *color };
                self.queue.write_buffer(&self.ui_params_buf, 0, bytemuck::bytes_of(&p));
                rp.set_bind_group(0, &self.ui_bind_group, &[]);
                rp.draw(0..6, 0..1);
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        Ok(())
    }

    pub fn render_split_ui(&mut self, left: UpscaleMode, right: UpscaleMode, video_h: f32, ui_rects: &[( [f32;4], [f32;4] )]) -> Result<()> {
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost) | Err(wgpu::SurfaceError::Outdated) => { self.resize(self.size.0, self.size.1); return Ok(()); }
            Err(wgpu::SurfaceError::OutOfMemory) => anyhow::bail!("GPU out of memory"),
            Err(wgpu::SurfaceError::Timeout) => { return Ok(()); }
            Err(e) => { log::warn!("surface error: {e:?}"); return Ok(()); }
        };
        let out_view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());

        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let vh = video_h.max(1.0);
        let half_w = (self.size.0 / 2).max(1);
        let half_w_f = half_w as f32;
        let right_w_f = (w - half_w_f).max(1.0);

        let left_params = Params { src_size: [self.video_size.0 as f32, self.video_size.1 as f32], dst_size: [half_w_f, vh], mode: left.shader_mode(), _pad: 0 };
        let right_params = Params { src_size: [self.video_size.0 as f32, self.video_size.1 as f32], dst_size: [right_w_f, vh], mode: right.shader_mode(), _pad: 0 };
        self.queue.write_buffer(&self.params_buf_left, 0, bytemuck::bytes_of(&left_params));
        self.queue.write_buffer(&self.params_buf_right, 0, bytemuck::bytes_of(&right_params));

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("encoder") });

        if right == UpscaleMode::Fsr1 {
            {
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("easu"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &self.intermediate_view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None,
                });
                rp.set_pipeline(&self.fsr_easu_pipeline);
                rp.set_bind_group(0, &self.bind_group_right, &[]);
                rp.set_viewport(half_w_f, 0.0, right_w_f, vh, 0.0, 1.0);
                rp.draw(0..3, 0..1);
            }
            #[repr(C)]
            #[derive(Clone, Copy, Pod, Zeroable)]
            struct RcasParams { src_size: [f32; 2], dst_size: [f32; 2], sharpness: f32, _pad: u32 }
            let rcas = RcasParams { src_size: [w, vh], dst_size: [right_w_f, vh], sharpness: 0.2, _pad: 0 };
            self.queue.write_buffer(&self.fsr_rcas_params_buf, 0, bytemuck::bytes_of(&rcas));
        }

        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &out_view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None,
            });
            // Left baseline
            rp.set_pipeline(&self.blit_pipeline);
            rp.set_bind_group(0, &self.bind_group_left, &[]);
            rp.set_viewport(0.0, 0.0, half_w_f, vh, 0.0, 1.0);
            rp.draw(0..3, 0..1);
            // Right selected
            if right == UpscaleMode::Fsr1 {
                rp.set_pipeline(&self.fsr_rcas_pipeline);
                rp.set_bind_group(0, &self.fsr_rcas_bg, &[]);
            } else {
                rp.set_pipeline(&self.blit_pipeline);
                rp.set_bind_group(0, &self.bind_group_right, &[]);
            }
            rp.set_viewport(half_w_f, 0.0, right_w_f, vh, 0.0, 1.0);
            rp.draw(0..3, 0..1);

            // UI rects
            if !ui_rects.is_empty() {
                rp.set_pipeline(&self.ui_pipeline);
                #[repr(C)]
                #[derive(Clone, Copy, Pod, Zeroable)]
                struct UiParams { rect: [f32;4], color: [f32;4] }
                for (rect, color) in ui_rects {
                    let up = UiParams { rect: *rect, color: *color };
                    // write_buffer can't be used inside pass, but we can use a single buffer and draw per rect.
                    // This is a limitation; to keep it simple we draw using a shared buffer updated before pass.
                    let _ = up;
                }
            }
        }

        // Draw UI in a second pass (so we can update uniform per rect)
        if !ui_rects.is_empty() {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &out_view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None,
            });
            rp.set_pipeline(&self.ui_pipeline);
            #[repr(C)]
            #[derive(Clone, Copy, Pod, Zeroable)]
            struct UiParams { rect: [f32;4], color: [f32;4] }
            // We can't write_buffer between draws in the same encoder in a way that's visible per-draw without separate buffers.
            // Workaround: create temp buffers per rect (cheap for few buttons).
            for (rect, color) in ui_rects {
                let up = UiParams { rect: *rect, color: *color };
                let buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ui_tmp"),
                    contents: bytemuck::bytes_of(&up),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ui_tmp_bg"),
                    layout: &self.ui_bind_group_layout,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }],
                });
                rp.set_bind_group(0, &bg, &[]);
                rp.draw(0..6, 0..1);
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        Ok(())
    }

    pub fn render_single_capture(&mut self, mode: UpscaleMode, out_w: u32, out_h: u32) -> Result<Vec<u8>> {
        let capture_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture"),
            size: wgpu::Extent3d { width: out_w.max(1), height: out_h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let out_view = capture_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let params = Params { src_size: [self.video_size.0 as f32, self.video_size.1 as f32], dst_size: [out_w as f32, out_h as f32], mode: mode.shader_mode(), _pad: 0 };
        self.queue.write_buffer(&self.params_buf_left, 0, bytemuck::bytes_of(&params));

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("cap_encoder") });
        if mode == UpscaleMode::Fsr1 {
            let (itex, iview) = Self::make_intermediate_texture(&self.device, out_w, out_h, self.config.format);
            {
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("easu"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &iview, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None });
                rp.set_pipeline(&self.fsr_easu_pipeline); rp.set_bind_group(0, &self.bind_group_left, &[]); rp.draw(0..3,0..1);
            }
            #[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)] struct RcasParams { src_size: [f32; 2], dst_size: [f32; 2], sharpness: f32, _pad: u32 }
            let rcas = RcasParams { src_size: [out_w as f32, out_h as f32], dst_size: [out_w as f32, out_h as f32], sharpness: 0.2, _pad: 0 };
            self.queue.write_buffer(&self.fsr_rcas_params_buf, 0, bytemuck::bytes_of(&rcas));
            let rcas_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("rcas_tmp"), layout: &self.bind_group_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&iview) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler_linear) }, wgpu::BindGroupEntry { binding: 2, resource: self.fsr_rcas_params_buf.as_entire_binding() }] });
            {
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("rcas"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &out_view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None });
                rp.set_pipeline(&self.fsr_rcas_pipeline); rp.set_bind_group(0, &rcas_bg, &[]); rp.draw(0..3,0..1);
            }
            let _ = itex;
        } else {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("main"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &out_view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None });
            rp.set_pipeline(&self.blit_pipeline); rp.set_bind_group(0, &self.bind_group_left, &[]); rp.draw(0..3,0..1);
        }

        let bytes_per_pixel = 4u32; let unpadded = bytes_per_pixel * out_w; let padded = ((unpadded + 255) / 256) * 256;
        let read_buf = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("readback"), size: (padded * out_h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        encoder.copy_texture_to_buffer(wgpu::ImageCopyTexture { texture: &capture_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All }, wgpu::ImageCopyBuffer { buffer: &read_buf, layout: wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(out_h) } }, wgpu::Extent3d { width: out_w, height: out_h, depth_or_array_layers: 1 });
        self.queue.submit(std::iter::once(encoder.finish()));
        let slice = read_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().context("map recv")??;
        let data = slice.get_mapped_range();
        let mut out = vec![0u8; (out_w*out_h*4) as usize];
        let is_bgra = matches!(self.config.format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        for y in 0..out_h as usize {
            let src = y * padded as usize; let dst = y * unpadded as usize;
            out[dst..dst+unpadded as usize].copy_from_slice(&data[src..src+unpadded as usize]);
            if is_bgra {
                let row = &mut out[dst..dst+unpadded as usize];
                for px in row.chunks_exact_mut(4) { px.swap(0,2); }
            }
        }
        drop(data); read_buf.unmap();
        Ok(out)
    }

    pub fn render_split_ui_capture(&mut self, left: UpscaleMode, right: UpscaleMode, video_h: f32, ui_rects: &[( [f32;4], [f32;4] )]) -> Result<Vec<u8>> {
        let (w, h) = (self.size.0, self.size.1);
        let capture_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture"),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let out_view = capture_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let (wf, hf) = (w as f32, h as f32);
        let vh = video_h.max(1.0);
        let half_w = (w / 2).max(1);
        let half_w_f = half_w as f32;
        let right_w_f = (wf - half_w_f).max(1.0);

        let left_params = Params { src_size: [self.video_size.0 as f32, self.video_size.1 as f32], dst_size: [half_w_f, vh], mode: left.shader_mode(), _pad: 0 };
        let right_params = Params { src_size: [self.video_size.0 as f32, self.video_size.1 as f32], dst_size: [right_w_f, vh], mode: right.shader_mode(), _pad: 0 };
        self.queue.write_buffer(&self.params_buf_left, 0, bytemuck::bytes_of(&left_params));
        self.queue.write_buffer(&self.params_buf_right, 0, bytemuck::bytes_of(&right_params));

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("cap_encoder") });

        if right == UpscaleMode::Fsr1 {
            {
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("easu"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &self.intermediate_view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None,
                });
                rp.set_pipeline(&self.fsr_easu_pipeline);
                rp.set_bind_group(0, &self.bind_group_right, &[]);
                rp.set_viewport(half_w_f, 0.0, right_w_f, vh, 0.0, 1.0);
                rp.draw(0..3, 0..1);
            }
            #[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)] struct RcasParams { src_size: [f32; 2], dst_size: [f32; 2], sharpness: f32, _pad: u32 }
            let rcas = RcasParams { src_size: [wf, vh], dst_size: [right_w_f, vh], sharpness: 0.2, _pad: 0 };
            self.queue.write_buffer(&self.fsr_rcas_params_buf, 0, bytemuck::bytes_of(&rcas));
        }

        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &out_view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None,
            });
            rp.set_pipeline(&self.blit_pipeline);
            rp.set_bind_group(0, &self.bind_group_left, &[]);
            rp.set_viewport(0.0, 0.0, half_w_f, vh, 0.0, 1.0);
            rp.draw(0..3, 0..1);
            if right == UpscaleMode::Fsr1 { rp.set_pipeline(&self.fsr_rcas_pipeline); rp.set_bind_group(0, &self.fsr_rcas_bg, &[]); }
            else { rp.set_pipeline(&self.blit_pipeline); rp.set_bind_group(0, &self.bind_group_right, &[]); }
            rp.set_viewport(half_w_f, 0.0, right_w_f, vh, 0.0, 1.0);
            rp.draw(0..3, 0..1);
        }

        // UI pass
        if !ui_rects.is_empty() {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &out_view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None,
            });
            rp.set_pipeline(&self.ui_pipeline);
            #[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)] struct UiParams { rect: [f32;4], color: [f32;4] }
            for (rect, color) in ui_rects {
                let up = UiParams { rect: *rect, color: *color };
                let buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("ui_tmp"), contents: bytemuck::bytes_of(&up), usage: wgpu::BufferUsages::UNIFORM });
                let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("ui_tmp_bg"), layout: &self.ui_bind_group_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }] });
                rp.set_bind_group(0, &bg, &[]);
                rp.draw(0..6, 0..1);
            }
        }

        // copy to buffer
        let bytes_per_pixel = 4u32;
        let unpadded = bytes_per_pixel * w;
        let padded = ((unpadded + 255) / 256) * 256;
        let read_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"), size: (padded * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture { texture: &capture_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::ImageCopyBuffer { buffer: &read_buf, layout: wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );

        self.queue.submit(std::iter::once(encoder.finish()));
        let slice = read_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().context("map recv")??;
        let data = slice.get_mapped_range();
        let mut out = vec![0u8; (w*h*4) as usize];
        let is_bgra = matches!(self.config.format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        for y in 0..h as usize {
            let src = y * padded as usize;
            let dst = y * unpadded as usize;
            out[dst..dst+unpadded as usize].copy_from_slice(&data[src..src+unpadded as usize]);
            if is_bgra {
                let row = &mut out[dst..dst+unpadded as usize];
                for px in row.chunks_exact_mut(4) { px.swap(0,2); }
            }
        }
        drop(data);
        read_buf.unmap();
        Ok(out)
    }
}

