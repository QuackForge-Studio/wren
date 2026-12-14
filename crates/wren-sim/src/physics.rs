use crate::events::SimEvent;
use crate::world::WrenWorld;
use glam::{Vec2, Vec3};
use wren_core::{
    AgentBrain, Collider2D, Collider3D, ColliderShape, ColliderShape3D, Health, Lifetime, Sprite,
    SpriteAnimation, StableId, Tilemap2D, Transform2D, Transform3D, Velocity, Velocity3D,
};

#[derive(Clone)]
struct BodySnapshot {
    id: StableId,
    pos: Vec2,
    vel: Vec2,
    collider: Collider2D,
}

struct Contact {
    normal: Vec2,
    penetration: f32,
}

/// Deterministic fixed-step 2D physics pass:
/// 1. Tick down lifetimes, invulnerability frames, and brain cooldowns in ascending `StableId` order.
/// 2. Integrate linear/angular velocities for non-static entities.
/// 3. Clamp non-static entities to `arena_bounds` if configured.
/// 4. Broad + narrow-phase collision & trigger detection over sorted `(StableId, StableId)` pairs.
pub fn step_physics(world: &mut WrenWorld) {
    let ids = world.all_ids();
    let dt = world.dt;
    let gravity = Vec2::new(
        world.globals.get("gravity_x").copied().unwrap_or(0.0) as f32,
        world.globals.get("gravity_y").copied().unwrap_or(0.0) as f32,
    );

    // 1. Timers, sprite animations & deterministic lifetime expiry
    let mut expired = Vec::new();
    for &id in &ids {
        if let Some(mut health) = world.get_component_mut::<Health>(id)
            && health.invuln_ticks > 0
        {
            health.invuln_ticks -= 1;
        }
        if let Some(mut brain) = world.get_component_mut::<AgentBrain>(id)
            && brain.cooldown_ticks > 0
        {
            brain.cooldown_ticks -= 1;
        }
        let next_uv = if let Some(mut anim) = world.get_component_mut::<SpriteAnimation>(id) {
            if anim.playing && !anim.frames.is_empty() {
                anim.elapsed_ticks = anim.elapsed_ticks.saturating_add(1);
                let step_ticks = anim.frame_ticks.max(1);
                if anim.elapsed_ticks >= step_ticks {
                    anim.elapsed_ticks = 0;
                    if anim.current_idx + 1 < anim.frames.len() {
                        anim.current_idx += 1;
                    } else if anim.looping {
                        anim.current_idx = 0;
                    } else {
                        anim.playing = false;
                    }
                }
            }
            anim.current_uv_rect()
        } else {
            None
        };
        if let Some(uv) = next_uv
            && let Some(mut sprite) = world.get_component_mut::<Sprite>(id)
        {
            sprite.uv_rect = Some(uv);
        }
        if let Some(mut life) = world.get_component_mut::<Lifetime>(id) {
            if life.remaining_ticks <= 1 {
                expired.push(id);
            } else {
                life.remaining_ticks -= 1;
            }
        }
    }
    for id in expired {
        if world.despawn(id) {
            world.push_event(SimEvent::EntityDespawned {
                id,
                reason: "lifetime_expired".to_string(),
            });
        }
    }

    // 2. Gravity, damping & velocity integration (in ascending StableId order)
    let active_ids = world.all_ids();
    for &id in &active_ids {
        let col_info = world
            .get_component::<Collider2D>(id)
            .map(|c| (c.is_static, c.gravity_scale, c.linear_damping))
            .unwrap_or((false, 0.0, 0.0));
        if col_info.0 {
            continue;
        }

        let vel_updated = if let Some(mut vel) = world.get_component_mut::<Velocity>(id) {
            if col_info.1.abs() > 1e-6 && gravity.length_squared() > 0.0 {
                vel.linear += gravity * (col_info.1 * dt);
            }
            if col_info.2 > 0.0 {
                let damp = (1.0 - col_info.2 * dt).clamp(0.0, 1.0);
                vel.linear *= damp;
                vel.angular *= damp;
            }
            Some((*vel).clone())
        } else {
            None
        };
        if let Some(vel) = vel_updated
            && let Some(mut tr) = world.get_component_mut::<Transform2D>(id)
        {
            tr.position += vel.linear * dt;
            tr.rotation += vel.angular * dt;
        }
    }

    // 3. Collect colliders deterministically
    let mut bodies: Vec<BodySnapshot> = Vec::new();
    for &id in &active_ids {
        let pos = world.get_component::<Transform2D>(id).map(|t| t.position);
        let col = world
            .get_component::<Collider2D>(id)
            .map(|c| (*c).clone());
        let vel = world
            .get_component::<Velocity>(id)
            .map(|v| v.linear)
            .unwrap_or(Vec2::ZERO);

        if let (Some(pos), Some(collider)) = (pos, col) {
            bodies.push(BodySnapshot {
                id,
                pos,
                vel,
                collider,
            });
        }
    }

    // 4. Pairwise collision & trigger resolution in deterministic order
    let len = bodies.len();
    for i in 0..len {
        for j in (i + 1)..len {
            let (left, right) = bodies.split_at_mut(j);
            let a = &mut left[i];
            let b = &mut right[0];

            if a.collider.is_static && b.collider.is_static {
                continue;
            }
            let mask_ok =
                (a.collider.layer & b.collider.mask) != 0 && (b.collider.layer & a.collider.mask) != 0;
            if !mask_ok {
                continue;
            }

            let Some(contact) = test_overlap(a.pos, &a.collider.shape, b.pos, &b.collider.shape)
            else {
                continue;
            };

            if a.collider.is_trigger || b.collider.is_trigger {
                world.push_event(SimEvent::TriggerOverlap { a: a.id, b: b.id });
                continue;
            }

            // Solid separation weighted by inverse mass: `contact.normal` points from A toward B.
            let inv_a = if a.collider.is_static {
                0.0
            } else {
                1.0 / a.collider.mass.max(0.001)
            };
            let inv_b = if b.collider.is_static {
                0.0
            } else {
                1.0 / b.collider.mass.max(0.001)
            };
            let inv_sum = inv_a + inv_b;
            if inv_sum > 0.0 {
                let corr = contact.normal * (contact.penetration / inv_sum);
                a.pos -= corr * inv_a;
                b.pos += corr * inv_b;
            }

            // Deterministic relative velocity impulse along contact normal + Coulomb tangential friction
            let rel_vel = b.vel - a.vel;
            let vel_along_normal = rel_vel.dot(contact.normal);
            if vel_along_normal < 0.0 && inv_sum > 0.0 {
                let restitution = a.collider.restitution.min(b.collider.restitution).clamp(0.0, 1.0);
                let j = -(1.0 + restitution) * vel_along_normal / inv_sum;
                let impulse = contact.normal * j;
                a.vel -= impulse * inv_a;
                b.vel += impulse * inv_b;

                let mu = (a.collider.friction.max(0.0) * b.collider.friction.max(0.0)).sqrt();
                if mu > 0.0 {
                    let post_rel = b.vel - a.vel;
                    let tangent = post_rel - contact.normal * post_rel.dot(contact.normal);
                    let t_len = tangent.length();
                    if t_len > 1e-6 {
                        let t_dir = tangent / t_len;
                        let jt = (-post_rel.dot(t_dir) / inv_sum).clamp(-j * mu, j * mu);
                        let fric_imp = t_dir * jt;
                        a.vel -= fric_imp * inv_a;
                        b.vel += fric_imp * inv_b;
                    }
                }
            }

            world.push_event(SimEvent::Collision {
                a: a.id,
                b: b.id,
                normal: [contact.normal.x, contact.normal.y],
                penetration: contact.penetration,
            });
        }
    }

    // 4b. Deterministic dynamic bodies vs solid Tilemap2D cells
    let mut tilemaps: Vec<(StableId, Vec2, Tilemap2D)> = Vec::new();
    for &id in &active_ids {
        if let Some(tm) = world.get_component::<Tilemap2D>(id).map(|t| (*t).clone()) {
            let origin = world
                .get_component::<Transform2D>(id)
                .map(|t| t.position)
                .unwrap_or(Vec2::ZERO);
            tilemaps.push((id, origin, tm));
        }
    }
    for (tm_id, origin, tm) in &tilemaps {
        if tm.width == 0 || tm.height == 0 || tm.tile_size[0] <= 0.0 || tm.tile_size[1] <= 0.0 {
            continue;
        }
        let tile_half = Vec2::new(tm.tile_size[0] * 0.5, tm.tile_size[1] * 0.5);
        let map_w = tm.width as f32 * tm.tile_size[0];
        let map_h = tm.height as f32 * tm.tile_size[1];
        let map_left = origin.x - map_w * 0.5;
        let map_top = origin.y + map_h * 0.5;

        for body in &mut bodies {
            if body.collider.is_static || body.collider.is_trigger {
                continue;
            }
            let (bhx, bhy) = match body.collider.shape {
                ColliderShape::Aabb { half_extents } => (half_extents.x, half_extents.y),
                ColliderShape::Circle { radius } => (radius, radius),
            };
            let min_col = (((body.pos.x - bhx) - map_left) / tm.tile_size[0]).floor() as i32;
            let max_col = (((body.pos.x + bhx) - map_left) / tm.tile_size[0]).floor() as i32;
            let min_row = ((map_top - (body.pos.y + bhy)) / tm.tile_size[1]).floor() as i32;
            let max_row = ((map_top - (body.pos.y - bhy)) / tm.tile_size[1]).floor() as i32;

            let c0 = min_col.max(0) as u32;
            let c1 = (max_col.min(tm.width as i32 - 1)).max(-1);
            let r0 = min_row.max(0) as u32;
            let r1 = (max_row.min(tm.height as i32 - 1)).max(-1);
            if c1 < c0 as i32 || r1 < r0 as i32 {
                continue;
            }

            let tile_shape = ColliderShape::Aabb {
                half_extents: tile_half,
            };
            for row in r0..=(r1 as u32) {
                for col in c0..=(c1 as u32) {
                    if !tm.is_solid(col, row) {
                        continue;
                    }
                    let tile_center = tm.tile_world_center(*origin, col, row);
                    if let Some(contact) =
                        test_overlap(tile_center, &tile_shape, body.pos, &body.collider.shape)
                    {
                        body.pos += contact.normal * contact.penetration;
                        let vn = body.vel.dot(contact.normal);
                        if vn < 0.0 {
                            let rest = body.collider.restitution.clamp(0.0, 1.0);
                            body.vel -= contact.normal * ((1.0 + rest) * vn);
                        }
                        world.push_event(SimEvent::Collision {
                            a: *tm_id,
                            b: body.id,
                            normal: [contact.normal.x, contact.normal.y],
                            penetration: contact.penetration,
                        });
                    }
                }
            }
        }
    }

    // Write back resolved positions & velocities and apply arena_bounds clamping
    let bounds = world.arena_bounds;
    for body in bodies {
        if body.collider.is_static {
            continue;
        }
        let mut final_pos = body.pos;
        let mut final_vel = body.vel;

        if let Some([min_x, min_y, max_x, max_y]) = bounds
            && !body.collider.is_trigger
        {
            let (hx, hy) = match body.collider.shape {
                ColliderShape::Aabb { half_extents } => (half_extents.x, half_extents.y),
                ColliderShape::Circle { radius } => (radius, radius),
            };
            let lo_x = min_x + hx;
            let hi_x = max_x - hx;
            let lo_y = min_y + hy;
            let hi_y = max_y - hy;
            if lo_x <= hi_x {
                if final_pos.x < lo_x {
                    final_pos.x = lo_x;
                    if final_vel.x < 0.0 {
                        final_vel.x = 0.0;
                    }
                } else if final_pos.x > hi_x {
                    final_pos.x = hi_x;
                    if final_vel.x > 0.0 {
                        final_vel.x = 0.0;
                    }
                }
            }
            if lo_y <= hi_y {
                if final_pos.y < lo_y {
                    final_pos.y = lo_y;
                    if final_vel.y < 0.0 {
                        final_vel.y = 0.0;
                    }
                } else if final_pos.y > hi_y {
                    final_pos.y = hi_y;
                    if final_vel.y > 0.0 {
                        final_vel.y = 0.0;
                    }
                }
            }
        }

        if let Some(mut tr) = world.get_component_mut::<Transform2D>(body.id) {
            tr.position = final_pos;
        }
        if let Some(mut vel) = world.get_component_mut::<Velocity>(body.id) {
            vel.linear = final_vel;
        }
    }

    step_physics_3d(world);
}

