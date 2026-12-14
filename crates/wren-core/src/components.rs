use glam::{Vec2, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// 2D spatial transform (position, rotation in radians, non-uniform scale).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Transform2D {
    #[schemars(with = "[f32; 2]")]
    pub position: Vec2,
    #[serde(default)]
    pub rotation: f32,
    #[schemars(with = "[f32; 2]")]
    #[serde(default = "default_scale")]
    pub scale: Vec2,
}

fn default_scale() -> Vec2 {
    Vec2::ONE
}

impl Default for Transform2D {
    fn default() -> Self {
        Self {
            position: Vec2::ZERO,
            rotation: 0.0,
            scale: Vec2::ONE,
        }
    }
}

impl Transform2D {
    pub fn from_xy(x: f32, y: f32) -> Self {
        Self {
            position: Vec2::new(x, y),
            rotation: 0.0,
            scale: Vec2::ONE,
        }
    }
}

/// 2D linear and angular velocity.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Velocity {
    #[schemars(with = "[f32; 2]")]
    pub linear: Vec2,
    #[serde(default)]
    pub angular: f32,
}

impl Velocity {
    pub fn new(vx: f32, vy: f32) -> Self {
        Self {
            linear: Vec2::new(vx, vy),
            angular: 0.0,
        }
    }
}

/// Collision shape primitive in 2D space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ColliderShape {
    Aabb {
        #[schemars(with = "[f32; 2]")]
        half_extents: Vec2,
    },
    Circle {
        radius: f32,
    },
}

/// 2D physics collider supporting solid resolution and non-blocking triggers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Collider2D {
    pub shape: ColliderShape,
    #[serde(default)]
    pub is_trigger: bool,
    #[serde(default)]
    pub is_static: bool,
    #[serde(default = "default_layer")]
    pub layer: u32,
    #[serde(default = "default_mask")]
    pub mask: u32,
    #[serde(default)]
    pub restitution: f32,
    #[serde(default)]
    pub friction: f32,
    #[serde(default = "default_mass")]
    pub mass: f32,
    #[serde(default)]
    pub linear_damping: f32,
    #[serde(default)]
    pub gravity_scale: f32,
}

fn default_mass() -> f32 {
    1.0
}

fn default_layer() -> u32 {
    1
}

fn default_mask() -> u32 {
    u32::MAX
}

impl Collider2D {
    pub fn aabb(half_w: f32, half_h: f32) -> Self {
        Self {
            shape: ColliderShape::Aabb {
                half_extents: Vec2::new(half_w, half_h),
            },
            is_trigger: false,
            is_static: false,
            layer: 1,
            mask: u32::MAX,
            restitution: 0.0,
            friction: 0.0,
            mass: 1.0,
            linear_damping: 0.0,
            gravity_scale: 0.0,
        }
    }

    pub fn circle(radius: f32) -> Self {
        Self {
            shape: ColliderShape::Circle { radius },
            is_trigger: false,
            is_static: false,
            layer: 1,
            mask: u32::MAX,
            restitution: 0.0,
            friction: 0.0,
            mass: 1.0,
            linear_damping: 0.0,
            gravity_scale: 0.0,
        }
    }

    pub fn with_static(mut self, is_static: bool) -> Self {
        self.is_static = is_static;
        self
    }

    pub fn with_trigger(mut self, is_trigger: bool) -> Self {
        self.is_trigger = is_trigger;
        self
    }

    pub fn with_mass(mut self, mass: f32) -> Self {
        self.mass = mass.max(0.001);
        self
    }

    pub fn with_damping(mut self, damping: f32) -> Self {
        self.linear_damping = damping.max(0.0);
        self
    }

    pub fn with_gravity_scale(mut self, scale: f32) -> Self {
        self.gravity_scale = scale;
        self
    }

    pub fn with_restitution(mut self, restitution: f32) -> Self {
        self.restitution = restitution.clamp(0.0, 1.0);
        self
    }

    pub fn with_friction(mut self, friction: f32) -> Self {
        self.friction = friction.max(0.0);
        self
    }
}

/// Built-in SDF vector primitive shapes rendered by `wren-render`.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SpriteShape {
    #[default]
    Rect,
    Circle,
    Diamond,
    Ring,
}

/// Renderable 2D sprite/quad component.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Sprite {
    pub color: [f32; 4],
    #[schemars(with = "[f32; 2]")]
    pub size: Vec2,
    #[serde(default)]
    pub z_order: i32,
    #[serde(default)]
    pub shape: SpriteShape,
    #[serde(default)]
    pub texture: Option<String>,
    #[serde(default)]
    pub uv_rect: Option<[f32; 4]>,
    #[serde(default = "default_visible")]
    pub visible: bool,
}

