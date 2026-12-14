use crate::protocol::mcp_text_result;
use crate::session::McpSession;
use base64::Engine as _;
use glam::Vec2;
use schemars::schema_for;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use wren_ai::{
    ActionSpace, AgentController, AssertionRunner, HeuristicArenaBot, PlaytestConfig,
    WorldAssertion, run_playtest,
};
use wren_core::{
    EntityMeta, Health, Score, StableId, Tag, Transform2D, Transform3D, Velocity,
};
use wren_hotreload::HotReloadHost;
use wren_render::{Camera3D, DebugOverlayConfig, RenderConfig};
use wren_scene::{SceneFile, SceneFormat, ScenePatch, apply_patches};
use wren_sim::{EntityRecord, InputFrame, diff_snapshots, entities_in_radius};

pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "schema_list",
            "description": "List JSON Schemas for Wren components, scene files, scene patches, actions, or assertions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["all", "components", "scene", "patch", "actions", "assertions"], "default": "all" }
                }
            }
        },
        {
            "name": "world_inspect",
            "description": "Inspect ECS world state using spatial/tag/name/id filters and summary/compact/full modes to conserve tokens.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tag": { "type": "string" },
                    "name": { "type": "string" },
                    "ids": { "type": "array", "items": { "type": "integer" } },
                    "near": {
                        "type": "object",
                        "properties": { "x": { "type": "number" }, "y": { "type": "number" }, "radius": { "type": "number" } },
                        "required": ["x", "y", "radius"]
                    },
                    "components": { "type": "array", "items": { "type": "string" } },
                    "mode": { "type": "string", "enum": ["summary", "compact", "full"], "default": "compact" },
                    "limit": { "type": "integer", "default": 32 }
                }
            }
        },
        {
            "name": "scene_load",
            "description": "Load a declarative JSON/RON scene file from disk or inline content into the active world.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" },
                    "format": { "type": "string", "enum": ["json", "ron"] }
                }
            }
        },
        {
            "name": "scene_patch",
            "description": "Apply incremental patch operations (spawn, despawn, update_transform, set_component, remove_component, set_global) to the world.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "patches": { "type": "array", "items": { "type": "object" } }
                },
                "required": ["patches"]
            }
        },
        {
            "name": "scene_save",
            "description": "Serialize the active world back to a JSON or RON scene file on disk.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "format": { "type": "string", "enum": ["json", "ron"] }
                },
                "required": ["path"]
            }
        },
        {
            "name": "sim_step",
            "description": "Advance deterministic fixed-step simulation by N ticks, optionally driven by input or the built-in AI bot.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ticks": { "type": "integer", "default": 1, "minimum": 1 },
                    "input": { "type": "object" },
                    "use_bot": { "type": "boolean", "default": false },
                    "bot_target": { "type": "string", "default": "player" }
                }
            }
        },
        {
            "name": "sim_snapshot",
            "description": "Save a named deterministic WorldSnapshot for instant rollback or branching.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "default": "default" }
                }
            }
        },
        {
            "name": "sim_restore",
            "description": "Restore the world to a previously saved named WorldSnapshot.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "default": "default" }
                }
            }
        },
        {
            "name": "sim_diff",
            "description": "Compare two saved snapshots (or a saved snapshot against the current world) for concise delta inspection.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "from": { "type": "string" },
                    "to": { "type": "string" }
                },
                "required": ["from"]
            }
        },
        {
            "name": "viewport_capture",
            "description": "Render an offscreen 2D or 3D PNG frame (with optional debug collider/ID/velocity overlay) for visual verification.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["2d", "3d"], "default": "2d" },
                    "width": { "type": "integer", "default": 960 },
                    "height": { "type": "integer", "default": 600 },
                    "debug_overlay": { "type": "boolean", "default": true },
                    "camera3d": {
                        "type": "object",
                        "properties": {
                            "eye": { "type": "array", "items": { "type": "number" } },
                            "target": { "type": "array", "items": { "type": "number" } },
                            "fov_y_deg": { "type": "number" }
                        }
                    },
                    "output_path": { "type": "string" },
                    "include_base64": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "assert_world",
            "description": "Evaluate declarative invariant assertions against the current world state.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "assertions": { "type": "array", "items": { "type": "object" } }
                },
                "required": ["assertions"]
            }
        },
        {
            "name": "hot_reload",
            "description": "Compile a Rust gameplay cdylib crate via cargo JSON diagnostics and hot-reload it safely while preserving world state.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "manifest_path": { "type": "string" },
                    "package": { "type": "string" },
                    "target_dir": { "type": "string" }
                }
            }
        },
        {
            "name": "playtest_run",
            "description": "Run multi-seed headless AI playtests over the current world and evaluate periodic and final invariants.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ticks": { "type": "integer", "default": 300 },
                    "seeds": { "type": "array", "items": { "type": "integer" }, "default": [42, 1337] },
                    "target_name": { "type": "string", "default": "player" },
                    "periodic_assertions": { "type": "array", "items": { "type": "object" } },
                    "final_assertions": { "type": "array", "items": { "type": "object" } }
                }
            }
        }
    ])
}

