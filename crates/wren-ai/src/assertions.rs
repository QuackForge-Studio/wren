use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use wren_core::{Collider2D, ColliderShape, Health, Score, StableId, Transform2D};
use wren_sim::WrenWorld;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CompareOp {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
}

impl CompareOp {
    pub fn eval_f64(self, left: f64, right: f64) -> bool {
        match self {
            Self::Eq => (left - right).abs() <= 1e-6,
            Self::Ne => (left - right).abs() > 1e-6,
            Self::Gt => left > right,
            Self::Ge => left >= right,
            Self::Lt => left < right,
            Self::Le => left <= right,
        }
    }

    pub fn eval_usize(self, left: usize, right: usize) -> bool {
        match self {
            Self::Eq => left == right,
            Self::Ne => left != right,
            Self::Gt => left > right,
            Self::Ge => left >= right,
            Self::Lt => left < right,
            Self::Le => left <= right,
        }
    }
}

/// Declarative world invariant assertions verified during automated headless QA & MCP calls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorldAssertion {
    EntityExists {
        #[serde(default)]
        id: Option<StableId>,
        #[serde(default)]
        name: Option<String>,
    },
    EntityNotExists {
        #[serde(default)]
        id: Option<StableId>,
        #[serde(default)]
        name: Option<String>,
    },
    EntityCount {
        #[serde(default)]
        tag: Option<String>,
        op: CompareOp,
        value: usize,
    },
    WithinBounds {
        #[serde(default)]
        id: Option<StableId>,
        #[serde(default)]
        name: Option<String>,
        bounds: [f32; 4],
    },
    NoOverlap {
        #[serde(default)]
        tag_a: Option<String>,
        #[serde(default)]
        tag_b: Option<String>,
        min_gap: f32,
    },
    MinDistance {
        name_a: String,
        name_b: String,
        min_distance: f32,
    },
    MaxDistance {
        name_a: String,
        name_b: String,
        max_distance: f32,
    },
    GlobalCompare {
        key: String,
        op: CompareOp,
        value: f64,
    },
    HealthAbove {
        #[serde(default)]
        id: Option<StableId>,
        #[serde(default)]
        name: Option<String>,
        min_health: f32,
    },
    ScoreAtLeast {
        #[serde(default)]
        id: Option<StableId>,
        #[serde(default)]
        name: Option<String>,
        min_score: i64,
    },
    #[serde(rename = "no_nan_transforms")]
    NoNaNTransforms,
    StateHashEquals {
        expected: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AssertionOutcome {
    pub index: usize,
    pub passed: bool,
    pub description: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AssertionReport {
    pub tick: u64,
    pub passed: bool,
    pub total: usize,
    pub failed_count: usize,
    pub outcomes: Vec<AssertionOutcome>,
}

fn resolve_id(world: &WrenWorld, id: Option<StableId>, name: Option<&str>) -> Option<StableId> {
    if let Some(eid) = id {
        world.contains(eid).then_some(eid)
    } else if let Some(n) = name {
        world.find_by_name(n)
    } else {
        None
    }
}

pub struct AssertionRunner;

impl AssertionRunner {
    pub fn evaluate(world: &WrenWorld, assertions: &[WorldAssertion]) -> AssertionReport {
        let mut outcomes = Vec::with_capacity(assertions.len());
        let mut failed_count = 0;

        for (index, assertion) in assertions.iter().enumerate() {
            let (passed, description, detail) = eval_one(world, assertion);
            if !passed {
                failed_count += 1;
            }
            outcomes.push(AssertionOutcome {
                index,
                passed,
                description,
                detail,
            });
        }

        AssertionReport {
            tick: world.tick,
            passed: failed_count == 0,
            total: assertions.len(),
            failed_count,
            outcomes,
        }
    }
}

fn eval_one(world: &WrenWorld, assertion: &WorldAssertion) -> (bool, String, String) {
    match assertion {
        WorldAssertion::EntityExists { id, name } => {
            let found = resolve_id(world, *id, name.as_deref());
            let label = format!("entity_exists(id={id:?}, name={name:?})");
            match found {
                Some(eid) => (true, label, format!("found {eid}")),
                None => (false, label, "entity missing".to_string()),
            }
        }
        WorldAssertion::EntityNotExists { id, name } => {
            let found = resolve_id(world, *id, name.as_deref());
            let label = format!("entity_not_exists(id={id:?}, name={name:?})");
            match found {
                None => (true, label, "entity absent".to_string()),
                Some(eid) => (false, label, format!("entity still exists as {eid}")),
            }
        }
        WorldAssertion::EntityCount { tag, op, value } => {
            let count = match tag.as_deref() {
                Some(t) => world.entities_with_tag(t).len(),
                None => world.entity_count(),
            };
            let ok = op.eval_usize(count, *value);
            (
                ok,
                format!("entity_count(tag={tag:?} {op:?} {value})"),
                format!("actual count={count}"),
            )
        }
        WorldAssertion::WithinBounds { id, name, bounds } => {
            let label = format!("within_bounds(id={id:?}, name={name:?})");
            let Some(eid) = resolve_id(world, *id, name.as_deref()) else {
                return (false, label, "entity missing".to_string());
            };
            let Some(tr) = world.get_component::<Transform2D>(eid) else {
                return (false, label, "entity has no Transform2D".to_string());
            };
            let p = tr.position;
            let ok = p.x >= bounds[0]
                && p.y >= bounds[1]
                && p.x <= bounds[2]
                && p.y <= bounds[3];
            (
                ok,
                label,
                format!("pos=[{:.2}, {:.2}], bounds={bounds:?}", p.x, p.y),
            )
        }
        WorldAssertion::NoOverlap {
            tag_a,
            tag_b,
            min_gap,
        } => {
            let ids_a = match tag_a.as_deref() {
                Some(t) => world.entities_with_tag(t),
                None => world.all_ids(),
            };
            let ids_b = match tag_b.as_deref() {
                Some(t) => world.entities_with_tag(t),
                None => world.all_ids(),
            };
            let mut violation: Option<String> = None;
            for &a in &ids_a {
                let Some(ta) = world.get_component::<Transform2D>(a) else {
                    continue;
                };
                let ra = collider_radius(world.get_component::<Collider2D>(a).as_deref());
                for &b in &ids_b {
                    if a == b {
                        continue;
                    }
                    let Some(tb) = world.get_component::<Transform2D>(b) else {
                        continue;
                    };
                    let rb = collider_radius(world.get_component::<Collider2D>(b).as_deref());
                    let dist = (ta.position - tb.position).length();
                    if dist < ra + rb + *min_gap {
                        violation = Some(format!(
                            "{a} and {b} distance={dist:.2} < required {:.2}",
                            ra + rb + *min_gap
                        ));
                        break;
                    }
                }
                if violation.is_some() {
                    break;
                }
            }
            let label = format!("no_overlap({tag_a:?}, {tag_b:?})");
            match violation {
                None => (true, label, "no overlaps detected".to_string()),
                Some(v) => (false, label, v),
            }
        }
        WorldAssertion::MinDistance {
            name_a,
            name_b,
            min_distance,
        } => eval_pair_dist(world, name_a, name_b, *min_distance, true),
        WorldAssertion::MaxDistance {
            name_a,
            name_b,
            max_distance,
        } => eval_pair_dist(world, name_a, name_b, *max_distance, false),
        WorldAssertion::GlobalCompare { key, op, value } => {
            let actual = world.globals.get(key).copied().unwrap_or(0.0);
            let ok = op.eval_f64(actual, *value);
            (
                ok,
                format!("global({key} {op:?} {value})"),
                format!("actual={actual}"),
            )
        }
        WorldAssertion::HealthAbove {
            id,
            name,
            min_health,
        } => {
            let label = format!("health_above(id={id:?}, name={name:?}, >= {min_health})");
            let Some(eid) = resolve_id(world, *id, name.as_deref()) else {
                return (false, label, "entity missing".to_string());
            };
            let Some(h) = world.get_component::<Health>(eid) else {
                return (false, label, "entity has no Health".to_string());
            };
            (
                h.current >= *min_health,
                label,
                format!("health={:.2}/{:.2}", h.current, h.max),
            )
        }
        WorldAssertion::ScoreAtLeast {
            id,
            name,
            min_score,
        } => {
            let label = format!("score_at_least(id={id:?}, name={name:?}, >= {min_score})");
            let Some(eid) = resolve_id(world, *id, name.as_deref()) else {
                return (false, label, "entity missing".to_string());
            };
            let Some(s) = world.get_component::<Score>(eid) else {
                return (false, label, "entity has no Score".to_string());
            };
            (s.value >= *min_score, label, format!("score={}", s.value))
        }
        WorldAssertion::NoNaNTransforms => {
            let mut bad = Vec::new();
            for id in world.all_ids() {
                if let Some(tr) = world.get_component::<Transform2D>(id)
                    && (!tr.position.is_finite()
                        || !tr.rotation.is_finite()
                        || !tr.scale.is_finite())
                {
                    bad.push(format!("{id}"));
                }
            }
            (
                bad.is_empty(),
                "no_nan_transforms".to_string(),
                if bad.is_empty() {
                    "all transforms finite".to_string()
                } else {
                    format!("non-finite transforms on {}", bad.join(", "))
                },
            )
        }
        WorldAssertion::StateHashEquals { expected } => {
            let actual = world.state_hash();
            (
                actual == *expected,
                "state_hash_equals".to_string(),
                format!("expected={expected}, actual={actual}"),
            )
        }
    }
}

fn eval_pair_dist(
    world: &WrenWorld,
    name_a: &str,
    name_b: &str,
    threshold: f32,
    is_min: bool,
) -> (bool, String, String) {
    let label = if is_min {
        format!("min_distance({name_a}, {name_b} >= {threshold})")
    } else {
        format!("max_distance({name_a}, {name_b} <= {threshold})")
    };
    let (Some(a), Some(b)) = (world.find_by_name(name_a), world.find_by_name(name_b)) else {
        return (false, label, "one or both entities missing".to_string());
    };
    let (Some(ta), Some(tb)) = (
        world.get_component::<Transform2D>(a),
        world.get_component::<Transform2D>(b),
    ) else {
        return (false, label, "missing Transform2D".to_string());
    };
    let dist = (ta.position - tb.position).length();
    let ok = if is_min {
        dist >= threshold
    } else {
        dist <= threshold
    };
    (ok, label, format!("distance={dist:.2}"))
}

fn collider_radius(col: Option<&Collider2D>) -> f32 {
    match col.map(|c| &c.shape) {
        Some(ColliderShape::Circle { radius }) => *radius,
        Some(ColliderShape::Aabb { half_extents }) => half_extents.x.min(half_extents.y),
        None => 0.0,
    }
}
