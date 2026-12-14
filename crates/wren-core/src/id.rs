use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Persistent, deterministic entity identifier exposed across scenes, snapshots, MCP, and AI observations.
/// Raw ECS handles (`hecs::Entity`) are never exposed externally.
#[derive(
    Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct StableId(pub u64);

impl StableId {
    pub const INVALID: Self = Self(0);

    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    #[inline]
    pub const fn as_u64(self) -> u64 {
        self.0
    }
}

impl fmt::Display for StableId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Deterministic, serializable allocator for `StableId`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StableIdGenerator {
    next: u64,
}

impl Default for StableIdGenerator {
    fn default() -> Self {
        Self { next: 1 }
    }
}

impl StableIdGenerator {
    pub fn from_next(next: u64) -> Self {
        Self {
            next: next.max(1),
        }
    }

    pub fn next_raw(&self) -> u64 {
        self.next
    }

    pub fn allocate(&mut self) -> StableId {
        let id = StableId(self.next);
        self.next = self.next.saturating_add(1);
        id
    }

    /// Ensures the generator will never emit an ID <= `used.0`.
    pub fn observe(&mut self, used: StableId) {
        if used.0 >= self.next {
            self.next = used.0.saturating_add(1);
        }
    }
}
