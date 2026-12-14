use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::thread;
use wren_core::{AudioEvent, synthesize_wav_pcm16};

/// Non-blocking windowed audio worker that synthesizes `AudioEvent`s to WAV PCM16
/// and streams them to the host audio sink (`pw-play`, `paplay`, or `aplay`) when available.
pub struct LiveAudioPlayer {
    tx: Option<Sender<(Vec<AudioEvent>, f32)>>,
}

impl LiveAudioPlayer {
    pub fn spawn() -> Self {
        let player_cmd = ["pw-play", "paplay", "aplay"]
            .into_iter()
            .find(|cmd| {
                Command::new("which")
                    .arg(cmd)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            })
            .map(str::to_string);

        let Some(cmd_name) = player_cmd else {
            return Self { tx: None };
        };

        let (tx, rx) = mpsc::channel::<(Vec<AudioEvent>, f32)>();
        thread::spawn(move || {
            while let Ok((events, dt)) = rx.recv() {
                if events.is_empty() {
                    continue;
                }
                let max_dur = events
                    .iter()
                    .map(|e| e.duration_ms)
                    .max()
                    .unwrap_or(80)
                    .clamp(40, 1000);
                let normalized: Vec<AudioEvent> = events
                    .into_iter()
                    .map(|mut e| {
                        e.tick = 0;
                        e
                    })
                    .collect();
                let wav = synthesize_wav_pcm16(&normalized, 22_050, max_dur, dt);
                if let Ok(mut child) = Command::new(&cmd_name)
                    .arg("-")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(&wav);
                    }
                    let _ = child.wait();
                }
            }
        });

        Self { tx: Some(tx) }
    }

    pub fn play_events(&self, events: &[AudioEvent], dt: f32) {
        if events.is_empty() {
            return;
        }
        if let Some(ref tx) = self.tx {
            let _ = tx.send((events.to_vec(), dt));
        }
    }
}
