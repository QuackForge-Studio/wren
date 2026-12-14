use crate::action::AgentAction;
use crate::observation::AgentObservation;
use glam::Vec2;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

pub trait AgentController {
    fn name(&self) -> &str;
    fn decide(&mut self, obs: &AgentObservation) -> AgentAction;
}

/// Deterministic heuristic arena bot:
/// seeks nearest orb/pickup, avoids walls/enemies/hazards, fires primary at nearby threats, and dashes out of danger.
#[derive(Clone, Debug, Default)]
pub struct HeuristicArenaBot {
    pub avoid_radius: f32,
    pub fire_range: f32,
}

impl HeuristicArenaBot {
    pub fn new() -> Self {
        Self {
            avoid_radius: 115.0,
            fire_range: 240.0,
        }
    }
}

impl AgentController for HeuristicArenaBot {
    fn name(&self) -> &str {
        "heuristic_arena_bot"
    }

    fn decide(&mut self, obs: &AgentObservation) -> AgentAction {
        let mut steer = Vec2::ZERO;
        let mut nearest_enemy: Option<(Vec2, f32)> = None;
        let mut nearest_orb: Option<(Vec2, f32)> = None;

        for ent in &obs.nearby {
            let rel = Vec2::new(ent.relative_pos[0], ent.relative_pos[1]);
            let is_pickup = ent.tags.iter().any(|t| t == "orb" || t == "pickup");
            let is_threat = ent
                .tags
                .iter()
                .any(|t| t == "enemy" || t == "sentinel" || t == "hazard");
            let is_wall = ent.tags.iter().any(|t| t == "wall" || t == "obstacle");

            if is_pickup {
                if nearest_orb.as_ref().is_none_or(|(_, d)| ent.distance < *d) {
                    nearest_orb = Some((rel, ent.distance));
                }
            } else if is_threat {
                if nearest_enemy.as_ref().is_none_or(|(_, d)| ent.distance < *d) {
                    nearest_enemy = Some((rel, ent.distance));
                }
                if ent.distance < self.avoid_radius && ent.distance > 1e-3 {
                    let away = -rel / ent.distance;
                    let strength = (self.avoid_radius - ent.distance) / self.avoid_radius;
                    steer += away * (1.8 * strength);
                }
            } else if is_wall && ent.distance < 65.0 && ent.distance > 1e-3 {
                let away = -rel / ent.distance;
                steer += away * ((65.0 - ent.distance) / 65.0) * 1.1;
            }
        }

        if let Some((orb_rel, dist)) = nearest_orb
            && dist > 1e-3
        {
            steer += (orb_rel / dist) * 1.4;
        } else {
            // Orbit center gently if no orbs are visible yet
            let pos = Vec2::new(obs.position[0], obs.position[1]);
            if pos.length() > 40.0 {
                steer += -pos.normalize() * 0.8;
            } else {
                let angle = (obs.tick as f32) * 0.05;
                steer += Vec2::new(angle.cos(), angle.sin()) * 0.7;
            }
        }

        // Keep away from arena borders
        if let Some([min_x, min_y, max_x, max_y]) = obs.arena_bounds {
            let margin = 48.0;
            if obs.position[0] < min_x + margin {
                steer.x += 1.2;
            } else if obs.position[0] > max_x - margin {
                steer.x -= 1.2;
            }
            if obs.position[1] < min_y + margin {
                steer.y += 1.2;
            } else if obs.position[1] > max_y - margin {
                steer.y -= 1.2;
            }
        }

        let move_vec = if steer.length_squared() > 1e-6 {
            steer.normalize()
        } else {
            Vec2::X
        };

        let (aim_vec, primary, dash) = match nearest_enemy {
            Some((rel, dist)) if dist > 1e-3 => {
                (rel / dist, dist <= self.fire_range, dist < 64.0)
            }
            _ => (move_vec, false, false),
        };

        AgentAction {
            move_dir: [move_vec.x, move_vec.y],
            aim_dir: [aim_vec.x, aim_vec.y],
            primary,
            secondary: false,
            dash,
        }
        .normalized()
    }
}

