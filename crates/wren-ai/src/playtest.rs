use crate::assertions::{AssertionReport, AssertionRunner, WorldAssertion};
use crate::controller::AgentController;
use crate::observation::ObservationEncoder;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
use wren_core::StableId;
use wren_sim::{InputFrame, WorldSnapshot, WrenWorld};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlaytestConfig {
    pub ticks: u64,
    pub seeds: Vec<u64>,
    #[serde(default = "default_target")]
    pub target_name: String,
    #[serde(default = "default_periodic")]
    pub periodic_interval: u64,
    #[serde(default)]
    pub periodic_assertions: Vec<WorldAssertion>,
    #[serde(default)]
    pub final_assertions: Vec<WorldAssertion>,
}

fn default_target() -> String {
    "player".to_string()
}

fn default_periodic() -> u64 {
    30
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EpisodeSummary {
    pub seed: u64,
    pub ticks_executed: u64,
    pub final_hash: String,
    pub passed: bool,
    pub final_report: AssertionReport,
    pub periodic_failures: Vec<AssertionReport>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlaytestReport {
    pub passed: bool,
    pub total_ticks: u64,
    pub elapsed_ms: u64,
    pub episodes: Vec<EpisodeSummary>,
}

/// Runs multi-seed automated headless AI playtests over a starting `WorldSnapshot`.
pub fn run_playtest(
    base_snapshot: &WorldSnapshot,
    cfg: &PlaytestConfig,
    encoder: &ObservationEncoder,
    controller: &mut dyn AgentController,
    mut step_rule: impl FnMut(&mut WrenWorld, Option<&InputFrame>),
) -> PlaytestReport {
    #[cfg(not(target_arch = "wasm32"))]
    let start = Instant::now();
    let mut episodes = Vec::with_capacity(cfg.seeds.len());
    let mut total_ticks = 0u64;
    let mut all_passed = true;

    for &seed in &cfg.seeds {
        let mut seeded_snap = base_snapshot.clone();
        seeded_snap.rng.seed = seed;
        seeded_snap.rng.word_pos = 0;

        let mut world = WrenWorld::new(seed, seeded_snap.dt);
        let _ = world.restore(&seeded_snap);

        let mut periodic_failures = Vec::new();
        let interval = cfg.periodic_interval.max(1);

        for t in 1..=cfg.ticks {
            let target_id = world
                .find_by_name(&cfg.target_name)
                .or_else(|| world.entities_with_tag("player").into_iter().next())
                .unwrap_or(StableId(1));

            let input = encoder.encode(&world, target_id).map(|obs| {
                let action = controller.decide(&obs);
                let ei = action.to_entity_input();
                InputFrame {
                    tick: t,
                    entities: BTreeMap::from([(target_id, ei.clone())]),
                    default_player: Some(ei),
                }
            });

            world.step_with_rule(input.as_ref(), &mut step_rule);
            total_ticks += 1;

            if !cfg.periodic_assertions.is_empty() && t % interval == 0 {
                let rep = AssertionRunner::evaluate(&world, &cfg.periodic_assertions);
                if !rep.passed {
                    periodic_failures.push(rep);
                }
            }
        }

        let final_report = AssertionRunner::evaluate(&world, &cfg.final_assertions);
        let ep_passed = final_report.passed && periodic_failures.is_empty();
        if !ep_passed {
            all_passed = false;
        }

        episodes.push(EpisodeSummary {
            seed,
            ticks_executed: cfg.ticks,
            final_hash: world.state_hash(),
            passed: ep_passed,
            final_report,
            periodic_failures,
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    let elapsed_ms = start.elapsed().as_millis() as u64;
    #[cfg(target_arch = "wasm32")]
    let elapsed_ms = 0u64;

    PlaytestReport {
        passed: all_passed,
        total_ticks,
        elapsed_ms,
        episodes,
    }
}
