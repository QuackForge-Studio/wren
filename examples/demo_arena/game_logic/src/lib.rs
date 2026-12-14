use glam::Vec2;
use wren_core::{
    AgentBrain, Collider2D, Health, Lifetime, Score, Sprite, SpriteShape, StableId, Tag,
    Transform2D, Velocity,
};
use wren_hotreload::export_game_plugin;
use wren_sim::{EntityRecord, InputFrame, SimEvent, WrenWorld};

/// Pure-Rust deterministic gameplay tick for **Starlight Relay** (`demo_arena`).
/// Runs identically in headless verification, MCP sessions, `winit` windows, and `cdylib` hot-reload.
pub fn step_arena(world: &mut WrenWorld, input: Option<&InputFrame>) {
    let player_id = world.find_by_name("player");

    let base_speed = world
        .globals
        .get("player_speed")
        .copied()
        .unwrap_or(210.0) as f32;
    let dash_boost = world.globals.get("dash_boost").copied().unwrap_or(1.85) as f32;

    // 1. Player movement, dash & pulse firing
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
            can_fire = wants_fire && (world.tick.is_multiple_of(12));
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

    // 2. Deterministic Sentinel Drone patrol & pursuit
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

    // 3. Orb pickup & deterministic respawn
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

    // 4. Projectile vs Sentinel hits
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

    // 5. Sentinel vs Player contact damage (with invuln window)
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

export_game_plugin!(step_arena);
