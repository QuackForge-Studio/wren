use glam::Vec2;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wren_core::{EntityMeta, Health, Score, StableId, Tag, Transform2D, Velocity};
use wren_sim::{WrenWorld, entities_in_radius, raycast_2d};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NearbyEntityObs {
    pub id: StableId,
    pub name: Option<String>,
    pub tags: Vec<String>,
    pub relative_pos: [f32; 2],
    pub distance: f32,
    pub velocity: [f32; 2],
    pub health_ratio: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RaySensorObs {
    pub angle_rad: f32,
    pub hit_distance: f32,
    pub hit_tag: Option<String>,
}

/// Structured spatial/semantic world observation for RL, heuristic bots, or async LLM NPCs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentObservation {
    pub tick: u64,
    pub self_id: StableId,
    pub position: [f32; 2],
    pub velocity: [f32; 2],
    pub health_ratio: Option<f32>,
    pub score: i64,
    pub arena_bounds: Option<[f32; 4]>,
    pub nearby: Vec<NearbyEntityObs>,
    pub rays: Vec<RaySensorObs>,
    pub globals: BTreeMap<String, f64>,
    pub recent_event_count: usize,
}

#[derive(Clone, Debug)]
pub struct ObservationEncoder {
    pub sight_radius: f32,
    pub max_nearby: usize,
    pub ray_count: usize,
    pub ray_range: f32,
}

impl Default for ObservationEncoder {
    fn default() -> Self {
        Self {
            sight_radius: 480.0,
            max_nearby: 16,
            ray_count: 8,
            ray_range: 260.0,
        }
    }
}

impl ObservationEncoder {
    pub fn encode(&self, world: &WrenWorld, self_id: StableId) -> Option<AgentObservation> {
        let tr = world.get_component::<Transform2D>(self_id)?.clone();
        let vel = world
            .get_component::<Velocity>(self_id)
            .map(|v| v.linear)
            .unwrap_or(Vec2::ZERO);
        let health_ratio = world
            .get_component::<Health>(self_id)
            .map(|h| (h.current / h.max.max(1.0)).clamp(0.0, 1.0));
        let score = world
            .get_component::<Score>(self_id)
            .map(|s| s.value)
            .unwrap_or(0);

        let mut nearby = Vec::new();
        for (other_id, dist) in entities_in_radius(world, tr.position, self.sight_radius) {
            if other_id == self_id {
                continue;
            }
            if nearby.len() >= self.max_nearby {
                break;
            }
            let Some(other_tr) = world.get_component::<Transform2D>(other_id) else {
                continue;
            };
            let rel = other_tr.position - tr.position;
            let other_vel = world
                .get_component::<Velocity>(other_id)
                .map(|v| v.linear)
                .unwrap_or(Vec2::ZERO);
            let name = world
                .get_component::<EntityMeta>(other_id)
                .and_then(|m| m.name.clone());
            let tags = world
                .get_component::<Tag>(other_id)
                .map(|t| t.tags.iter().cloned().collect())
                .unwrap_or_default();
            let other_hp = world
                .get_component::<Health>(other_id)
                .map(|h| (h.current / h.max.max(1.0)).clamp(0.0, 1.0));

            nearby.push(NearbyEntityObs {
                id: other_id,
                name,
                tags,
                relative_pos: [rel.x, rel.y],
                distance: dist,
                velocity: [other_vel.x, other_vel.y],
                health_ratio: other_hp,
            });
        }

        let mut rays = Vec::with_capacity(self.ray_count);
        for i in 0..self.ray_count {
            let angle = (i as f32) * (std::f32::consts::TAU / self.ray_count.max(1) as f32);
            let dir = Vec2::new(angle.cos(), angle.sin());
            let hit = raycast_2d(world, tr.position, dir, self.ray_range, Some(self_id), u32::MAX);
            rays.push(RaySensorObs {
                angle_rad: angle,
                hit_distance: hit.as_ref().map(|h| h.distance).unwrap_or(self.ray_range),
                hit_tag: hit.and_then(|h| h.tags.into_iter().next()),
            });
        }

        Some(AgentObservation {
            tick: world.tick,
            self_id,
            position: [tr.position.x, tr.position.y],
            velocity: [vel.x, vel.y],
            health_ratio,
            score,
            arena_bounds: world.arena_bounds,
            nearby,
            rays,
            globals: world.globals.clone(),
            recent_event_count: world.recent_events.len(),
        })
    }

    /// Fixed-length normalized feature vector `[self_pos(2), self_vel(2), hp(1), nearest_pickup(3), nearest_enemy(3), ray_distances(N)]`
    /// ready for RL policies (Burn / Candle / PyTorch IPC).
    pub fn encode_tensor(&self, obs: &AgentObservation) -> Vec<f32> {
        let norm_scale = self.sight_radius.max(1.0);
        let mut out = Vec::with_capacity(11 + obs.rays.len());

        out.push(obs.position[0] / norm_scale);
        out.push(obs.position[1] / norm_scale);
        out.push(obs.velocity[0] / 300.0);
        out.push(obs.velocity[1] / 300.0);
        out.push(obs.health_ratio.unwrap_or(1.0));

        let nearest_pickup = obs
            .nearby
            .iter()
            .find(|e| e.tags.iter().any(|t| t == "orb" || t == "pickup"));
        match nearest_pickup {
            Some(p) => {
                out.push(p.relative_pos[0] / norm_scale);
                out.push(p.relative_pos[1] / norm_scale);
                out.push(1.0 - (p.distance / norm_scale).clamp(0.0, 1.0));
            }
            None => out.extend_from_slice(&[0.0, 0.0, 0.0]),
        }

        let nearest_enemy = obs
            .nearby
            .iter()
            .find(|e| e.tags.iter().any(|t| t == "enemy" || t == "sentinel" || t == "hazard"));
        match nearest_enemy {
            Some(e) => {
                out.push(e.relative_pos[0] / norm_scale);
                out.push(e.relative_pos[1] / norm_scale);
                out.push(1.0 - (e.distance / norm_scale).clamp(0.0, 1.0));
            }
            None => out.extend_from_slice(&[0.0, 0.0, 0.0]),
        }

        for r in &obs.rays {
            out.push((r.hit_distance / self.ray_range.max(1.0)).clamp(0.0, 1.0));
        }

        out
    }
}
