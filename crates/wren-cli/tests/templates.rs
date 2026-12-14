use wren_ai::{HeuristicArenaBot, ObservationEncoder, PlaytestConfig, WorldAssertion, run_playtest};
use wren_cli::scaffold::{VALID_TEMPLATES, create_project};
use wren_core::StableId;
use wren_render::{Camera2D, HeadlessRenderer, RenderConfig};
use wren_scene::SceneFile;

#[test]
fn all_five_starter_templates_scaffold_validate_simulate_and_render() {
    let renderer = HeadlessRenderer::new();

    for &tmpl in VALID_TEMPLATES {
        let dir = tempfile::tempdir().unwrap();
        let proj_dir = dir.path().join(format!("proj_{tmpl}"));
        create_project(&proj_dir, &format!("proj_{tmpl}"), tmpl)
            .unwrap_or_else(|e| panic!("failed to scaffold template {tmpl}: {e}"));

        let scene_path = proj_dir.join("scenes/main.wren.json");
        let inv_path = proj_dir.join("tests/invariants.json");
        assert!(proj_dir.join(".mcp.json").exists());
        assert!(proj_dir.join("AGENTS.md").exists());
        assert!(proj_dir.join("game_logic/src/lib.rs").exists());

        let scene = SceneFile::load_file(&scene_path).expect("scene load");
        let world = scene.instantiate().expect("scene instantiate");
        let assertions: Vec<WorldAssertion> =
            serde_json::from_str(&std::fs::read_to_string(&inv_path).unwrap()).unwrap();

        let cfg = PlaytestConfig {
            ticks: 120,
            seeds: vec![42, 99],
            target_name: "player".to_string(),
            periodic_interval: 30,
            periodic_assertions: vec![WorldAssertion::NoNaNTransforms],
            final_assertions: assertions,
        };
        let encoder = ObservationEncoder::default();
        let mut bot = HeuristicArenaBot::new();
        let report = run_playtest(&world.snapshot(), &cfg, &encoder, &mut bot, |w, inp| {
            if let Some(pid) = w.find_by_name("player")
                && let Some(ei) = inp.and_then(|f| f.for_entity(pid, true))
                && let Some(mut vel) = w.get_component_mut::<wren_core::Velocity>(pid)
            {
                vel.linear.x = ei.move_dir[0] * 140.0;
                vel.linear.y = ei.move_dir[1] * 140.0;
            }
        });
        assert!(report.passed, "template {tmpl} failed playtest: {report:?}");

        let png = renderer
            .render_to_png_bytes(
                &world,
                &Camera2D::new(320, 200),
                &RenderConfig {
                    width: 320,
                    height: 200,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");

        // Ensure StableId(1) or player is addressable
        assert!(
            world.find_by_name("player").is_some() || world.contains(StableId(1)),
            "template {tmpl} missing player"
        );
    }

    assert!(create_project(tempfile::tempdir().unwrap().path(), "bad", "nonexistent").is_err());
}
