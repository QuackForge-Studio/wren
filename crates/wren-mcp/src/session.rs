use std::path::PathBuf;
use wren_ai::{HeuristicArenaBot, ObservationEncoder};
use wren_core::ComponentRegistry;
use wren_hotreload::HotReloadHost;
use wren_render::{Camera2D, HeadlessRenderer};
use wren_sim::{InputFrame, SnapshotStore, WrenWorld};

/// Stateful simulation/render/hot-reload session owned by an MCP server instance.
pub struct McpSession {
    pub world: WrenWorld,
    pub snapshots: SnapshotStore,
    pub registry: ComponentRegistry,
    pub renderer: HeadlessRenderer,
    pub camera: Camera2D,
    pub encoder: ObservationEncoder,
    pub bot: HeuristicArenaBot,
    pub hotreload: Option<HotReloadHost>,
    pub active_scene_path: Option<PathBuf>,
    pub active_scene_name: String,
}

impl Default for McpSession {
    fn default() -> Self {
        Self::new()
    }
}

impl McpSession {
    pub fn new() -> Self {
        Self {
            world: WrenWorld::new(42, 1.0 / 60.0),
            snapshots: SnapshotStore::new(),
            registry: ComponentRegistry::default_builtin(),
            renderer: HeadlessRenderer::new(),
            camera: Camera2D::default(),
            encoder: ObservationEncoder::default(),
            bot: HeuristicArenaBot::new(),
            hotreload: None,
            active_scene_path: None,
            active_scene_name: "untitled".to_string(),
        }
    }

    pub fn step_once(&mut self, input: Option<&InputFrame>) -> Result<(), String> {
        if let Some(host) = &self.hotreload
            && host.is_loaded()
        {
            return host
                .step_world(&mut self.world, input)
                .map_err(|e| e.to_string());
        }
        self.world.step(input);
        Ok(())
    }
}