fn default_visible() -> bool {
    true
}

impl Default for Sprite {
    fn default() -> Self {
        Self {
            color: [1.0, 1.0, 1.0, 1.0],
            size: Vec2::new(32.0, 32.0),
            z_order: 0,
            shape: SpriteShape::Rect,
            texture: None,
            uv_rect: None,
            visible: true,
        }
    }
}

/// Deterministic ordered set of semantic string tags for filtering and rules.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Tag {
    pub tags: BTreeSet<String>,
}

impl Tag {
    pub fn from_slice(items: &[&str]) -> Self {
        Self {
            tags: items.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    pub fn has(&self, tag: &str) -> bool {
        self.tags.contains(tag)
    }

    pub fn insert(&mut self, tag: impl Into<String>) -> bool {
        self.tags.insert(tag.into())
    }
}

/// Optional human/agent-readable metadata for an entity.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EntityMeta {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub prefab: Option<String>,
}

/// Hit-point state with optional post-hit invulnerability window in ticks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Health {
    pub current: f32,
    pub max: f32,
    #[serde(default)]
    pub invuln_ticks: u32,
}

impl Health {
    pub fn new(max: f32) -> Self {
        Self {
            current: max,
            max,
            invuln_ticks: 0,
        }
    }
}

/// Countdown timer in ticks; entity is deterministically despawned when it reaches zero.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Lifetime {
    pub remaining_ticks: u32,
}

/// Integer score counter attached to players or teams.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Score {
    pub value: i64,
}

/// Generic deterministic key-value stats map for gameplay tuning/state without ABI changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Stats {
    pub values: BTreeMap<String, f64>,
}

/// Metadata driving built-in or external AI controllers for an entity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentBrain {
    pub kind: String,
    #[serde(default)]
    pub team: u8,
    #[serde(default = "default_sight_radius")]
    pub sight_radius: f32,
    #[serde(default)]
    pub cooldown_ticks: u32,
}

fn default_sight_radius() -> f32 {
    300.0
}

fn default_true() -> bool {
    true
}

fn default_scale3() -> Vec3 {
    Vec3::ONE
}

fn default_roughness() -> f32 {
    0.5
}

/// Frame-by-frame deterministic sprite sheet animation controller.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SpriteAnimation {
    pub columns: u32,
    pub rows: u32,
    pub frames: Vec<u32>,
    pub frame_ticks: u32,
    #[serde(default)]
    pub current_idx: usize,
    #[serde(default)]
    pub elapsed_ticks: u32,
    #[serde(default = "default_true")]
    pub looping: bool,
    #[serde(default = "default_true")]
    pub playing: bool,
}

impl SpriteAnimation {
    pub fn current_uv_rect(&self) -> Option<[f32; 4]> {
        if self.columns == 0 || self.rows == 0 || self.frames.is_empty() {
            return None;
        }
        let frame_id = self.frames[self.current_idx % self.frames.len()];
        let col = frame_id % self.columns;
        let row = (frame_id / self.columns) % self.rows;
        let cell_w = 1.0 / self.columns as f32;
        let cell_h = 1.0 / self.rows as f32;
        let u0 = col as f32 * cell_w;
        let v0 = row as f32 * cell_h;
        Some([u0, v0, u0 + cell_w, v0 + cell_h])
    }
}

/// Visual and physical definition for a palette entry in `Tilemap2D`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TileDef {
    pub color: [f32; 4],
    #[serde(default)]
    pub solid: bool,
    #[serde(default)]
    pub uv_rect: Option<[f32; 4]>,
    #[serde(default)]
    pub texture: Option<String>,
}

/// Deterministic 2D grid tilemap centered around the entity's `Transform2D::position`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Tilemap2D {
    pub tile_size: [f32; 2],
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub z_order: i32,
    pub tiles: Vec<u16>,
    #[serde(default)]
    pub palette: BTreeMap<u16, TileDef>,
}

impl Tilemap2D {
    pub fn tile_at(&self, col: u32, row: u32) -> Option<u16> {
        if col >= self.width || row >= self.height {
            return None;
        }
        let idx = (row as usize) * (self.width as usize) + (col as usize);
        self.tiles.get(idx).copied()
    }

    pub fn is_solid(&self, col: u32, row: u32) -> bool {
        self.tile_at(col, row)
            .and_then(|id| self.palette.get(&id))
            .map(|def| def.solid)
            .unwrap_or(false)
    }

    pub fn tile_world_center(&self, origin: Vec2, col: u32, row: u32) -> Vec2 {
        let total_w = self.width as f32 * self.tile_size[0];
        let total_h = self.height as f32 * self.tile_size[1];
        let x = origin.x - total_w * 0.5 + (col as f32 + 0.5) * self.tile_size[0];
        // Row 0 is top (+Y), row H-1 is bottom (-Y)
        let y = origin.y + total_h * 0.5 - (row as f32 + 0.5) * self.tile_size[1];
        Vec2::new(x, y)
    }
}

