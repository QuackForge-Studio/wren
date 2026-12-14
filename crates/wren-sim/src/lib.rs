pub mod events;
pub mod input;
pub mod physics;
pub mod query;
pub mod snapshot;
pub mod world;

pub use events::SimEvent;
pub use input::{EntityInput, InputFrame, ReplayError, ReplayLog};
pub use query::{RayHit, RayHit3D, entities_in_radius, raycast_2d, raycast_3d};
pub use snapshot::{EntityDelta, SnapshotDiff, SnapshotStore, WorldSnapshot, diff_snapshots, EntityRecord};
pub use world::{SimError, WrenWorld};

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;
    use std::collections::BTreeMap;
    use wren_core::{
        Collider2D, Collider3D, EntityMeta, Mesh3D, MeshPrimitive, Sprite, SpriteAnimation,
        StableId, Tag, Text2D, TileDef, Tilemap2D, Transform2D, Transform3D, Vec3, Velocity,
        Velocity3D,
    };

    fn build_bouncing_world(seed: u64) -> WrenWorld {
        let mut world = WrenWorld::new(seed, 1.0 / 60.0);
        world.arena_bounds = Some([-200.0, -150.0, 200.0, 150.0]);

        for i in 0..8 {
            let angle = (i as f32) * 0.7;
            let vx = world.rng.range_f32(-140.0, 140.0);
            let vy = world.rng.range_f32(-140.0, 140.0);
            let mut rec = EntityRecord::new(StableId::INVALID);
            rec.meta = Some(EntityMeta {
                name: Some(format!("orb_{i}")),
                prefab: None,
            });
            rec.transform = Some(Transform2D::from_xy(angle.cos() * 60.0, angle.sin() * 40.0));
            rec.velocity = Some(Velocity::new(vx, vy));
            let mut col = Collider2D::circle(14.0);
            col.restitution = 0.9;
            rec.collider = Some(col);
            rec.sprite = Some(Sprite::default());
            rec.tag = Some(Tag::from_slice(&["orb"]));
            world.spawn_record(rec);
        }

        // Add a static wall obstacle
        let mut wall = EntityRecord::new(StableId::INVALID);
        wall.meta = Some(EntityMeta {
            name: Some("center_wall".to_string()),
            prefab: None,
        });
        wall.transform = Some(Transform2D::from_xy(0.0, 0.0));
        wall.collider = Some(Collider2D::aabb(24.0, 24.0).with_static(true));
        world.spawn_record(wall);

        world
    }

    #[test]
    fn determinism_1000_ticks_and_snapshot_rollback_match_byte_for_byte() {
        let mut world_a = build_bouncing_world(9981);
        let mut world_b = build_bouncing_world(9981);

        for _ in 0..1000 {
            world_a.step(None);
        }

        for _ in 0..500 {
            world_b.step(None);
        }
        let snap_500 = world_b.snapshot();

        let mut world_c = WrenWorld::new(1, 1.0 / 60.0);
        world_c.restore(&snap_500).expect("restore at tick 500");

        for _ in 0..500 {
            world_b.step(None);
            world_c.step(None);
        }

        let bytes_a = world_a.snapshot().to_canonical_bytes();
        let bytes_b = world_b.snapshot().to_canonical_bytes();
        let bytes_c = world_c.snapshot().to_canonical_bytes();

        assert_eq!(bytes_a, bytes_b, "independent 1000-tick runs diverged");
        assert_eq!(bytes_a, bytes_c, "snapshot/restore at tick 500 diverged");
    }

    #[test]
    fn trigger_and_raycast_work_deterministically() {
        let mut world = WrenWorld::new(7, 1.0 / 60.0);
        let mut a = EntityRecord::new(StableId::INVALID);
        a.transform = Some(Transform2D::from_xy(0.0, 0.0));
        a.collider = Some(Collider2D::circle(12.0));
        let id_a = world.spawn_record(a);

        let mut trig = EntityRecord::new(StableId::INVALID);
        trig.transform = Some(Transform2D::from_xy(10.0, 0.0));
        trig.collider = Some(Collider2D::circle(10.0).with_trigger(true));
        trig.tag = Some(Tag::from_slice(&["pickup"]));
        let id_t = world.spawn_record(trig);

        let mut solid = EntityRecord::new(StableId::INVALID);
        solid.transform = Some(Transform2D::from_xy(80.0, 0.0));
        solid.collider = Some(Collider2D::aabb(10.0, 20.0).with_static(true));
        solid.tag = Some(Tag::from_slice(&["wall"]));
        let id_s = world.spawn_record(solid);

        world.step(None);
        assert!(world.recent_events.iter().any(|ev| {
            matches!(ev, SimEvent::TriggerOverlap { a, b } if *a == id_a && *b == id_t)
        }));

        let hit = raycast_2d(&world, Vec2::ZERO, Vec2::X, 200.0, Some(id_a), u32::MAX)
            .expect("raycast should hit wall");
        assert_eq!(hit.entity, id_s);
        assert!((hit.distance - 70.0).abs() < 1e-3);

        // Replay verification
        let snap0 = world.snapshot();
        for _ in 0..10 {
            world.step(None);
        }
        let replay = ReplayLog {
            version: 1,
            seed: snap0.rng.seed,
            dt: snap0.dt,
            initial_snapshot: snap0,
            frames: BTreeMap::new(),
            expected_final_tick: world.tick,
            expected_final_hash: world.state_hash(),
        };
        assert!(replay.verify_with_rule(|_, _| {}).is_ok());
    }

    #[test]
    fn sprite_animation_tilemap_collision_and_3d_snapshot_roundtrip() {
        let mut world = WrenWorld::new(55, 1.0 / 60.0);
        world.globals.insert("gravity_y".to_string(), -120.0);

        // Tilemap 3x3 with center solid wall at (col=1, row=1) -> (0,0)
        let mut map = EntityRecord::new(StableId::INVALID);
        map.transform = Some(Transform2D::from_xy(0.0, 0.0));
        map.tilemap = Some(Tilemap2D {
            tile_size: [40.0, 40.0],
            width: 3,
            height: 3,
            z_order: 0,
            tiles: vec![0, 0, 0, 0, 1, 0, 0, 0, 0],
            palette: BTreeMap::from([(
                1,
                TileDef {
                    color: [0.3, 0.3, 0.4, 1.0],
                    solid: true,
                    uv_rect: None,
                    texture: None,
                },
            )]),
        });
        world.spawn_record(map);

        // Animated mover moving right into center solid tile
        let mut mover = EntityRecord::new(StableId::INVALID);
        mover.meta = Some(EntityMeta {
            name: Some("mover".to_string()),
            prefab: None,
        });
        mover.transform = Some(Transform2D::from_xy(-32.0, 0.0));
        mover.velocity = Some(Velocity::new(120.0, 0.0));
        mover.collider = Some(Collider2D::circle(10.0).with_mass(2.0).with_gravity_scale(0.0));
        mover.sprite = Some(Sprite::default());
        mover.sprite_anim = Some(SpriteAnimation {
            columns: 2,
            rows: 2,
            frames: vec![0, 1, 2, 3],
            frame_ticks: 2,
            current_idx: 0,
            elapsed_ticks: 0,
            looping: true,
            playing: true,
        });
        mover.transform3d = Some(Transform3D {
            position: Vec3::new(1.0, 2.0, 3.0),
            rotation_euler: Vec3::ZERO,
            scale: Vec3::ONE,
        });
        mover.mesh3d = Some(Mesh3D {
            primitive: MeshPrimitive::Sphere,
            ..Default::default()
        });
        let mid = world.spawn_record(mover);

        for _ in 0..10 {
            world.step(None);
        }

        let pos = world.get_component::<Transform2D>(mid).unwrap().position;
        assert!(pos.x <= -29.5, "mover should be blocked outside solid tile at x=-20 (pos={pos})");
        let uv = world.get_component::<Sprite>(mid).unwrap().uv_rect.unwrap();
        assert!(uv[0] >= 0.0 && uv[2] > uv[0]);

        let snap = world.snapshot();
        let mut restored = WrenWorld::new(1, 1.0 / 60.0);
        restored.restore(&snap).unwrap();
        assert_eq!(restored.snapshot().to_canonical_bytes(), snap.to_canonical_bytes());
    }

    #[test]
    fn physics_3d_collision_raycast3d_and_text2d_snapshot_work() {
        let mut world = WrenWorld::new(12, 1.0 / 60.0);

        let mut floor = EntityRecord::new(StableId::INVALID);
        floor.transform3d = Some(Transform3D {
            position: Vec3::new(0.0, -1.0, 0.0),
            ..Default::default()
        });
        floor.collider3d = Some(Collider3D::aabb(5.0, 0.5, 5.0).with_static(true));
        floor.tag = Some(Tag::from_slice(&["ground"]));
        let fid = world.spawn_record(floor);

        let mut ball = EntityRecord::new(StableId::INVALID);
        ball.transform3d = Some(Transform3D {
            position: Vec3::new(0.0, 0.2, 0.0),
            ..Default::default()
        });
        ball.velocity3d = Some(Velocity3D::new(0.0, -12.0, 0.0));
        ball.collider3d = Some(Collider3D::sphere(0.5).with_restitution(0.5));
        ball.text2d = Some(Text2D {
            content: "BALL".to_string(),
            ..Default::default()
        });
        let bid = world.spawn_record(ball);

        for _ in 0..15 {
            world.step(None);
        }

        let bpos = world.get_component::<Transform3D>(bid).unwrap().position;
        assert!(bpos.y >= -0.05, "3D ball fell through static 3D floor: y={}", bpos.y);

        let hit = raycast_3d(&world, Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y, 20.0, Some(bid), u32::MAX)
            .expect("3D raycast should hit floor");
        assert_eq!(hit.entity, fid);

        let snap = world.snapshot();
        assert_eq!(snap.entities.iter().find(|e| e.id == bid).unwrap().text2d.as_ref().unwrap().content, "BALL");
    }
}