/// Deterministic scripted action schedule keyed by tick.
pub struct ScriptedController {
    pub actions: BTreeMap<u64, AgentAction>,
    pub default_action: AgentAction,
}

impl AgentController for ScriptedController {
    fn name(&self) -> &str {
        "scripted_controller"
    }

    fn decide(&mut self, obs: &AgentObservation) -> AgentAction {
        self.actions
            .get(&obs.tick)
            .cloned()
            .unwrap_or_else(|| self.default_action.clone())
    }
}

/// Non-blocking async bridge so LLM or slow external planners never stall the 60Hz simulation loop.
/// Sends observations to a background worker thread and always returns the latest computed `AgentAction` immediately.
pub struct AsyncAgentBridge {
    name: String,
    obs_tx: Sender<AgentObservation>,
    act_rx: Receiver<AgentAction>,
    last_action: AgentAction,
}

impl AsyncAgentBridge {
    pub fn spawn<F>(name: impl Into<String>, mut planner: F) -> Self
    where
        F: FnMut(AgentObservation) -> AgentAction + Send + 'static,
    {
        let (obs_tx, obs_rx) = channel::<AgentObservation>();
        let (act_tx, act_rx) = channel::<AgentAction>();

        thread::spawn(move || {
            while let Ok(mut latest) = obs_rx.recv() {
                // Coalesce queued observations so the async planner always evaluates the freshest state
                while let Ok(newer) = obs_rx.try_recv() {
                    latest = newer;
                }
                let action = planner(latest);
                if act_tx.send(action).is_err() {
                    break;
                }
            }
        });

        Self {
            name: name.into(),
            obs_tx,
            act_rx,
            last_action: AgentAction::default(),
        }
    }
}

impl AgentController for AsyncAgentBridge {
    fn name(&self) -> &str {
        &self.name
    }

    fn decide(&mut self, obs: &AgentObservation) -> AgentAction {
        let _ = self.obs_tx.send(obs.clone());
        while let Ok(act) = self.act_rx.try_recv() {
            self.last_action = act;
        }
        self.last_action.clone()
    }
}

/// NDJSON stdin/stdout IPC controller for external Python/RL/Node agents.
pub struct IpcAgentController {
    name: String,
    child: Option<Child>,
    writer: Box<dyn Write + Send>,
    reader: BufReader<Box<dyn std::io::Read + Send>>,
    fallback: AgentAction,
}

impl IpcAgentController {
    pub fn from_streams(
        name: impl Into<String>,
        writer: Box<dyn Write + Send>,
        reader: Box<dyn std::io::Read + Send>,
    ) -> Self {
        Self {
            name: name.into(),
            child: None,
            writer,
            reader: BufReader::new(reader),
            fallback: AgentAction::default(),
        }
    }

    pub fn spawn_process(program: &str, args: &[&str]) -> Result<Self, std::io::Error> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;

        let stdin = child.stdin.take().expect("stdin piped");
        let stdout = child.stdout.take().expect("stdout piped");

        Ok(Self {
            name: format!("ipc:{program}"),
            child: Some(child),
            writer: Box::new(stdin),
            reader: BufReader::new(Box::new(stdout)),
            fallback: AgentAction::default(),
        })
    }
}

impl Drop for IpcAgentController {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl AgentController for IpcAgentController {
    fn name(&self) -> &str {
        &self.name
    }

    fn decide(&mut self, obs: &AgentObservation) -> AgentAction {
        let Ok(line) = serde_json::to_string(obs) else {
            return self.fallback.clone();
        };
        if writeln!(self.writer, "{line}").is_err() || self.writer.flush().is_err() {
            return self.fallback.clone();
        }
        let mut resp = String::new();
        match self.reader.read_line(&mut resp) {
            Ok(n) if n > 0 => serde_json::from_str::<AgentAction>(resp.trim())
                .unwrap_or_else(|_| self.fallback.clone()),
            _ => self.fallback.clone(),
        }
    }
}