pub fn dispatch_tool(session: &mut McpSession, name: &str, args: Value) -> Value {
    match name {
        "schema_list" => handle_schema_list(session, args),
        "world_inspect" => handle_world_inspect(session, args),
        "scene_load" => handle_scene_load(session, args),
        "scene_patch" => handle_scene_patch(session, args),
        "scene_save" => handle_scene_save(session, args),
        "sim_step" => handle_sim_step(session, args),
        "sim_snapshot" => handle_sim_snapshot(session, args),
        "sim_restore" => handle_sim_restore(session, args),
        "sim_diff" => handle_sim_diff(session, args),
        "viewport_capture" => handle_viewport_capture(session, args),
        "assert_world" => handle_assert_world(session, args),
        "hot_reload" => handle_hot_reload(session, args),
        "playtest_run" => handle_playtest_run(session, args),
        other => mcp_text_result(json!({ "error": format!("unknown tool '{other}'") }), true),
    }
}

fn handle_schema_list(session: &McpSession, args: Value) -> Value {
    let kind = args.get("kind").and_then(Value::as_str).unwrap_or("all");
    let payload = match kind {
        "components" => session.registry.all_schemas_json(),
        "scene" => serde_json::to_value(schema_for!(SceneFile)).unwrap_or(Value::Null),
        "patch" => serde_json::to_value(schema_for!(ScenePatch)).unwrap_or(Value::Null),
        "actions" => ActionSpace::schema_json(),
        "assertions" => serde_json::to_value(schema_for!(WorldAssertion)).unwrap_or(Value::Null),
        "all" => json!({
            "components": session.registry.all_schemas_json(),
            "scene": schema_for!(SceneFile),
            "patch": schema_for!(ScenePatch),
            "actions": ActionSpace::schema_json(),
            "assertions": schema_for!(WorldAssertion),
        }),
        other => {
            return mcp_text_result(
                json!({ "error": format!("unknown schema kind '{other}'") }),
                true,
            );
        }
    };
    mcp_text_result(payload, false)
}

#[derive(Deserialize)]
struct NearFilter {
    x: f32,
    y: f32,
    radius: f32,
}

