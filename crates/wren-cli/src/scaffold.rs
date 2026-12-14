use serde_json::{Value, json};
use std::fs;
use std::path::Path;

pub const VALID_TEMPLATES: &[&str] = &["minimal", "arena", "survivor", "dungeon", "tower_defense"];

pub fn create_project(target_dir: &Path, name: &str, template: &str) -> Result<(), String> {
    if !VALID_TEMPLATES.contains(&template) {
        return Err(format!(
            "unknown template '{template}'. valid templates: {}",
            VALID_TEMPLATES.join(", ")
        ));
    }
    if target_dir.exists() {
        return Err(format!(
            "target directory '{}' already exists",
            target_dir.display()
        ));
    }
    fs::create_dir_all(target_dir.join("scenes")).map_err(|e| e.to_string())?;
    fs::create_dir_all(target_dir.join("tests")).map_err(|e| e.to_string())?;
    fs::create_dir_all(target_dir.join("game_logic/src")).map_err(|e| e.to_string())?;

    let (scene_json, invariants, plugin_rs) = match template {
        "minimal" => build_minimal_template(name),
        "arena" => build_arena_template(name),
        "survivor" => build_survivor_template(name),
        "dungeon" => build_dungeon_template(name),
        "tower_defense" => build_tower_defense_template(name),
        _ => unreachable!(),
    };

    fs::write(
        target_dir.join("scenes/main.wren.json"),
        serde_json::to_string_pretty(&scene_json).unwrap(),
    )
    .map_err(|e| e.to_string())?;

    fs::write(
        target_dir.join("tests/invariants.json"),
        serde_json::to_string_pretty(&invariants).unwrap(),
    )
    .map_err(|e| e.to_string())?;

    let plugin_toml = format!(
        r#"[package]
name = "{name}_logic"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
wren-core = "0.3"
wren-sim = "0.3"
wren-hotreload = "0.3"
"#
    );
    fs::write(target_dir.join("game_logic/Cargo.toml"), plugin_toml).map_err(|e| e.to_string())?;
    fs::write(target_dir.join("game_logic/src/lib.rs"), plugin_rs).map_err(|e| e.to_string())?;

    let mcp_json = json!({
        "mcpServers": {
            "wren": {
                "command": "wren",
                "args": ["mcp", "--scene", "scenes/main.wren.json", "--plugin-manifest", "game_logic/Cargo.toml"]
            }
        }
    });
    fs::write(
        target_dir.join(".mcp.json"),
        serde_json::to_string_pretty(&mcp_json).unwrap(),
    )
    .map_err(|e| e.to_string())?;

    let agents_md = format!(
        "# {name} ({template}) — Wren Project Guide\n\n\
         - Scene: `scenes/main.wren.json`\n\
         - Gameplay plugin (`cdylib`): `game_logic/src/lib.rs`\n\
         - Assertions: `tests/invariants.json`\n\n\
         ## Agent Workflow\n\
         1. `wren schema --kind all` to inspect component & patch schemas\n\
         2. `wren test scenes/main.wren.json --assertions tests/invariants.json --bot`\n\
         3. `wren screenshot scenes/main.wren.json --out frame.png --ticks 120 --bot --debug`\n"
    );
    fs::write(target_dir.join("AGENTS.md"), agents_md).map_err(|e| e.to_string())?;

    Ok(())
}

