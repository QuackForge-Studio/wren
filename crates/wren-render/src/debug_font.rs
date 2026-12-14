use crate::camera::{Camera2D, DebugOverlayConfig};
use glam::Vec2;
use image::{Rgba, RgbaImage};
use wren_core::{
    Collider2D, ColliderShape, EntityMeta, Health, Score, Sprite, Text2D, Transform2D, Velocity,
};
use wren_sim::WrenWorld;

/// Minimal 5x7 ASCII bitmap glyphs for debug overlays (`#StableId`, entity names, HUD telemetry).
fn glyph_rows(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        '/' => [0b00001, 0b00010, 0b00100, 0b00100, 0b01000, 0b10000, 0b00000],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '=' => [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b01000],
        '>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        '<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '\'' => [0b00100, 0b00100, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000],
        '&' => [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
        '·' => [0b00000, 0b00000, 0b00000, 0b00100, 0b00000, 0b00000, 0b00000],
        ' ' => [0; 7],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}

pub fn blend_pixel(img: &mut RgbaImage, x: i32, y: i32, color: Rgba<u8>) {
    if x < 0 || y < 0 {
        return;
    }
    let (ux, uy) = (x as u32, y as u32);
    if ux >= img.width() || uy >= img.height() {
        return;
    }
    let a = color.0[3] as f32 / 255.0;
    if a <= 0.0 {
        return;
    }
    let dst = img.get_pixel_mut(ux, uy);
    let inv = 1.0 - a;
    dst.0[0] = (color.0[0] as f32 * a + dst.0[0] as f32 * inv).round() as u8;
    dst.0[1] = (color.0[1] as f32 * a + dst.0[1] as f32 * inv).round() as u8;
    dst.0[2] = (color.0[2] as f32 * a + dst.0[2] as f32 * inv).round() as u8;
    dst.0[3] = 255;
}

pub fn draw_line(img: &mut RgbaImage, mut x0: i32, mut y0: i32, x1: i32, y1: i32, color: Rgba<u8>) {
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        blend_pixel(img, x0, y0, color);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

pub fn draw_rect_outline(
    img: &mut RgbaImage,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: Rgba<u8>,
) {
    let x1 = x + w;
    let y1 = y + h;
    draw_line(img, x, y, x1, y, color);
    draw_line(img, x1, y, x1, y1, color);
    draw_line(img, x1, y1, x, y1, color);
    draw_line(img, x, y1, x, y, color);
}

pub fn fill_rect(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, color: Rgba<u8>) {
    for py in y..(y + h) {
        for px in x..(x + w) {
            blend_pixel(img, px, py, color);
        }
    }
}

pub fn draw_circle_outline(img: &mut RgbaImage, cx: i32, cy: i32, radius: i32, color: Rgba<u8>) {
    let r = radius.max(1);
    let mut x = r;
    let mut y = 0;
    let mut err = 1 - r;
    while x >= y {
        blend_pixel(img, cx + x, cy + y, color);
        blend_pixel(img, cx + y, cy + x, color);
        blend_pixel(img, cx - y, cy + x, color);
        blend_pixel(img, cx - x, cy + y, color);
        blend_pixel(img, cx - x, cy - y, color);
        blend_pixel(img, cx - y, cy - x, color);
        blend_pixel(img, cx + y, cy - x, color);
        blend_pixel(img, cx + x, cy - y, color);
        y += 1;
        if err < 0 {
            err += 2 * y + 1;
        } else {
            x -= 1;
            err += 2 * (y - x) + 1;
        }
    }
}

pub fn draw_text(img: &mut RgbaImage, x: i32, y: i32, text: &str, scale: i32, color: Rgba<u8>) {
    let sc = scale.max(1);
    let mut cursor_x = x;
    for ch in text.chars() {
        let rows = glyph_rows(ch);
        for (ry, row) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (row >> (4 - rx)) & 1 == 1 {
                    fill_rect(
                        img,
                        cursor_x + rx * sc,
                        y + (ry as i32) * sc,
                        sc,
                        sc,
                        color,
                    );
                }
            }
        }
        cursor_x += 6 * sc;
    }
}