#[derive(Clone)]
struct BodySnapshot3D {
    id: StableId,
    pos: Vec3,
    vel: Vec3,
    collider: Collider3D,
}

struct Contact3D {
    normal: Vec3,
    penetration: f32,
}

fn step_physics_3d(world: &mut WrenWorld) {
    let active_ids = world.all_ids();
    let dt = world.dt;

    // Integrate Velocity3D -> Transform3D
    for &id in &active_ids {
        let is_static = world
            .get_component::<Collider3D>(id)
            .map(|c| c.is_static)
            .unwrap_or(false);
        if is_static {
            continue;
        }
        let vel_opt = world.get_component::<Velocity3D>(id).map(|v| (*v).clone());
        if let Some(vel) = vel_opt
            && let Some(mut tr) = world.get_component_mut::<Transform3D>(id)
        {
            tr.position += vel.linear * dt;
            tr.rotation_euler += vel.angular * dt;
        }
    }

    let mut bodies = Vec::new();
    for &id in &active_ids {
        let pos = world.get_component::<Transform3D>(id).map(|t| t.position);
        let col = world.get_component::<Collider3D>(id).map(|c| (*c).clone());
        let vel = world
            .get_component::<Velocity3D>(id)
            .map(|v| v.linear)
            .unwrap_or(Vec3::ZERO);
        if let (Some(pos), Some(collider)) = (pos, col) {
            bodies.push(BodySnapshot3D {
                id,
                pos,
                vel,
                collider,
            });
        }
    }

    let len = bodies.len();
    for i in 0..len {
        for j in (i + 1)..len {
            let (left, right) = bodies.split_at_mut(j);
            let a = &mut left[i];
            let b = &mut right[0];

            if a.collider.is_static && b.collider.is_static {
                continue;
            }
            if (a.collider.layer & b.collider.mask) == 0
                || (b.collider.layer & a.collider.mask) == 0
            {
                continue;
            }

            let Some(contact) =
                test_overlap_3d(a.pos, &a.collider.shape, b.pos, &b.collider.shape)
            else {
                continue;
            };

            if a.collider.is_trigger || b.collider.is_trigger {
                world.push_event(SimEvent::TriggerOverlap3D { a: a.id, b: b.id });
                continue;
            }

            let inv_a = if a.collider.is_static {
                0.0
            } else {
                1.0 / a.collider.mass.max(0.001)
            };
            let inv_b = if b.collider.is_static {
                0.0
            } else {
                1.0 / b.collider.mass.max(0.001)
            };
            let inv_sum = inv_a + inv_b;
            if inv_sum > 0.0 {
                let corr = contact.normal * (contact.penetration / inv_sum);
                a.pos -= corr * inv_a;
                b.pos += corr * inv_b;

                let rel_vel = b.vel - a.vel;
                let vn = rel_vel.dot(contact.normal);
                if vn < 0.0 {
                    let rest = a.collider.restitution.min(b.collider.restitution).clamp(0.0, 1.0);
                    let j = -(1.0 + rest) * vn / inv_sum;
                    let imp = contact.normal * j;
                    a.vel -= imp * inv_a;
                    b.vel += imp * inv_b;
                }
            }

            world.push_event(SimEvent::Collision3D {
                a: a.id,
                b: b.id,
                normal: [contact.normal.x, contact.normal.y, contact.normal.z],
                penetration: contact.penetration,
            });
        }
    }

    for body in bodies {
        if body.collider.is_static {
            continue;
        }
        if let Some(mut tr) = world.get_component_mut::<Transform3D>(body.id) {
            tr.position = body.pos;
        }
        if let Some(mut vel) = world.get_component_mut::<Velocity3D>(body.id) {
            vel.linear = body.vel;
        }
    }
}