fn handle_world_inspect(session: &McpSession, args: Value) -> Value {
    let tag = args.get("tag").and_then(Value::as_str);
    let name = args.get("name").and_then(Value::as_str);
    let mode = args.get("mode").and_then(Value::as_str).unwrap_or("compact");
    let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(32) as usize;
    let ids_filter: Option<BTreeSet<StableId>> = args
        .get("ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_u64().map(StableId))
                .collect()
        });
    let near_filter: Option<NearFilter> = args
        .get("near")
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    let component_mask: Option<BTreeSet<String>> = args
        .get("components")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        });

    let mut candidate_ids: Vec<StableId> = if let Some(ref near) = near_filter {
        entities_in_radius(&session.world, Vec2::new(near.x, near.y), near.radius)
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    } else if let Some(t) = tag {
        session.world.entities_with_tag(t)
    } else {
        session.world.all_ids()
    };

    if let Some(target_name) = name {
        candidate_ids.retain(|id| {
            session
                .world
                .get_component::<EntityMeta>(*id)
                .and_then(|m| m.name.clone())
                .as_deref()
                == Some(target_name)
        });
    }
    if let Some(t) = tag
        && near_filter.is_some()
    {
        candidate_ids.retain(|id| {
            session
                .world
                .get_component::<Tag>(*id)
                .map(|tg| tg.has(t))
                .unwrap_or(false)
        });
    }
    if let Some(ref wanted) = ids_filter {
        candidate_ids.retain(|id| wanted.contains(id));
    }

    let matched_total = candidate_ids.len();

    if mode == "summary" {
        let mut tag_counts: BTreeMap<String, usize> = BTreeMap::new();
        for id in &candidate_ids {
            if let Some(tg) = session.world.get_component::<Tag>(*id) {
                for t in &tg.tags {
                    *tag_counts.entry(t.clone()).or_insert(0) += 1;
                }
            }
        }
        return mcp_text_result(
            json!({
                "tick": session.world.tick,
                "entity_count": session.world.entity_count(),
                "matched_count": matched_total,
                "state_hash": session.world.state_hash(),
                "globals": session.world.globals,
                "tag_counts": tag_counts,
                "recent_events_count": session.world.recent_events.len(),
            }),
            false,
        );
    }

    let truncated = candidate_ids.len() > limit;
    candidate_ids.truncate(limit);

    let entities: Vec<Value> = candidate_ids
        .into_iter()
        .filter_map(|id| {
            if mode == "full" {
                let rec = session.world.get_record(id)?;
                Some(filter_record_json(&rec, component_mask.as_ref()))
            } else {
                let name = session
                    .world
                    .get_component::<EntityMeta>(id)
                    .and_then(|m| m.name.clone());
                let tags: Vec<String> = session
                    .world
                    .get_component::<Tag>(id)
                    .map(|t| t.tags.iter().cloned().collect())
                    .unwrap_or_default();
                let pos = session
                    .world
                    .get_component::<Transform2D>(id)
                    .map(|t| [t.position.x, t.position.y]);
                let pos3d = session
                    .world
                    .get_component::<Transform3D>(id)
                    .map(|t| [t.position.x, t.position.y, t.position.z]);
                let vel = session
                    .world
                    .get_component::<Velocity>(id)
                    .map(|v| [v.linear.x, v.linear.y]);
                let hp = session
                    .world
                    .get_component::<Health>(id)
                    .map(|h| [h.current, h.max]);
                let score = session
                    .world
                    .get_component::<Score>(id)
                    .map(|s| s.value);
                Some(json!({
                    "id": id,
                    "name": name,
                    "tags": tags,
                    "pos": pos,
                    "pos3d": pos3d,
                    "vel": vel,
                    "hp": hp,
                    "score": score,
                }))
            }
        })
        .collect();

    mcp_text_result(
        json!({
            "tick": session.world.tick,
            "state_hash": session.world.state_hash(),
            "matched_total": matched_total,
            "returned": entities.len(),
            "truncated": truncated,
            "globals": session.world.globals,
            "entities": entities,
            "recent_events": session.world.recent_events,
        }),
        false,
    )
}

fn filter_record_json(rec: &EntityRecord, mask: Option<&BTreeSet<String>>) -> Value {
    let mut val = serde_json::to_value(rec).unwrap_or(Value::Null);
    if let (Some(wanted), Some(obj)) = (mask, val.as_object_mut()) {
        obj.retain(|k, _| k == "id" || wanted.contains(k));
    }
    val
}

