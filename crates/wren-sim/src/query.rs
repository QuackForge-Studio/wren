use crate::world::WrenWorld;
use glam::{Vec2, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use wren_core::{
    Collider2D, Collider3D, ColliderShape, ColliderShape3D, StableId, Tag, Transform2D, Transform3D,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RayHit {
    pub entity: StableId,
    pub distance: f32,
    pub point: [f32; 2],
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RayHit3D {
    pub entity: StableId,
    pub distance: f32,
    #[schemars(with = "[f32; 3]")]
    pub point: Vec3,
    pub tags: Vec<String>,
}

/// Returns entities within `radius` of `center`, sorted deterministically by `(distance, StableId)`.
pub fn entities_in_radius(world: &WrenWorld, center: Vec2, radius: f32) -> Vec<(StableId, f32)> {
    let r_sq = radius * radius;
    let mut hits = Vec::new();
    for id in world.all_ids() {
        if let Some(tr) = world.get_component::<Transform2D>(id) {
            let d_sq = (tr.position - center).length_squared();
            if d_sq <= r_sq {
                hits.push((id, d_sq.sqrt()));
            }
        }
    }
    hits.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    hits
}

/// Deterministic 2D raycast against all non-trigger colliders matching `layer_mask`.
pub fn raycast_2d(
    world: &WrenWorld,
    origin: Vec2,
    dir: Vec2,
    max_distance: f32,
    ignore: Option<StableId>,
    layer_mask: u32,
) -> Option<RayHit> {
    let dir_len = dir.length();
    if dir_len <= 1e-6 || max_distance <= 0.0 {
        return None;
    }
    let dir_norm = dir / dir_len;

    let mut best: Option<(f32, StableId)> = None;

    for id in world.all_ids() {
        if Some(id) == ignore {
            continue;
        }
        let Some(col) = world.get_component::<Collider2D>(id) else {
            continue;
        };
        if col.is_trigger || (col.layer & layer_mask) == 0 {
            continue;
        }
        let Some(tr) = world.get_component::<Transform2D>(id) else {
            continue;
        };

        let hit_dist = match col.shape {
            ColliderShape::Circle { radius } => {
                ray_circle(origin, dir_norm, tr.position, radius, max_distance)
            }
            ColliderShape::Aabb { half_extents } => {
                ray_aabb(origin, dir_norm, tr.position, half_extents, max_distance)
            }
        };

        if let Some(dist) = hit_dist {
            let replace = match best {
                None => true,
                Some((best_d, best_id)) => {
                    dist < best_d || ((dist - best_d).abs() <= 1e-6 && id < best_id)
                }
            };
            if replace {
                best = Some((dist, id));
            }
        }
    }

    best.map(|(distance, entity)| {
        let hit_point = origin + dir_norm * distance;
        let tags = world
            .get_component::<Tag>(entity)
            .map(|t| t.tags.iter().cloned().collect())
            .unwrap_or_default();
        RayHit {
            entity,
            distance,
            point: [hit_point.x, hit_point.y],
            tags,
        }
    })
}

fn ray_circle(
    origin: Vec2,
    dir: Vec2,
    center: Vec2,
    radius: f32,
    max_distance: f32,
) -> Option<f32> {
    let oc = origin - center;
    let b = oc.dot(dir);
    let c = oc.length_squared() - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let sqrt_d = disc.sqrt();
    let t0 = -b - sqrt_d;
    let t1 = -b + sqrt_d;
    if t0 >= 0.0 && t0 <= max_distance {
        Some(t0)
    } else if t1 >= 0.0 && t1 <= max_distance {
        Some(t1)
    } else {
        None
    }
}

fn ray_aabb(
    origin: Vec2,
    dir: Vec2,
    center: Vec2,
    half: Vec2,
    max_distance: f32,
) -> Option<f32> {
    let min = center - half;
    let max = center + half;
    let mut tmin = 0.0_f32;
    let mut tmax = max_distance;

    for axis in 0..2 {
        let o = if axis == 0 { origin.x } else { origin.y };
        let d = if axis == 0 { dir.x } else { dir.y };
        let bmin = if axis == 0 { min.x } else { min.y };
        let bmax = if axis == 0 { max.x } else { max.y };

        if d.abs() < 1e-8 {
            if o < bmin || o > bmax {
                return None;
            }
        } else {
            let inv_d = 1.0 / d;
            let mut t1 = (bmin - o) * inv_d;
            let mut t2 = (bmax - o) * inv_d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }

    (tmin >= 0.0 && tmin <= max_distance).then_some(tmin)
}

/// Deterministic 3D raycast against all non-trigger `Collider3D` bodies matching `layer_mask`.
pub fn raycast_3d(
    world: &WrenWorld,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
    ignore: Option<StableId>,
    layer_mask: u32,
) -> Option<RayHit3D> {
    let dir_len = direction.length();
    if dir_len <= 1e-6 || max_distance <= 0.0 {
        return None;
    }
    let dir_norm = direction / dir_len;
    let mut best: Option<(f32, StableId)> = None;

    for id in world.all_ids() {
        if Some(id) == ignore {
            continue;
        }
        let Some(col) = world.get_component::<Collider3D>(id) else {
            continue;
        };
        if col.is_trigger || (col.layer & layer_mask) == 0 {
            continue;
        }
        let Some(tr) = world.get_component::<Transform3D>(id) else {
            continue;
        };
        let hit_dist = match col.shape {
            ColliderShape3D::Sphere { radius } => {
                ray_sphere_3d(origin, dir_norm, tr.position, radius, max_distance)
            }
            ColliderShape3D::Aabb { half_extents } => {
                ray_aabb_3d(origin, dir_norm, tr.position, half_extents, max_distance)
            }
        };
        if let Some(dist) = hit_dist {
            let replace = match best {
                None => true,
                Some((best_d, best_id)) => {
                    dist < best_d || ((dist - best_d).abs() <= 1e-6 && id < best_id)
                }
            };
            if replace {
                best = Some((dist, id));
            }
        }
    }

    best.map(|(distance, entity)| {
        let point = origin + dir_norm * distance;
        let tags = world
            .get_component::<Tag>(entity)
            .map(|t| t.tags.iter().cloned().collect())
            .unwrap_or_default();
        RayHit3D {
            entity,
            distance,
            point,
            tags,
        }
    })
}

fn ray_sphere_3d(
    origin: Vec3,
    dir: Vec3,
    center: Vec3,
    radius: f32,
    max_distance: f32,
) -> Option<f32> {
    let oc = origin - center;
    let b = oc.dot(dir);
    let c = oc.length_squared() - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let sqrt_d = disc.sqrt();
    let t0 = -b - sqrt_d;
    let t1 = -b + sqrt_d;
    if t0 >= 0.0 && t0 <= max_distance {
        Some(t0)
    } else if t1 >= 0.0 && t1 <= max_distance {
        Some(t1)
    } else {
        None
    }
}

fn ray_aabb_3d(
    origin: Vec3,
    dir: Vec3,
    center: Vec3,
    half: Vec3,
    max_distance: f32,
) -> Option<f32> {
    let min = center - half;
    let max = center + half;
    let mut tmin = 0.0_f32;
    let mut tmax = max_distance;
    for axis in 0..3 {
        let (o, d, bmin, bmax) = match axis {
            0 => (origin.x, dir.x, min.x, max.x),
            1 => (origin.y, dir.y, min.y, max.y),
            _ => (origin.z, dir.z, min.z, max.z),
        };
        if d.abs() < 1e-8 {
            if o < bmin || o > bmax {
                return None;
            }
        } else {
            let inv_d = 1.0 / d;
            let mut t1 = (bmin - o) * inv_d;
            let mut t2 = (bmax - o) * inv_d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    (tmin >= 0.0 && tmin <= max_distance).then_some(tmin)
}
