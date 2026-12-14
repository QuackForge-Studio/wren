use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use wren_core::StableId;

/// Deterministic simulation events emitted during a fixed-step tick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SimEvent {
    Collision {
        a: StableId,
        b: StableId,
        normal: [f32; 2],
        penetration: f32,
    },
    TriggerOverlap {
        a: StableId,
        b: StableId,
    },
    Collision3D {
        a: StableId,
        b: StableId,
        normal: [f32; 3],
        penetration: f32,
    },
    TriggerOverlap3D {
        a: StableId,
        b: StableId,
    },
    EntitySpawned {
        id: StableId,
        name: Option<String>,
    },
    EntityDespawned {
        id: StableId,
        reason: String,
    },
    Custom {
        name: String,
        source: Option<StableId>,
        target: Option<StableId>,
        value: f64,
    },
}
