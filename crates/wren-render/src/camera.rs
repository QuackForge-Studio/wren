use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wren_core::{Sprite, SpriteShape, StableId, Tilemap2D, Transform2D};
use wren_sim::WrenWorld;

/// Orthographic 2D camera with world/screen coordinate transforms.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Camera2D {
    pub position: [f32; 2],
    pub zoom: f32,
    pub viewport_width: u32,
    pub viewport_height: u32,
}

impl Default for Camera2D {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0],
            zoom: 1.0,
            viewport_width: 960,
            viewport_height: 600,
        }
    }
}

impl Camera2D {
    pub fn new(viewport_width: u32, viewport_height: u32) -> Self {
        Self {
            position: [0.0, 0.0],
            zoom: 1.0,
            viewport_width: viewport_width.max(1),
            viewport_height: viewport_height.max(1),
        }
    }

    pub fn fit_bounds(&mut self, bounds: [f32; 4], padding: f32) {
        let [min_x, min_y, max_x, max_y] = bounds;
        let world_w = (max_x - min_x).max(1.0) + padding * 2.0;
        let world_h = (max_y - min_y).max(1.0) + padding * 2.0;
        self.position = [(min_x + max_x) * 0.5, (min_y + max_y) * 0.5];
        let zx = self.viewport_width as f32 / world_w;
        let zy = self.viewport_height as f32 / world_h;
        self.zoom = zx.min(zy).max(0.05);
    }

    pub fn view_proj_matrix(&self) -> [[f32; 4]; 4] {
        let half_w = (self.viewport_width as f32 * 0.5) / self.zoom.max(0.01);
        let half_h = (self.viewport_height as f32 * 0.5) / self.zoom.max(0.01);
        let cx = self.position[0];
        let cy = self.position[1];
        Mat4::orthographic_rh(cx - half_w, cx + half_w, cy - half_h, cy + half_h, -1.0, 1.0)
            .to_cols_array_2d()
    }

    /// Converts world coordinates (+Y up) to pixel coordinates (+Y down).
    pub fn world_to_screen(&self, world_pos: Vec2) -> Vec2 {
        let dx = (world_pos.x - self.position[0]) * self.zoom;
        let dy = (world_pos.y - self.position[1]) * self.zoom;
        Vec2::new(
            self.viewport_width as f32 * 0.5 + dx,
            self.viewport_height as f32 * 0.5 - dy,
        )
    }

    pub fn screen_to_world(&self, screen_pos: Vec2) -> Vec2 {
        let dx = (screen_pos.x - self.viewport_width as f32 * 0.5) / self.zoom.max(0.01);
        let dy = -(screen_pos.y - self.viewport_height as f32 * 0.5) / self.zoom.max(0.01);
        Vec2::new(self.position[0] + dx, self.position[1] + dy)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DebugOverlayConfig {
    pub enabled: bool,
    pub show_colliders: bool,
    pub show_velocities: bool,
    pub show_ids: bool,
    pub show_health_bars: bool,
    pub show_hud: bool,
    pub show_grid: bool,
}

impl Default for DebugOverlayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            show_colliders: true,
            show_velocities: true,
            show_ids: true,
            show_health_bars: true,
            show_hud: true,
            show_grid: true,
        }
    }
}

