use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use wren_sim::EntityInput;

/// Typed, schema-validated action emitted by a bot, RL policy, or async LLM controller.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentAction {
    #[serde(default)]
    pub move_dir: [f32; 2],
    #[serde(default)]
    pub aim_dir: [f32; 2],
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub secondary: bool,
    #[serde(default)]
    pub dash: bool,
}

impl AgentAction {
    pub fn normalized(mut self) -> Self {
        let len_sq = self.move_dir[0] * self.move_dir[0] + self.move_dir[1] * self.move_dir[1];
        if len_sq > 1.0 {
            let len = len_sq.sqrt();
            self.move_dir[0] /= len;
            self.move_dir[1] /= len;
        }
        let aim_sq = self.aim_dir[0] * self.aim_dir[0] + self.aim_dir[1] * self.aim_dir[1];
        if aim_sq > 1e-6 {
            let len = aim_sq.sqrt();
            self.aim_dir[0] /= len;
            self.aim_dir[1] /= len;
        }
        self
    }

    pub fn to_entity_input(&self) -> EntityInput {
        let norm = self.clone().normalized();
        let mut actions = BTreeSet::new();
        if norm.primary {
            actions.insert("primary".to_string());
        }
        if norm.secondary {
            actions.insert("secondary".to_string());
        }
        if norm.dash {
            actions.insert("dash".to_string());
        }
        EntityInput {
            move_dir: norm.move_dir,
            aim_dir: norm.aim_dir,
            actions,
        }
    }
}

pub struct ActionSpace;

impl ActionSpace {
    pub fn schema_json() -> Value {
        serde_json::to_value(schema_for!(AgentAction)).unwrap_or(Value::Null)
    }
}
