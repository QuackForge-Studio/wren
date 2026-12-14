use glam::Vec2;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use wren_ai::{
    AgentController, AssertionRunner, HeuristicArenaBot, ObservationEncoder, WorldAssertion,
};
use wren_core::{
    AgentBrain, Collider2D, ColliderShape, Health, Lifetime, Score, Sprite, SpriteShape, StableId,
    Tag, Transform2D, Velocity,
};
use wren_scene::{SceneFile, SceneFormat};
use wren_sim::{EntityInput, EntityRecord, InputFrame, SimEvent, WorldSnapshot, WrenWorld};

const ARENA_SCENE_JSON: &str = include_str!("../../../examples/demo_arena/scenes/arena.wren.json");

struct WasmArenaState {
    world: WrenWorld,
    encoder: ObservationEncoder,
    bot: HeuristicArenaBot,
}

static STATE: Mutex<Option<WasmArenaState>> = Mutex::new(None);
static RESULT_BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());

#[derive(Serialize)]
struct UiVec2 {
    x: f32,
    y: f32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UiEntity {
    id: u64,
    name: String,
    kind: String,
    pos: UiVec2,
    vel: UiVec2,
    rotation: f32,
    radius: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    half_extents: Option<UiVec2>,
    is_static: bool,
    is_trigger: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    hp: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_hp: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cooldown_ticks: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    invuln_ticks: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lifetime_ticks: Option<u32>,
}

#[derive(Serialize)]
struct UiInvariant {
    label: String,
    passed: bool,
    detail: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UiWorldSnapshot {
    tick: u64,
    seed: u64,
    rng_state: u64,
    next_id: u64,
    score: i64,
    orbs_collected: u64,
    pulses_fired: u64,
    sentinels_disabled: u64,
    entities: Vec<UiEntity>,
    hash: String,
    invariants: Vec<UiInvariant>,
    engine: &'static str,
}

/// Pure-Rust deterministic gameplay tick for Starlight Relay (`demo_arena`), matching `game_logic` 1:1.
pub fn step_arena(world: &mut WrenWorld, input: Option<&InputFrame>) {
    let player_id = world.find_by_name("player");

    let base_speed = world
        .globals
        .get("player_speed")
        .copied()
        .unwrap_or(210.0) as f32;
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
        if let Some(mut brain) = world.get_component_mut::<AgentBrain>(pid) {
            if wants_dash && brain.cooldown_ticks == 0 {
                dash_mult = dash_boost;
                brain.cooldown_ticks = 28;
            }
            if wants_fire && brain.cooldown_ticks == 0 {
                can_fire = true;
                brain.cooldown_ticks = 12;
            }
        } else {
            can_fire = wants_fire && world.tick.is_multiple_of(12);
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
                texture: None,
                uv_rect: None,
                visible: true,
            });
            pulse.tag = Some(Tag::from_slice(&["pulse", "projectile"]));
            pulse.lifetime = Some(Lifetime {
                remaining_ticks: 40,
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

        let sentinels = world.entities_with_tag("sentinel");
        for (idx, sid) in sentinels.into_iter().enumerate() {
            let spos = world
                .get_component::<Transform2D>(sid)
                .map(|t| t.position)
                .unwrap_or(Vec2::ZERO);
            let sight = world
                .get_component::<AgentBrain>(sid)
                .map(|b| b.sight_radius)
                .unwrap_or(260.0);

            let to_player = ppos - spos;
            let dist = to_player.length();
            let desired = if dist <= sight && dist > 1e-3 {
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
    }

    if let Some(pid) = player_id {
        let ppos = world
            .get_component::<Transform2D>(pid)
            .map(|t| t.position)
            .unwrap_or(Vec2::ZERO);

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
            *world
                .globals
                .entry("orbs_collected".to_string())
                .or_insert(0.0) += 1.0;

            let nx = world.rng.range_f32(-340.0, 340.0);
            let ny = world.rng.range_f32(-190.0, 190.0);
            let _ = world.set_position(oid, Vec2::new(nx, ny));
            world.push_event(SimEvent::Custom {
                name: "orb_collected".to_string(),
                source: Some(pid),
                target: Some(oid),
                value: 100.0,
            });
        }
    }

    let pulses = world.entities_with_tag("pulse");
    let sentinels = world.entities_with_tag("sentinel");
    let mut hit_pulses = Vec::new();

    for pulse_id in pulses {
        let Some(p_pos) = world.get_component::<Transform2D>(pulse_id).map(|t| t.position) else {
            continue;
        };
        for &sid in &sentinels {
            let Some(s_pos) = world.get_component::<Transform2D>(sid).map(|t| t.position) else {
                continue;
            };
            if (p_pos - s_pos).length() <= 24.0 {
                hit_pulses.push(pulse_id);
                let knock = (s_pos - p_pos).normalize_or_zero() * 45.0;
                let _ = world.set_position(sid, s_pos + knock);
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
                    if let Some(pid) = player_id
                        && let Some(mut sc) = world.get_component_mut::<Score>(pid)
                    {
                        sc.value += 150;
                    }
                    *world
                        .globals
                        .entry("sentinels_disabled".to_string())
                        .or_insert(0.0) += 1.0;
                }
                break;
            }
        }
    }
    for pulse_id in hit_pulses {
        world.despawn(pulse_id);
    }

    if let Some(pid) = player_id {
        let ppos = world
            .get_component::<Transform2D>(pid)
            .map(|t| t.position)
            .unwrap_or(Vec2::ZERO);
        for sid in world.entities_with_tag("sentinel") {
            let spos = world
                .get_component::<Transform2D>(sid)
                .map(|t| t.position)
                .unwrap_or(Vec2::ZERO);
            if (ppos - spos).length() <= 30.0
                && let Some(mut hp) = world.get_component_mut::<Health>(pid)
                && hp.invuln_ticks == 0
            {
                hp.current = (hp.current - 12.0).max(5.0);
                hp.invuln_ticks = 45;
            }
        }
    }
}

fn export_ui_snapshot(world: &WrenWorld) -> UiWorldSnapshot {
    let snap = world.snapshot();
    let player = world.find_by_name("player");
    let score = player
        .and_then(|pid| world.get_component::<Score>(pid).map(|s| s.value))
        .unwrap_or(0);
    let p_tr = player.and_then(|pid| world.get_component::<Transform2D>(pid).map(|t| t.position));
    let p_hp = player.and_then(|pid| world.get_component::<Health>(pid).map(|h| (h.current, h.max)));

    let mut entities = Vec::with_capacity(snap.entities.len());
    for rec in &snap.entities {
        let name = rec
            .meta
            .as_ref()
            .and_then(|m| m.name.clone())
            .unwrap_or_else(|| format!("entity_{}", rec.id.0));
        let kind = if rec.tag.as_ref().is_some_and(|t| t.has("player")) {
            "player"
        } else if rec.tag.as_ref().is_some_and(|t| t.has("wall")) {
            "wall"
        } else if rec.tag.as_ref().is_some_and(|t| t.has("orb")) {
            "orb"
        } else if rec.tag.as_ref().is_some_and(|t| t.has("sentinel")) {
            "sentinel"
        } else {
            "pulse"
        };
        let pos = rec.transform.as_ref().map(|t| t.position).unwrap_or(Vec2::ZERO);
        let vel = rec.velocity.as_ref().map(|v| v.linear).unwrap_or(Vec2::ZERO);
        let rot = rec.transform.as_ref().map(|t| t.rotation).unwrap_or(0.0);
        let (radius, half_extents, is_static, is_trigger) = match rec.collider.as_ref() {
            Some(c) => match c.shape {
                ColliderShape::Circle { radius } => (radius, None, c.is_static, c.is_trigger),
                ColliderShape::Aabb { half_extents } => (
                    half_extents.x.max(half_extents.y),
                    Some(UiVec2 {
                        x: half_extents.x,
                        y: half_extents.y,
                    }),
                    c.is_static,
                    c.is_trigger,
                ),
            },
            None => (12.0, None, false, false),
        };
        entities.push(UiEntity {
            id: rec.id.0,
            name,
            kind: kind.to_string(),
            pos: UiVec2 { x: pos.x, y: pos.y },
            vel: UiVec2 { x: vel.x, y: vel.y },
            rotation: rot,
            radius,
            half_extents,
            is_static,
            is_trigger,
            hp: rec.health.as_ref().map(|h| h.current),
            max_hp: rec.health.as_ref().map(|h| h.max),
            cooldown_ticks: rec.agent_brain.as_ref().map(|b| b.cooldown_ticks),
            invuln_ticks: rec.health.as_ref().map(|h| h.invuln_ticks),
            lifetime_ticks: rec.lifetime.as_ref().map(|l| l.remaining_ticks),
        });
    }

    let assertions = vec![
        WorldAssertion::WithinBounds {
            id: None,
            name: Some("player".to_string()),
            bounds: [-420.0, -260.0, 420.0, 260.0],
        },
        WorldAssertion::NoNaNTransforms,
        WorldAssertion::HealthAbove {
            id: None,
            name: Some("player".to_string()),
            min_health: 1.0,
        },
    ];
    let rep = AssertionRunner::evaluate(world, &assertions);
    let invariants = vec![
        UiInvariant {
            label: "within_bounds(player)".to_string(),
            passed: rep.outcomes[0].passed,
            detail: p_tr
                .map(|p| format!("[{:.1}, {:.1}]", p.x, p.y))
                .unwrap_or_else(|| "missing".to_string()),
        },
        UiInvariant {
            label: "no_nan_transforms".to_string(),
            passed: rep.outcomes[1].passed,
            detail: format!("{} finite", entities.len()),
        },
        UiInvariant {
            label: "health_above(1)".to_string(),
            passed: rep.outcomes[2].passed,
            detail: p_hp
                .map(|(c, m)| format!("{}/{}", c.round() as i32, m.round() as i32))
                .unwrap_or_else(|| "0".to_string()),
        },
    ];

    UiWorldSnapshot {
        tick: snap.tick,
        seed: snap.rng.seed,
        rng_state: snap.rng.word_pos as u64,
        next_id: snap.next_id,
        score,
        orbs_collected: snap.globals.get("orbs_collected").copied().unwrap_or(0.0) as u64,
        pulses_fired: snap.globals.get("pulses_fired").copied().unwrap_or(0.0) as u64,
        sentinels_disabled: snap.globals.get("sentinels_disabled").copied().unwrap_or(0.0) as u64,
        entities,
        hash: snap.state_hash(),
        invariants,
        engine: "rust-wasm",
    }
}

fn store_result(bytes: Vec<u8>) {
    if let Ok(mut buf) = RESULT_BUF.lock() {
        *buf = bytes;
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn wren_alloc(len: usize) -> *mut u8 {
    let mut buf = vec![0u8; len.max(1)];
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` must have been allocated by `wren_alloc` with the same `len`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wren_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        let cap = len.max(1);
        drop(unsafe { Vec::from_raw_parts(ptr, cap, cap) });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn wren_result_ptr() -> *const u8 {
    RESULT_BUF
        .lock()
        .map(|b| b.as_ptr())
        .unwrap_or(std::ptr::null())
}

#[unsafe(no_mangle)]
pub extern "C" fn wren_result_len() -> usize {
    RESULT_BUF.lock().map(|b| b.len()).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn wren_init(seed: u64) -> u32 {
    let Ok(mut scene) = SceneFile::from_str(ARENA_SCENE_JSON, SceneFormat::Json) else {
        return 0;
    };
    scene.seed = seed;
    let Ok(world) = scene.instantiate() else {
        return 0;
    };
    let ui = export_ui_snapshot(&world);
    let bytes = serde_json::to_vec(&ui).unwrap_or_default();
    store_result(bytes);

    if let Ok(mut guard) = STATE.lock() {
        *guard = Some(WasmArenaState {
            world,
            encoder: ObservationEncoder::default(),
            bot: HeuristicArenaBot::new(),
        });
        1
    } else {
        0
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn wren_step(use_bot: u32, mx: f32, my: f32, fire: u32, dash: u32) -> u32 {
    let Ok(mut guard) = STATE.lock() else {
        return 0;
    };
    let Some(st) = guard.as_mut() else {
        return 0;
    };

    let pid = st.world.find_by_name("player").unwrap_or(StableId(1));
    let input = if use_bot != 0 {
        st.encoder.encode(&st.world, pid).map(|obs| {
            let act = st.bot.decide(&obs);
            let ei = act.to_entity_input();
            InputFrame {
                tick: st.world.tick + 1,
                entities: BTreeMap::from([(pid, ei.clone())]),
                default_player: Some(ei),
            }
        })
    } else {
        let mut actions = BTreeSet::new();
        if fire != 0 {
            actions.insert("primary".to_string());
        }
        if dash != 0 {
            actions.insert("dash".to_string());
        }
        let ei = EntityInput {
            move_dir: [mx, my],
            aim_dir: if mx.abs() > 1e-4 || my.abs() > 1e-4 {
                [mx, my]
            } else {
                [1.0, 0.0]
            },
            actions,
        };
        Some(InputFrame {
            tick: st.world.tick + 1,
            entities: BTreeMap::from([(pid, ei.clone())]),
            default_player: Some(ei),
        })
    };

    st.world.step_with_rule(input.as_ref(), step_arena);
    let ui = export_ui_snapshot(&st.world);
    let bytes = serde_json::to_vec(&ui).unwrap_or_default();
    store_result(bytes);
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn wren_snapshot_full() -> u32 {
    let Ok(guard) = STATE.lock() else {
        return 0;
    };
    let Some(st) = guard.as_ref() else {
        return 0;
    };
    let snap = st.world.snapshot();
    store_result(snap.to_canonical_bytes());
    1
}

/// # Safety
/// `ptr` must point to `len` valid UTF-8 JSON bytes of a `WorldSnapshot`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wren_restore_full(ptr: *const u8, len: usize) -> u32 {
    if ptr.is_null() || len == 0 {
        return 0;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let Ok(snap) = serde_json::from_slice::<WorldSnapshot>(bytes) else {
        return 0;
    };
    let Ok(mut guard) = STATE.lock() else {
        return 0;
    };
    let Some(st) = guard.as_mut() else {
        return 0;
    };
    if st.world.restore(&snap).is_err() {
        return 0;
    }
    let ui = export_ui_snapshot(&st.world);
    store_result(serde_json::to_vec(&ui).unwrap_or_default());
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_result_string() -> String {
        let ptr = wren_result_ptr();
        let len = wren_result_len();
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        String::from_utf8(slice.to_vec()).unwrap()
    }

    #[test]
    fn wasm_bridge_is_deterministic_and_supports_full_snapshot_restore() {
        assert_eq!(wren_init(42), 1);
        for _ in 0..120 {
            assert_eq!(wren_step(1, 0.0, 0.0, 0, 0), 1);
        }
        let ui_120_a = read_result_string();
        assert_eq!(wren_snapshot_full(), 1);
        let full_120 = read_result_string();

        for _ in 0..60 {
            assert_eq!(wren_step(1, 0.0, 0.0, 0, 0), 1);
        }
        let ui_180_a = read_result_string();

        // Re-init and verify identical tick 120 + restore parity to tick 180
        assert_eq!(wren_init(42), 1);
        for _ in 0..120 {
            assert_eq!(wren_step(1, 0.0, 0.0, 0, 0), 1);
        }
        let ui_120_b = read_result_string();
        assert_eq!(ui_120_a, ui_120_b);

        let raw = full_120.as_bytes();
        let ptr = wren_alloc(raw.len());
        unsafe {
            std::ptr::copy_nonoverlapping(raw.as_ptr(), ptr, raw.len());
            assert_eq!(wren_restore_full(ptr, raw.len()), 1);
            wren_free(ptr, raw.len());
        }
        for _ in 0..60 {
            assert_eq!(wren_step(1, 0.0, 0.0, 0, 0), 1);
        }
        let ui_180_b = read_result_string();
        assert_eq!(ui_180_a, ui_180_b);
    }
}