impl DebugOverlayConfig {
    pub fn all_on() -> Self {
        Self {
            enabled: true,
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderConfig {
    pub width: u32,
    pub height: u32,
    pub clear_color: [f32; 4],
    pub debug: DebugOverlayConfig,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            width: 960,
            height: 600,
            // Deep carbon studio canvas matching Wren's visual identity
            clear_color: [0.067, 0.075, 0.094, 1.0],
            debug: DebugOverlayConfig::default(),
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct CameraUniform {
    pub view_proj: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct QuadInstance {
    pub pos_size: [f32; 4],      // x, y, width, height
    pub color: [f32; 4],         // rgba
    pub rot_shape_pad: [f32; 4], // rotation_rad, shape_code, tex_flag (1.0=textured), 0
    pub uv_rect: [f32; 4],       // u0, v0, u1, v1
}

pub fn shape_to_code(shape: SpriteShape) -> f32 {
    match shape {
        SpriteShape::Rect => 0.0,
        SpriteShape::Circle => 1.0,
        SpriteShape::Diamond => 2.0,
        SpriteShape::Ring => 3.0,
    }
}

/// Converts deterministic ECS state into z-sorted GPU instances (tied by `StableId`).
pub fn build_draw_list(world: &WrenWorld) -> Vec<QuadInstance> {
    build_draw_list_with_atlas(world, &BTreeMap::new())
}

/// Same as `build_draw_list`, resolving `Sprite::texture` and `TileDef::texture` against packed atlas UV rects.
pub fn build_draw_list_with_atlas(
    world: &WrenWorld,
    atlas_uvs: &BTreeMap<String, [f32; 4]>,
) -> Vec<QuadInstance> {
    let mut items: Vec<(i32, StableId, QuadInstance)> = Vec::new();

    // Optional subtle arena floor backdrop if arena_bounds is present
    if let Some([min_x, min_y, max_x, max_y]) = world.arena_bounds {
        let w = max_x - min_x;
        let h = max_y - min_y;
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        items.push((
            -100,
            StableId(0),
            QuadInstance {
                pos_size: [cx, cy, w, h],
                color: [0.098, 0.112, 0.141, 1.0],
                rot_shape_pad: [0.0, 0.0, 0.0, 0.0],
                uv_rect: [0.0, 0.0, 1.0, 1.0],
            },
        ));
    }

    for id in world.all_ids() {
        let origin = world
            .get_component::<Transform2D>(id)
            .map(|t| t.position)
            .unwrap_or(glam::Vec2::ZERO);

        if let Some(tm) = world.get_component::<Tilemap2D>(id) {
            for row in 0..tm.height {
                for col in 0..tm.width {
                    let Some(tile_id) = tm.tile_at(col, row) else {
                        continue;
                    };
                    if tile_id == 0 {
                        continue;
                    }
                    let Some(def) = tm.palette.get(&tile_id) else {
                        continue;
                    };
                    let center = tm.tile_world_center(origin, col, row);
                    let atlas_rect = def.texture.as_ref().and_then(|t| atlas_uvs.get(t)).copied();
                    let final_uv = combine_uv(atlas_rect, def.uv_rect);
                    let tex_flag = if def.texture.is_some() || def.uv_rect.is_some() {
                        1.0
                    } else {
                        0.0
                    };
                    items.push((
                        tm.z_order,
                        id,
                        QuadInstance {
                            pos_size: [center.x, center.y, tm.tile_size[0], tm.tile_size[1]],
                            color: def.color,
                            rot_shape_pad: [0.0, 0.0, tex_flag, 0.0],
                            uv_rect: final_uv,
                        },
                    ));
                }
            }
        }

        let Some(sprite) = world.get_component::<Sprite>(id) else {
            continue;
        };
        if !sprite.visible {
            continue;
        }
        let Some(tr) = world.get_component::<Transform2D>(id) else {
            continue;
        };
        let w = sprite.size.x * tr.scale.x;
        let h = sprite.size.y * tr.scale.y;
        let atlas_rect = sprite.texture.as_ref().and_then(|t| atlas_uvs.get(t)).copied();
        let final_uv = combine_uv(atlas_rect, sprite.uv_rect);
        let tex_flag = if sprite.texture.is_some() || sprite.uv_rect.is_some() {
            1.0
        } else {
            0.0
        };
        items.push((
            sprite.z_order,
            id,
            QuadInstance {
                pos_size: [tr.position.x, tr.position.y, w, h],
                color: sprite.color,
                rot_shape_pad: [tr.rotation, shape_to_code(sprite.shape), tex_flag, 0.0],
                uv_rect: final_uv,
            },
        ));
    }

    items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    items.into_iter().map(|(_, _, inst)| inst).collect()
}

fn combine_uv(atlas: Option<[f32; 4]>, sub: Option<[f32; 4]>) -> [f32; 4] {
    match (atlas, sub) {
        (Some(a), Some(s)) => [
            a[0] + (a[2] - a[0]) * s[0],
            a[1] + (a[3] - a[1]) * s[1],
            a[0] + (a[2] - a[0]) * s[2],
            a[1] + (a[3] - a[1]) * s[3],
        ],
        (Some(a), None) => a,
        (None, Some(s)) => s,
        (None, None) => [0.0, 0.0, 1.0, 1.0],
    }
}
