use crate::camera::RenderConfig;
use crate::mesh_loader::MeshAssetStore;
use bytemuck::{Pod, Zeroable};
use glam::{EulerRot, Mat4, Vec3, Vec4};
use image::{Rgba, RgbaImage};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::mem::size_of;
use wren_core::{Mesh3D, MeshPrimitive, Transform3D};
use wren_sim::WrenWorld;

/// Perspective 3D camera for Wren's 3D render pipeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Camera3D {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    pub fov_y_deg: f32,
    pub near: f32,
    pub far: f32,
    pub viewport_width: u32,
    pub viewport_height: u32,
}

impl Default for Camera3D {
    fn default() -> Self {
        Self {
            eye: [4.0, 3.2, 5.2],
            target: [0.0, 0.4, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 48.0,
            near: 0.1,
            far: 200.0,
            viewport_width: 960,
            viewport_height: 600,
        }
    }
}

impl Camera3D {
    pub fn view_proj_mat4(&self) -> Mat4 {
        let aspect = (self.viewport_width.max(1) as f32) / (self.viewport_height.max(1) as f32);
        let view = Mat4::look_at_rh(
            Vec3::from_array(self.eye),
            Vec3::from_array(self.target),
            Vec3::from_array(self.up),
        );
        let proj = Mat4::perspective_rh(
            self.fov_y_deg.to_radians(),
            aspect,
            self.near.max(0.01),
            self.far.max(self.near + 1.0),
        );
        proj * view
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Vertex3D {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct MeshInstance3D {
    pub model_c0: [f32; 4],
    pub model_c1: [f32; 4],
    pub model_c2: [f32; 4],
    pub model_c3: [f32; 4],
    pub color: [f32; 4],
    pub pbr: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct Scene3DUniform {
    view_proj: [[f32; 4]; 4],
    light_dir: [f32; 4],
    camera_pos: [f32; 4],
}

pub fn build_primitive_mesh(primitive: MeshPrimitive) -> (Vec<Vertex3D>, Vec<u32>) {
    match primitive {
        MeshPrimitive::Cube => build_cube(),
        MeshPrimitive::Plane => build_plane(),
        MeshPrimitive::Sphere => build_sphere(16, 12),
        MeshPrimitive::Cylinder => build_cylinder(18),
    }
}

fn build_cube() -> (Vec<Vertex3D>, Vec<u32>) {
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([0.0, 0.0, 1.0], [[-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5]]),
        ([0.0, 0.0, -1.0], [[0.5, -0.5, -0.5], [-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5], [0.5, 0.5, -0.5]]),
        ([1.0, 0.0, 0.0], [[0.5, -0.5, 0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [0.5, 0.5, 0.5]]),
        ([-1.0, 0.0, 0.0], [[-0.5, -0.5, -0.5], [-0.5, -0.5, 0.5], [-0.5, 0.5, 0.5], [-0.5, 0.5, -0.5]]),
        ([0.0, 1.0, 0.0], [[-0.5, 0.5, 0.5], [0.5, 0.5, 0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5]]),
        ([0.0, -1.0, 0.0], [[-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, -0.5, 0.5], [-0.5, -0.5, 0.5]]),
    ];
    let mut verts = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (n, quad) in faces {
        let base = verts.len() as u32;
        for p in quad {
            verts.push(Vertex3D { pos: p, normal: n });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (verts, indices)
}

fn build_plane() -> (Vec<Vertex3D>, Vec<u32>) {
    let n = [0.0, 1.0, 0.0];
    let verts = vec![
        Vertex3D { pos: [-0.5, 0.0, 0.5], normal: n },
        Vertex3D { pos: [0.5, 0.0, 0.5], normal: n },
        Vertex3D { pos: [0.5, 0.0, -0.5], normal: n },
        Vertex3D { pos: [-0.5, 0.0, -0.5], normal: n },
    ];
    (verts, vec![0, 1, 2, 0, 2, 3])
}

fn build_sphere(stacks: u32, slices: u32) -> (Vec<Vertex3D>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    let r = 0.5_f32;
    for i in 0..=stacks {
        let phi = std::f32::consts::PI * (i as f32 / stacks as f32);
        let y = r * phi.cos();
        let sin_phi = phi.sin();
        for j in 0..=slices {
            let theta = std::f32::consts::TAU * (j as f32 / slices as f32);
            let x = r * sin_phi * theta.cos();
            let z = r * sin_phi * theta.sin();
            let n = Vec3::new(x, y, z).normalize_or_zero();
            verts.push(Vertex3D {
                pos: [x, y, z],
                normal: n.to_array(),
            });
        }
    }
    let stride = slices + 1;
    for i in 0..stacks {
        for j in 0..slices {
            let a = i * stride + j;
            let b = a + stride;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    (verts, indices)
}

fn build_cylinder(segments: u32) -> (Vec<Vertex3D>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    let r = 0.5_f32;
    let half_h = 0.5_f32;
    for i in 0..=segments {
        let theta = std::f32::consts::TAU * (i as f32 / segments as f32);
        let nx = theta.cos();
        let nz = theta.sin();
        verts.push(Vertex3D {
            pos: [r * nx, -half_h, r * nz],
            normal: [nx, 0.0, nz],
        });
        verts.push(Vertex3D {
            pos: [r * nx, half_h, r * nz],
            normal: [nx, 0.0, nz],
        });
    }
    for i in 0..segments {
        let b = i * 2;
        indices.extend_from_slice(&[b, b + 1, b + 2, b + 2, b + 1, b + 3]);
    }
    // Top cap
    let top_center = verts.len() as u32;
    verts.push(Vertex3D {
        pos: [0.0, half_h, 0.0],
        normal: [0.0, 1.0, 0.0],
    });
    for i in 0..=segments {
        let theta = std::f32::consts::TAU * (i as f32 / segments as f32);
        verts.push(Vertex3D {
            pos: [r * theta.cos(), half_h, r * theta.sin()],
            normal: [0.0, 1.0, 0.0],
        });
    }
    for i in 0..segments {
        indices.extend_from_slice(&[top_center, top_center + 1 + i + 1, top_center + 1 + i]);
    }
    (verts, indices)
}

struct DrawBatch3D {
    primitive: Option<MeshPrimitive>,
    asset_name: Option<String>,
    instances: Vec<MeshInstance3D>,
}

fn collect_3d_batches_with_assets(
    world: &WrenWorld,
    assets: &MeshAssetStore,
) -> Vec<DrawBatch3D> {
    let mut buckets: [Vec<MeshInstance3D>; 4] = Default::default();
    let mut custom: BTreeMap<String, Vec<MeshInstance3D>> = BTreeMap::new();
    for id in world.all_ids() {
        let Some(mesh) = world.get_component::<Mesh3D>(id) else {
            continue;
        };
        if !mesh.visible {
            continue;
        }
        let Some(tr) = world.get_component::<Transform3D>(id) else {
            continue;
        };
        let rot = Mat4::from_euler(
            EulerRot::XYZ,
            tr.rotation_euler.x,
            tr.rotation_euler.y,
            tr.rotation_euler.z,
        );
        let model = Mat4::from_translation(tr.position) * rot * Mat4::from_scale(tr.scale);
        let cols = model.to_cols_array_2d();
        let inst = MeshInstance3D {
            model_c0: cols[0],
            model_c1: cols[1],
            model_c2: cols[2],
            model_c3: cols[3],
            color: mesh.color,
            pbr: [mesh.metallic, mesh.roughness, 0.0, 0.0],
        };
        if let Some(ref asset_name) = mesh.mesh_asset
            && assets.get(asset_name).is_some()
        {
            custom.entry(asset_name.clone()).or_default().push(inst);
            continue;
        }
        let idx = match mesh.primitive {
            MeshPrimitive::Cube => 0,
            MeshPrimitive::Sphere => 1,
            MeshPrimitive::Plane => 2,
            MeshPrimitive::Cylinder => 3,
        };
        buckets[idx].push(inst);
    }

    let primitives = [
        MeshPrimitive::Cube,
        MeshPrimitive::Sphere,
        MeshPrimitive::Plane,
        MeshPrimitive::Cylinder,
    ];
    let mut out: Vec<DrawBatch3D> = primitives
        .into_iter()
        .zip(buckets)
        .filter_map(|(primitive, instances)| {
            if instances.is_empty() {
                None
            } else {
                Some(DrawBatch3D {
                    primitive: Some(primitive),
                    asset_name: None,
                    instances,
                })
            }
        })
        .collect();
    for (name, instances) in custom {
        out.push(DrawBatch3D {
            primitive: None,
            asset_name: Some(name),
            instances,
        });
    }
    out
}

struct MeshGpuBuffers {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    index_count: u32,
}

pub struct Gpu3dPipelineState {
    pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    instance_buffer: wgpu::Buffer,
    meshes: [MeshGpuBuffers; 4],
}

const MAX_3D_INSTANCES: usize = 2048;

impl Gpu3dPipelineState {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("wren_3d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader3d.wgsl").into()),
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wren_3d_uniform"),
            size: size_of::<Scene3DUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wren_3d_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wren_3d_bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wren_3d_pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex3D>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x3,
                },
            ],
        };

        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<MeshInstance3D>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 48,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 64,
                    shader_location: 6,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 80,
                    shader_location: 7,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("wren_3d_pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_layout, instance_layout],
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
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wren_3d_instances"),
            size: (MAX_3D_INSTANCES * size_of::<MeshInstance3D>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let upload_mesh = |prim: MeshPrimitive| {
            let (verts, idx) = build_primitive_mesh(prim);
            let vb_bytes = bytemuck::cast_slice(&verts);
            let ib_bytes = bytemuck::cast_slice(&idx);
            let vb = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("wren_3d_vb"),
                size: vb_bytes.len() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: true,
            });
            vb.slice(..).get_mapped_range_mut().copy_from_slice(vb_bytes);
            vb.unmap();

            let ib = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("wren_3d_ib"),
                size: ib_bytes.len() as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: true,
            });
            ib.slice(..).get_mapped_range_mut().copy_from_slice(ib_bytes);
            ib.unmap();

            MeshGpuBuffers {
                vb,
                ib,
                index_count: idx.len() as u32,
            }
        };

        let meshes = [
            upload_mesh(MeshPrimitive::Cube),
            upload_mesh(MeshPrimitive::Sphere),
            upload_mesh(MeshPrimitive::Plane),
            upload_mesh(MeshPrimitive::Cylinder),
        ];

        Self {
            pipeline,
            uniform_buffer,
            bind_group,
            instance_buffer,
            meshes,
        }
    }

    pub fn render_offscreen(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &WrenWorld,
        camera: &Camera3D,
        cfg: &RenderConfig,
        assets: &MeshAssetStore,
    ) -> RgbaImage {
        let width = cfg.width.max(1);
        let height = cfg.height.max(1);

        let mut cam = camera.clone();
        cam.viewport_width = width;
        cam.viewport_height = height;

        let light = Vec3::new(-0.55, -0.85, -0.45).normalize();
        let uniform = Scene3DUniform {
            view_proj: cam.view_proj_mat4().to_cols_array_2d(),
            light_dir: [light.x, light.y, light.z, 0.0],
            camera_pos: [cam.eye[0], cam.eye[1], cam.eye[2], 1.0],
        };
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniform));

