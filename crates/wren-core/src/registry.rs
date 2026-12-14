use crate::components::{
    AgentBrain, Collider2D, Collider3D, EntityMeta, Health, Lifetime, Mesh3D, Score, Sprite,
    SpriteAnimation, Stats, Tag, Text2D, Tilemap2D, Transform2D, Transform3D, Velocity, Velocity3D,
};
use schemars::schema::RootSchema;
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

type ValidatorFn = fn(&Value) -> Result<(), String>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ComponentSchemaInfo {
    pub name: String,
    pub description: String,
    pub schema: RootSchema,
}

struct RegisteredComponent {
    info: ComponentSchemaInfo,
    validator: ValidatorFn,
}

/// Registry of engine/gameplay components capable of emitting JSON Schemas and validating values.
pub struct ComponentRegistry {
    entries: BTreeMap<String, RegisteredComponent>,
}

impl Default for ComponentRegistry {
    fn default() -> Self {
        Self::default_builtin()
    }
}

impl ComponentRegistry {
    pub fn empty() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    pub fn default_builtin() -> Self {
        let mut reg = Self::empty();
        reg.register::<Transform2D>(
            "transform",
            "2D position, rotation (radians), and scale.",
        );
        reg.register::<Velocity>("velocity", "2D linear and angular velocity.");
        reg.register::<Collider2D>(
            "collider",
            "2D physics collider (AABB or Circle) with trigger/static/layer flags.",
        );
        reg.register::<Sprite>(
            "sprite",
            "2D renderable shape/sprite with RGBA color, size, shape, and z_order.",
        );
        reg.register::<Tag>(
            "tag",
            "Ordered set of semantic tags used for queries, filters, and game logic.",
        );
        reg.register::<EntityMeta>(
            "meta",
            "Optional human/agent-readable entity name and prefab source.",
        );
        reg.register::<Health>(
            "health",
            "Health pool (current, max) and post-damage invulnerability ticks.",
        );
        reg.register::<Lifetime>(
            "lifetime",
            "Remaining ticks before automatic deterministic despawn.",
        );
        reg.register::<Score>("score", "Integer score counter.");
        reg.register::<Stats>(
            "stats",
            "Deterministic key-value numeric properties for custom gameplay logic.",
        );
        reg.register::<AgentBrain>(
            "agent_brain",
            "AI/NPC behavior descriptor, team, sight radius, and cooldown ticks.",
        );
        reg.register::<SpriteAnimation>(
            "sprite_anim",
            "Deterministic frame-by-frame sprite sheet animation controller.",
        );
        reg.register::<Tilemap2D>(
            "tilemap",
            "2D grid tilemap with solid collision and palette definitions.",
        );
        reg.register::<Transform3D>(
            "transform3d",
            "3D position, Euler XYZ rotation (radians), and scale.",
        );
        reg.register::<Mesh3D>(
            "mesh3d",
            "3D procedural primitive or custom asset mesh with RGBA color and PBR metallic/roughness.",
        );
        reg.register::<Collider3D>(
            "collider3d",
            "3D physics collider (AABB or Sphere) with trigger/static/layer/mass flags.",
        );
        reg.register::<Velocity3D>(
            "velocity3d",
            "3D linear and Euler angular velocity.",
        );
        reg.register::<Text2D>(
            "text2d",
            "2D world-space bitmap text overlay rendered cleanly at Transform2D position.",
        );
        reg
    }

    pub fn register<T>(&mut self, name: impl Into<String>, description: impl Into<String>)
    where
        T: for<'de> Deserialize<'de> + JsonSchema,
    {
        let name = name.into();
        let schema = schema_for!(T);
        let validator: ValidatorFn = |val| {
            serde_json::from_value::<T>(val.clone())
                .map(|_| ())
                .map_err(|err| err.to_string())
        };
        self.entries.insert(
            name.clone(),
            RegisteredComponent {
                info: ComponentSchemaInfo {
                    name,
                    description: description.into(),
                    schema,
                },
                validator,
            },
        );
    }

    pub fn list_names(&self) -> Vec<&str> {
        self.entries.keys().map(String::as_str).collect()
    }

    pub fn get(&self, name: &str) -> Option<&ComponentSchemaInfo> {
        self.entries.get(name).map(|entry| &entry.info)
    }

    pub fn all_schemas(&self) -> BTreeMap<String, &ComponentSchemaInfo> {
        self.entries
            .iter()
            .map(|(k, v)| (k.clone(), &v.info))
            .collect()
    }

    pub fn all_schemas_json(&self) -> Value {
        let mut map = serde_json::Map::new();
        for (name, entry) in &self.entries {
            if let Ok(val) = serde_json::to_value(&entry.info) {
                map.insert(name.clone(), val);
            }
        }
        Value::Object(map)
    }

    pub fn validate_component_value(&self, name: &str, value: &Value) -> Result<(), String> {
        let Some(entry) = self.entries.get(name) else {
            return Err(format!("unknown component '{name}'"));
        };
        (entry.validator)(value)
    }
}
