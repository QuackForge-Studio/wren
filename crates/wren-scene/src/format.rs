use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use thiserror::Error;
use wren_core::{
    AgentBrain, Collider2D, Collider3D, EntityMeta, Health, Lifetime, Mesh3D, Score, Sprite,
    SpriteAnimation, StableId, Stats, Tag, Text2D, Tilemap2D, Transform2D, Transform3D, Velocity,
    Velocity3D,
};
use wren_sim::{EntityRecord, SimError, WrenWorld};

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SceneFormat {
    Json,
    Ron,
}

impl SceneFormat {
    pub fn detect_from_path(path: &Path) -> Self {
        match path.extension().and_then(|e| e.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("ron") => Self::Ron,
            _ => Self::Json,
        }
    }
}

#[derive(Debug, Error)]
pub enum SceneError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse/serialize error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("RON parse error: {0}")]
    RonDe(#[from] ron::error::SpannedError),
    #[error("RON serialize error: {0}")]
    RonSer(#[from] ron::Error),
    #[error("unknown prefab '{0}'")]
    UnknownPrefab(String),
    #[error("simulation error: {0}")]
    Sim(#[from] SimError),
    #[error("scene validation failed: {0}")]
    Validation(String),
}

/// Reusable component bundle for prefabs and scene entities.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EntityTemplate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity: Option<Velocity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider: Option<Collider2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<Sprite>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<Tag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<Health>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifetime: Option<Lifetime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<Score>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<Stats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_brain: Option<AgentBrain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite_anim: Option<SpriteAnimation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilemap: Option<Tilemap2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform3d: Option<Transform3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh3d: Option<Mesh3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider3d: Option<Collider3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity3d: Option<Velocity3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text2d: Option<Text2D>,
}

/// Declarative entity entry in a scene file, optionally inheriting from a named prefab.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SceneEntityDef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<StableId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefab: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity: Option<Velocity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider: Option<Collider2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<Sprite>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<Tag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<Health>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifetime: Option<Lifetime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<Score>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<Stats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_brain: Option<AgentBrain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite_anim: Option<SpriteAnimation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilemap: Option<Tilemap2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform3d: Option<Transform3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh3d: Option<Mesh3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider3d: Option<Collider3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity3d: Option<Velocity3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text2d: Option<Text2D>,
}

/// Text-first declarative scene file in JSON or RON.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SceneFile {
    #[serde(default = "default_version")]
    pub version: u32,
    pub name: String,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default = "default_dt")]
    pub dt: f32,
    #[serde(default)]
    pub arena_bounds: Option<[f32; 4]>,
    #[serde(default)]
    pub globals: BTreeMap<String, f64>,
    #[serde(default)]
    pub prefabs: BTreeMap<String, EntityTemplate>,
    #[serde(default)]
    pub entities: Vec<SceneEntityDef>,
}

fn default_version() -> u32 {
    1
}

fn default_seed() -> u64 {
    42
}

fn default_dt() -> f32 {
    1.0 / 60.0
}

impl SceneFile {
    pub fn from_str(content: &str, format: SceneFormat) -> Result<Self, SceneError> {
        match format {
            SceneFormat::Json => Ok(serde_json::from_str(content)?),
            SceneFormat::Ron => Ok(ron::from_str(content)?),
        }
    }

