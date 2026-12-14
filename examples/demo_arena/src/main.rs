use demo_arena_logic::step_arena;
use std::collections::BTreeMap;
use std::path::PathBuf;
use wren_ai::{AgentController, HeuristicArenaBot, ObservationEncoder, PlaytestConfig, WorldAssertion, run_playtest};
use wren_core::StableId;
use wren_render::{
    Camera2D, DebugOverlayConfig, HeadlessRenderer, RenderConfig, WindowedAppConfig, run_windowed,
};
use wren_scene::SceneFile;
use wren_sim::InputFrame;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let headless = args.iter().any(|a| a == "--headless-demo");

    let base_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let scene_path = base_dir.join("scenes/arena.wren.json");
    let inv_path = base_dir.join("tests/invariants.json");

    let scene = SceneFile::load_file(&scene_path).expect("failed to load arena.wren.json");

    if headless {
        let mut world = scene.instantiate().expect("scene instantiate");
        let base_snap = world.snapshot();

        let encoder = ObservationEncoder::default();
        let mut bot = HeuristicArenaBot::new();
        let renderer = HeadlessRenderer::new();
        let cam = Camera2D::new(960, 600);
        let art_dir = base_dir.join("artifacts");

        for tick in 0..=180u64 {
            if tick == 0 || tick == 90 || tick == 180 {
                let clean_cfg = RenderConfig {
                    width: 960,
                    height: 600,
                    ..Default::default()
                };
                let debug_cfg = RenderConfig {
                    width: 960,
                    height: 600,
                    debug: DebugOverlayConfig::all_on(),
                    ..Default::default()
                };
                renderer
                    .render_to_png_file(
                        &world,
                        &cam,
                        &clean_cfg,
                        &art_dir.join(format!("demo_t{tick:03}_clean.png")),
                    )
                    .expect("write clean png");
                renderer
                    .render_to_png_file(
                        &world,
                        &cam,
                        &debug_cfg,
                        &art_dir.join(format!("demo_t{tick:03}_debug.png")),
                    )
                    .expect("write debug png");
            }

            if tick < 180 {
                let pid = world.find_by_name("player").unwrap_or(StableId(1));
                let input = encoder.encode(&world, pid).map(|obs| {
                    let ei = bot.decide(&obs).to_entity_input();
                    InputFrame {
                        tick: world.tick + 1,
                        entities: BTreeMap::from([(pid, ei.clone())]),
                        default_player: Some(ei),
                    }
                });
                world.step_with_rule(input.as_ref(), step_arena);
            }
        }

        let assertions: Vec<WorldAssertion> =
            serde_json::from_str(&std::fs::read_to_string(inv_path).unwrap()).unwrap();
        let cfg = PlaytestConfig {
            ticks: 300,
            seeds: vec![42, 1337, 2026],
            target_name: "player".to_string(),
            periodic_interval: 30,
            periodic_assertions: vec![WorldAssertion::NoNaNTransforms],
            final_assertions: assertions,
        };
        let mut playtest_bot = HeuristicArenaBot::new();
        let report = run_playtest(&base_snap, &cfg, &encoder, &mut playtest_bot, step_arena);
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
        assert!(report.passed, "demo_arena headless playtest failed");
        return;
    }

    let world = scene.instantiate().expect("scene instantiate");
    let encoder = ObservationEncoder::default();
    let mut bot = HeuristicArenaBot::new();

    let cfg = WindowedAppConfig {
        title: "Wren Demo Arena — Starlight Relay (WASD / Space / Shift / B=Bot / F5-F9 Snapshot)"
            .to_string(),
        ..Default::default()
    };

    run_windowed(
        cfg,
        world,
        Box::new(move |w, inp, use_bot| {
            let bot_inp = if use_bot {
                let pid = w.find_by_name("player").unwrap_or(StableId(1));
                encoder.encode(w, pid).map(|obs| {
                    let ei = bot.decide(&obs).to_entity_input();
                    InputFrame {
                        tick: w.tick + 1,
                        entities: BTreeMap::from([(pid, ei.clone())]),
                        default_player: Some(ei),
                    }
                })
            } else {
                None
            };
            let effective = bot_inp.as_ref().or(inp);
            w.step_with_rule(effective, step_arena);
        }),
    )
    .expect("windowed run failed");
}
