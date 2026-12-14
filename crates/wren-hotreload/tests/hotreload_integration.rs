use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;
use wren_core::{StableId, Transform2D};
use wren_hotreload::HotReloadHost;
use wren_sim::{EntityRecord, WrenWorld};

fn write_plugin_source(crate_dir: &std::path::Path, delta_x: f32, broken: bool) {
    let body = if broken {
        r#"
use wren_hotreload::export_game_plugin;
use wren_sim::{InputFrame, WrenWorld};

fn step_game(world: &mut WrenWorld, _input: Option<&InputFrame>) {
    let _bad: i32 = "this_is_a_compile_error";
}

export_game_plugin!(step_game);
"#
        .to_string()
    } else {
        format!(
            r#"
use wren_core::Transform2D;
use wren_hotreload::export_game_plugin;
use wren_sim::{{InputFrame, WrenWorld}};

fn step_game(world: &mut WrenWorld, _input: Option<&InputFrame>) {{
    for id in world.all_ids() {{
        if let Some(mut tr) = world.get_component_mut::<Transform2D>(id) {{
            tr.position.x += {delta_x:.1}_f32;
        }}
    }}
}}

export_game_plugin!(step_game);
"#
        )
    };
    fs::write(crate_dir.join("src/lib.rs"), body).unwrap();
}

#[test]
fn build_step_error_recovery_and_hot_reload_preserve_state() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();

    let temp_pkg = TempDir::new().unwrap();
    let pkg_dir = temp_pkg.path();
    fs::create_dir_all(pkg_dir.join("src")).unwrap();

    let cargo_toml = format!(
        r#"[package]
name = "temp_hotreload_plugin"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
wren-core = {{ path = "{}/crates/wren-core" }}
wren-sim = {{ path = "{}/crates/wren-sim" }}
wren-hotreload = {{ path = "{}/crates/wren-hotreload" }}
"#,
        workspace_root.display(),
        workspace_root.display(),
        workspace_root.display(),
    );
    fs::write(pkg_dir.join("Cargo.toml"), cargo_toml).unwrap();

    // v1: move +1.0 per tick
    write_plugin_source(pkg_dir, 1.0, false);

    let shared_target = workspace_root.join("target");
    let mut host = HotReloadHost::new(pkg_dir.join("Cargo.toml"), None)
        .unwrap()
        .with_target_dir(shared_target);

    let res_v1 = host.build_and_reload().unwrap();
    assert!(res_v1.reloaded, "v1 build should succeed: {:?}", res_v1.errors);
    assert_eq!(res_v1.generation, 1);

    let mut world = WrenWorld::new(1, 1.0 / 60.0);
    let mut rec = EntityRecord::new(StableId::INVALID);
    rec.transform = Some(Transform2D::from_xy(0.0, 0.0));
    let id = world.spawn_record(rec);

    for _ in 0..10 {
        host.step_world(&mut world, None).unwrap();
    }
    assert_eq!(world.tick, 10);
    assert!((world.get_component::<Transform2D>(id).unwrap().position.x - 10.0).abs() < 1e-4);

    // Introduce deliberate syntax/type error -> must return structured diagnostics & keep v1 loaded
    write_plugin_source(pkg_dir, 5.0, true);
    let res_err = host.build_and_reload().unwrap();
    assert!(!res_err.reloaded);
    assert!(!res_err.errors.is_empty(), "expected structured compiler error");
    assert_eq!(host.generation(), 1);

    // Fix code to v2: move +5.0 per tick -> reload preserving state at tick 10!
    write_plugin_source(pkg_dir, 5.0, false);
    let res_v2 = host.build_and_reload().unwrap();
    assert!(res_v2.reloaded, "v2 build should succeed: {:?}", res_v2.errors);
    assert_eq!(res_v2.generation, 2);

    host.step_world(&mut world, None).unwrap();
    assert_eq!(world.tick, 11);
    assert!((world.get_component::<Transform2D>(id).unwrap().position.x - 15.0).abs() < 1e-4);
}
