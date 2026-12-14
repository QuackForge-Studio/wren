use crate::format::SceneFile;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use wren_core::{ColliderShape, ColliderShape3D, StableId};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ValidationReport {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl ValidationReport {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

pub fn validate_scene(scene: &SceneFile) -> ValidationReport {
    let mut report = ValidationReport::default();

    if !scene.dt.is_finite() || scene.dt <= 0.0 {
        report
            .errors
            .push(format!("scene dt must be finite and > 0, got {}", scene.dt));
    }

    if let Some([min_x, min_y, max_x, max_y]) = scene.arena_bounds
        && (min_x >= max_x || min_y >= max_y)
    {
        report.errors.push(format!(
            "arena_bounds invalid: [{min_x}, {min_y}, {max_x}, {max_y}]"
        ));
    }

    let mut seen_names = BTreeSet::new();
    let mut seen_ids = BTreeSet::new();

    for (idx, ent) in scene.entities.iter().enumerate() {
        if let Some(id) = ent.id {
            if id == StableId::INVALID {
                report
                    .errors
                    .push(format!("entity[{idx}] uses reserved StableId(0)"));
            } else if !seen_ids.insert(id) {
                report
                    .errors
                    .push(format!("entity[{idx}] duplicates explicit id {id}"));
            }
        }

        if let Some(ref name) = ent.name
            && !seen_names.insert(name.clone())
        {
            report
                .errors
                .push(format!("entity[{idx}] duplicates name '{name}'"));
        }

        if let Some(ref prefab) = ent.prefab
            && !scene.prefabs.contains_key(prefab)
        {
            report
                .errors
                .push(format!("entity[{idx}] references missing prefab '{prefab}'"));
        }

        if let Some(ref tr) = ent.transform
            && (!tr.position.is_finite() || !tr.rotation.is_finite() || !tr.scale.is_finite())
        {
            report
                .errors
                .push(format!("entity[{idx}] has non-finite transform"));
        }

        if let Some(ref tr3) = ent.transform3d
            && (!tr3.position.is_finite()
                || !tr3.rotation_euler.is_finite()
                || !tr3.scale.is_finite())
        {
            report
                .errors
                .push(format!("entity[{idx}] has non-finite transform3d"));
        }

        if let Some(ref col3) = ent.collider3d {
            match col3.shape {
                ColliderShape3D::Sphere { radius } if !radius.is_finite() || radius <= 0.0 => {
                    report
                        .errors
                        .push(format!("entity[{idx}] collider3d sphere radius must be > 0"));
                }
                ColliderShape3D::Aabb { half_extents }
                    if !half_extents.is_finite()
                        || half_extents.x <= 0.0
                        || half_extents.y <= 0.0
                        || half_extents.z <= 0.0 =>
                {
                    report
                        .errors
                        .push(format!("entity[{idx}] collider3d aabb half_extents must be > 0"));
                }
                _ => {}
            }
        }

        if let Some(ref tm) = ent.tilemap {
            if tm.tile_size[0] <= 0.0 || tm.tile_size[1] <= 0.0 {
                report
                    .errors
                    .push(format!("entity[{idx}] tilemap tile_size must be > 0"));
            }
            let expected = (tm.width as usize).saturating_mul(tm.height as usize);
            if tm.tiles.len() != expected {
                report.errors.push(format!(
                    "entity[{idx}] tilemap tiles len {} != width*height ({expected})",
                    tm.tiles.len()
                ));
            }
        }

        if let Some(ref col) = ent.collider {
            match col.shape {
                ColliderShape::Circle { radius } if !radius.is_finite() || radius <= 0.0 => {
                    report
                        .errors
                        .push(format!("entity[{idx}] circle collider radius must be > 0"));
                }
                ColliderShape::Aabb { half_extents }
                    if !half_extents.is_finite()
                        || half_extents.x <= 0.0
                        || half_extents.y <= 0.0 =>
                {
                    report
                        .errors
                        .push(format!("entity[{idx}] aabb half_extents must be > 0"));
                }
                _ => {}
            }
        }
    }

    report
}
