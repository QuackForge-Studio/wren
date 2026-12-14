use crate::audio_out::LiveAudioPlayer;
use crate::camera::{Camera2D, CameraUniform, QuadInstance, RenderConfig, build_draw_list};
use std::collections::BTreeSet;
use std::mem::size_of;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowAttributes, WindowId};
use wren_sim::{EntityInput, InputFrame, SnapshotStore, WrenWorld};

const MAX_INSTANCES: usize = 8192;

pub type WindowStepCallback = Box<dyn FnMut(&mut WrenWorld, Option<&InputFrame>, bool)>;

pub struct WindowedAppConfig {
    pub title: String,
    pub render: RenderConfig,
    pub camera: Camera2D,
}

impl Default for WindowedAppConfig {
    fn default() -> Self {
        Self {
            title: "Wren Engine".to_string(),
            render: RenderConfig::default(),
            camera: Camera2D::default(),
        }
    }
}

struct WindowGpu {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    instance_buffer: wgpu::Buffer,
}

impl WindowGpu {
    fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| format!("create_surface failed: {e}"))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "no compatible GPU adapter for surface".to_string())?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("wren_window_device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: Default::default(),
            },
            None,
        ))
        .map_err(|e| format!("request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("wren_window_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wren_window_cam"),
            size: size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wren_window_bgl"),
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

        let default_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wren_window_default_tex"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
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
                texture: &default_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[255u8, 255, 255, 255],
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let tex_view = default_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("wren_window_sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wren_window_bg"),
            layout: &bgl,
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
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wren_window_pl"),
            bind_group_layouts: &[&bgl],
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
            label: Some("wren_window_pipeline"),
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
                    format,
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
            label: Some("wren_window_instances"),
            size: (MAX_INSTANCES * size_of::<QuadInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Ok(Self {
            window,
            surface,
            device,
            queue,
            surface_config,
            pipeline,
            camera_buffer,
            camera_bind_group,
            instance_buffer,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.surface_config.width = width;
            self.surface_config.height = height;
            self.surface.configure(&self.device, &self.surface_config);
        }
    }

    fn render(&mut self, world: &WrenWorld, camera: &Camera2D, clear: [f32; 4]) {
        let Ok(frame) = self.surface.get_current_texture() else {
            return;
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let instances = build_draw_list(world);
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

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("wren_window_encoder"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("wren_window_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear[0] as f64,
                            g: clear[1] as f64,
                            b: clear[2] as f64,
                            a: clear[3] as f64,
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

        self.queue.submit(Some(encoder.finish()));
        frame.present();
    }
}

struct AppRunner {
    cfg: WindowedAppConfig,
    world: WrenWorld,
    step_fn: WindowStepCallback,
    gpu: Option<WindowGpu>,
    audio: LiveAudioPlayer,
    pressed: BTreeSet<KeyCode>,
    snapshots: SnapshotStore,
    bot_mode: bool,
    last_frame: Instant,
    accumulator: Duration,
}

impl AppRunner {
    fn build_input(&self) -> InputFrame {
        let mut mx = 0.0_f32;
        let mut my = 0.0_f32;
        if self.pressed.contains(&KeyCode::KeyA) || self.pressed.contains(&KeyCode::ArrowLeft) {
            mx -= 1.0;
        }
        if self.pressed.contains(&KeyCode::KeyD) || self.pressed.contains(&KeyCode::ArrowRight) {
            mx += 1.0;
        }
        if self.pressed.contains(&KeyCode::KeyW) || self.pressed.contains(&KeyCode::ArrowUp) {
            my += 1.0;
        }
        if self.pressed.contains(&KeyCode::KeyS) || self.pressed.contains(&KeyCode::ArrowDown) {
            my -= 1.0;
        }
        let mut actions = BTreeSet::new();
        if self.pressed.contains(&KeyCode::Space) {
            actions.insert("primary".to_string());
        }
        if self.pressed.contains(&KeyCode::ShiftLeft) || self.pressed.contains(&KeyCode::ShiftRight)
        {
            actions.insert("dash".to_string());
        }

        InputFrame {
            tick: self.world.tick + 1,
            entities: Default::default(),
            default_player: Some(EntityInput {
                move_dir: [mx, my],
                aim_dir: [mx, my],
                actions,
            }),
        }
    }
}

impl ApplicationHandler for AppRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title(self.cfg.title.clone())
            .with_inner_size(LogicalSize::new(
                self.cfg.render.width,
                self.cfg.render.height,
            ));
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create window"),
        );
        match WindowGpu::new(window.clone()) {
            Ok(gpu) => {
                if let Some(bounds) = self.world.arena_bounds {
                    self.cfg.camera.viewport_width = gpu.surface_config.width;
                    self.cfg.camera.viewport_height = gpu.surface_config.height;
                    self.cfg.camera.fit_bounds(bounds, 40.0);
                }
                window.request_redraw();
                self.gpu = Some(gpu);
            }
            Err(err) => {
                tracing::error!("Failed to initialize GPU surface: {err}");
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(new_size.width, new_size.height);
                    self.cfg.camera.viewport_width = new_size.width.max(1);
                    self.cfg.camera.viewport_height = new_size.height.max(1);
                    if let Some(bounds) = self.world.arena_bounds {
                        self.cfg.camera.fit_bounds(bounds, 40.0);
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            if !event.repeat {
                                match code {
                                    KeyCode::Escape => event_loop.exit(),
                                    KeyCode::KeyB => self.bot_mode = !self.bot_mode,
                                    KeyCode::F5 => {
                                        self.snapshots.save("quicksave", self.world.snapshot());
                                    }
                                    KeyCode::F9 => {
                                        if let Some(snap) = self.snapshots.get("quicksave").cloned() {
                                            let _ = self.world.restore(&snap);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            self.pressed.insert(code);
                        }
                        ElementState::Released => {
                            self.pressed.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let elapsed = now.saturating_duration_since(self.last_frame);
                self.last_frame = now;
                self.accumulator += elapsed.min(Duration::from_millis(100));

                let fixed_dt = Duration::from_secs_f32(self.world.dt.max(1.0 / 240.0));
                while self.accumulator >= fixed_dt {
                    let input = self.build_input();
                    (self.step_fn)(&mut self.world, Some(&input), self.bot_mode);
                    self.audio
                        .play_events(&self.world.recent_audio_events, self.world.dt);
                    self.accumulator -= fixed_dt;
                }

                if let Some(gpu) = &mut self.gpu {
                    gpu.render(&self.world, &self.cfg.camera, self.cfg.render.clear_color);
                    gpu.window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }
}

pub fn run_windowed(
    cfg: WindowedAppConfig,
    world: WrenWorld,
    step_fn: WindowStepCallback,
) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| format!("EventLoop failed: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut runner = AppRunner {
        cfg,
        world,
        step_fn,
        gpu: None,
        audio: LiveAudioPlayer::spawn(),
        pressed: BTreeSet::new(),
        snapshots: SnapshotStore::new(),
        bot_mode: false,
        last_frame: Instant::now(),
        accumulator: Duration::ZERO,
    };

    event_loop
        .run_app(&mut runner)
        .map_err(|e| format!("Window loop failed: {e}"))
}