    pub fn to_string_pretty(&self, format: SceneFormat) -> Result<String, SceneError> {
        match format {
            SceneFormat::Json => Ok(serde_json::to_string_pretty(self)?),
            SceneFormat::Ron => {
                Ok(ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())?)
            }
        }
    }

    pub fn load_file(path: &Path) -> Result<Self, SceneError> {
        let content = fs::read_to_string(path)?;
        let format = SceneFormat::detect_from_path(path);
        Self::from_str(&content, format)
    }

    pub fn save_file(&self, path: &Path, format: Option<SceneFormat>) -> Result<(), SceneError> {
        let fmt = format.unwrap_or_else(|| SceneFormat::detect_from_path(path));
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let body = self.to_string_pretty(fmt)?;
        fs::write(path, body)?;
        Ok(())
    }

    /// Instantiates a fresh `WrenWorld` from this declarative scene, expanding prefabs deterministically.
    pub fn instantiate(&self) -> Result<WrenWorld, SceneError> {
        let report = crate::validate::validate_scene(self);
        if !report.is_valid() {
            return Err(SceneError::Validation(report.errors.join("; ")));
        }

        let mut world = WrenWorld::new(self.seed, self.dt);
        world.arena_bounds = self.arena_bounds;
        world.globals = self.globals.clone();

        for def in &self.entities {
            let base = match def.prefab.as_deref() {
                Some(prefab_name) => self
                    .prefabs
                    .get(prefab_name)
                    .cloned()
                    .ok_or_else(|| SceneError::UnknownPrefab(prefab_name.to_string()))?,
                None => EntityTemplate::default(),
            };

            let merged_tag = match (base.tag, def.tag.clone()) {
                (Some(mut t), Some(extra)) => {
                    for item in extra.tags {
                        t.insert(item);
                    }
                    Some(t)
                }
                (Some(t), None) => Some(t),
                (None, Some(t)) => Some(t),
                (None, None) => None,
            };

            let rec = EntityRecord {
                id: def.id.unwrap_or(StableId::INVALID),
                meta: if def.name.is_some() || def.prefab.is_some() {
                    Some(EntityMeta {
                        name: def.name.clone(),
                        prefab: def.prefab.clone(),
                    })
                } else {
                    None
                },
                transform: def.transform.clone().or(base.transform),
                velocity: def.velocity.clone().or(base.velocity),
                collider: def.collider.clone().or(base.collider),
                sprite: def.sprite.clone().or(base.sprite),
                tag: merged_tag,
                health: def.health.clone().or(base.health),
                lifetime: def.lifetime.clone().or(base.lifetime),
                score: def.score.clone().or(base.score),
                stats: def.stats.clone().or(base.stats),
                agent_brain: def.agent_brain.clone().or(base.agent_brain),
                sprite_anim: def.sprite_anim.clone().or(base.sprite_anim),
                tilemap: def.tilemap.clone().or(base.tilemap),
                transform3d: def.transform3d.clone().or(base.transform3d),
                mesh3d: def.mesh3d.clone().or(base.mesh3d),
                collider3d: def.collider3d.clone().or(base.collider3d),
                velocity3d: def.velocity3d.clone().or(base.velocity3d),
                text2d: def.text2d.clone().or(base.text2d),
            };

            if rec.id == StableId::INVALID {
                world.spawn_record(rec);
            } else {
                world.spawn_with_id(rec)?;
            }
        }

        Ok(world)
    }

    /// Exports the current `WrenWorld` state back into a declarative `SceneFile`.
    pub fn from_world(world: &WrenWorld, name: impl Into<String>) -> Self {
        let entities = world
            .all_ids()
            .into_iter()
            .filter_map(|id| world.get_record(id))
            .map(|r| SceneEntityDef {
                id: Some(r.id),
                name: r.meta.as_ref().and_then(|m| m.name.clone()),
                prefab: r.meta.as_ref().and_then(|m| m.prefab.clone()),
                transform: r.transform,
                velocity: r.velocity,
                collider: r.collider,
                sprite: r.sprite,
                tag: r.tag,
                health: r.health,
                lifetime: r.lifetime,
                score: r.score,
                stats: r.stats,
                agent_brain: r.agent_brain,
                sprite_anim: r.sprite_anim,
                tilemap: r.tilemap,
                transform3d: r.transform3d,
                mesh3d: r.mesh3d,
                collider3d: r.collider3d,
                velocity3d: r.velocity3d,
                text2d: r.text2d,
            })
            .collect();

        Self {
            version: 1,
            name: name.into(),
            seed: world.rng.seed(),
            dt: world.dt,
            arena_bounds: world.arena_bounds,
            globals: world.globals.clone(),
            prefabs: BTreeMap::new(),
            entities,
        }
    }
}
