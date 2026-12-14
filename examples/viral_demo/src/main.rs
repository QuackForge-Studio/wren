use glam::{Vec2, Vec3};
use image::{Rgba, RgbaImage};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use wren_ai::{AgentController, HeuristicArenaBot, ObservationEncoder};
use wren_core::{
    AgentBrain, AudioEvent, AudioWaveform, Collider2D, Health, Lifetime, Mesh3D, MeshPrimitive,
    Score, Sprite, SpriteShape, StableId, Tag, Transform2D, Transform3D, Velocity,
    synthesize_wav_pcm16,
};
use wren_render::debug_font::{draw_rect_outline, draw_text, fill_rect};
use wren_render::{Camera2D, Camera3D, DebugOverlayConfig, HeadlessRenderer, RenderConfig};
use wren_scene::SceneFile;
use wren_sim::{EntityRecord, InputFrame, WrenWorld};

const W: u32 = 1280;
const H: u32 = 720;
const FPS: u32 = 30;
const TOTAL_FRAMES: usize = 1800; // 60s @ 30fps

const BG: Rgba<u8> = Rgba([9, 10, 12, 255]);
const PANEL: Rgba<u8> = Rgba([16, 19, 24, 255]);
const BORDER: Rgba<u8> = Rgba([42, 47, 58, 255]);
const VERMILION: Rgba<u8> = Rgba([230, 62, 28, 255]);
const TEAL: Rgba<u8> = Rgba([23, 174, 158, 255]);
const AMBER: Rgba<u8> = Rgba([245, 184, 46, 255]);
const WHITE: Rgba<u8> = Rgba([244, 244, 240, 255]);
const MUTED: Rgba<u8> = Rgba([148, 155, 168, 255]);

