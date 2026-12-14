use wren_cli::scaffold;

use clap::{Parser, Subcommand, ValueEnum};
use schemars::schema_for;
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use wren_ai::{
    ActionSpace, AgentController, HeuristicArenaBot, ObservationEncoder, PlaytestConfig,
    WorldAssertion, run_playtest,
};
use wren_core::{ComponentRegistry, StableId};
use wren_hotreload::HotReloadHost;
use wren_mcp::{McpSession, serve_stdio};
use wren_render::{
    Camera2D, DebugOverlayConfig, HeadlessRenderer, RenderConfig, WindowedAppConfig, run_windowed,
};
use wren_scene::{SceneFile, ScenePatch};
use wren_sim::{InputFrame, ReplayLog, WrenWorld};

#[derive(Parser)]
#[command(
    name = "wren",
    version,
    about = "Wren — AI-Agent-Native Rust Game Engine CLI & MCP Server"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Copy, Clone, ValueEnum)]
enum SchemaKind {
    All,
    Components,
    Scene,
    Patch,
    Actions,
    Assertions,
}

#[derive(Subcommand)]
enum Commands {
    /// Scaffold a new Wren project with scene, Rust cdylib gameplay, invariants, and .mcp.json
    New {
        name: String,
        #[arg(long, default_value = "arena")]
        template: String,
    },
    /// Launch interactive wgpu + winit window (with optional --watch file-change hot-reload)
    Run {
        scene: PathBuf,
        #[arg(long)]
        plugin_manifest: Option<PathBuf>,
        #[arg(long)]
        debug: bool,
        #[arg(long)]
        watch: bool,
        #[arg(long, default_value_t = 960)]
        width: u32,
        #[arg(long, default_value_t = 600)]
        height: u32,
    },
    /// Launch Wren Time-Travel Studio (external Tier 1 binary if installed)
    Studio {
        scene: PathBuf,
        #[arg(long)]
        plugin_manifest: Option<PathBuf>,
        #[arg(long, default_value_t = 120)]
        ticks: u64,
        #[arg(long)]
        bot: bool,
        #[arg(long, default_value_t = 7878)]
        port: u16,
    },
    /// Step deterministic headless simulation for N ticks
    Step {
        scene: PathBuf,
        #[arg(long, default_value_t = 60)]
        ticks: u64,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long)]
        bot: bool,
        #[arg(long)]
        plugin_manifest: Option<PathBuf>,
        #[arg(long)]
        snapshot_out: Option<PathBuf>,
        #[arg(long)]
        replay_out: Option<PathBuf>,
    },
    /// Render a headless offscreen PNG screenshot (with optional debug overlays)
    Screenshot {
        scene: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 0)]
        ticks: u64,
        #[arg(long, default_value_t = 960)]
        width: u32,
        #[arg(long, default_value_t = 600)]
        height: u32,
        #[arg(long)]
        debug: bool,
        #[arg(long)]
        bot: bool,
        #[arg(long)]
        plugin_manifest: Option<PathBuf>,
    },
    /// Run automated multi-seed headless AI playtest & invariant assertions
    Test {
        scene: PathBuf,
        #[arg(long)]
        assertions: Option<PathBuf>,
        #[arg(long, default_value_t = 300)]
        ticks: u64,
        #[arg(long, default_value_t = 2)]
        seeds: u64,
        #[arg(long)]
        bot: bool,
        #[arg(long)]
        plugin_manifest: Option<PathBuf>,
    },
    /// Emit machine-readable JSON Schemas for components, scenes, patches, actions, and assertions
    Schema {
        #[arg(long, value_enum, default_value_t = SchemaKind::All)]
        kind: SchemaKind,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Replay and deterministically verify a ReplayLog JSON artifact
    Replay {
        replay: PathBuf,
        #[arg(long)]
        plugin_manifest: Option<PathBuf>,
    },
    /// Start the stdio JSON-RPC 2.0 MCP Server
    Mcp {
        #[arg(long)]
        scene: Option<PathBuf>,
        #[arg(long)]
        plugin_manifest: Option<PathBuf>,
    },
}

fn max_mtime_in_tree(path: &Path) -> Option<SystemTime> {
    let meta = fs::metadata(path).ok()?;
    let mut best = meta.modified().ok();
    if meta.is_dir()
        && let Ok(entries) = fs::read_dir(path)
    {
        for entry in entries.flatten() {
            if let Some(t) = max_mtime_in_tree(&entry.path()) {
                best = Some(match best {
                    Some(prev) if prev >= t => prev,
                    _ => t,
                });
            }
        }
    }
    best
}