fn handle_scene_load(session: &mut McpSession, args: Value) -> Value {
    let fmt = args
        .get("format")
        .and_then(Value::as_str)
        .map(|s| if s == "ron" { SceneFormat::Ron } else { SceneFormat::Json });

    let scene_res = if let Some(path_str) = args.get("path").and_then(Value::as_str) {
        let path = PathBuf::from(path_str);
        session.active_scene_path = Some(path.clone());
        SceneFile::load_file(&path)
    } else if let Some(content) = args.get("content").and_then(Value::as_str) {
        SceneFile::from_str(content, fmt.unwrap_or(SceneFormat::Json))
    } else {
        return mcp_text_result(
            json!({ "error": "scene_load requires 'path' or 'content'" }),
            true,
        );
    };

    match scene_res.and_then(|scene| {
        let name = scene.name.clone();
        let world = scene.instantiate()?;
        Ok((name, world))
    }) {
        Ok((name, world)) => {
            session.active_scene_name = name.clone();
            session.world = world;
            session.snapshots.save("initial", session.world.snapshot());
            mcp_text_result(
                json!({
                    "loaded": true,
                    "scene_name": name,
                    "entity_count": session.world.entity_count(),
                    "tick": session.world.tick,
                    "state_hash": session.world.state_hash(),
                }),
                false,
            )
        }
        Err(err) => mcp_text_result(json!({ "error": err.to_string() }), true),
    }
}

fn handle_scene_patch(session: &mut McpSession, args: Value) -> Value {
    let Some(raw_patches) = args.get("patches") else {
        return mcp_text_result(json!({ "error": "missing 'patches' array" }), true);
    };
    let patches: Vec<ScenePatch> = match serde_json::from_value(raw_patches.clone()) {
        Ok(p) => p,
        Err(err) => return mcp_text_result(json!({ "error": err.to_string() }), true),
    };
    match apply_patches(&mut session.world, &patches) {
        Ok(res) => mcp_text_result(
            json!({
                "patched": true,
                "result": res,
                "entity_count": session.world.entity_count(),
                "state_hash": session.world.state_hash(),
            }),
            false,
        ),
        Err(err) => mcp_text_result(json!({ "error": err.to_string() }), true),
    }
}

fn handle_scene_save(session: &mut McpSession, args: Value) -> Value {
    let Some(path_str) = args.get("path").and_then(Value::as_str) else {
        return mcp_text_result(json!({ "error": "missing 'path'" }), true);
    };
    let fmt = args
        .get("format")
        .and_then(Value::as_str)
        .map(|s| if s == "ron" { SceneFormat::Ron } else { SceneFormat::Json });
    let scene = SceneFile::from_world(&session.world, session.active_scene_name.clone());
    match scene.save_file(&PathBuf::from(path_str), fmt) {
        Ok(()) => mcp_text_result(
            json!({
                "saved": true,
                "path": path_str,
                "entity_count": session.world.entity_count(),
            }),
            false,
        ),
        Err(err) => mcp_text_result(json!({ "error": err.to_string() }), true),
    }
}

fn handle_sim_step(session: &mut McpSession, args: Value) -> Value {
    let ticks = args.get("ticks").and_then(Value::as_u64).unwrap_or(1).max(1);
    let use_bot = args.get("use_bot").and_then(Value::as_bool).unwrap_or(false);
    let bot_target = args
        .get("bot_target")
        .and_then(Value::as_str)
        .unwrap_or("player");
    let explicit_input: Option<InputFrame> = args
        .get("input")
        .and_then(|v| serde_json::from_value(v.clone()).ok());

    for _ in 0..ticks {
        let step_input = if use_bot {
            let target_id = session
                .world
                .find_by_name(bot_target)
                .or_else(|| session.world.entities_with_tag("player").into_iter().next())
                .unwrap_or(StableId(1));
            session.encoder.encode(&session.world, target_id).map(|obs| {
                let ei = session.bot.decide(&obs).to_entity_input();
                InputFrame {
                    tick: session.world.tick + 1,
                    entities: BTreeMap::from([(target_id, ei.clone())]),
                    default_player: Some(ei),
                }
            })
        } else {
            explicit_input.clone()
        };

        if let Err(err) = session.step_once(step_input.as_ref()) {
            return mcp_text_result(json!({ "error": err }), true);
        }
    }

    mcp_text_result(
        json!({
            "tick": session.world.tick,
            "ticks_stepped": ticks,
            "entity_count": session.world.entity_count(),
            "state_hash": session.world.state_hash(),
            "recent_events": session.world.recent_events,
        }),
        false,
    )
}

