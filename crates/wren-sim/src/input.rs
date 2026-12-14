use crate::snapshot::WorldSnapshot;
use crate::world::{SimError, WrenWorld};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;
use wren_core::StableId;

/// Deterministic per-entity input state for a single tick.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EntityInput {
    #[serde(default)]
    pub move_dir: [f32; 2],
    #[serde(default)]
    pub aim_dir: [f32; 2],
    #[serde(default)]
    pub actions: BTreeSet<String>,
}

/// Deterministic input frame for one tick, keyed by `StableId` or default player target.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InputFrame {
    pub tick: u64,
    #[serde(default)]
    pub entities: BTreeMap<StableId, EntityInput>,
    #[serde(default)]
    pub default_player: Option<EntityInput>,
}

impl InputFrame {
    pub fn for_entity(&self, id: StableId, is_default_player: bool) -> Option<&EntityInput> {
        self.entities
            .get(&id)
            .or_else(|| is_default_player.then_some(self.default_player.as_ref()).flatten())
    }
}

#[derive(Debug, Error)]
pub enum ReplayError {
    #[error("failed to restore initial snapshot: {0}")]
    SnapshotRestore(#[from] SimError),
    #[error("replay hash mismatch: expected {expected}, got {actual}")]
    HashMismatch { expected: String, actual: String },
}

/// Self-contained deterministic replay artifact from an initial snapshot + ordered input frames.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReplayLog {
    pub version: u32,
    pub seed: u64,
    pub dt: f32,
    pub initial_snapshot: WorldSnapshot,
    pub frames: BTreeMap<u64, InputFrame>,
    pub expected_final_tick: u64,
    pub expected_final_hash: String,
}

impl ReplayLog {
    pub fn verify_with_rule(
        &self,
        mut rule: impl FnMut(&mut WrenWorld, Option<&InputFrame>),
    ) -> Result<String, ReplayError> {
        let mut world = WrenWorld::new(self.seed, self.dt);
        world.restore(&self.initial_snapshot)?;
        while world.tick < self.expected_final_tick {
            let next_tick = world.tick + 1;
            let frame = self.frames.get(&next_tick);
            world.step_with_rule(frame, &mut rule);
        }
        let actual = world.state_hash();
        if actual != self.expected_final_hash {
            return Err(ReplayError::HashMismatch {
                expected: self.expected_final_hash.clone(),
                actual,
            });
        }
        Ok(actual)
    }
}