fn test_overlap_3d(
    pos_a: Vec3,
    shape_a: &ColliderShape3D,
    pos_b: Vec3,
    shape_b: &ColliderShape3D,
) -> Option<Contact3D> {
    match (shape_a, shape_b) {
        (ColliderShape3D::Sphere { radius: ra }, ColliderShape3D::Sphere { radius: rb }) => {
            let delta = pos_b - pos_a;
            let r_sum = ra + rb;
            let dist_sq = delta.length_squared();
            if dist_sq >= r_sum * r_sum {
                return None;
            }
            let dist = dist_sq.sqrt();
            let normal = if dist > 1e-6 { delta / dist } else { Vec3::Y };
            Some(Contact3D {
                normal,
                penetration: r_sum - dist,
            })
        }
        (
            ColliderShape3D::Aabb { half_extents: ha },
            ColliderShape3D::Aabb { half_extents: hb },
        ) => {
            let delta = pos_b - pos_a;
            let ox = (ha.x + hb.x) - delta.x.abs();
            let oy = (ha.y + hb.y) - delta.y.abs();
            let oz = (ha.z + hb.z) - delta.z.abs();
            if ox <= 0.0 || oy <= 0.0 || oz <= 0.0 {
                return None;
            }
            if ox <= oy && ox <= oz {
                Some(Contact3D {
                    normal: Vec3::new(if delta.x >= 0.0 { 1.0 } else { -1.0 }, 0.0, 0.0),
                    penetration: ox,
                })
            } else if oy <= oz {
                Some(Contact3D {
                    normal: Vec3::new(0.0, if delta.y >= 0.0 { 1.0 } else { -1.0 }, 0.0),
                    penetration: oy,
                })
            } else {
                Some(Contact3D {
                    normal: Vec3::new(0.0, 0.0, if delta.z >= 0.0 { 1.0 } else { -1.0 }),
                    penetration: oz,
                })
            }
        }
        (ColliderShape3D::Aabb { half_extents: ha }, ColliderShape3D::Sphere { radius: rb }) => {
            aabb_sphere_3d(pos_a, *ha, pos_b, *rb)
        }
        (ColliderShape3D::Sphere { radius: ra }, ColliderShape3D::Aabb { half_extents: hb }) => {
            aabb_sphere_3d(pos_b, *hb, pos_a, *ra).map(|c| Contact3D {
                normal: -c.normal,
                penetration: c.penetration,
            })
        }
    }
}