fn handle_sim_snapshot(session: &mut McpSession, args: Value) -> Value {
    let name = args.get("name").and_then(Value::as_str).unwrap_or("default");
    let snap = session.world.snapshot();
    let hash = snap.state_hash();
    let tick = snap.tick;
    session.snapshots.save(name, snap);
    mcp_text_result(
        json!({
            "saved": name,
            "tick": tick,
            "state_hash": hash,
        }),
        false,
    )
}

fn handle_sim_restore(session: &mut McpSession, args: Value) -> Value {
    let name = args.get("name").and_then(Value::as_str).unwrap_or("default");
    let Some(snap) = session.snapshots.get(name).cloned() else {
        return mcp_text_result(
            json!({ "error": format!("snapshot '{name}' not found") }),
            true,
        );
    };
    match session.world.restore(&snap) {
        Ok(()) => mcp_text_result(
            json!({
                "restored": name,
                "tick": session.world.tick,
                "entity_count": session.world.entity_count(),
                "state_hash": session.world.state_hash(),
            }),
            false,
        ),
        Err(err) => mcp_text_result(json!({ "error": err.to_string() }), true),
    }
}

fn handle_sim_diff(session: &McpSession, args: Value) -> Value {
    let Some(from_name) = args.get("from").and_then(Value::as_str) else {
        return mcp_text_result(json!({ "error": "missing 'from' snapshot name" }), true);
    };
    let Some(from_snap) = session.snapshots.get(from_name) else {
        return mcp_text_result(
            json!({ "error": format!("snapshot '{from_name}' not found") }),
            true,
        );
    };
    let current_snap;
    let to_snap = match args.get("to").and_then(Value::as_str) {
        Some(to_name) => match session.snapshots.get(to_name) {
            Some(s) => s,
            None => {
                return mcp_text_result(
                    json!({ "error": format!("snapshot '{to_name}' not found") }),
                    true,
                );
            }
        },
        None => {
            current_snap = session.world.snapshot();
            &current_snap
        }
    };
    let diff = diff_snapshots(from_snap, to_snap);
    mcp_text_result(serde_json::to_value(diff).unwrap_or(Value::Null), false)
}

fn handle_viewport_capture(session: &McpSession, args: Value) -> Value {
    let mode = args.get("mode").and_then(Value::as_str).unwrap_or("2d");
    let width = args.get("width").and_then(Value::as_u64).unwrap_or(960) as u32;
    let height = args.get("height").and_then(Value::as_u64).unwrap_or(600) as u32;
    let debug_overlay = args
        .get("debug_overlay")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let include_base64 = args
        .get("include_base64")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let cfg = RenderConfig {
        width,
        height,
        debug: if debug_overlay {
            DebugOverlayConfig::all_on()
        } else {
            DebugOverlayConfig::default()
        },
        ..Default::default()
    };

    let png_res = if mode == "3d" {
        let mut cam3 = Camera3D {
            viewport_width: width,
            viewport_height: height,
            ..Default::default()
        };
        if let Some(c) = args.get("camera3d") {
            if let Some(eye) = c.get("eye").and_then(Value::as_array)
                && eye.len() == 3
            {
                cam3.eye = [
                    eye[0].as_f64().unwrap_or(4.0) as f32,
                    eye[1].as_f64().unwrap_or(3.2) as f32,
                    eye[2].as_f64().unwrap_or(5.2) as f32,
                ];
            }
            if let Some(target) = c.get("target").and_then(Value::as_array)
                && target.len() == 3
            {
                cam3.target = [
                    target[0].as_f64().unwrap_or(0.0) as f32,
                    target[1].as_f64().unwrap_or(0.4) as f32,
                    target[2].as_f64().unwrap_or(0.0) as f32,
                ];
            }
            if let Some(fov) = c.get("fov_y_deg").and_then(Value::as_f64) {
                cam3.fov_y_deg = fov as f32;
            }
        }
        session.renderer.render_3d_to_png_bytes(&session.world, &cam3, &cfg)
    } else {
        session
            .renderer
            .render_to_png_bytes(&session.world, &session.camera, &cfg)
    };

    let png_bytes = match png_res {
        Ok(b) => b,
        Err(err) => return mcp_text_result(json!({ "error": err.to_string() }), true),
    };

    let out_path = args
        .get("output_path")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("wren_viewport_tick_{}.png", session.world.tick))
        });

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(err) = std::fs::write(&out_path, &png_bytes) {
        return mcp_text_result(json!({ "error": err.to_string() }), true);
    }

    let meta = json!({
        "captured": true,
        "path": out_path.display().to_string(),
        "backend": session.renderer.backend_name(),
        "width": width,
        "height": height,
        "tick": session.world.tick,
        "state_hash": session.world.state_hash(),
        "byte_len": png_bytes.len(),
    });

    if include_base64 {
        let encoded = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
        json!({
            "content": [
                { "type": "text", "text": serde_json::to_string_pretty(&meta).unwrap_or_default() },
                { "type": "image", "data": encoded, "mimeType": "image/png" }
            ],
            "isError": false
        })
    } else {
        mcp_text_result(meta, false)
    }
}