fn build_minimal_template(name: &str) -> (Value, Value, &'static str) {
    let scene = json!({
        "version": 1,
        "name": name,
        "seed": 42,
        "dt": 1.0 / 60.0,
        "arena_bounds": [-320.0, -200.0, 320.0, 200.0],
        "globals": {},
        "prefabs": {},
        "entities": [
            {
                "name": "player",
                "transform": { "position": [0.0, 0.0], "rotation": 0.0, "scale": [1.0, 1.0] },
                "velocity": { "linear": [0.0, 0.0], "angular": 0.0 },
                "collider": { "shape": { "kind": "circle", "radius": 16.0 } },
                "sprite": { "color": [0.85, 0.28, 0.15, 1.0], "size": [32.0, 32.0], "shape": "diamond", "z_order": 2 },
                "tag": { "tags": ["player"] },
                "health": { "current": 100.0, "max": 100.0 },
                "score": { "value": 0 }
            }
        ]
    });
    let inv = json!([
        { "kind": "entity_exists", "name": "player" },
        { "kind": "within_bounds", "name": "player", "bounds": [-320.0, -200.0, 320.0, 200.0] },
        { "kind": "no_nan_transforms" },
        { "kind": "health_above", "name": "player", "min_health": 1.0 }
    ]);
    (scene, inv, ARENA_PLUGIN_RS)
}

fn build_arena_template(name: &str) -> (Value, Value, &'static str) {
    let scene = json!({
        "version": 1,
        "name": name,
        "seed": 42,
        "dt": 1.0 / 60.0,
        "arena_bounds": [-360.0, -220.0, 360.0, 220.0],
        "globals": { "orbs_collected": 0.0, "player_speed": 180.0 },
        "prefabs": {
            "orb": {
                "collider": { "shape": { "kind": "circle", "radius": 10.0 }, "is_trigger": true },
                "sprite": { "color": [0.96, 0.72, 0.18, 1.0], "size": [20.0, 20.0], "shape": "circle", "z_order": 1 },
                "tag": { "tags": ["orb", "pickup"] }
            }
        },
        "entities": [
            {
                "name": "player",
                "transform": { "position": [-120.0, 0.0], "rotation": 0.0, "scale": [1.0, 1.0] },
                "velocity": { "linear": [0.0, 0.0], "angular": 0.0 },
                "collider": { "shape": { "kind": "circle", "radius": 15.0 } },
                "sprite": { "color": [0.85, 0.28, 0.15, 1.0], "size": [30.0, 30.0], "shape": "diamond", "z_order": 3 },
                "tag": { "tags": ["player"] },
                "health": { "current": 100.0, "max": 100.0 },
                "score": { "value": 0 }
            },
            {
                "name": "orb_0",
                "prefab": "orb",
                "transform": { "position": [80.0, 40.0], "rotation": 0.0, "scale": [1.0, 1.0] }
            },
            {
                "name": "orb_1",
                "prefab": "orb",
                "transform": { "position": [160.0, -80.0], "rotation": 0.0, "scale": [1.0, 1.0] }
            }
        ]
    });
    let inv = json!([
        { "kind": "entity_exists", "name": "player" },
        { "kind": "within_bounds", "name": "player", "bounds": [-360.0, -220.0, 360.0, 220.0] },
        { "kind": "no_nan_transforms" },
        { "kind": "health_above", "name": "player", "min_health": 1.0 }
    ]);
    (scene, inv, ARENA_PLUGIN_RS)
}