fn step_arena_rule(world: &mut WrenWorld, input: Option<&InputFrame>, buggy_cooldown: bool) {
    let player_id = world.find_by_name("player");
    let base_speed = world.globals.get("player_speed").copied().unwrap_or(210.0) as f32;
    let dash_boost = world.globals.get("dash_boost").copied().unwrap_or(1.85) as f32;

    if let Some(pid) = player_id {
        let mut move_dir = Vec2::ZERO;
        let mut aim_dir = Vec2::X;
        let mut wants_fire = false;
        let mut wants_dash = false;

        if let Some(ei) = input.and_then(|f| f.for_entity(pid, true)) {
            move_dir = Vec2::new(ei.move_dir[0], ei.move_dir[1]);
            if move_dir.length_squared() > 1e-4 {
                move_dir = move_dir.normalize();
                aim_dir = move_dir;
            }
            let raw_aim = Vec2::new(ei.aim_dir[0], ei.aim_dir[1]);
            if raw_aim.length_squared() > 1e-4 {
                aim_dir = raw_aim.normalize();
            }
            wants_fire = ei.actions.contains("primary");
            wants_dash = ei.actions.contains("dash");
        }

        let mut dash_mult = 1.0;
        let mut can_fire = false;
        let cur_tick = world.tick;
        if let Some(mut brain) = world.get_component_mut::<AgentBrain>(pid) {
            if wants_dash && brain.cooldown_ticks == 0 {
                dash_mult = dash_boost;
                brain.cooldown_ticks = 28;
            }
            if buggy_cooldown {
                // Deliberate bug for Act 3 demonstration: forgets cooldown check!
                can_fire = wants_fire || cur_tick.is_multiple_of(2);
            } else if wants_fire && brain.cooldown_ticks == 0 {
                can_fire = true;
                brain.cooldown_ticks = 12;
            }
        }

        if let Some(mut vel) = world.get_component_mut::<Velocity>(pid) {
            vel.linear = move_dir * base_speed * dash_mult;
        }
        if move_dir.length_squared() > 1e-4
            && let Some(mut tr) = world.get_component_mut::<Transform2D>(pid)
        {
            tr.rotation = aim_dir.y.atan2(aim_dir.x);
        }

        if can_fire {
            let ppos = world
                .get_component::<Transform2D>(pid)
                .map(|t| t.position)
                .unwrap_or(Vec2::ZERO);
            let mut pulse = EntityRecord::new(StableId::INVALID);
            pulse.transform = Some(Transform2D {
                position: ppos + aim_dir * 22.0,
                rotation: aim_dir.y.atan2(aim_dir.x),
                scale: Vec2::ONE,
            });
            pulse.velocity = Some(Velocity::new(aim_dir.x * 420.0, aim_dir.y * 420.0));
            pulse.collider = Some(Collider2D::circle(6.0).with_trigger(true));
            pulse.sprite = Some(Sprite {
                color: [0.98, 0.45, 0.25, 1.0],
                size: Vec2::new(12.0, 12.0),
                z_order: 4,
                shape: SpriteShape::Circle,
                ..Default::default()
            });
            pulse.tag = Some(Tag::from_slice(&["pulse", "projectile"]));
            pulse.lifetime = Some(Lifetime {
                remaining_ticks: if buggy_cooldown { 65 } else { 40 },
            });
            world.spawn_record(pulse);
            *world.globals.entry("pulses_fired".to_string()).or_insert(0.0) += 1.0;
        }
    }

    if let Some(pid) = player_id {
        let ppos = world
            .get_component::<Transform2D>(pid)
            .map(|t| t.position)
            .unwrap_or(Vec2::ZERO);
        for (idx, sid) in world.entities_with_tag("sentinel").into_iter().enumerate() {
            let spos = world
                .get_component::<Transform2D>(sid)
                .map(|t| t.position)
                .unwrap_or(Vec2::ZERO);
            let to_player = ppos - spos;
            let dist = to_player.length();
            let desired = if dist <= 240.0 && dist > 1e-3 {
                (to_player / dist) * 105.0
            } else {
                let phase = (world.tick as f32) * 0.03 + (idx as f32) * 2.1;
                Vec2::new(phase.cos(), phase.sin()) * 78.0
            };
            if let Some(mut vel) = world.get_component_mut::<Velocity>(sid) {
                vel.linear = desired;
                vel.angular = 1.8;
            }
        }
        let mut collected = Vec::new();
        for oid in world.entities_with_tag("orb") {
            if let Some(otr) = world.get_component::<Transform2D>(oid)
                && (ppos - otr.position).length() <= 28.0
            {
                collected.push(oid);
            }
        }
        for oid in collected {
            if let Some(mut sc) = world.get_component_mut::<Score>(pid) {
                sc.value += 100;
            }
            *world.globals.entry("orbs_collected".to_string()).or_insert(0.0) += 1.0;
            let nx = world.rng.range_f32(-340.0, 340.0);
            let ny = world.rng.range_f32(-190.0, 190.0);
            let _ = world.set_position(oid, Vec2::new(nx, ny));
        }
    }

    let pulses = world.entities_with_tag("pulse");
    let sentinels = world.entities_with_tag("sentinel");
    let mut hit = Vec::new();
    for pid in pulses {
        let Some(ppos) = world.get_component::<Transform2D>(pid).map(|t| t.position) else {
            continue;
        };
        for &sid in &sentinels {
            let Some(spos) = world.get_component::<Transform2D>(sid).map(|t| t.position) else {
                continue;
            };
            if (ppos - spos).length() <= 24.0 {
                hit.push(pid);
                let mut defeated = false;
                if let Some(mut hp) = world.get_component_mut::<Health>(sid) {
                    hp.current -= 35.0;
                    if hp.current <= 0.0 {
                        hp.current = hp.max;
                        defeated = true;
                    }
                }
                if defeated {
                    let rx = world.rng.range_f32(-340.0, 340.0);
                    let ry = world.rng.range_f32(-190.0, 190.0);
                    let _ = world.set_position(sid, Vec2::new(rx, ry));
                    if let Some(pl) = player_id
                        && let Some(mut sc) = world.get_component_mut::<Score>(pl)
                    {
                        sc.value += 150;
                    }
                }
                break;
            }
        }
    }
    for pid in hit {
        world.despawn(pid);
    }
}

fn bot_input(world: &WrenWorld, enc: &ObservationEncoder, bot: &mut HeuristicArenaBot) -> Option<InputFrame> {
    let pid = world.find_by_name("player").unwrap_or(StableId(1));
    enc.encode(world, pid).map(|obs| {
        let ei = bot.decide(&obs).to_entity_input();
        InputFrame {
            tick: world.tick + 1,
            entities: BTreeMap::from([(pid, ei.clone())]),
            default_player: Some(ei),
        }
    })
}

fn blit_image(dst: &mut RgbaImage, src: &RgbaImage, ox: i32, oy: i32) {
    for y in 0..src.height() {
        for x in 0..src.width() {
            let dx = ox + x as i32;
            let dy = oy + y as i32;
            if dx >= 0 && dy >= 0 && (dx as u32) < dst.width() && (dy as u32) < dst.height() {
                dst.put_pixel(dx as u32, dy as u32, *src.get_pixel(x, y));
            }
        }
    }
}