fn handle_assert_world(session: &McpSession, args: Value) -> Value {
    let Some(raw) = args.get("assertions") else {
        return mcp_text_result(json!({ "error": "missing 'assertions' array" }), true);
    };
    let assertions: Vec<WorldAssertion> = match serde_json::from_value(raw.clone()) {
        Ok(a) => a,
        Err(err) => return mcp_text_result(json!({ "error": err.to_string() }), true),
    };
    let report = AssertionRunner::evaluate(&session.world, &assertions);
    let is_error = !report.passed;
    mcp_text_result(serde_json::to_value(report).unwrap_or(Value::Null), is_error)
}

fn handle_hot_reload(session: &mut McpSession, args: Value) -> Value {
    if let Some(manifest) = args.get("manifest_path").and_then(Value::as_str) {
        let pkg = args
            .get("package")
            .and_then(Value::as_str)
            .map(str::to_string);
        let mut host = match HotReloadHost::new(manifest, pkg) {
            Ok(h) => h,
            Err(err) => return mcp_text_result(json!({ "error": err.to_string() }), true),
        };
        if let Some(td) = args.get("target_dir").and_then(Value::as_str) {
            host = host.with_target_dir(td);
        }
        session.hotreload = Some(host);
    }

    let Some(host) = &mut session.hotreload else {
        return mcp_text_result(
            json!({ "error": "no hotreload manifest configured; pass 'manifest_path'" }),
            true,
        );
    };

    match host.build_and_reload() {
        Ok(res) => {
            let is_error = !res.reloaded;
            mcp_text_result(serde_json::to_value(res).unwrap_or(Value::Null), is_error)
        }
        Err(err) => mcp_text_result(json!({ "error": err.to_string() }), true),
    }
}

fn handle_playtest_run(session: &McpSession, args: Value) -> Value {
    let ticks = args.get("ticks").and_then(Value::as_u64).unwrap_or(300);
    let seeds: Vec<u64> = args
        .get("seeds")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_else(|| vec![42, 1337]);
    let target_name = args
        .get("target_name")
        .and_then(Value::as_str)
        .unwrap_or("player")
        .to_string();
    let periodic_assertions: Vec<WorldAssertion> = args
        .get("periodic_assertions")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let final_assertions: Vec<WorldAssertion> = args
        .get("final_assertions")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    let cfg = PlaytestConfig {
        ticks,
        seeds,
        target_name,
        periodic_interval: 30,
        periodic_assertions,
        final_assertions,
    };

    let base_snap = session.world.snapshot();
    let mut bot = HeuristicArenaBot::new();
    let hotreload_ref = session.hotreload.as_ref();

    let report = run_playtest(&base_snap, &cfg, &session.encoder, &mut bot, |w, inp| {
        if let Some(host) = hotreload_ref
            && host.is_loaded()
        {
            let _ = host.step_world(w, inp);
        }
    });
    let is_error = !report.passed;
    mcp_text_result(serde_json::to_value(report).unwrap_or(Value::Null), is_error)
}
