use crate::camera::{Camera2D, RenderConfig, build_draw_list_with_atlas};
use image::{Rgba, RgbaImage};
use std::collections::BTreeMap;
use wren_sim::WrenWorld;

/// Pure-CPU deterministic SDF + texture-atlas rasterizer used automatically when no GPU/Vulkan adapter is available.
pub fn render_cpu_fallback(
    world: &WrenWorld,
    camera: &Camera2D,
    cfg: &RenderConfig,
    atlas: Option<&RgbaImage>,
    atlas_uvs: &BTreeMap<String, [f32; 4]>,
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

    let instances = build_draw_list_with_atlas(world, atlas_uvs);
    for inst in instances {
        let center_world = glam::Vec2::new(inst.pos_size[0], inst.pos_size[1]);
        let size_world = glam::Vec2::new(inst.pos_size[2], inst.pos_size[3]);
        let center_px = camera.world_to_screen(center_world);
        let half_px = size_world * 0.5 * camera.zoom;
        let rot = inst.rot_shape_pad[0];
        let shape = inst.rot_shape_pad[1];
        let use_tex = inst.rot_shape_pad[2] > 0.5;

        let max_r = half_px.length().ceil() as i32 + 2;
        let x0 = (center_px.x.floor() as i32 - max_r).max(0);
        let x1 = (center_px.x.ceil() as i32 + max_r).min(w as i32 - 1);
        let y0 = (center_px.y.floor() as i32 - max_r).max(0);
        let y1 = (center_px.y.ceil() as i32 + max_r).min(h as i32 - 1);

        let cos_r = rot.cos();
        let sin_r = rot.sin();

        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = px as f32 + 0.5 - center_px.x;
                let dy = -(py as f32 + 0.5 - center_px.y);
                let lx = dx * cos_r + dy * sin_r;
                let ly = -dx * sin_r + dy * cos_r;

                let nx = lx / half_px.x.max(1e-4);
                let ny = ly / half_px.y.max(1e-4);

                let inside = if (0.5..1.5).contains(&shape) {
                    nx * nx + ny * ny <= 1.0
                } else if (1.5..2.5).contains(&shape) {
                    nx.abs() + ny.abs() <= 1.0
                } else if shape >= 2.5 {
                    let r = (nx * nx + ny * ny).sqrt();
                    (0.58..=1.0).contains(&r)
                } else {
                    nx.abs() <= 1.0 && ny.abs() <= 1.0
                };

                if inside {
                    let mut sr = inst.color[0];
                    let mut sg = inst.color[1];
                    let mut sb = inst.color[2];
                    let mut sa = inst.color[3].clamp(0.0, 1.0);
                    if use_tex
                        && let Some(tex) = atlas
                        && tex.width() > 0
                        && tex.height() > 0
                    {
                        let unit_u = (nx * 0.5 + 0.5).clamp(0.0, 1.0);
                        let unit_v = (0.5 - ny * 0.5).clamp(0.0, 1.0);
                        let u = inst.uv_rect[0] + (inst.uv_rect[2] - inst.uv_rect[0]) * unit_u;
                        let v = inst.uv_rect[1] + (inst.uv_rect[3] - inst.uv_rect[1]) * unit_v;
                        let tx = ((u * tex.width() as f32).floor() as i32)
                            .clamp(0, tex.width() as i32 - 1) as u32;
                        let ty = ((v * tex.height() as f32).floor() as i32)
                            .clamp(0, tex.height() as i32 - 1) as u32;
                        let tp = tex.get_pixel(tx, ty);
                        sr *= tp.0[0] as f32 / 255.0;
                        sg *= tp.0[1] as f32 / 255.0;
                        sb *= tp.0[2] as f32 / 255.0;
                        sa *= tp.0[3] as f32 / 255.0;
                    }
                    if sa <= 0.005 {
                        continue;
                    }
                    let dst = img.get_pixel_mut(px as u32, py as u32);
                    let inv = 1.0 - sa;
                    dst.0[0] = (sr * 255.0 * sa + dst.0[0] as f32 * inv).round() as u8;
                    dst.0[1] = (sg * 255.0 * sa + dst.0[1] as f32 * inv).round() as u8;
                    dst.0[2] = (sb * 255.0 * sa + dst.0[2] as f32 * inv).round() as u8;
                    dst.0[3] = 255;
                }
            }
        }
    }

    img
}