/// 3D spatial transform (position, Euler XYZ radians, non-uniform scale).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Transform3D {
    #[schemars(with = "[f32; 3]")]
    pub position: Vec3,
    #[schemars(with = "[f32; 3]")]
    #[serde(default)]
    pub rotation_euler: Vec3,
    #[schemars(with = "[f32; 3]")]
    #[serde(default = "default_scale3")]
    pub scale: Vec3,
}

impl Default for Transform3D {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation_euler: Vec3::ZERO,
            scale: Vec3::ONE,
        }
    }
}

/// Built-in procedural 3D primitives rendered by `wren-render`.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MeshPrimitive {
    #[default]
    Cube,
    Sphere,
    Plane,
    Cylinder,
}

/// Renderable 3D primitive or asset mesh component.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Mesh3D {
    #[serde(default)]
    pub primitive: MeshPrimitive,
    #[serde(default)]
    pub mesh_asset: Option<String>,
    #[serde(default)]
    pub texture: Option<String>,
    pub color: [f32; 4],
    #[serde(default)]
    pub metallic: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default = "default_true")]
    pub visible: bool,
}

impl Default for Mesh3D {
    fn default() -> Self {
        Self {
            primitive: MeshPrimitive::Cube,
            mesh_asset: None,
            texture: None,
            color: [0.85, 0.28, 0.15, 1.0],
            metallic: 0.0,
            roughness: 0.5,
            visible: true,
        }
    }
}

fn default_text_scale() -> u32 {
    2
}

/// Collision shape primitive in 3D space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ColliderShape3D {
    Aabb {
        #[schemars(with = "[f32; 3]")]
        half_extents: Vec3,
    },
    Sphere {
        radius: f32,
    },
}

/// 3D physics collider supporting solid resolution and non-blocking triggers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Collider3D {
    pub shape: ColliderShape3D,
    #[serde(default)]
    pub is_trigger: bool,
    #[serde(default)]
    pub is_static: bool,
    #[serde(default = "default_layer")]
    pub layer: u32,
    #[serde(default = "default_mask")]
    pub mask: u32,
    #[serde(default)]
    pub restitution: f32,
    #[serde(default = "default_mass")]
    pub mass: f32,
}

impl Collider3D {
    pub fn aabb(hx: f32, hy: f32, hz: f32) -> Self {
        Self {
            shape: ColliderShape3D::Aabb {
                half_extents: Vec3::new(hx, hy, hz),
            },
            is_trigger: false,
            is_static: false,
            layer: 1,
            mask: u32::MAX,
            restitution: 0.0,
            mass: 1.0,
        }
    }

    pub fn sphere(radius: f32) -> Self {
        Self {
            shape: ColliderShape3D::Sphere { radius },
            is_trigger: false,
            is_static: false,
            layer: 1,
            mask: u32::MAX,
            restitution: 0.0,
            mass: 1.0,
        }
    }

    pub fn with_static(mut self, is_static: bool) -> Self {
        self.is_static = is_static;
        self
    }

    pub fn with_trigger(mut self, is_trigger: bool) -> Self {
        self.is_trigger = is_trigger;
        self
    }

    pub fn with_mass(mut self, mass: f32) -> Self {
        self.mass = mass.max(0.001);
        self
    }

    pub fn with_restitution(mut self, restitution: f32) -> Self {
        self.restitution = restitution.clamp(0.0, 1.0);
        self
    }
}

/// 3D linear and Euler angular velocity.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Velocity3D {
    #[schemars(with = "[f32; 3]")]
    pub linear: Vec3,
    #[serde(default)]
    #[schemars(with = "[f32; 3]")]
    pub angular: Vec3,
}

impl Velocity3D {
    pub fn new(vx: f32, vy: f32, vz: f32) -> Self {
        Self {
            linear: Vec3::new(vx, vy, vz),
            angular: Vec3::ZERO,
        }
    }
}

/// World-space 2D bitmap text label rendered cleanly in both clean and debug passes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Text2D {
    pub content: String,
    pub color: [f32; 4],
    #[serde(default = "default_text_scale")]
    pub scale: u32,
    #[serde(default)]
    pub z_order: i32,
    #[serde(default = "default_true")]
    pub visible: bool,
}

impl Default for Text2D {
    fn default() -> Self {
        Self {
            content: String::new(),
            color: [1.0, 1.0, 1.0, 1.0],
            scale: 2,
            z_order: 10,
            visible: true,
        }
    }
}
