use crate::assets::TextureManager;
use crate::camera::{
    Camera2D, CameraUniform, QuadInstance, RenderConfig, build_draw_list_with_atlas,
};
use crate::cpu_fallback::render_cpu_fallback;
use crate::debug_font::{apply_debug_overlays, apply_text2d_overlays};
use crate::mesh_loader::MeshAssetStore;
use crate::render3d::{Camera3D, Gpu3dPipelineState, render_3d_cpu_fallback};
use image::{ImageFormat, RgbaImage};
use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::mem::size_of;
use std::path::Path;
use thiserror::Error;
use wren_sim::WrenWorld;

const MAX_INSTANCES: usize = 8192;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("failed to encode PNG: {0}")]
    Image(#[from] image::ImageError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("GPU initialization error: {0}")]
    Gpu(String),
}

struct GpuPipelineState {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    bind_group_layout: wgpu::BindGroupLayout,
    camera_bind_group: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    instance_buffer: wgpu::Buffer,
    pipeline_3d: Gpu3dPipelineState,
}

impl GpuPipelineState {
    fn create_atlas_bind_group(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        camera_buffer: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
        atlas: &RgbaImage,
    ) -> wgpu::BindGroup {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wren_atlas_texture"),
            size: wgpu::Extent3d {
                width: atlas.width().max(1),
                height: atlas.height().max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            atlas.as_raw(),
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(4 * atlas.width().max(1)),
                rows_per_image: Some(atlas.height().max(1)),
            },
            wgpu::Extent3d {
                width: atlas.width().max(1),
                height: atlas.height().max(1),
                depth_or_array_layers: 1,
            },
        );
        let tex_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wren_camera_bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&tex_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    fn try_init() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            tracing::warn!("No hardware GPU adapter found; retrying wgpu with software fallback adapter");
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
            }))
        })?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("wren_headless_device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: Default::default(),
            },
            None,
        ))
        .ok()?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("wren_2d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wren_camera_uniform"),
            size: size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wren_camera_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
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
            ],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("wren_atlas_sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let default_atlas = RgbaImage::from_pixel(1, 1, image::Rgba([255, 255, 255, 255]));
        let camera_bind_group = Self::create_atlas_bind_group(
            &device,
            &queue,
            &bind_group_layout,
            &camera_buffer,
            &sampler,
            &default_atlas,
        );

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wren_2d_pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<QuadInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 48,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("wren_2d_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[instance_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wren_quad_instances"),
            size: (MAX_INSTANCES * size_of::<QuadInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let pipeline_3d = Gpu3dPipelineState::new(&device);

        Some(Self {
            device,
            queue,
            pipeline,
            camera_buffer,
            bind_group_layout,
            camera_bind_group,
            sampler,
            instance_buffer,
            pipeline_3d,
        })
    }

    fn render_offscreen(
        &self,
        world: &WrenWorld,
        camera: &Camera2D,
        cfg: &RenderConfig,
        atlas_uvs: &BTreeMap<String, [f32; 4]>,
    ) -> RgbaImage {
        let width = cfg.width.max(1);
        let height = cfg.height.max(1);

        let instances = build_draw_list_with_atlas(world, atlas_uvs);
        let draw_count = instances.len().min(MAX_INSTANCES);

        let uniform = CameraUniform {
            view_proj: camera.view_proj_matrix(),
        };
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
        if draw_count > 0 {
            self.queue.write_buffer(
                &self.instance_buffer,
                0,
                bytemuck::cast_slice(&instances[..draw_count]),
            );
        }

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wren_offscreen_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let bytes_per_pixel = 4u32;
        let unpadded_bytes_per_row = width * bytes_per_pixel;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;

        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wren_offscreen_staging"),
            size: (padded_bytes_per_row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("wren_offscreen_encoder"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("wren_offscreen_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: cfg.clear_color[0] as f64,
                            g: cfg.clear_color[1] as f64,
                            b: cfg.clear_color[2] as f64,
                            a: cfg.clear_color[3] as f64,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });

            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            if draw_count > 0 {
                pass.set_vertex_buffer(0, self.instance_buffer.slice(..));
                pass.draw(0..6, 0..(draw_count as u32));
            }
        }

        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &staging,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );

        self.queue.submit(Some(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("map_async callback dropped").expect("staging buffer map failed");

        let data = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity((unpadded_bytes_per_row * height) as usize);
        for row in 0..height {
            let start = (row * padded_bytes_per_row) as usize;
            let end = start + unpadded_bytes_per_row as usize;
            pixels.extend_from_slice(&data[start..end]);
        }
        drop(data);
        staging.unmap();

        RgbaImage::from_raw(width, height, pixels).expect("offscreen image buffer size mismatch")
    }
}

/// Offscreen 2D + 3D renderer supporting hardware `wgpu`, software `wgpu` fallback, and CPU fallback.
pub struct HeadlessRenderer {
    gpu: Option<GpuPipelineState>,
    atlas: Option<RgbaImage>,
    atlas_uvs: BTreeMap<String, [f32; 4]>,
    textures: TextureManager,
    meshes: MeshAssetStore,
}

impl Default for HeadlessRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl HeadlessRenderer {
    pub fn new() -> Self {
        Self {
            gpu: GpuPipelineState::try_init(),
            atlas: None,
            atlas_uvs: BTreeMap::new(),
            textures: TextureManager::new(),
            meshes: MeshAssetStore::new(),
        }
    }

    /// Uploads a custom RGBA sprite/tile texture atlas used by both GPU and CPU fallback paths.
    pub fn set_texture_atlas(&mut self, img: RgbaImage) {
        if let Some(gpu) = &mut self.gpu {
            gpu.camera_bind_group = GpuPipelineState::create_atlas_bind_group(
                &gpu.device,
                &gpu.queue,
                &gpu.bind_group_layout,
                &gpu.camera_buffer,
                &gpu.sampler,
                &img,
            );
        }
        self.atlas = Some(img);
    }

    pub fn load_texture_atlas(&mut self, path: &Path) -> Result<(), RenderError> {
        let img = image::open(path)?.to_rgba8();
        self.set_texture_atlas(img);
        Ok(())
    }

    /// Registers a named 2D texture and automatically repacks the shared GPU/CPU texture atlas.
    pub fn register_texture(&mut self, name: impl Into<String>, img: RgbaImage) {
        self.textures.insert(name, img);
        if let Some((packed, uvs)) = self.textures.pack_atlas() {
            self.atlas_uvs = uvs;
            self.set_texture_atlas(packed);
        }
    }

    pub fn load_texture_file(&mut self, name: impl Into<String>, path: &Path) -> Result<(), RenderError> {
        self.textures.load_file(name, path)?;
        if let Some((packed, uvs)) = self.textures.pack_atlas() {
            self.atlas_uvs = uvs;
            self.set_texture_atlas(packed);
        }
        Ok(())
    }

    /// Registers a custom 3D mesh from `.obj` or `.gltf` file path.
    pub fn load_mesh_file(&mut self, name: impl Into<String>, path: &Path) -> Result<(), RenderError> {
        self.meshes
            .load_file(name, path)
            .map_err(RenderError::Gpu)
    }

    pub fn register_mesh_obj(&mut self, name: impl Into<String>, obj_src: &str) -> Result<(), RenderError> {
        let (verts, idx) = crate::mesh_loader::parse_obj_str(obj_src).map_err(RenderError::Gpu)?;
        self.meshes.insert(name, verts, idx);
        Ok(())
    }

    pub fn register_mesh_gltf(&mut self, name: impl Into<String>, gltf_src: &str) -> Result<(), RenderError> {
        let (verts, idx) = crate::mesh_loader::parse_gltf_str(gltf_src).map_err(RenderError::Gpu)?;
        self.meshes.insert(name, verts, idx);
        Ok(())
    }

    pub fn backend_name(&self) -> &'static str {
        if self.gpu.is_some() {
            "wgpu-offscreen"
        } else {
            "cpu-fallback"
        }
    }

    pub fn render_to_image(
        &self,
        world: &WrenWorld,
        camera: &Camera2D,
        cfg: &RenderConfig,
    ) -> RgbaImage {
        let mut cam = camera.clone();
        cam.viewport_width = cfg.width.max(1);
        cam.viewport_height = cfg.height.max(1);
        if let Some(bounds) = world.arena_bounds
            && cam.position == [0.0, 0.0]
            && (cam.zoom - 1.0).abs() < 1e-4
        {
            cam.fit_bounds(bounds, 40.0);
        }

        let mut img = match &self.gpu {
            Some(gpu) => gpu.render_offscreen(world, &cam, cfg, &self.atlas_uvs),
            None => render_cpu_fallback(world, &cam, cfg, self.atlas.as_ref(), &self.atlas_uvs),
        };
        apply_text2d_overlays(&mut img, world, &cam);
        apply_debug_overlays(&mut img, world, &cam, &cfg.debug);
        img
    }

    pub fn render_3d_to_image(
        &self,
        world: &WrenWorld,
        camera: &Camera3D,
        cfg: &RenderConfig,
    ) -> RgbaImage {
        match &self.gpu {
            Some(gpu) => gpu
                .pipeline_3d
                .render_offscreen(&gpu.device, &gpu.queue, world, camera, cfg, &self.meshes),
            None => render_3d_cpu_fallback(world, camera, cfg, &self.meshes),
        }
    }

    pub fn render_3d_to_png_bytes(
        &self,
        world: &WrenWorld,
        camera: &Camera3D,
        cfg: &RenderConfig,
    ) -> Result<Vec<u8>, RenderError> {
        let img = self.render_3d_to_image(world, camera, cfg);
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, ImageFormat::Png)?;
        Ok(buf.into_inner())
    }

    pub fn render_3d_to_png_file(
        &self,
        world: &WrenWorld,
        camera: &Camera3D,
        cfg: &RenderConfig,
        path: &Path,
    ) -> Result<(), RenderError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let bytes = self.render_3d_to_png_bytes(world, camera, cfg)?;
        fs::write(path, bytes)?;
        Ok(())
    }

    pub fn render_to_png_bytes(
        &self,
        world: &WrenWorld,
        camera: &Camera2D,
        cfg: &RenderConfig,
    ) -> Result<Vec<u8>, RenderError> {
        let img = self.render_to_image(world, camera, cfg);
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, ImageFormat::Png)?;
        Ok(buf.into_inner())
    }

    pub fn render_to_png_file(
        &self,
        world: &WrenWorld,
        camera: &Camera2D,
        cfg: &RenderConfig,
        path: &Path,
    ) -> Result<(), RenderError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let bytes = self.render_to_png_bytes(world, camera, cfg)?;
        fs::write(path, bytes)?;
        Ok(())
    }
}
