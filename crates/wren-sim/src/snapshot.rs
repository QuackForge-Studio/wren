use crate::events::SimEvent;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wren_core::{
    AgentBrain, AudioEvent, Collider2D, Collider3D, EntityMeta, Health, Lifetime, Mesh3D,
    RngState, Score, Sprite, SpriteAnimation, StableId, Stats, Tag, Text2D, Tilemap2D,
    Transform2D, Transform3D, Velocity, Velocity3D, fnv1a64_hex,
};

/// Complete serializable representation of a single entity and all attached components.
/// Always keyed by `StableId`, never `hecs::Entity`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EntityRecord {
    pub id: StableId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<EntityMeta>,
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

impl EntityRecord {
    pub fn new(id: StableId) -> Self {
        Self {
            id,
            meta: None,
            transform: None,
            velocity: None,
            collider: None,
            sprite: None,
            tag: None,
            health: None,
            lifetime: None,
            score: None,
            stats: None,
            agent_brain: None,
            sprite_anim: None,
            tilemap: None,
            transform3d: None,
            mesh3d: None,
            collider3d: None,
            velocity3d: None,
            text2d: None,
        }
    }
}

/// Canonical, deterministic snapshot of an entire `WrenWorld`.
/// Sorted by `StableId` so serialization is bit-for-bit identical across runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorldSnapshot {
    pub version: u32,
    pub tick: u64,
    pub dt: f32,
    pub rng: RngState,
    pub next_id: u64,
    #[serde(default)]
    pub arena_bounds: Option<[f32; 4]>,
    #[serde(default)]
    pub globals: BTreeMap<String, f64>,
    pub entities: Vec<EntityRecord>,
    #[serde(default)]
    pub recent_events: Vec<SimEvent>,
    #[serde(default)]
    pub recent_audio_events: Vec<AudioEvent>,
}

impl WorldSnapshot {
    pub const CURRENT_VERSION: u32 = 1;

    pub fn to_canonical_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("WorldSnapshot serialization must never fail")
    }

    pub fn state_hash(&self) -> String {
        fnv1a64_hex(&self.to_canonical_bytes())
    }
}

/// Concise diff between two `WorldSnapshot`s for token-efficient AI inspection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SnapshotDiff {
    pub from_tick: u64,
    pub to_tick: u64,
    pub from_hash: String,
    pub to_hash: String,
    pub spawned: Vec<StableId>,
    pub despawned: Vec<StableId>,
    pub modified: Vec<EntityDelta>,
    pub changed_globals: BTreeMap<String, [Option<f64>; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EntityDelta {
    pub id: StableId,
    pub changed_fields: Vec<String>,
}

pub fn diff_snapshots(before: &WorldSnapshot, after: &WorldSnapshot) -> SnapshotDiff {
    let before_map: BTreeMap<StableId, &EntityRecord> =
        before.entities.iter().map(|e| (e.id, e)).collect();
    let after_map: BTreeMap<StableId, &EntityRecord> =
        after.entities.iter().map(|e| (e.id, e)).collect();

    let mut spawned = Vec::new();
    let mut despawned = Vec::new();
    let mut modified = Vec::new();

    for id in before_map.keys() {
        if !after_map.contains_key(id) {
            despawned.push(*id);
        }
    }

    for (id, after_rec) in &after_map {
        match before_map.get(id) {
            None => spawned.push(*id),
            Some(before_rec) => {
                let mut changed = Vec::new();
                if before_rec.meta != after_rec.meta {
                    changed.push("meta".to_string());
                }
                if before_rec.transform != after_rec.transform {
                    changed.push("transform".to_string());
                }
                if before_rec.velocity != after_rec.velocity {
                    changed.push("velocity".to_string());
                }
                if before_rec.collider != after_rec.collider {
                    changed.push("collider".to_string());
                }
                if before_rec.sprite != after_rec.sprite {
                    changed.push("sprite".to_string());
                }
                if before_rec.tag != after_rec.tag {
                    changed.push("tag".to_string());
                }
                if before_rec.health != after_rec.health {
                    changed.push("health".to_string());
                }
                if before_rec.lifetime != after_rec.lifetime {
                    changed.push("lifetime".to_string());
                }
                if before_rec.score != after_rec.score {
                    changed.push("score".to_string());
                }
                if before_rec.stats != after_rec.stats {
                    changed.push("stats".to_string());
                }
                if before_rec.agent_brain != after_rec.agent_brain {
                    changed.push("agent_brain".to_string());
                }
                if before_rec.sprite_anim != after_rec.sprite_anim {
                    changed.push("sprite_anim".to_string());
                }
                if before_rec.tilemap != after_rec.tilemap {
                    changed.push("tilemap".to_string());
                }
                if before_rec.transform3d != after_rec.transform3d {
                    changed.push("transform3d".to_string());
                }
                if before_rec.mesh3d != after_rec.mesh3d {
                    changed.push("mesh3d".to_string());
                }
                if before_rec.collider3d != after_rec.collider3d {
                    changed.push("collider3d".to_string());
                }
                if before_rec.velocity3d != after_rec.velocity3d {
                    changed.push("velocity3d".to_string());
                }
                if before_rec.text2d != after_rec.text2d {
                    changed.push("text2d".to_string());
                }
                if !changed.is_empty() {
                    modified.push(EntityDelta {
                        id: *id,
                        changed_fields: changed,
                    });
                }
            }
        }
    }

    let mut changed_globals = BTreeMap::new();
    for (k, v_before) in &before.globals {
        match after.globals.get(k) {
            Some(v_after) if (v_before - v_after).abs() <= f64::EPSILON => {}
            other => {
                changed_globals.insert(k.clone(), [Some(*v_before), other.copied()]);
            }
        }
    }
    for (k, v_after) in &after.globals {
        if !before.globals.contains_key(k) {
            changed_globals.insert(k.clone(), [None, Some(*v_after)]);
        }
    }

    SnapshotDiff {
        from_tick: before.tick,
        to_tick: after.tick,
        from_hash: before.state_hash(),
        to_hash: after.state_hash(),
        spawned,
        despawned,
        modified,
        changed_globals,
    }
}

/// In-memory named checkpoint bank for instant time-travel branching and rollback.
#[derive(Clone, Debug, Default)]
pub struct SnapshotStore {
    slots: BTreeMap<String, WorldSnapshot>,
}

impl SnapshotStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn save(&mut self, name: impl Into<String>, snapshot: WorldSnapshot) {
        self.slots.insert(name.into(), snapshot);
    }

    pub fn get(&self, name: &str) -> Option<&WorldSnapshot> {
        self.slots.get(name)
    }

    pub fn list(&self) -> Vec<(&str, u64, String)> {
        self.slots
            .iter()
            .map(|(k, v)| (k.as_str(), v.tick, v.state_hash()))
            .collect()
    }

    pub fn remove(&mut self, name: &str) -> Option<WorldSnapshot> {
        self.slots.remove(name)
    }
}