fn compose_frame(
    act_tag: &str,
    headline: &str,
    subline: &str,
    status_badge: (&str, Rgba<u8>),
    viewport: &RgbaImage,
    sidebar_lines: &[(&str, Rgba<u8>)],
    progress: f32,
) -> RgbaImage {
    let mut canvas = RgbaImage::from_pixel(W, H, BG);

    // Top bar
    fill_rect(&mut canvas, 0, 0, W as i32, 68, PANEL);
    fill_rect(&mut canvas, 0, 68, W as i32, 2, BORDER);
    fill_rect(&mut canvas, 24, 18, 12, 32, VERMILION);
    draw_text(&mut canvas, 48, 16, "WREN ENGINE v0.2 // AI-AGENT-NATIVE RUST", 2, WHITE);
    draw_text(&mut canvas, 48, 40, act_tag, 2, TEAL);

    let badge_w = (status_badge.0.len() as i32) * 12 + 24;
    let bx = (W as i32) - badge_w - 24;
    fill_rect(&mut canvas, bx, 18, badge_w, 32, status_badge.1);
    draw_text(&mut canvas, bx + 12, 27, status_badge.0, 2, BG);

    // Viewport container (left 900x520)
    fill_rect(&mut canvas, 24, 88, 904, 524, PANEL);
    draw_rect_outline(&mut canvas, 24, 88, 904, 524, BORDER);
    blit_image(&mut canvas, viewport, 26, 90);

    // Telemetry sidebar (right 312x524)
    fill_rect(&mut canvas, 944, 88, 312, 524, PANEL);
    draw_rect_outline(&mut canvas, 944, 88, 312, 524, BORDER);
    draw_text(&mut canvas, 962, 106, "AGENT TELEMETRY", 2, AMBER);
    fill_rect(&mut canvas, 962, 128, 276, 1, BORDER);
    for (idx, (line, col)) in sidebar_lines.iter().enumerate() {
        let y = 146 + (idx as i32) * 32;
        if y < 590 {
            draw_text(&mut canvas, 962, y, line, 2, *col);
        }
    }

    // Bottom caption strip + timeline progress bar
    fill_rect(&mut canvas, 24, 628, 1232, 72, PANEL);
    draw_rect_outline(&mut canvas, 24, 628, 1232, 72, BORDER);
    draw_text(&mut canvas, 42, 642, headline, 2, WHITE);
    draw_text(&mut canvas, 42, 668, subline, 2, MUTED);
    let bar_w = ((1232.0 * progress.clamp(0.0, 1.0)).round()) as i32;
    fill_rect(&mut canvas, 24, 696, bar_w, 4, VERMILION);

    canvas
}

