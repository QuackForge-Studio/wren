pub mod format;
pub mod patch;
pub mod validate;

pub use format::{EntityTemplate, SceneEntityDef, SceneError, SceneFile, SceneFormat};
pub use patch::{PatchResult, ScenePatch, apply_patch, apply_patches};
pub use validate::{ValidationReport, validate_scene};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;
    use wren_core::{Collider2D, Sprite, SpriteShape, StableId, Tag, Transform2D, Vec2};

    #[test]
    fn json_and_ron_round_trip_and_prefab_instantiation() {
        let mut prefabs = BTreeMap::new();
        prefabs.insert(
            "orb".to_string(),
            EntityTemplate {
                collider: Some(Collider2D::circle(10.0).with_trigger(true)),
                sprite: Some(Sprite {
                    color: [1.0, 0.8, 0.2, 1.0],
                    size: Vec2::new(20.0, 20.0),
                    z_order: 2,
                    shape: SpriteShape::Circle,
                    texture: None,
                    uv_rect: None,
                    visible: true,
                }),
                tag: Some(Tag::from_slice(&["orb", "pickup"])),
                ..Default::default()
            },
        );

        let scene = SceneFile {
            version: 1,
            name: "test_scene".to_string(),
            seed: 77,
            dt: 1.0 / 60.0,
            arena_bounds: Some([-200.0, -200.0, 200.0, 200.0]),
            globals: BTreeMap::from([("target_score".to_string(), 300.0)]),
            prefabs,
            entities: vec![SceneEntityDef {
                id: Some(StableId(1)),
                name: Some("orb_alpha".to_string()),
                prefab: Some("orb".to_string()),
                transform: Some(Transform2D::from_xy(30.0, -40.0)),
                tag: Some(Tag::from_slice(&["shiny"])),
                ..Default::default()
            }],
        };

        let json_str = scene.to_string_pretty(SceneFormat::Json).unwrap();
        let parsed_json = SceneFile::from_str(&json_str, SceneFormat::Json).unwrap();
        assert_eq!(scene, parsed_json);

        let ron_str = scene.to_string_pretty(SceneFormat::Ron).unwrap();
        let parsed_ron = SceneFile::from_str(&ron_str, SceneFormat::Ron).unwrap();
        assert_eq!(scene.name, parsed_ron.name);

        let mut world = parsed_json.instantiate().unwrap();
        let orb_id = world.find_by_name("orb_alpha").unwrap();
        let tag = world.get_component::<Tag>(orb_id).unwrap();
        assert!(tag.has("orb") && tag.has("shiny"));
        drop(tag);

        apply_patch(
            &mut world,
            &ScenePatch::UpdateTransform {
                id: Some(orb_id),
                name: None,
                position: Some([99.0, 12.0]),
                rotation: None,
                scale: None,
            },
        )
        .unwrap();
        let tr = world.get_component::<Transform2D>(orb_id).unwrap();
        assert_eq!(tr.position, Vec2::new(99.0, 12.0));
        drop(tr);

        apply_patch(
            &mut world,
            &ScenePatch::SetComponent {
                id: None,
                name: Some("orb_alpha".to_string()),
                component: "score".to_string(),
                value: json!({ "value": 50 }),
            },
        )
        .unwrap();
        assert_eq!(world.get_record(orb_id).unwrap().score.unwrap().value, 50);
    }
}