        let batches = collect_3d_batches_with_assets(world, assets);
        let mut all_instances = Vec::new();
        let mut draw_ranges: Vec<(Option<usize>, Option<MeshGpuBuffers>, u32, u32)> = Vec::new();
        for batch in batches {
            let start = all_instances.len() as u32;
            let remaining = MAX_3D_INSTANCES.saturating_sub(all_instances.len());
            if remaining == 0 {
                break;
            }
            let take = batch.instances.len().min(remaining);
            all_instances.extend_from_slice(&batch.instances[..take]);
            if let Some(prim) = batch.primitive {
                let mesh_idx = match prim {
                    MeshPrimitive::Cube => 0,
                    MeshPrimitive::Sphere => 1,
                    MeshPrimitive::Plane => 2,
                    MeshPrimitive::Cylinder => 3,
                };
                draw_ranges.push((Some(mesh_idx), None, start, start + take as u32));
            } else if let Some(ref asset_name) = batch.asset_name
                && let Some((verts, idx)) = assets.get(asset_name)
                && !verts.is_empty()
                && !idx.is_empty()
            {
                let vb_bytes = bytemuck::cast_slice(verts);
                let ib_bytes = bytemuck::cast_slice(idx);
                let vb = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("wren_3d_custom_vb"),
                    size: vb_bytes.len() as u64,
                    usage: wgpu::BufferUsages::VERTEX,
                    mapped_at_creation: true,
                });
                vb.slice(..).get_mapped_range_mut().copy_from_slice(vb_bytes);
                vb.unmap();
                let ib = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("wren_3d_custom_ib"),
                    size: ib_bytes.len() as u64,
                    usage: wgpu::BufferUsages::INDEX,
                    mapped_at_creation: true,
                });
                ib.slice(..).get_mapped_range_mut().copy_from_slice(ib_bytes);
                ib.unmap();
                draw_ranges.push((
                    None,
                    Some(MeshGpuBuffers {
                        vb,
                        ib,
                        index_count: idx.len() as u32,
                    }),
                    start,
                    start + take as u32,
                ));
            }
        }

        if !all_instances.is_empty() {
            queue.write_buffer(
                &self.instance_buffer,
                0,
                bytemuck::cast_slice(&all_instances),
            );
        }

        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wren_3d_color"),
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
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wren_3d_depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let bytes_per_pixel = 4u32;
        let unpadded = width * bytes_per_pixel;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;

        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wren_3d_staging"),
            size: (padded * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("wren_3d_encoder"),
        });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("wren_3d_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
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
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
            });

            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            if !all_instances.is_empty() {
                pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
                for (mesh_idx, custom_buf, start, end) in &draw_ranges {
                    let mesh = match (mesh_idx, custom_buf) {
                        (Some(i), _) => &self.meshes[*i],
                        (None, Some(cb)) => cb,
                        _ => continue,
                    };
                    pass.set_vertex_buffer(0, mesh.vb.slice(..));
                    pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..mesh.index_count, 0, *start..*end);
                }
            }
        }

        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &color_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &staging,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );

        queue.submit(Some(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("map_async callback dropped").expect("3D staging map failed");

        let data = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity((unpadded * height) as usize);
        for row in 0..height {
            let start = (row * padded) as usize;
            let end = start + unpadded as usize;
            pixels.extend_from_slice(&data[start..end]);
        }
        drop(data);
        staging.unmap();

        RgbaImage::from_raw(width, height, pixels).expect("3D offscreen image buffer mismatch")
    }
}