fn build_survivor_template(name: &str) -> (Value, Value, &'static str) {
    let scene = json!({
        "version": 1,
        "name": name,
        "seed": 101,
        "dt": 1.0 / 60.0,
        "arena_bounds": [-400.0, -260.0, 400.0, 260.0],
        "globals": { "player_speed": 170.0, "wave": 1.0, "kills": 0.0 },
        "prefabs": {
            "swarmer": {
                "velocity": { "linear": [0.0, 0.0], "angular": 1.2 },
                "collider": { "shape": { "kind": "circle", "radius": 11.0 } },
                "sprite": { "color": [0.09, 0.68, 0.62, 1.0], "size": [22.0, 22.0], "shape": "ring", "z_order": 2 },
                "tag": { "tags": ["enemy", "swarmer"] },
                "health": { "current": 40.0, "max": 40.0 },
                "agent_brain": { "kind": "swarmer", "team": 2, "sight_radius": 600.0 }
            },
            "xp_gem": {
                "collider": { "shape": { "kind": "circle", "radius": 8.0 }, "is_trigger": true },
                "sprite": { "color": [0.96, 0.72, 0.18, 1.0], "size": [14.0, 14.0], "shape": "diamond", "z_order": 1 },
                "tag": { "tags": ["orb", "xp_gem"] }
            }
        },
        "entities": [
            {
                "name": "player",
                "transform": { "position": [0.0, 0.0], "rotation": 0.0, "scale": [1.0, 1.0] },
                "velocity": { "linear": [0.0, 0.0], "angular": 0.0 },
                "collider": { "shape": { "kind": "circle", "radius": 15.0 } },
                "sprite": { "color": [0.90, 0.24, 0.11, 1.0], "size": [30.0, 30.0], "shape": "diamond", "z_order": 4 },
                "tag": { "tags": ["player"] },
                "health": { "current": 100.0, "max": 100.0 },
                "score": { "value": 0 },
                "agent_brain": { "kind": "survivor_hero", "team": 1, "sight_radius": 450.0 }
            },
            { "name": "swarmer_0", "prefab": "swarmer", "transform": { "position": [-260.0, 150.0] } },
            { "name": "swarmer_1", "prefab": "swarmer", "transform": { "position": [270.0, -140.0] } },
            { "name": "swarmer_2", "prefab": "swarmer", "transform": { "position": [240.0, 170.0] } },
            { "name": "xp_0", "prefab": "xp_gem", "transform": { "position": [75.0, 30.0] } },
            { "name": "xp_1", "prefab": "xp_gem", "transform": { "position": [-85.0, -45.0] } }
        ]
    });
    let inv = json!([
        { "kind": "entity_exists", "name": "player" },
        { "kind": "within_bounds", "name": "player", "bounds": [-400.0, -260.0, 400.0, 260.0] },
        { "kind": "no_nan_transforms" },
        { "kind": "health_above", "name": "player", "min_health": 1.0 }
    ]);
    (scene, inv, SURVIVOR_PLUGIN_RS)
}

fn build_dungeon_template(name: &str) -> (Value, Value, &'static str) {
    // 9x7 walled dungeon room using Tilemap2D (1 = solid stone wall, 0 = floor)
    let tiles = vec![
        1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 0, 0, 0, 1, 0, 0, 0, 1,
        1, 0, 0, 0, 0, 0, 0, 0, 1,
        1, 0, 0, 1, 0, 1, 0, 0, 1,
        1, 0, 0, 0, 0, 0, 0, 0, 1,
        1, 0, 0, 0, 1, 0, 0, 0, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1,
    ];
    let scene = json!({
        "version": 1,
        "name": name,
        "seed": 77,
        "dt": 1.0 / 60.0,
        "arena_bounds": [-270.0, -210.0, 270.0, 210.0],
        "globals": { "player_speed": 150.0, "relics_found": 0.0 },
        "prefabs": {
            "relic": {
                "collider": { "shape": { "kind": "circle", "radius": 10.0 }, "is_trigger": true },
                "sprite": { "color": [0.96, 0.72, 0.18, 1.0], "size": [18.0, 18.0], "shape": "circle", "z_order": 2 },
                "tag": { "tags": ["orb", "relic"] }
            },
            "guardian": {
                "velocity": { "linear": [0.0, 55.0], "angular": 0.0 },
                "collider": { "shape": { "kind": "circle", "radius": 12.0 } },
                "sprite": { "color": [0.09, 0.68, 0.62, 1.0], "size": [24.0, 24.0], "shape": "ring", "z_order": 3 },
                "tag": { "tags": ["enemy", "guardian"] },
                "health": { "current": 60.0, "max": 60.0 }
            }
        },
        "entities": [
            {
                "name": "dungeon_grid",
                "transform": { "position": [0.0, 0.0] },
                "tilemap": {
                    "tile_size": [60.0, 60.0],
                    "width": 9,
                    "height": 7,
                    "z_order": 0,
                    "tiles": tiles,
                    "palette": {
                        "1": { "color": [0.22, 0.25, 0.31, 1.0], "solid": true }
                    }
                }
            },
            {
                "name": "player",
                "transform": { "position": [-150.0, 0.0] },
                "velocity": { "linear": [0.0, 0.0] },
                "collider": { "shape": { "kind": "circle", "radius": 14.0 } },
                "sprite": { "color": [0.90, 0.24, 0.11, 1.0], "size": [28.0, 28.0], "shape": "diamond", "z_order": 4 },
                "tag": { "tags": ["player"] },
                "health": { "current": 100.0, "max": 100.0 },
                "score": { "value": 0 }
            },
            { "name": "relic_east", "prefab": "relic", "transform": { "position": [150.0, 60.0] } },
            { "name": "relic_south", "prefab": "relic", "transform": { "position": [90.0, -90.0] } },
            { "name": "guardian_hall", "prefab": "guardian", "transform": { "position": [0.0, 0.0] } }
        ]
    });
    let inv = json!([
        { "kind": "entity_exists", "name": "player" },
        { "kind": "entity_exists", "name": "dungeon_grid" },
        { "kind": "within_bounds", "name": "player", "bounds": [-270.0, -210.0, 270.0, 210.0] },
        { "kind": "no_nan_transforms" },
        { "kind": "health_above", "name": "player", "min_health": 1.0 }
    ]);
    (scene, inv, DUNGEON_PLUGIN_RS)
}

