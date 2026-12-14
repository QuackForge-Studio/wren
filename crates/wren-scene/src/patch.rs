use crate::format::{SceneEntityDef, SceneError};
use glam::Vec2;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wren_core::{
    AgentBrain, Collider2D, Collider3D, EntityMeta, Health, Lifetime, Mesh3D, Score, Sprite,
    SpriteAnimation, StableId, Stats, Tag, Text2D, Tilemap2D, Transform2D, Transform3D, Velocity,
    Velocity3D,
};
use wren_sim::{EntityRecord, WrenWorld};

/// Declarative patch operations applied incrementally to a running `WrenWorld`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ScenePatch {
    Spawn {
        entity: Box<SceneEntityDef>,
    },
    Despawn {
        #[serde(default)]
        id: Option<StableId>,
        #[serde(default)]
        name: Option<String>,
    },
    UpdateTransform {
        #[serde(default)]
        id: Option<StableId>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        position: Option<[f32; 2]>,
        #[serde(default)]
        rotation: Option<f32>,
        #[serde(default)]
        scale: Option<[f32; 2]>,
    },
    SetComponent {
        #[serde(default)]
        id: Option<StableId>,
        #[serde(default)]
        name: Option<String>,
        component: String,
        value: Value,
    },
    RemoveComponent {
        #[serde(default)]
        id: Option<StableId>,
        #[serde(default)]
        name: Option<String>,
        component: String,
    },
    SetGlobal {
        key: String,
        value: f64,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PatchResult {
    pub spawned_ids: Vec<StableId>,
    pub despawned_ids: Vec<StableId>,
    pub updated_ids: Vec<StableId>,
}

fn resolve_target(
    world: &WrenWorld,
    id: Option<StableId>,
    name: Option<&str>,
) -> Result<StableId, SceneError> {
    if let Some(eid) = id {
        if world.contains(eid) {
            return Ok(eid);
        }
        return Err(SceneError::Validation(format!("entity {eid} not found")));
    }
    if let Some(n) = name {
        return world
            .find_by_name(n)
            .ok_or_else(|| SceneError::Validation(format!("entity named '{n}' not found")));
    }
    Err(SceneError::Validation(
        "patch target requires either 'id' or 'name'".to_string(),
    ))
}

pub fn apply_patch(world: &mut WrenWorld, patch: &ScenePatch) -> Result<PatchResult, SceneError> {
    let mut out = PatchResult::default();

    match patch {
        ScenePatch::Spawn { entity } => {
            let rec = EntityRecord {
                id: entity.id.unwrap_or(StableId::INVALID),
                meta: if entity.name.is_some() || entity.prefab.is_some() {
                    Some(EntityMeta {
                        name: entity.name.clone(),
                        prefab: entity.prefab.clone(),
                    })
                } else {
                    None
                },
                transform: entity.transform.clone(),
                velocity: entity.velocity.clone(),
                collider: entity.collider.clone(),
                sprite: entity.sprite.clone(),
                tag: entity.tag.clone(),
                health: entity.health.clone(),
                lifetime: entity.lifetime.clone(),
                score: entity.score.clone(),
                stats: entity.stats.clone(),
                agent_brain: entity.agent_brain.clone(),
                sprite_anim: entity.sprite_anim.clone(),
                tilemap: entity.tilemap.clone(),
                transform3d: entity.transform3d.clone(),
                mesh3d: entity.mesh3d.clone(),
                collider3d: entity.collider3d.clone(),
                velocity3d: entity.velocity3d.clone(),
                text2d: entity.text2d.clone(),
            };
            let id = if rec.id == StableId::INVALID {
                world.spawn_record(rec)
            } else {
                world.spawn_with_id(rec)?
            };
            out.spawned_ids.push(id);
        }
        ScenePatch::Despawn { id, name } => {
            let target = resolve_target(world, *id, name.as_deref())?;
            if world.despawn(target) {
                out.despawned_ids.push(target);
            }
        }
        ScenePatch::UpdateTransform {
            id,
            name,
            position,
            rotation,
            scale,
        } => {
            let target = resolve_target(world, *id, name.as_deref())?;
            let mut tr = world
                .get_component::<Transform2D>(target)
                .map(|t| (*t).clone())
                .unwrap_or_default();
            if let Some(p) = position {
                tr.position = Vec2::new(p[0], p[1]);
            }
            if let Some(r) = rotation {
                tr.rotation = *r;
            }
            if let Some(s) = scale {
                tr.scale = Vec2::new(s[0], s[1]);
            }
            world.insert_component(target, tr)?;
            out.updated_ids.push(target);
        }
        ScenePatch::SetComponent {
            id,
            name,
            component,
            value,
        } => {
            let target = resolve_target(world, *id, name.as_deref())?;
            match component.as_str() {
                "meta" => {
                    let c: EntityMeta = serde_json::from_value(value.clone())?;
                    let mut rec = world
                        .get_record(target)
                        .ok_or_else(|| SceneError::Validation(format!("missing {target}")))?;
                    rec.meta = Some(c);
                    world.update_record(rec)?;
                }
                "transform" => {
                    world.insert_component(target, serde_json::from_value::<Transform2D>(value.clone())?)?;
                }
                "velocity" => {
                    world.insert_component(target, serde_json::from_value::<Velocity>(value.clone())?)?;
                }
                "collider" => {
                    world.insert_component(target, serde_json::from_value::<Collider2D>(value.clone())?)?;
                }
                "sprite" => {
                    world.insert_component(target, serde_json::from_value::<Sprite>(value.clone())?)?;
                }
                "tag" => {
                    world.insert_component(target, serde_json::from_value::<Tag>(value.clone())?)?;
                }
                "health" => {
                    world.insert_component(target, serde_json::from_value::<Health>(value.clone())?)?;
                }
                "lifetime" => {
                    world.insert_component(target, serde_json::from_value::<Lifetime>(value.clone())?)?;
                }
                "score" => {
                    world.insert_component(target, serde_json::from_value::<Score>(value.clone())?)?;
                }
                "stats" => {
                    world.insert_component(target, serde_json::from_value::<Stats>(value.clone())?)?;
                }
                "agent_brain" => {
                    world.insert_component(target, serde_json::from_value::<AgentBrain>(value.clone())?)?;
                }
                "sprite_anim" => {
                    world.insert_component(
                        target,
                        serde_json::from_value::<SpriteAnimation>(value.clone())?,
                    )?;
                }
                "tilemap" => {
                    world.insert_component(target, serde_json::from_value::<Tilemap2D>(value.clone())?)?;
                }
                "transform3d" => {
                    world.insert_component(target, serde_json::from_value::<Transform3D>(value.clone())?)?;
                }
                "mesh3d" => {
                    world.insert_component(target, serde_json::from_value::<Mesh3D>(value.clone())?)?;
                }
                "collider3d" => {
                    world.insert_component(target, serde_json::from_value::<Collider3D>(value.clone())?)?;
                }
                "velocity3d" => {
                    world.insert_component(target, serde_json::from_value::<Velocity3D>(value.clone())?)?;
                }
                "text2d" => {
                    world.insert_component(target, serde_json::from_value::<Text2D>(value.clone())?)?;
                }
                other => {
                    return Err(SceneError::Validation(format!(
                        "unknown component '{other}'"
                    )));
                }
            }
            out.updated_ids.push(target);
        }
        ScenePatch::RemoveComponent {
            id,
            name,
            component,
        } => {
            let target = resolve_target(world, *id, name.as_deref())?;
            match component.as_str() {
                "transform" => world.remove_component::<Transform2D>(target)?,
                "velocity" => world.remove_component::<Velocity>(target)?,
                "collider" => world.remove_component::<Collider2D>(target)?,
                "sprite" => world.remove_component::<Sprite>(target)?,
                "tag" => world.remove_component::<Tag>(target)?,
                "health" => world.remove_component::<Health>(target)?,
                "lifetime" => world.remove_component::<Lifetime>(target)?,
                "score" => world.remove_component::<Score>(target)?,
                "stats" => world.remove_component::<Stats>(target)?,
                "agent_brain" => world.remove_component::<AgentBrain>(target)?,
                "sprite_anim" => world.remove_component::<SpriteAnimation>(target)?,
                "tilemap" => world.remove_component::<Tilemap2D>(target)?,
                "transform3d" => world.remove_component::<Transform3D>(target)?,
                "mesh3d" => world.remove_component::<Mesh3D>(target)?,
                "collider3d" => world.remove_component::<Collider3D>(target)?,
                "velocity3d" => world.remove_component::<Velocity3D>(target)?,
                "text2d" => world.remove_component::<Text2D>(target)?,
                other => {
                    return Err(SceneError::Validation(format!(
                        "unknown component '{other}'"
                    )));
                }
            }
            out.updated_ids.push(target);
        }
        ScenePatch::SetGlobal { key, value } => {
            world.globals.insert(key.clone(), *value);
        }
    }

    Ok(out)
}

pub fn apply_patches(world: &mut WrenWorld, patches: &[ScenePatch]) -> Result<PatchResult, SceneError> {
    let mut agg = PatchResult::default();
    for patch in patches {
        let r = apply_patch(world, patch)?;
        agg.spawned_ids.extend(r.spawned_ids);
        agg.despawned_ids.extend(r.despawned_ids);
        agg.updated_ids.extend(r.updated_ids);
    }
    Ok(agg)
}
