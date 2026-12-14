pub mod assets;
pub mod audio_out;
pub mod camera;
pub mod cpu_fallback;
pub mod debug_font;
pub mod diff;
pub mod headless;
pub mod mesh_loader;
pub mod render3d;
pub mod windowed;

pub use assets::TextureManager;
pub use audio_out::LiveAudioPlayer;
pub use camera::{
    Camera2D, DebugOverlayConfig, QuadInstance, RenderConfig, build_draw_list,
    build_draw_list_with_atlas,
};
pub use diff::{DiffError, ImageDiffReport, compare_images, compare_png_files};
pub use headless::{HeadlessRenderer, RenderError};
pub use mesh_loader::{MeshAssetStore, parse_gltf_str, parse_obj_str};
pub use render3d::Camera3D;
pub use windowed::{WindowStepCallback, WindowedAppConfig, run_windowed};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use wren_core::{
        Collider2D, EntityMeta, Mesh3D, MeshPrimitive, Sprite, SpriteShape, StableId, Text2D,
        TileDef, Tilemap2D, Transform2D, Transform3D, Vec2, Vec3,
    };
    use wren_sim::{EntityRecord, WrenWorld};

    #[test]
    fn headless_renderer_outputs_valid_png_and_debug_overlay_differs() {
        let mut world = WrenWorld::new(1, 1.0 / 60.0);
        world.arena_bounds = Some([-240.0, -150.0, 240.0, 150.0]);

        let mut player = EntityRecord::new(StableId::INVALID);
        player.meta = Some(EntityMeta {
            name: Some("player".to_string()),
            prefab: None,
        });
        player.transform = Some(Transform2D::from_xy(-40.0, 20.0));
        player.collider = Some(Collider2D::circle(16.0));
        player.sprite = Some(Sprite {
            color: [0.85, 0.28, 0.15, 1.0],
            size: Vec2::new(32.0, 32.0),
            z_order: 2,
            shape: SpriteShape::Diamond,
            texture: None,
            uv_rect: None,
            visible: true,
        });
        world.spawn_record(player);

        let renderer = HeadlessRenderer::new();
        let cam = Camera2D::new(320, 200);

        let clean_cfg = RenderConfig {
            width: 320,
            height: 200,
            ..Default::default()
        };
        let clean_bytes = renderer.render_to_png_bytes(&world, &cam, &clean_cfg).unwrap();
        assert_eq!(&clean_bytes[..8], b"\x89PNG\r\n\x1a\n");

        let clean_img = renderer.render_to_image(&world, &cam, &clean_cfg);
        let debug_cfg = RenderConfig {
            width: 320,
            height: 200,
            debug: DebugOverlayConfig::all_on(),
            ..Default::default()
        };
        let debug_img = renderer.render_to_image(&world, &cam, &debug_cfg);

        let diff = compare_images(&clean_img, &debug_img).unwrap();
        assert!(
            diff.changed_pixel_ratio > 0.01,
            "debug overlay should visibly annotate the frame"
        );
    }

    #[test]
    fn tilemap_texture_atlas_and_3d_pipeline_render_valid_pngs() {
        let mut world = WrenWorld::new(2, 1.0 / 60.0);
        world.arena_bounds = Some([-120.0, -90.0, 120.0, 90.0]);

        let mut tm = EntityRecord::new(StableId::INVALID);
        tm.transform = Some(Transform2D::from_xy(0.0, 0.0));
        tm.tilemap = Some(Tilemap2D {
            tile_size: [40.0, 40.0],
            width: 3,
            height: 2,
            z_order: 0,
            tiles: vec![1, 0, 1, 0, 1, 0],
            palette: BTreeMap::from([(
                1,
                TileDef {
                    color: [1.0, 1.0, 1.0, 1.0],
                    solid: true,
                    uv_rect: Some([0.0, 0.0, 0.5, 1.0]),
                    texture: Some("atlas".to_string()),
                },
            )]),
        });
        world.spawn_record(tm);

        let mut cube = EntityRecord::new(StableId::INVALID);
        cube.transform3d = Some(Transform3D {
            position: Vec3::new(-0.9, 0.5, 0.0),
            rotation_euler: Vec3::new(0.2, 0.6, 0.0),
            scale: Vec3::ONE,
        });
        cube.mesh3d = Some(Mesh3D {
            primitive: MeshPrimitive::Cube,
            color: [0.90, 0.24, 0.11, 1.0],
            ..Default::default()
        });
        world.spawn_record(cube);

        let mut sphere = EntityRecord::new(StableId::INVALID);
        sphere.transform3d = Some(Transform3D {
            position: Vec3::new(1.0, 0.6, 0.2),
            rotation_euler: Vec3::ZERO,
            scale: Vec3::splat(1.1),
        });
        sphere.mesh3d = Some(Mesh3D {
            primitive: MeshPrimitive::Sphere,
            color: [0.09, 0.68, 0.62, 1.0],
            ..Default::default()
        });
        world.spawn_record(sphere);

        let mut renderer = HeadlessRenderer::new();
        let mut atlas = image::RgbaImage::new(4, 2);
        for x in 0..2 {
            for y in 0..2 {
                atlas.put_pixel(x, y, image::Rgba([230, 62, 28, 255]));
            }
        }
        for x in 2..4 {
            for y in 0..2 {
                atlas.put_pixel(x, y, image::Rgba([23, 174, 158, 255]));
            }
        }
        renderer.set_texture_atlas(atlas);

        let cfg = RenderConfig {
            width: 320,
            height: 200,
            ..Default::default()
        };
        let img2d = renderer.render_to_image(&world, &Camera2D::new(320, 200), &cfg);
        assert!(img2d.pixels().any(|p| p.0[0] > 200 && p.0[1] < 90));

        let png3d = renderer
            .render_3d_to_png_bytes(&world, &Camera3D::default(), &cfg)
            .unwrap();
        assert_eq!(&png3d[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn texture_manager_obj_gltf_loader_and_text2d_render_cleanly() {
        use base64::Engine as _;

        // 1. Multi-texture atlas packing + Text2D rendering
        let mut world = WrenWorld::new(3, 1.0 / 60.0);
        world.arena_bounds = Some([-120.0, -90.0, 120.0, 90.0]);

        let mut sp = EntityRecord::new(StableId::INVALID);
        sp.transform = Some(Transform2D::from_xy(-30.0, 0.0));
        sp.sprite = Some(Sprite {
            color: [1.0, 1.0, 1.0, 1.0],
            size: Vec2::new(40.0, 40.0),
            texture: Some("hero".to_string()),
            ..Default::default()
        });
        sp.text2d = Some(Text2D {
            content: "HERO".to_string(),
            color: [0.96, 0.72, 0.18, 1.0],
            scale: 2,
            z_order: 5,
            visible: true,
        });
        world.spawn_record(sp);

        // 2. Custom OBJ + glTF 3D meshes
        let obj = "v -0.6 -0.6 0.0\nv 0.6 -0.6 0.0\nv 0.0 0.7 0.0\nf 1 2 3\n";
        let mut bin = Vec::new();
        for f in [-0.5_f32, -0.5, 0.0, 0.5, -0.5, 0.0, 0.0, 0.6, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bin);
        let gltf = format!(
            r#"{{
                "asset": {{ "version": "2.0" }},
                "buffers": [{{ "uri": "data:application/octet-stream;base64,{b64}", "byteLength": {} }}],
                "bufferViews": [{{ "buffer": 0, "byteOffset": 0, "byteLength": {} }}],
                "accessors": [{{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }}],
                "meshes": [{{ "primitives": [{{ "attributes": {{ "POSITION": 0 }} }}] }}]
            }}"#,
            bin.len(),
            bin.len()
        );

        let mut renderer = HeadlessRenderer::new();
        renderer.register_texture(
            "hero",
            image::RgbaImage::from_pixel(16, 16, image::Rgba([23, 174, 158, 255])),
        );
        renderer.register_mesh_obj("tri_obj", obj).unwrap();
        renderer.register_mesh_gltf("tri_gltf", &gltf).unwrap();

        let mut e_obj = EntityRecord::new(StableId::INVALID);
        e_obj.transform3d = Some(Transform3D {
            position: Vec3::new(-0.8, 0.2, 0.0),
            ..Default::default()
        });
        e_obj.mesh3d = Some(Mesh3D {
            mesh_asset: Some("tri_obj".to_string()),
            color: [0.9, 0.24, 0.11, 1.0],
            ..Default::default()
        });
        world.spawn_record(e_obj);

        let mut e_gltf = EntityRecord::new(StableId::INVALID);
        e_gltf.transform3d = Some(Transform3D {
            position: Vec3::new(0.8, 0.2, 0.0),
            ..Default::default()
        });
        e_gltf.mesh3d = Some(Mesh3D {
            mesh_asset: Some("tri_gltf".to_string()),
            color: [0.1, 0.7, 0.6, 1.0],
            ..Default::default()
        });
        world.spawn_record(e_gltf);

        let cfg = RenderConfig {
            width: 320,
            height: 200,
            ..Default::default()
        };
        let img2d = renderer.render_to_image(&world, &Camera2D::new(320, 200), &cfg);
        assert!(img2d.pixels().any(|p| p.0[1] > 150 && p.0[2] > 140));
        assert!(img2d.pixels().any(|p| p.0[0] > 230 && p.0[1] > 170));

        let png3d = renderer
            .render_3d_to_png_bytes(&world, &Camera3D::default(), &cfg)
            .unwrap();
        assert_eq!(&png3d[..8], b"\x89PNG\r\n\x1a\n");
    }
}