fn build_tower_defense_template(name: &str) -> (Value, Value, &'static str) {
    let scene = json!({
        "version": 1,
        "name": name,
        "seed": 2026,
        "dt": 1.0 / 60.0,
        "arena_bounds": [-400.0, -240.0, 400.0, 240.0],
        "globals": { "gold": 100.0, "creeps_cleared": 0.0 },
        "prefabs": {
            "turret": {
                "collider": { "shape": { "kind": "aabb", "half_extents": [16.0, 16.0] }, "is_static": true },
                "sprite": { "color": [0.09, 0.68, 0.62, 1.0], "size": [32.0, 32.0], "shape": "rect", "z_order": 3 },
                "tag": { "tags": ["turret"] },
                "agent_brain": { "kind": "auto_turret", "team": 1, "sight_radius": 240.0 }
            },
            "creep": {
                "velocity": { "linear": [65.0, 0.0], "angular": 0.0 },
                "collider": { "shape": { "kind": "circle", "radius": 11.0 } },
                "sprite": { "color": [0.96, 0.72, 0.18, 1.0], "size": [22.0, 22.0], "shape": "circle", "z_order": 2 },
                "tag": { "tags": ["enemy", "creep"] },
                "health": { "current": 45.0, "max": 45.0 }
            }
        },
        "entities": [
            {
                "name": "player",
                "transform": { "position": [320.0, 0.0] },
                "collider": { "shape": { "kind": "aabb", "half_extents": [24.0, 24.0] }, "is_static": true },
                "sprite": { "color": [0.90, 0.24, 0.11, 1.0], "size": [48.0, 48.0], "shape": "diamond", "z_order": 3 },
                "tag": { "tags": ["player", "base"] },
                "health": { "current": 100.0, "max": 100.0 },
                "score": { "value": 0 }
            },
            { "name": "turret_west", "prefab": "turret", "transform": { "position": [-80.0, 70.0] } },
            { "name": "turret_east", "prefab": "turret", "transform": { "position": [110.0, -70.0] } },
            { "name": "creep_0", "prefab": "creep", "transform": { "position": [-320.0, 0.0] } },
            { "name": "creep_1", "prefab": "creep", "transform": { "position": [-240.0, 15.0] } }
        ]
    });
    let inv = json!([
        { "kind": "entity_exists", "name": "player" },
        { "kind": "within_bounds", "name": "player", "bounds": [-400.0, -240.0, 400.0, 240.0] },
        { "kind": "no_nan_transforms" },
        { "kind": "health_above", "name": "player", "min_health": 1.0 }
    ]);
    (scene, inv, TOWER_DEFENSE_PLUGIN_RS)
}