/// Pure-CPU z-buffered 3D triangle rasterizer fallback when no GPU adapter is present.
pub fn render_3d_cpu_fallback(
    world: &WrenWorld,
    camera: &Camera3D,
    cfg: &RenderConfig,
    assets: &MeshAssetStore,
) -> RgbaImage {
    let w = cfg.width.max(1);
    let h = cfg.height.max(1);
    let bg = Rgba([
        (cfg.clear_color[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (cfg.clear_color[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (cfg.clear_color[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        255,
    ]);
    let mut img = RgbaImage::from_pixel(w, h, bg);
    let mut zbuf = vec![f32::INFINITY; (w * h) as usize];

    let mut cam = camera.clone();
    cam.viewport_width = w;
    cam.viewport_height = h;
    let vp = cam.view_proj_mat4();
    let light_dir = Vec3::new(-0.55, -0.85, -0.45).normalize();
    let l = -light_dir;

    for batch in collect_3d_batches_with_assets(world, assets) {
        let owned;
        let (verts, indices): (&[Vertex3D], &[u32]) = if let Some(ref name) = batch.asset_name
            && let Some((v, i)) = assets.get(name)
        {
            (v.as_slice(), i.as_slice())
        } else {
            owned = build_primitive_mesh(batch.primitive.unwrap_or(MeshPrimitive::Cube));
            (owned.0.as_slice(), owned.1.as_slice())
        };
        for inst in batch.instances {
            let model = Mat4::from_cols(
                Vec4::from_array(inst.model_c0),
                Vec4::from_array(inst.model_c1),
                Vec4::from_array(inst.model_c2),
                Vec4::from_array(inst.model_c3),
            );
            for tri in indices.as_chunks::<3>().0 {
                let mut sx = [0.0_f32; 3];
                let mut sy = [0.0_f32; 3];
                let mut sz = [0.0_f32; 3];
                let mut shaded = [Vec3::ZERO; 3];
                let mut behind = false;

                for (k, &vi) in tri.iter().enumerate() {
                    let v = verts[vi as usize];
                    let wp = (model * Vec4::from((Vec3::from_array(v.pos), 1.0))).truncate();
                    let wn = model.transform_vector3(Vec3::from_array(v.normal)).normalize_or_zero();
                    let clip = vp * Vec4::from((wp, 1.0));
                    if clip.w <= 0.05 {
                        behind = true;
                        break;
                    }
                    let ndc = clip.truncate() / clip.w;
                    sx[k] = (ndc.x * 0.5 + 0.5) * w as f32;
                    sy[k] = (0.5 - ndc.y * 0.5) * h as f32;
                    sz[k] = ndc.z;

                    let ndotl = wn.dot(l).max(0.0);
                    let hemi = 0.24 + 0.14 * (wn.y * 0.5 + 0.5).clamp(0.0, 1.0);
                    let base = Vec3::new(inst.color[0], inst.color[1], inst.color[2]);
                    shaded[k] = (base * (hemi + ndotl * 0.82)).clamp(Vec3::ZERO, Vec3::ONE);
                }
                if behind {
                    continue;
                }

                let min_x = sx[0].min(sx[1]).min(sx[2]).floor().max(0.0) as i32;
                let max_x = sx[0].max(sx[1]).max(sx[2]).ceil().min(w as f32 - 1.0) as i32;
                let min_y = sy[0].min(sy[1]).min(sy[2]).floor().max(0.0) as i32;
                let max_y = sy[0].max(sy[1]).max(sy[2]).ceil().min(h as f32 - 1.0) as i32;

                let area = (sx[1] - sx[0]) * (sy[2] - sy[0]) - (sx[2] - sx[0]) * (sy[1] - sy[0]);
                if area.abs() < 1e-4 {
                    continue;
                }

                for py in min_y..=max_y {
                    for px in min_x..=max_x {
                        let cx = px as f32 + 0.5;
                        let cy = py as f32 + 0.5;
                        let w0 = ((sx[1] - cx) * (sy[2] - cy) - (sx[2] - cx) * (sy[1] - cy)) / area;
                        let w1 = ((sx[2] - cx) * (sy[0] - cy) - (sx[0] - cx) * (sy[2] - cy)) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                            let z = w0 * sz[0] + w1 * sz[1] + w2 * sz[2];
                            let idx = (py as u32 * w + px as u32) as usize;
                            if (0.0..=1.0).contains(&z) && z < zbuf[idx] {
                                zbuf[idx] = z;
                                let c = shaded[0] * w0 + shaded[1] * w1 + shaded[2] * w2;
                                img.put_pixel(
                                    px as u32,
                                    py as u32,
                                    Rgba([
                                        (c.x * 255.0).round() as u8,
                                        (c.y * 255.0).round() as u8,
                                        (c.z * 255.0).round() as u8,
                                        255,
                                    ]),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    img
}