fn aabb_sphere_3d(
    box_pos: Vec3,
    half: Vec3,
    sphere_pos: Vec3,
    radius: f32,
) -> Option<Contact3D> {
    let delta = sphere_pos - box_pos;
    let clamped = delta.clamp(-half, half);
    let diff = delta - clamped;
    let dist_sq = diff.length_squared();
    if dist_sq > radius * radius {
        return None;
    }
    if dist_sq > 1e-8 {
        let dist = dist_sq.sqrt();
        Some(Contact3D {
            normal: diff / dist,
            penetration: radius - dist,
        })
    } else {
        let dx = half.x - delta.x.abs();
        let dy = half.y - delta.y.abs();
        let dz = half.z - delta.z.abs();
        if dx <= dy && dx <= dz {
            Some(Contact3D {
                normal: Vec3::new(if delta.x >= 0.0 { 1.0 } else { -1.0 }, 0.0, 0.0),
                penetration: dx + radius,
            })
        } else if dy <= dz {
            Some(Contact3D {
                normal: Vec3::new(0.0, if delta.y >= 0.0 { 1.0 } else { -1.0 }, 0.0),
                penetration: dy + radius,
            })
        } else {
            Some(Contact3D {
                normal: Vec3::new(0.0, 0.0, if delta.z >= 0.0 { 1.0 } else { -1.0 }),
                penetration: dz + radius,
            })
        }
    }
}