/// Draws Wren's diagnostic overlays (grid, colliders, velocities, StableIds, HP bars, HUD) onto an RGBA frame.
pub fn apply_debug_overlays(
    img: &mut RgbaImage,
    world: &WrenWorld,
    camera: &Camera2D,
    cfg: &DebugOverlayConfig,
) {
    if !cfg.enabled {
        return;
    }

    // 1. Subtle coordinate grid inside arena_bounds
    if cfg.show_grid {
        let grid_color = Rgba([255, 255, 255, 22]);
        let step = 80.0;
        let bounds = world
            .arena_bounds
            .unwrap_or([-400.0, -240.0, 400.0, 240.0]);
        let mut gx = (bounds[0] / step).ceil() * step;
        while gx <= bounds[2] {
            let p0 = camera.world_to_screen(Vec2::new(gx, bounds[1]));
            let p1 = camera.world_to_screen(Vec2::new(gx, bounds[3]));
            draw_line(
                img,
                p0.x.round() as i32,
                p0.y.round() as i32,
                p1.x.round() as i32,
                p1.y.round() as i32,
                grid_color,
            );
            gx += step;
        }
        let mut gy = (bounds[1] / step).ceil() * step;
        while gy <= bounds[3] {
            let p0 = camera.world_to_screen(Vec2::new(bounds[0], gy));
            let p1 = camera.world_to_screen(Vec2::new(bounds[2], gy));
            draw_line(
                img,
                p0.x.round() as i32,
                p0.y.round() as i32,
                p1.x.round() as i32,
                p1.y.round() as i32,
                grid_color,
            );
            gy += step;
        }
        let tl = camera.world_to_screen(Vec2::new(bounds[0], bounds[3]));
        let br = camera.world_to_screen(Vec2::new(bounds[2], bounds[1]));
        draw_rect_outline(
            img,
            tl.x.round() as i32,
            tl.y.round() as i32,
            (br.x - tl.x).round() as i32,
            (br.y - tl.y).round() as i32,
            Rgba([217, 72, 38, 160]),
        );
    }

    // 2. Entity overlays in ascending StableId order
    for id in world.all_ids() {
        let Some(tr) = world.get_component::<Transform2D>(id) else {
            continue;
        };
        let screen = camera.world_to_screen(tr.position);
        let sx = screen.x.round() as i32;
        let sy = screen.y.round() as i32;

        if cfg.show_colliders
            && let Some(col) = world.get_component::<Collider2D>(id)
        {
            let col_color = if col.is_trigger {
                Rgba([245, 158, 11, 220])
            } else if col.is_static {
                Rgba([148, 163, 184, 210])
            } else {
                Rgba([45, 212, 191, 230])
            };
            match col.shape {
                ColliderShape::Aabb { half_extents } => {
                    let hw = (half_extents.x * camera.zoom).round() as i32;
                    let hh = (half_extents.y * camera.zoom).round() as i32;
                    draw_rect_outline(img, sx - hw, sy - hh, hw * 2, hh * 2, col_color);
                }
                ColliderShape::Circle { radius } => {
                    let r = (radius * camera.zoom).round() as i32;
                    draw_circle_outline(img, sx, sy, r, col_color);
                }
            }
        }

        if cfg.show_velocities
            && let Some(vel) = world.get_component::<Velocity>(id)
            && vel.linear.length_squared() > 1.0
        {
            let tip = camera.world_to_screen(tr.position + vel.linear * 0.25);
            draw_line(
                img,
                sx,
                sy,
                tip.x.round() as i32,
                tip.y.round() as i32,
                Rgba([244, 63, 94, 240]),
            );
        }

        if cfg.show_health_bars
            && let Some(hp) = world.get_component::<Health>(id)
        {
            let ratio = (hp.current / hp.max.max(1.0)).clamp(0.0, 1.0);
            let bar_w = 28;
            let bar_x = sx - bar_w / 2;
            let bar_y = sy - 24;
            fill_rect(img, bar_x - 1, bar_y - 1, bar_w + 2, 6, Rgba([15, 23, 42, 220]));
            fill_rect(
                img,
                bar_x,
                bar_y,
                (bar_w as f32 * ratio).round() as i32,
                4,
                Rgba([16, 185, 129, 245]),
            );
        }

        if cfg.show_ids {
            let label = match world.get_component::<EntityMeta>(id).and_then(|m| m.name.clone()) {
                Some(name) => format!("{id} {name}"),
                None => format!("{id}"),
            };
            let bg_w = (label.len() as i32) * 6 + 6;
            let lx = sx - bg_w / 2;
            let ly = sy
                + world
                    .get_component::<Sprite>(id)
                    .map(|s| (s.size.y * 0.5 * camera.zoom).round() as i32 + 5)
                    .unwrap_or(16);
            fill_rect(img, lx, ly, bg_w, 11, Rgba([13, 15, 20, 205]));
            draw_text(img, lx + 3, ly + 2, &label, 1, Rgba([241, 245, 249, 255]));
        }
    }

    // 3. Top telemetry HUD bar
    if cfg.show_hud {
        fill_rect(
            img,
            0,
            0,
            img.width() as i32,
            24,
            Rgba([15, 18, 24, 225]),
        );
        let player_score = world
            .find_by_name("player")
            .and_then(|pid| world.get_component::<Score>(pid).map(|s| s.value))
            .unwrap_or(0);
        let hud_line = format!(
            "WREN DEBUG | TICK {} | ENTITIES {} | SCORE {} | SEED {}",
            world.tick,
            world.entity_count(),
            player_score,
            world.rng.seed()
        );
        draw_text(img, 10, 8, &hud_line, 1, Rgba([248, 250, 252, 255]));
    }
}

/// Renders all visible `Text2D` components at their `Transform2D` positions sorted by `(z_order, StableId)`.
pub fn apply_text2d_overlays(img: &mut RgbaImage, world: &WrenWorld, camera: &Camera2D) {
    let mut labels: Vec<(i32, wren_core::StableId, String, [f32; 4], u32, Vec2)> = Vec::new();
    for id in world.all_ids() {
        let Some(txt) = world.get_component::<Text2D>(id) else {
            continue;
        };
        if !txt.visible || txt.content.is_empty() {
            continue;
        }
        let pos = world
            .get_component::<Transform2D>(id)
            .map(|t| t.position)
            .unwrap_or(Vec2::ZERO);
        labels.push((txt.z_order, id, txt.content.clone(), txt.color, txt.scale, pos));
    }
    labels.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    for (_, _, content, color, scale, world_pos) in labels {
        let sp = camera.world_to_screen(world_pos);
        let sc = scale.max(1) as i32;
        let tw = (content.chars().count() as i32) * 6 * sc;
        let x = sp.x.round() as i32 - tw / 2;
        let y = sp.y.round() as i32 - (7 * sc) / 2;
        let rgba = Rgba([
            (color[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (color[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (color[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            (color[3].clamp(0.0, 1.0) * 255.0).round() as u8,
        ]);
        draw_text(img, x, y, &content, sc, rgba);
    }
}
