use crate::hash::fnv1a64;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Supported procedural synthesis waveforms for deterministic headless audio events.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AudioWaveform {
    #[default]
    Sine,
    Square,
    Triangle,
    Noise,
}

/// Deterministic audio event emitted during simulation ticks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AudioEvent {
    pub tick: u64,
    pub clip: String,
    #[serde(default)]
    pub waveform: AudioWaveform,
    #[serde(default = "default_freq")]
    pub freq_hz: f32,
    #[serde(default = "default_duration_ms")]
    pub duration_ms: u32,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default)]
    pub position: Option<[f32; 2]>,
}

fn default_freq() -> f32 {
    440.0
}

fn default_duration_ms() -> u32 {
    90
}

fn default_volume() -> f32 {
    0.25
}

/// Deterministically synthesizes a 16-bit mono RIFF/WAVE PCM buffer from timestamped `AudioEvent`s.
pub fn synthesize_wav_pcm16(
    events: &[AudioEvent],
    sample_rate: u32,
    total_duration_ms: u32,
    dt: f32,
) -> Vec<u8> {
    let sr = sample_rate.max(8_000);
    let total_samples = ((sr as u64 * total_duration_ms as u64) / 1000).max(1) as usize;
    let mut mix = vec![0.0_f32; total_samples];
    let safe_dt = if dt > 0.0 && dt.is_finite() {
        dt as f64
    } else {
        1.0 / 60.0
    };

    for (idx, ev) in events.iter().enumerate() {
        let start_sample = ((ev.tick as f64 * safe_dt) * sr as f64).round() as usize;
        if start_sample >= total_samples {
            continue;
        }
        let len_samples = ((sr as u64 * ev.duration_ms.max(1) as u64) / 1000).max(1) as usize;
        let end_sample = (start_sample + len_samples).min(total_samples);
        let freq = ev.freq_hz.clamp(20.0, 16_000.0);
        let vol = ev.volume.clamp(0.0, 1.0);
        let seed = fnv1a64(ev.clip.as_bytes()) ^ (ev.tick.wrapping_mul(0x9E3779B97F4A7C15)) ^ (idx as u64);

        for (offset, dst) in mix[start_sample..end_sample].iter_mut().enumerate() {
            let t = offset as f32 / sr as f32;
            let progress = offset as f32 / len_samples.max(1) as f32;
            let attack = (progress / 0.06).min(1.0);
            let decay = (1.0 - progress).powf(1.4);
            let env = attack * decay;

            let phase = (t * freq).fract();
            let sample = match ev.waveform {
                AudioWaveform::Sine => (phase * std::f32::consts::TAU).sin(),
                AudioWaveform::Square => {
                    if phase < 0.5 {
                        0.75
                    } else {
                        -0.75
                    }
                }
                AudioWaveform::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
                AudioWaveform::Noise => {
                    let mut x = seed.wrapping_add((offset as u64).wrapping_mul(0xBF58476D1CE4E5B9));
                    x = (x ^ (x >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
                    x = (x ^ (x >> 27)).wrapping_mul(0x94D049BB133111EB);
                    x ^= x >> 31;
                    ((x as f64 / u64::MAX as f64) * 2.0 - 1.0) as f32 * 0.8
                }
            };

            *dst += sample * vol * env;
        }
    }

    let data_bytes = (total_samples * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format = 1
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sr.to_le_bytes());
    out.extend_from_slice(&(sr * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for s in mix {
        let clamped = (s.tanh() * 32760.0).round().clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&clamped.to_le_bytes());
    }
    out
}