fn test_overlap(
    pos_a: Vec2,
    shape_a: &ColliderShape,
    pos_b: Vec2,
    shape_b: &ColliderShape,
) -> Option<Contact> {
    match (shape_a, shape_b) {
        (
            ColliderShape::Aabb { half_extents: ha },
            ColliderShape::Aabb { half_extents: hb },
        ) => aabb_aabb(pos_a, *ha, pos_b, *hb),
        (ColliderShape::Circle { radius: ra }, ColliderShape::Circle { radius: rb }) => {
            circle_circle(pos_a, *ra, pos_b, *rb)
        }
        (ColliderShape::Aabb { half_extents: ha }, ColliderShape::Circle { radius: rb }) => {
            aabb_circle(pos_a, *ha, pos_b, *rb)
        }
        (ColliderShape::Circle { radius: ra }, ColliderShape::Aabb { half_extents: hb }) => {
            aabb_circle(pos_b, *hb, pos_a, *ra).map(|c| Contact {
                normal: -c.normal,
                penetration: c.penetration,
            })
        }
    }
}

fn aabb_aabb(pos_a: Vec2, ha: Vec2, pos_b: Vec2, hb: Vec2) -> Option<Contact> {
    let delta = pos_b - pos_a;
    let ox = (ha.x + hb.x) - delta.x.abs();
    let oy = (ha.y + hb.y) - delta.y.abs();
    if ox <= 0.0 || oy <= 0.0 {
        return None;
    }
    if ox < oy {
        let sign = if delta.x >= 0.0 { 1.0 } else { -1.0 };
        Some(Contact {
            normal: Vec2::new(sign, 0.0),
            penetration: ox,
        })
    } else {
        let sign = if delta.y >= 0.0 { 1.0 } else { -1.0 };
        Some(Contact {
            normal: Vec2::new(0.0, sign),
            penetration: oy,
        })
    }
}

