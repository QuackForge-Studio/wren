pub use wren_ai as ai;
pub use wren_core as core;
pub use wren_scene as scene;
pub use wren_sim as sim;

#[cfg(feature = "render")]
pub use wren_render as render;

#[cfg(feature = "hotreload")]
pub use wren_hotreload as hotreload;

#[cfg(feature = "mcp")]
pub use wren_mcp as mcp;

pub mod prelude {
    pub use wren_ai::{
        ActionSpace, AgentAction, AgentController, AssertionRunner, HeuristicArenaBot,
        ObservationEncoder, PlaytestConfig, WorldAssertion, run_playtest,
    };
    pub use wren_core::{
        AudioEvent, AudioWaveform, Collider2D, ComponentRegistry, DeterministicRng, EntityMeta,
        Health, Lifetime, Mesh3D, MeshPrimitive, Score, Sprite, SpriteAnimation, SpriteShape,
        StableId, Stats, Tag, TileDef, Tilemap2D, Transform2D, Transform3D, Vec2, Vec3, Velocity,
    };
    pub use wren_scene::{SceneEntityDef, SceneFile, SceneFormat, ScenePatch, apply_patches};
    pub use wren_sim::{EntityRecord, InputFrame, ReplayLog, WorldSnapshot, WrenWorld};

    #[cfg(feature = "render")]
    pub use wren_render::{
        Camera2D, Camera3D, DebugOverlayConfig, HeadlessRenderer, RenderConfig,
    };
}

#[cfg(test)]
mod tests {
    use super::prelude::*;

    #[test]
    fn prelude_creates_and_steps_zero_gpu_world() {
        let mut world = WrenWorld::new(42, 1.0 / 60.0);
        let mut player = EntityRecord::new(StableId::INVALID);
        player.transform = Some(Transform2D::from_xy(0.0, 0.0));
        player.velocity = Some(Velocity::new(60.0, 0.0));
        let pid = world.spawn_record(player);
        world.step(None);
        let pos = world.get_component::<Transform2D>(pid).unwrap().position;
        assert!((pos.x - 1.0).abs() < 1e-4);
    }
}