fn load_plugin(manifest: Option<&PathBuf>) -> Result<Option<HotReloadHost>, String> {
    let Some(path) = manifest else {
        return Ok(None);
    };
    let mut host = HotReloadHost::new(path, None).map_err(|e| e.to_string())?;
    let res = host.build_and_reload().map_err(|e| e.to_string())?;
    if !res.reloaded {
        return Err(format!(
            "plugin compile failed: {}",
            serde_json::to_string_pretty(&res.errors).unwrap_or_default()
        ));
    }
    Ok(Some(host))
}

fn step_with_optional_plugin(
    world: &mut WrenWorld,
    host: Option<&HotReloadHost>,
    input: Option<&InputFrame>,
) -> Result<(), String> {
    if let Some(h) = host
        && h.is_loaded()
    {
        h.step_world(world, input).map_err(|e| e.to_string())
    } else {
        world.step(input);
        Ok(())
    }
}

fn make_bot_input(
    world: &WrenWorld,
    encoder: &ObservationEncoder,
    bot: &mut HeuristicArenaBot,
) -> Option<InputFrame> {
    let target_id = world
        .find_by_name("player")
        .or_else(|| world.entities_with_tag("player").into_iter().next())
        .unwrap_or(StableId(1));
    encoder.encode(world, target_id).map(|obs| {
        let ei = bot.decide(&obs).to_entity_input();
        InputFrame {
            tick: world.tick + 1,
            entities: BTreeMap::from([(target_id, ei.clone())]),
            default_player: Some(ei),
        }
    })
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();

    match run_cli(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli(cli: Cli) -> Result<(), String> {
    match cli.command {
        Commands::New { name, template } => {
            scaffold::create_project(&PathBuf::from(&name), &name, &template)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "created": name,
                    "template": template,
                    "next": format!("cd {name} && wren test scenes/main.wren.json --assertions tests/invariants.json --bot")
                }))
                .unwrap()
            );
            Ok(())
        }
        Commands::Run {
            scene,
            plugin_manifest,
            debug,
            watch,
            width,
            height,
        } => {
            let scene_file = SceneFile::load_file(&scene).map_err(|e| e.to_string())?;
            let world = scene_file.instantiate().map_err(|e| e.to_string())?;
            let host = Arc::new(Mutex::new(load_plugin(plugin_manifest.as_ref())?));
            let pending_scene_reload: Arc<Mutex<Option<SceneFile>>> = Arc::new(Mutex::new(None));

            if watch {
                let watch_scene = scene.clone();
                let watch_plugin_dir = plugin_manifest
                    .as_ref()
                    .and_then(|p| p.parent().map(|d| d.join("src")));
                let host_bg = Arc::clone(&host);
                let scene_bg = Arc::clone(&pending_scene_reload);
                std::thread::spawn(move || {
                    let mut last_scene_mt = max_mtime_in_tree(&watch_scene);
                    let mut last_src_mt = watch_plugin_dir
                        .as_deref()
                        .and_then(max_mtime_in_tree);
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(450));
                        let cur_scene = max_mtime_in_tree(&watch_scene);
                        if cur_scene != last_scene_mt {
                            last_scene_mt = cur_scene;
                            if let Ok(sf) = SceneFile::load_file(&watch_scene) {
                                *scene_bg.lock().unwrap() = Some(sf);
                            }
                        }
                        if let Some(ref dir) = watch_plugin_dir {
                            let cur_src = max_mtime_in_tree(dir);
                            if cur_src != last_src_mt {
                                last_src_mt = cur_src;
                                if let Ok(mut guard) = host_bg.lock()
                                    && let Some(ref mut h) = *guard
                                {
                                    match h.build_and_reload() {
                                        Ok(res) if res.reloaded => {
                                            tracing::info!("hot-reloaded plugin gen {}", res.generation);
                                        }
                                        Ok(res) => {
                                            tracing::warn!("hot-reload compile failed: {:?}", res.errors);
                                        }
                                        Err(e) => tracing::warn!("hot-reload error: {e}"),
                                    }
                                }
                            }
                        }
                    }
                });
            }

            let encoder = ObservationEncoder::default();
            let mut bot = HeuristicArenaBot::new();

            let cfg = WindowedAppConfig {
                title: format!("Wren — {}", scene_file.name),
                render: RenderConfig {
                    width,
                    height,
                    debug: DebugOverlayConfig {
                        enabled: debug,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                ..Default::default()
            };

            run_windowed(
                cfg,
                world,
                Box::new(move |w, inp, use_bot| {
                    if let Ok(mut pending) = pending_scene_reload.lock()
                        && let Some(sf) = pending.take()
                        && let Ok(new_world) = sf.instantiate()
                    {
                        let _ = w.restore(&new_world.snapshot());
                    }
                    let bot_inp = if use_bot {
                        make_bot_input(w, &encoder, &mut bot)
                    } else {
                        None
                    };
                    let effective = bot_inp.as_ref().or(inp);
                    let guard = host.lock().unwrap();
                    let _ = step_with_optional_plugin(w, guard.as_ref(), effective);
                }),
            )
        }
        Commands::Studio {
            scene,
            plugin_manifest,
            ticks,
            bot,
            port,
        } => {
            let sibling = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("wren-studio")))
                .filter(|p| p.exists());
            let bin = sibling.unwrap_or_else(|| PathBuf::from("wren-studio"));
            let mut cmd = Command::new(&bin);
            cmd.arg("--scene")
                .arg(&scene)
                .arg("--ticks")
                .arg(ticks.to_string())
                .arg("--port")
                .arg(port.to_string());
            if bot {
                cmd.arg("--bot");
            }
            if let Some(pm) = plugin_manifest {
                cmd.arg("--plugin-manifest").arg(pm);
            }
            let status = cmd.status().map_err(|e| {
                format!(
                    "failed to launch '{}': {e} (build Tier 1 `wren-studio` binary or ensure it is on PATH)",
                    bin.display()
                )
            })?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("wren-studio exited with status {status}"))
            }
        }
        Commands::Step {
            scene,
            ticks,
            seed,
            bot,
            plugin_manifest,
            snapshot_out,
            replay_out,
        } => {
            let mut scene_file = SceneFile::load_file(&scene).map_err(|e| e.to_string())?;
            if let Some(s) = seed {
                scene_file.seed = s;
            }
            let mut world = scene_file.instantiate().map_err(|e| e.to_string())?;
            let initial_snap = world.snapshot();
            let host = load_plugin(plugin_manifest.as_ref())?;
            let encoder = ObservationEncoder::default();
            let mut ai_bot = HeuristicArenaBot::new();
            let mut frames = BTreeMap::new();

            for _ in 0..ticks {
                let inp = if bot {
                    make_bot_input(&world, &encoder, &mut ai_bot)
                } else {
                    None
                };
                if let Some(ref f) = inp {
                    frames.insert(f.tick, f.clone());
                }
                step_with_optional_plugin(&mut world, host.as_ref(), inp.as_ref())?;
            }

            let final_snap = world.snapshot();
            let hash = final_snap.state_hash();

            if let Some(path) = snapshot_out {
                fs::write(&path, serde_json::to_string_pretty(&final_snap).unwrap())
                    .map_err(|e| e.to_string())?;
            }
            if let Some(path) = replay_out {
                let replay = ReplayLog {
                    version: 1,
                    seed: initial_snap.rng.seed,
                    dt: initial_snap.dt,
                    initial_snapshot: initial_snap,
                    frames,
                    expected_final_tick: final_snap.tick,
                    expected_final_hash: hash.clone(),
                };
                fs::write(&path, serde_json::to_string_pretty(&replay).unwrap())
                    .map_err(|e| e.to_string())?;
            }

            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "tick": world.tick,
                    "entity_count": world.entity_count(),
                    "state_hash": hash,
                    "globals": world.globals,
                }))
                .unwrap()
            );
            Ok(())
        }
        Commands::Screenshot {
            scene,
            out,
            ticks,
            width,
            height,
            debug,
            bot,
            plugin_manifest,
        } => {
            let scene_file = SceneFile::load_file(&scene).map_err(|e| e.to_string())?;
            let mut world = scene_file.instantiate().map_err(|e| e.to_string())?;
            let host = load_plugin(plugin_manifest.as_ref())?;
            let encoder = ObservationEncoder::default();
            let mut ai_bot = HeuristicArenaBot::new();

            for _ in 0..ticks {
                let inp = if bot {
                    make_bot_input(&world, &encoder, &mut ai_bot)
                } else {
                    None
                };
                step_with_optional_plugin(&mut world, host.as_ref(), inp.as_ref())?;
            }

            let renderer = HeadlessRenderer::new();
            let cam = Camera2D::new(width, height);
            let cfg = RenderConfig {
                width,
                height,
                debug: if debug {
                    DebugOverlayConfig::all_on()
                } else {
                    DebugOverlayConfig::default()
                },
                ..Default::default()
            };
            renderer
                .render_to_png_file(&world, &cam, &cfg, &out)
                .map_err(|e| e.to_string())?;

            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "captured": out.display().to_string(),
                    "backend": renderer.backend_name(),
                    "width": width,
                    "height": height,
                    "tick": world.tick,
                    "state_hash": world.state_hash(),
                }))
                .unwrap()
            );
            Ok(())
        }
        Commands::Test {
            scene,
            assertions,
            ticks,
            seeds,
            bot,
            plugin_manifest,
        } => {
            let scene_file = SceneFile::load_file(&scene).map_err(|e| e.to_string())?;
            let world = scene_file.instantiate().map_err(|e| e.to_string())?;
            let host = load_plugin(plugin_manifest.as_ref())?;

            let loaded_assertions: Vec<WorldAssertion> = match assertions {
                Some(path) => {
                    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
                    serde_json::from_str(&raw).map_err(|e| e.to_string())?
                }
                None => vec![WorldAssertion::NoNaNTransforms],
            };

            let seed_list: Vec<u64> = (0..seeds.max(1)).map(|i| scene_file.seed + i).collect();
            let encoder = ObservationEncoder::default();
            let mut ai_bot = HeuristicArenaBot::new();

            let cfg = PlaytestConfig {
                ticks,
                seeds: seed_list,
                target_name: "player".to_string(),
                periodic_interval: 30,
                periodic_assertions: vec![WorldAssertion::NoNaNTransforms],
                final_assertions: loaded_assertions,
            };

            let snap = world.snapshot();
            let report = if bot {
                run_playtest(&snap, &cfg, &encoder, &mut ai_bot, |w, inp| {
                    let _ = step_with_optional_plugin(w, host.as_ref(), inp);
                })
            } else {
                let mut idle = wren_ai::ScriptedController {
                    actions: BTreeMap::new(),
                    default_action: Default::default(),
                };
                run_playtest(&snap, &cfg, &encoder, &mut idle, |w, inp| {
                    let _ = step_with_optional_plugin(w, host.as_ref(), inp);
                })
            };

            println!("{}", serde_json::to_string_pretty(&report).unwrap());
            if !report.passed {
                return Err("one or more playtest episodes failed assertions".to_string());
            }
            Ok(())
        }
        Commands::Schema { kind, out } => {
            let reg = ComponentRegistry::default_builtin();
            let val = match kind {
                SchemaKind::Components => reg.all_schemas_json(),
                SchemaKind::Scene => serde_json::to_value(schema_for!(SceneFile)).unwrap(),
                SchemaKind::Patch => serde_json::to_value(schema_for!(ScenePatch)).unwrap(),
                SchemaKind::Actions => ActionSpace::schema_json(),
                SchemaKind::Assertions => serde_json::to_value(schema_for!(WorldAssertion)).unwrap(),
                SchemaKind::All => json!({
                    "components": reg.all_schemas_json(),
                    "scene": schema_for!(SceneFile),
                    "patch": schema_for!(ScenePatch),
                    "actions": ActionSpace::schema_json(),
                    "assertions": schema_for!(WorldAssertion),
                }),
            };
            let pretty = serde_json::to_string_pretty(&val).unwrap();
            if let Some(path) = out {
                fs::write(&path, &pretty).map_err(|e| e.to_string())?;
            } else {
                println!("{pretty}");
            }
            Ok(())
        }
        Commands::Replay {
            replay,
            plugin_manifest,
        } => {
            let raw = fs::read_to_string(&replay).map_err(|e| e.to_string())?;
            let log: ReplayLog = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let host = load_plugin(plugin_manifest.as_ref())?;
            let actual = log
                .verify_with_rule(|w, inp| {
                    let _ = step_with_optional_plugin(w, host.as_ref(), inp);
                })
                .map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "verified": true,
                    "final_tick": log.expected_final_tick,
                    "state_hash": actual,
                }))
                .unwrap()
            );
            Ok(())
        }
        Commands::Mcp {
            scene,
            plugin_manifest,
        } => {
            let mut session = McpSession::new();
            if let Some(scene_path) = scene {
                let sf = SceneFile::load_file(&scene_path).map_err(|e| e.to_string())?;
                session.active_scene_name = sf.name.clone();
                session.active_scene_path = Some(scene_path);
                session.world = sf.instantiate().map_err(|e| e.to_string())?;
                session.snapshots.save("initial", session.world.snapshot());
            }
            if let Some(manifest) = plugin_manifest {
                let mut host = HotReloadHost::new(manifest, None).map_err(|e| e.to_string())?;
                let res = host.build_and_reload().map_err(|e| e.to_string())?;
                if res.reloaded {
                    session.hotreload = Some(host);
                } else {
                    return Err(format!(
                        "initial plugin compile failed: {}",
                        serde_json::to_string_pretty(&res.errors).unwrap_or_default()
                    ));
                }
            }
            serve_stdio(&mut session).map_err(|e| e.to_string())
        }
    }
}
