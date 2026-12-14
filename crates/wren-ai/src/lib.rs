pub mod action;
pub mod assertions;
pub mod controller;
pub mod observation;
pub mod playtest;

pub use action::{ActionSpace, AgentAction};
pub use assertions::{AssertionOutcome, AssertionReport, AssertionRunner, CompareOp, WorldAssertion};
pub use controller::{
    AgentController, AsyncAgentBridge, HeuristicArenaBot, IpcAgentController, ScriptedController,
};
pub use observation::{AgentObservation, NearbyEntityObs, ObservationEncoder, RaySensorObs};
pub use playtest::{EpisodeSummary, PlaytestConfig, PlaytestReport, run_playtest};

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;
    use std::io::{Cursor, Read, Write};
    use wren_core::{Collider2D, EntityMeta, Health, Score, Sprite, SpriteShape, StableId, Tag, Transform2D, Velocity};
    use wren_sim::{EntityRecord, InputFrame, SimEvent, WrenWorld};

    fn sample_arena_step(world: &mut WrenWorld, input: Option<&InputFrame>) {
        if let Some(pid) = world.find_by_name("player") {
            let speed = 170.0;
            if let Some(ei) = input.and_then(|f| f.for_entity(pid, true)) {
                let dir = Vec2::new(ei.move_dir[0], ei.move_dir[1]);
                let norm = if dir.length_squared() > 1e-4 {
                    dir.normalize()
                } else {
                    Vec2::ZERO
                };
                if let Some(mut vel) = world.get_component_mut::<Velocity>(pid) {
                    vel.linear = norm * speed;
                }
            }
        }

        // Move enemy toward player gently
        if let Some(pid) = world.find_by_name("player") {
            let ppos = world.get_component::<Transform2D>(pid).unwrap().position;
            for eid in world.entities_with_tag("enemy") {
                let epos = world.get_component::<Transform2D>(eid).unwrap().position;
                let dir = (ppos - epos).normalize_or_zero();
                if let Some(mut vel) = world.get_component_mut::<Velocity>(eid) {
                    vel.linear = dir * 65.0;
                }
            }
        }

        // Collect orbs on proximity
        if let Some(pid) = world.find_by_name("player") {
            let ppos = world.get_component::<Transform2D>(pid).unwrap().position;
            let mut collected = Vec::new();
            for oid in world.entities_with_tag("orb") {
                let opos = world.get_component::<Transform2D>(oid).unwrap().position;
                if (ppos - opos).length() < 28.0 {
                    collected.push(oid);
                }
            }
            for oid in collected {
                if let Some(mut score) = world.get_component_mut::<Score>(pid) {
                    score.value += 100;
                }
                let nx = world.rng.range_f32(-180.0, 180.0);
                let ny = world.rng.range_f32(-120.0, 120.0);
                let _ = world.set_position(oid, Vec2::new(nx, ny));
                world.push_event(SimEvent::Custom {
                    name: "orb_collected".to_string(),
                    source: Some(pid),
                    target: Some(oid),
                    value: 100.0,
                });
            }
        }
    }

    fn build_sample_world() -> WrenWorld {
        let mut world = WrenWorld::new(42, 1.0 / 60.0);
        world.arena_bounds = Some([-220.0, -150.0, 220.0, 150.0]);

        let mut player = EntityRecord::new(StableId::INVALID);
        player.meta = Some(EntityMeta {
            name: Some("player".to_string()),
            prefab: None,
        });
        player.transform = Some(Transform2D::from_xy(-80.0, 0.0));
        player.velocity = Some(Velocity::default());
        player.collider = Some(Collider2D::circle(14.0));
        player.sprite = Some(Sprite {
            shape: SpriteShape::Diamond,
            ..Default::default()
        });
        player.tag = Some(Tag::from_slice(&["player"]));
        player.health = Some(Health::new(100.0));
        player.score = Some(Score::default());
        world.spawn_record(player);

        let mut orb = EntityRecord::new(StableId::INVALID);
        orb.meta = Some(EntityMeta {
            name: Some("orb_0".to_string()),
            prefab: None,
        });
        orb.transform = Some(Transform2D::from_xy(60.0, 20.0));
        orb.collider = Some(Collider2D::circle(10.0).with_trigger(true));
        orb.tag = Some(Tag::from_slice(&["orb", "pickup"]));
        world.spawn_record(orb);

        let mut enemy = EntityRecord::new(StableId::INVALID);
        enemy.meta = Some(EntityMeta {
            name: Some("sentinel_0".to_string()),
            prefab: None,
        });
        enemy.transform = Some(Transform2D::from_xy(150.0, -70.0));
        enemy.velocity = Some(Velocity::default());
        enemy.collider = Some(Collider2D::circle(12.0));
        enemy.tag = Some(Tag::from_slice(&["enemy", "sentinel"]));
        world.spawn_record(enemy);

        world
    }

    #[test]
    fn heuristic_bot_plays_300_ticks_and_passes_invariants() {
        let world = build_sample_world();
        let snap = world.snapshot();
        let encoder = ObservationEncoder::default();
        let mut bot = HeuristicArenaBot::new();

        let cfg = PlaytestConfig {
            ticks: 300,
            seeds: vec![42, 1337],
            target_name: "player".to_string(),
            periodic_interval: 30,
            periodic_assertions: vec![
                WorldAssertion::EntityExists {
                    id: None,
                    name: Some("player".to_string()),
                },
                WorldAssertion::WithinBounds {
                    id: None,
                    name: Some("player".to_string()),
                    bounds: [-220.0, -150.0, 220.0, 150.0],
                },
                WorldAssertion::NoNaNTransforms,
            ],
            final_assertions: vec![
                WorldAssertion::ScoreAtLeast {
                    id: None,
                    name: Some("player".to_string()),
                    min_score: 100,
                },
                WorldAssertion::HealthAbove {
                    id: None,
                    name: Some("player".to_string()),
                    min_health: 1.0,
                },
            ],
        };

        let report = run_playtest(&snap, &cfg, &encoder, &mut bot, sample_arena_step);
        assert!(report.passed, "playtest failed: {report:?}");

        // Verify tensor encoding dimension consistency
        let obs = encoder.encode(&world, world.find_by_name("player").unwrap()).unwrap();
        let tensor = encoder.encode_tensor(&obs);
        assert_eq!(tensor.len(), 11 + encoder.ray_count);
    }

    #[test]
    fn async_bridge_and_ipc_controllers_work_without_blocking() {
        let world = build_sample_world();
        let encoder = ObservationEncoder::default();
        let pid = world.find_by_name("player").unwrap();
        let obs = encoder.encode(&world, pid).unwrap();

        let mut bridge = AsyncAgentBridge::spawn("mock_llm", |o| AgentAction {
            move_dir: [1.0, 0.0],
            aim_dir: [1.0, 0.0],
            primary: o.tick > 0,
            secondary: false,
            dash: false,
        });
        let _ = bridge.decide(&obs);
        std::thread::sleep(std::time::Duration::from_millis(15));
        let act = bridge.decide(&obs);
        assert!((act.move_dir[0] - 1.0).abs() < 1e-4 || act.move_dir == [0.0, 0.0]);

        // In-memory stream test for IpcAgentController
        let resp_json = format!("{}\n", serde_json::to_string(&AgentAction {
            move_dir: [0.0, 1.0],
            aim_dir: [0.0, 1.0],
            primary: true,
            secondary: false,
            dash: false,
        }).unwrap());
        struct Sink;
        impl Write for Sink {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let reader: Box<dyn Read + Send> = Box::new(Cursor::new(resp_json.into_bytes()));
        let mut ipc = IpcAgentController::from_streams("test_ipc", Box::new(Sink), reader);
        let ipc_act = ipc.decide(&obs);
        assert!(ipc_act.primary);
        assert!((ipc_act.move_dir[1] - 1.0).abs() < 1e-4);
    }
}