const ARENA_PLUGIN_RS: &str = r#"use wren_core::{Transform2D, Velocity};
use wren_hotreload::export_game_plugin;
use wren_sim::{InputFrame, WrenWorld};

pub fn step_game(world: &mut WrenWorld, input: Option<&InputFrame>) {
    if let Some(pid) = world.find_by_name("player") {
        let speed = world.globals.get("player_speed").copied().unwrap_or(180.0) as f32;
        if let Some(ei) = input.and_then(|f| f.for_entity(pid, true))
            && let Some(mut vel) = world.get_component_mut::<Velocity>(pid)
        {
            vel.linear.x = ei.move_dir[0] * speed;
            vel.linear.y = ei.move_dir[1] * speed;
        }
        if let Some(tr) = world.get_component::<Transform2D>(pid) {
            let _ = tr.position;
        }
    }
}

export_game_plugin!(step_game);
"#;

const SURVIVOR_PLUGIN_RS: &str = r#"use glam::Vec2;
use wren_core::{Health, Score, Transform2D, Velocity};
use wren_hotreload::export_game_plugin;
use wren_sim::{InputFrame, WrenWorld};

pub fn step_game(world: &mut WrenWorld, input: Option<&InputFrame>) {
    let Some(pid) = world.find_by_name("player") else { return };
    let ppos = world.get_component::<Transform2D>(pid).map(|t| t.position).unwrap_or(Vec2::ZERO);
    let speed = world.globals.get("player_speed").copied().unwrap_or(170.0) as f32;

    if let Some(ei) = input.and_then(|f| f.for_entity(pid, true))
        && let Some(mut vel) = world.get_component_mut::<Velocity>(pid)
    {
        let d = Vec2::new(ei.move_dir[0], ei.move_dir[1]);
        vel.linear = if d.length_squared() > 1e-4 { d.normalize() * speed } else { Vec2::ZERO };
    }

    for eid in world.entities_with_tag("swarmer") {
        let epos = world.get_component::<Transform2D>(eid).map(|t| t.position).unwrap_or(Vec2::ZERO);
        let dir = (ppos - epos).normalize_or_zero();
        if let Some(mut vel) = world.get_component_mut::<Velocity>(eid) {
            vel.linear = dir * 68.0;
        }
        if world.tick.is_multiple_of(30) && (ppos - epos).length() < 160.0 {
            if let Some(mut hp) = world.get_component_mut::<Health>(eid) {
                hp.current -= 20.0;
                if hp.current <= 0.0 {
                    hp.current = hp.max;
                    let rx = world.rng.range_f32(-340.0, 340.0);
                    let ry = world.rng.range_f32(-210.0, 210.0);
                    let _ = world.set_position(eid, Vec2::new(rx, ry));
                    if let Some(mut sc) = world.get_component_mut::<Score>(pid) {
                        sc.value += 50;
                    }
                    *world.globals.entry("kills".to_string()).or_insert(0.0) += 1.0;
                }
            }
        }
    }
}

export_game_plugin!(step_game);
"#;

const DUNGEON_PLUGIN_RS: &str = r#"use glam::Vec2;
use wren_core::{Score, Transform2D, Velocity};
use wren_hotreload::export_game_plugin;
use wren_sim::{InputFrame, WrenWorld};

