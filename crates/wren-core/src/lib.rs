pub mod audio;
pub mod components;
pub mod hash;
pub mod id;
pub mod registry;
pub mod rng;

pub use audio::{AudioEvent, AudioWaveform, synthesize_wav_pcm16};
pub use components::{
    AgentBrain, Collider2D, Collider3D, ColliderShape, ColliderShape3D, EntityMeta, Health,
    Lifetime, Mesh3D, MeshPrimitive, Score, Sprite, SpriteAnimation, SpriteShape, Stats, Tag,
    Text2D, TileDef, Tilemap2D, Transform2D, Transform3D, Velocity, Velocity3D,
};
pub use glam::{Mat4, Vec2, Vec3};
pub use hash::{fnv1a64, fnv1a64_hex};
pub use id::{StableId, StableIdGenerator};
pub use registry::{ComponentRegistry, ComponentSchemaInfo};
pub use rng::{DeterministicRng, RngState};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stable_id_generator_is_monotonic_and_observes_existing() {
        let mut id_gen = StableIdGenerator::default();
        assert_eq!(id_gen.allocate(), StableId(1));
        assert_eq!(id_gen.allocate(), StableId(2));
        id_gen.observe(StableId(10));
        assert_eq!(id_gen.allocate(), StableId(11));
    }

    #[test]
    fn deterministic_rng_produces_identical_sequences_and_restores_word_pos() {
        let mut rng_a = DeterministicRng::new(42);
        let mut rng_b = DeterministicRng::new(42);

        for _ in 0..50 {
            assert_eq!(rng_a.next_u64(), rng_b.next_u64());
        }

        let saved = rng_a.state();
        let expected_next: Vec<u64> = (0..25).map(|_| rng_a.next_u64()).collect();

        let mut restored = DeterministicRng::from_state(&saved);
        let actual_next: Vec<u64> = (0..25).map(|_| restored.next_u64()).collect();
        assert_eq!(expected_next, actual_next);
    }

    #[test]
    fn component_registry_emits_schemas_and_validates_payloads() {
        let reg = ComponentRegistry::default_builtin();
        let names = reg.list_names();
        assert!(names.contains(&"transform"));
        assert!(names.contains(&"collider"));
        assert!(names.contains(&"sprite"));

        let valid_transform = json!({
            "position": [10.0, -5.0],
            "rotation": 0.5,
            "scale": [1.0, 1.0]
        });
        assert!(
            reg.validate_component_value("transform", &valid_transform)
                .is_ok()
        );

        let invalid_transform = json!({
            "position": "not-a-vec2"
        });
        assert!(
            reg.validate_component_value("transform", &invalid_transform)
                .is_err()
        );

        let schemas = reg.all_schemas_json();
        assert!(schemas.get("collider").is_some());
        assert!(schemas.get("sprite_anim").is_some());
        assert!(schemas.get("tilemap").is_some());
        assert!(schemas.get("transform3d").is_some());
        assert!(schemas.get("mesh3d").is_some());
        assert!(schemas.get("collider3d").is_some());
        assert!(schemas.get("velocity3d").is_some());
        assert!(schemas.get("text2d").is_some());
    }

    #[test]
    fn audio_synth_emits_valid_riff_wave_buffer() {
        let events = vec![
            AudioEvent {
                tick: 0,
                clip: "pickup".to_string(),
                waveform: AudioWaveform::Sine,
                freq_hz: 660.0,
                duration_ms: 80,
                volume: 0.4,
                position: None,
            },
            AudioEvent {
                tick: 6,
                clip: "noise_hit".to_string(),
                waveform: AudioWaveform::Noise,
                freq_hz: 240.0,
                duration_ms: 50,
                volume: 0.3,
                position: Some([10.0, 0.0]),
            },
        ];
        let wav_a = synthesize_wav_pcm16(&events, 22_050, 250, 1.0 / 60.0);
        let wav_b = synthesize_wav_pcm16(&events, 22_050, 250, 1.0 / 60.0);
        assert_eq!(&wav_a[0..4], b"RIFF");
        assert_eq!(&wav_a[8..12], b"WAVE");
        assert_eq!(wav_a, wav_b, "WAV synthesis must be deterministic");
        assert!(wav_a.len() > 44);
    }
}