fn circle_circle(pos_a: Vec2, ra: f32, pos_b: Vec2, rb: f32) -> Option<Contact> {
    let delta = pos_b - pos_a;
    let r_sum = ra + rb;
    let dist_sq = delta.length_squared();
    if dist_sq >= r_sum * r_sum {
        return None;
    }
    let dist = dist_sq.sqrt();
    let normal = if dist > 1e-6 {
        delta / dist
    } else {
        Vec2::X
    };
    Some(Contact {
        normal,
        penetration: r_sum - dist,
    })
}

fn aabb_circle(box_pos: Vec2, half: Vec2, circle_pos: Vec2, radius: f32) -> Option<Contact> {
    let delta = circle_pos - box_pos;
    let clamped = Vec2::new(
        delta.x.clamp(-half.x, half.x),
        delta.y.clamp(-half.y, half.y),
    );
    let diff = delta - clamped;
    let dist_sq = diff.length_squared();

    if dist_sq > radius * radius {
        return None;
    }

    if dist_sq > 1e-8 {
        let dist = dist_sq.sqrt();
        Some(Contact {
            normal: diff / dist,
            penetration: radius - dist,
        })
    } else {
        // Circle center is inside the AABB: push along shallowest axis
        let dx = half.x - delta.x.abs();
        let dy = half.y - delta.y.abs();
        if dx < dy {
            let sign = if delta.x >= 0.0 { 1.0 } else { -1.0 };
            Some(Contact {
                normal: Vec2::new(sign, 0.0),
                penetration: dx + radius,
            })
        } else {
            let sign = if delta.y >= 0.0 { 1.0 } else { -1.0 };
            Some(Contact {
                normal: Vec2::new(0.0, sign),
                penetration: dy + radius,
            })
        }
    }
}