pub fn step_game(world: &mut WrenWorld, input: Option<&InputFrame>) {
    let Some(pid) = world.find_by_name("player") else { return };
    let speed = world.globals.get("player_speed").copied().unwrap_or(150.0) as f32;
    if let Some(ei) = input.and_then(|f| f.for_entity(pid, true))
        && let Some(mut vel) = world.get_component_mut::<Velocity>(pid)
    {
        vel.linear = Vec2::new(ei.move_dir[0], ei.move_dir[1]) * speed;
    }

    let ppos = world.get_component::<Transform2D>(pid).map(|t| t.position).unwrap_or(Vec2::ZERO);
    for rid in world.entities_with_tag("relic") {
        if let Some(rtr) = world.get_component::<Transform2D>(rid)
            && (ppos - rtr.position).length() < 26.0
        {
            if let Some(mut sc) = world.get_component_mut::<Score>(pid) {
                sc.value += 100;
            }
            *world.globals.entry("relics_found".to_string()).or_insert(0.0) += 1.0;
            let _ = world.set_position(rid, Vec2::new(world.rng.range_f32(-160.0, 160.0), world.rng.range_f32(-120.0, 120.0)));
        }
    }
}

export_game_plugin!(step_game);
"#;

const TOWER_DEFENSE_PLUGIN_RS: &str = r#"use glam::Vec2;
use wren_core::{AgentBrain, Collider2D, Health, Lifetime, Score, Sprite, SpriteShape, StableId, Tag, Transform2D, Velocity};
use wren_hotreload::export_game_plugin;
use wren_sim::{EntityRecord, InputFrame, WrenWorld};

pub fn step_game(world: &mut WrenWorld, _input: Option<&InputFrame>) {
    let creeps = world.entities_with_tag("creep");
    for tid in world.entities_with_tag("turret") {
        let tpos = world.get_component::<Transform2D>(tid).map(|t| t.position).unwrap_or(Vec2::ZERO);
        let ready = world.get_component::<AgentBrain>(tid).map(|b| b.cooldown_ticks == 0).unwrap_or(false);
        if !ready { continue; }
        if let Some(cid) = creeps.first().copied()
            && let Some(cpos) = world.get_component::<Transform2D>(cid).map(|t| t.position)
        {
            let dir = (cpos - tpos).normalize_or_zero();
            let mut bolt = EntityRecord::new(StableId::INVALID);
            bolt.transform = Some(Transform2D::from_xy(tpos.x, tpos.y));
            bolt.velocity = Some(Velocity::new(dir.x * 320.0, dir.y * 320.0));
            bolt.collider = Some(Collider2D::circle(5.0).with_trigger(true));
            bolt.sprite = Some(Sprite { color: [0.98, 0.45, 0.25, 1.0], size: Vec2::new(10.0, 10.0), shape: SpriteShape::Circle, ..Default::default() });
            bolt.tag = Some(Tag::from_slice(&["bolt"]));
            bolt.lifetime = Some(Lifetime { remaining_ticks: 40 });
            world.spawn_record(bolt);
            if let Some(mut b) = world.get_component_mut::<AgentBrain>(tid) { b.cooldown_ticks = 25; }
        }
    }

    for bid in world.entities_with_tag("bolt") {
        let bpos = world.get_component::<Transform2D>(bid).map(|t| t.position).unwrap_or(Vec2::ZERO);
        for &cid in &creeps {
            let cpos = world.get_component::<Transform2D>(cid).map(|t| t.position).unwrap_or(Vec2::ZERO);
            if (bpos - cpos).length() < 18.0 {
                world.despawn(bid);
                if let Some(mut hp) = world.get_component_mut::<Health>(cid) {
                    hp.current -= 25.0;
                    if hp.current <= 0.0 {
                        hp.current = hp.max;
                        let _ = world.set_position(cid, Vec2::new(-320.0, world.rng.range_f32(-60.0, 60.0)));
                        if let Some(pid) = world.find_by_name("player")
                            && let Some(mut sc) = world.get_component_mut::<Score>(pid)
                        {
                            sc.value += 50;
                        }
                        *world.globals.entry("creeps_cleared".to_string()).or_insert(0.0) += 1.0;
                    }
                }
                break;
            }
        }
    }
}

export_game_plugin!(step_game);
"#;