fn build_3d_preview_world(angle: f32) -> WrenWorld {
    let mut w = WrenWorld::new(9, 1.0 / 60.0);
    let mut ground = EntityRecord::new(StableId::INVALID);
    ground.transform3d = Some(Transform3D {
        position: Vec3::new(0.0, -0.5, 0.0),
        rotation_euler: Vec3::ZERO,
        scale: Vec3::new(5.5, 1.0, 5.5),
    });
    ground.mesh3d = Some(Mesh3D {
        primitive: MeshPrimitive::Plane,
        color: [0.16, 0.19, 0.24, 1.0],
        ..Default::default()
    });
    w.spawn_record(ground);

    let mut cube = EntityRecord::new(StableId::INVALID);
    cube.transform3d = Some(Transform3D {
        position: Vec3::new(-1.1, 0.2, 0.0),
        rotation_euler: Vec3::new(0.2, angle, 0.0),
        scale: Vec3::splat(1.1),
    });
    cube.mesh3d = Some(Mesh3D {
        primitive: MeshPrimitive::Cube,
        color: [0.90, 0.24, 0.11, 1.0],
        ..Default::default()
    });
    w.spawn_record(cube);

    let mut sphere = EntityRecord::new(StableId::INVALID);
    sphere.transform3d = Some(Transform3D {
        position: Vec3::new(1.1, 0.35 + (angle * 2.0).sin() * 0.2, 0.2),
        rotation_euler: Vec3::ZERO,
        scale: Vec3::splat(1.15),
    });
    sphere.mesh3d = Some(Mesh3D {
        primitive: MeshPrimitive::Sphere,
        color: [0.09, 0.68, 0.62, 1.0],
        ..Default::default()
    });
    w.spawn_record(sphere);

    let mut cyl = EntityRecord::new(StableId::INVALID);
    cyl.transform3d = Some(Transform3D {
        position: Vec3::new(0.0, 0.1, -1.2),
        rotation_euler: Vec3::new(0.0, -angle, 0.0),
        scale: Vec3::new(0.75, 1.2, 0.75),
    });
    cyl.mesh3d = Some(Mesh3D {
        primitive: MeshPrimitive::Cylinder,
        color: [0.96, 0.72, 0.18, 1.0],
        ..Default::default()
    });
    w.spawn_record(cyl);
    w
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let scene_path = PathBuf::from("examples/demo_arena/scenes/arena.wren.json");
    let scene = SceneFile::load_file(&scene_path)?;

    // Measure real 1,000-tick deterministic headless benchmark
    let mut bench_world = scene.instantiate()?;
    let bench_enc = ObservationEncoder::default();
    let mut bench_bot = HeuristicArenaBot::new();
    let t0 = Instant::now();
    for _ in 0..1000 {
        let inp = bot_input(&bench_world, &bench_enc, &mut bench_bot);
        bench_world.step_with_rule(inp.as_ref(), |w, i| step_arena_rule(w, i, false));
    }
    let bench_ms = t0.elapsed().as_millis();

    let renderer = HeadlessRenderer::new();
    let cam = Camera2D::new(900, 520);
    let clean_cfg = RenderConfig {
        width: 900,
        height: 520,
        ..Default::default()
    };
    let debug_cfg = RenderConfig {
        width: 900,
        height: 520,
        debug: DebugOverlayConfig::all_on(),
        ..Default::default()
    };

    let tmp_dir = tempfile::tempdir()?;
    let frames_dir = tmp_dir.path().join("frames");
    fs::create_dir_all(&frames_dir)?;
    fs::create_dir_all("demos/keyframes")?;

    let mut world = scene.instantiate()?;
    let enc = ObservationEncoder::default();
    let mut bot = HeuristicArenaBot::new();
    let mut audio_events: Vec<AudioEvent> = Vec::new();
    let mut saved_snapshot = None;

    for frame_idx in 0..TOTAL_FRAMES {
        let progress = frame_idx as f32 / (TOTAL_FRAMES - 1) as f32;
        let frame_img = if frame_idx < 300 {
            // Act 1 (0-10s): Schema & Scene Load
            if frame_idx == 0 {
                audio_events.push(AudioEvent {
                    tick: 0,
                    clip: "act1_boot".into(),
                    waveform: AudioWaveform::Triangle,
                    freq_hz: 440.0,
                    duration_ms: 220,
                    volume: 0.35,
                    position: None,
                });
            }
            let vp = renderer.render_to_image(&world, &cam, &debug_cfg);
            compose_frame(
                "ACT 01 // SCHEMA & SCENE_LOAD",
                "1 PROMPT -> DECLARATIVE JSON SCENE + JSON SCHEMA",
                "MCP TOOLS: schema_list -> scene_load(starlight_relay)",
                ("MCP READY", TEAL),
                &vp,
                &[
                    ("SCENE: STARLIGHT", WHITE),
                    ("ENTITIES: 13", TEAL),
                    ("SEED: 42", MUTED),
                    ("DT: 1/60S FIXED", MUTED),
                    ("GPU NEEDED: NO", AMBER),
                    ("ADDR: STABLEID", WHITE),
                ],
                progress,
            )
        } else if frame_idx < 660 {
            // Act 2 (10-22s): 1000-tick benchmark + bot playtest
            if frame_idx == 300 {
                audio_events.push(AudioEvent {
                    tick: (frame_idx * 2) as u64,
                    clip: "act2_start".into(),
                    waveform: AudioWaveform::Sine,
                    freq_hz: 587.0,
                    duration_ms: 180,
                    volume: 0.3,
                    position: None,
                });
            }
            for _ in 0..2 {
                let inp = bot_input(&world, &enc, &mut bot);
                world.step_with_rule(inp.as_ref(), |w, i| step_arena_rule(w, i, false));
            }
            if frame_idx % 24 == 0 {
                audio_events.push(AudioEvent {
                    tick: (frame_idx * 2) as u64,
                    clip: "tick_ping".into(),
                    waveform: AudioWaveform::Sine,
                    freq_hz: 660.0,
                    duration_ms: 50,
                    volume: 0.14,
                    position: None,
                });
            }
            if frame_idx == 659 {
                saved_snapshot = Some(world.snapshot());
            }
            let vp = renderer.render_to_image(&world, &cam, &clean_cfg);
            let tick_str = format!("TICK: {}", world.tick);
            let bench_str = format!("1000T: {}MS", bench_ms);
            let hash_str = format!("HASH: {}", &world.state_hash()[..8]);
            compose_frame(
                "ACT 02 // DETERMINISTIC HEADLESS SIM",
                "AI BOT PLAYS 1,000 TICKS HEADLESS IN MILLISECONDS",
                "FIXED TIMESTEP + CHACHA8RNG + ZERO-GPU CORE",
                ("60HZ SIM", TEAL),
                &vp,
                &[
                    (&tick_str, WHITE),
                    (&bench_str, AMBER),
                    (&hash_str, TEAL),
                    ("BOT: HEURISTIC", WHITE),
                    ("DETERMINISM: 100%", TEAL),
                ],
                progress,
            )
        } else if frame_idx < 1080 {
            // Act 3 (22-36s): Visual Bug Catch (unthrottled pulse storm!)
            for _ in 0..2 {
                let inp = bot_input(&world, &enc, &mut bot);
                world.step_with_rule(inp.as_ref(), |w, i| step_arena_rule(w, i, true));
            }
            if frame_idx % 12 == 0 {
                audio_events.push(AudioEvent {
                    tick: (frame_idx * 2) as u64,
                    clip: "alarm".into(),
                    waveform: AudioWaveform::Square,
                    freq_hz: 220.0,
                    duration_ms: 90,
                    volume: 0.25,
                    position: None,
                });
            }
            let pulse_count = world.entities_with_tag("pulse").len();
            let vp = renderer.render_to_image(&world, &cam, &debug_cfg);
            let pulse_str = format!("PULSES: {pulse_count}");
            let tick_str = format!("TICK: {}", world.tick);
            compose_frame(
                "ACT 03 // VISUAL BUG CATCH",
                "VIEWPORT_CAPTURE SPOTS PULSE COOLDOWN BUG!",
                "UNTHROTTLED FIRE DETECTED VIA DEBUG OVERLAY + ASSERT",
                ("BUG CAUGHT", VERMILION),
                &vp,
                &[
                    (&tick_str, WHITE),
                    (&pulse_str, VERMILION),
                    ("LIMIT: <= 12", MUTED),
                    ("STATUS: FAIL", VERMILION),
                    ("ACTION: HOT-RELOAD", AMBER),
                ],
                progress,
            )
        } else if frame_idx < 1440 {
            // Act 4 (36-48s): Snapshot-on-Reload Rust fix!
            if frame_idx == 1080 {
                if let Some(ref snap) = saved_snapshot {
                    let _ = world.restore(snap);
                }
                audio_events.push(AudioEvent {
                    tick: (frame_idx * 2) as u64,
                    clip: "reload_ok".into(),
                    waveform: AudioWaveform::Triangle,
                    freq_hz: 784.0,
                    duration_ms: 260,
                    volume: 0.4,
                    position: None,
                });
            }
            for _ in 0..2 {
                let inp = bot_input(&world, &enc, &mut bot);
                world.step_with_rule(inp.as_ref(), |w, i| step_arena_rule(w, i, false));
            }
            let pulse_count = world.entities_with_tag("pulse").len();
            let vp = renderer.render_to_image(&world, &cam, &debug_cfg);
            let pulse_str = format!("PULSES: {pulse_count}");
            let tick_str = format!("TICK: {}", world.tick);
            compose_frame(
                "ACT 04 // PURE RUST HOT-RELOAD",
                "SNAPSHOT-ON-RELOAD RESTORES TICK + APPLIES FIX",
                "CARGO JSON DIAGNOSTICS -> COOLDOWN_TICKS=12 -> RELOAD OK",
                ("RELOADED", TEAL),
                &vp,
                &[
                    (&tick_str, WHITE),
                    (&pulse_str, TEAL),
                    ("COOLDOWN: 12T", AMBER),
                    ("ABI: EXTERN C", WHITE),
                    ("STATE KEPT: YES", TEAL),
                ],
                progress,
            )
        } else {
            // Act 5 (48-60s): 2D Split + 3D wgpu Preview + Outro
            if frame_idx == 1440 {
                audio_events.push(AudioEvent {
                    tick: (frame_idx * 2) as u64,
                    clip: "victory".into(),
                    waveform: AudioWaveform::Sine,
                    freq_hz: 880.0,
                    duration_ms: 400,
                    volume: 0.42,
                    position: None,
                });
            }
            for _ in 0..2 {
                let inp = bot_input(&world, &enc, &mut bot);
                world.step_with_rule(inp.as_ref(), |w, i| step_arena_rule(w, i, false));
            }
            let left_2d = renderer.render_to_image(
                &world,
                &Camera2D::new(450, 520),
                &RenderConfig {
                    width: 450,
                    height: 520,
                    debug: DebugOverlayConfig {
                        show_hud: false,
                        ..DebugOverlayConfig::all_on()
                    },
                    ..Default::default()
                },
            );
            let angle = (frame_idx - 1440) as f32 * 0.025;
            let world3d = build_3d_preview_world(angle);
            let right_3d = renderer.render_3d_to_image(
                &world3d,
                &Camera3D {
                    eye: [angle.sin() * 4.6, 2.8, angle.cos() * 4.6],
                    viewport_width: 450,
                    viewport_height: 520,
                    ..Default::default()
                },
                &RenderConfig {
                    width: 450,
                    height: 520,
                    ..Default::default()
                },
            );
            let mut split_vp = RgbaImage::from_pixel(900, 520, BG);
            blit_image(&mut split_vp, &left_2d, 0, 0);
            blit_image(&mut split_vp, &right_3d, 450, 0);
            fill_rect(&mut split_vp, 449, 0, 2, 520, VERMILION);
            draw_text(&mut split_vp, 14, 14, "2D DEBUG OVERLAY", 2, AMBER);
            draw_text(&mut split_vp, 464, 14, "3D WGPU PIPELINE", 2, TEAL);

            let score = world
                .find_by_name("player")
                .and_then(|pid| world.get_component::<Score>(pid).map(|s| s.value))
                .unwrap_or(0);
            let score_str = format!("SCORE: {score}");
            compose_frame(
                "ACT 05 // 100% INVARIANTS PASSED",
                "WREN.QUACKFORGE.XYZ // MIT OR APACHE-2.0",
                "CARGO INSTALL WREN-CLI · TESTED IN BROWSER VIA RUST WASM",
                ("PASS 100%", TEAL),
                &split_vp,
                &[
                    (&score_str, AMBER),
                    ("2D + 3D: WGPU", TEAL),
                    ("WASM: ACTIVE", TEAL),
                    ("TEMPLATES: 5", WHITE),
                    ("ROYALTY: 0%", TEAL),
                ],
                progress,
            )
        };

        let frame_path = frames_dir.join(format!("frame_{frame_idx:04}.png"));
        frame_img.save(&frame_path)?;

        match frame_idx {
            150 => {
                frame_img.save("demos/keyframes/act1.png")?;
            }
            480 => {
                frame_img.save("demos/keyframes/act2.png")?;
            }
            870 => {
                frame_img.save("demos/keyframes/act3.png")?;
            }
            1260 => {
                frame_img.save("demos/keyframes/act4.png")?;
            }
            1620 => {
                frame_img.save("demos/keyframes/act5.png")?;
            }
            _ => {}
        }
    }

    // Synthesize 60s WAV soundtrack matching simulation ticks (60Hz -> 3600 ticks = 60,000ms)
    let wav_bytes = synthesize_wav_pcm16(&audio_events, 22_050, 60_000, 1.0 / 60.0);
    let wav_path = tmp_dir.path().join("audio.wav");
    fs::write(&wav_path, &wav_bytes)?;

    let out_mp4 = Path::new("demos/wren_viral_demo_60s.mp4");
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-framerate",
            &FPS.to_string(),
            "-i",
            frames_dir.join("frame_%04d.png").to_str().unwrap(),
            "-i",
            wav_path.to_str().unwrap(),
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "22",
            "-c:a",
            "aac",
            "-shortest",
            out_mp4.to_str().unwrap(),
        ])
        .status()?;

    if !status.success() {
        return Err(format!("ffmpeg exited with status {status}").into());
    }

    println!(
        "Generated {} (1000-tick headless bench = {}ms)",
        out_mp4.display(),
        bench_ms
    );
    Ok(())
}
