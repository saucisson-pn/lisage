//! Two-plane pool (M2-11, issue #23, statement C5): main and shadow
//! planes, mark-and-sweep collection, profiled compaction (the dead
//! threshold), and the pool metrics. Re-carried from the original
//! repository and adapted to this workspace: the trace vocabulary of
//! M2-9 is frozen (ten events, ADR-0104, draft), so the collection stays
//! silent here - it returns its [`StatsCollection`], it narrates nothing.
//!
//! The shadow plane carries the level-to-forms index, the main plane
//! carries the diagram nodes. Storage stays shared (C1); only the
//! traversal distinguishes the planes.

use std::collections::BTreeMap;

use lisage_algebra::interface::{Level, NodeId};

/// Plane of a node in the two-plane pool.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Plan {
    /// Main plane: the diagram nodes.
    Principal,
    /// Shadow plane: the level-to-forms index and auxiliary nodes.
    Shadow,
}

/// Numerator of the profiled compaction threshold: compact when the
/// dead slots reach one quarter of the total (`dead * 4 >= total`).
pub const THRESHOLD_COMPACTION_NUMERATOR: u64 = 1;

/// Denominator of the profiled compaction threshold.
pub const THRESHOLD_COMPACTION_DENOMINATOR: u64 = 4;

/// Percentage base of [`MetricsPool::rate_hit`] (percent, integer).
pub const BASE_PERCENTAGE: u64 = 100;

/// Pool metrics: the interning counters and the garbage-collection counters.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MetricsPool {
    /// Nodes created (a unique-table miss).
    pub creations: u64,
    /// Nodes shared (a unique-table hit, R-share).
    pub shared: u64,
    /// Live nodes after the last collection.
    pub live: u64,
    /// Nodes collected in total.
    pub dead: u64,
    /// Number of collections executed.
    pub collections: u64,
    /// Number of compactions executed.
    pub compactions: u64,
    /// Terminal singletons of the pool: one per distinct payload.
    pub terminals: u64,
}

impl MetricsPool {
    /// Cache hit rate: `shares / (creations + shares)` in percent, 0
    /// when nothing was interned.
    pub fn rate_hit(&self) -> u64 {
        let total = self.creations + self.shared;
        self.shared
            .checked_mul(BASE_PERCENTAGE)
            .and_then(|product| product.checked_div(total))
            .unwrap_or(0)
    }
}

/// Collection statistics: live, collected, whether the profiled compaction
/// ran, and the marking bitmap size in bytes (one bit per slot).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StatsCollection {
    /// Live nodes (reached from the roots).
    pub live: u64,
    /// Collected nodes (tombstoned).
    pub collected: u64,
    /// Compaction performed (the dead threshold was reached).
    pub compaction: bool,
    /// Marking bitmap size in bytes at this garbage collection.
    pub mark_bytes: u64,
}

/// Two-plane pool entry: the plane plus the form - the form leaves a
/// tombstone after a garbage-collection sweep.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct NodeEntry<Key, Payload> {
    /// Plane of the node.
    pub plan: Plan,
    /// The stored form; `None` marks a tombstone.
    pub form: Option<lisage_algebra::interface::Form<Key, Payload>>,
}

/// Shadow-plane index: the live nodes of each level. One `Vec` per
/// level: the push at creation is amortized, and no duplicate can
/// appear (the unique table creates one node per form); the garbage-collection sweep
/// and the compaction rebuild keep the same semantics.
pub(crate) type IndexLevels = BTreeMap<Level, Vec<NodeId>>;

/// Decides whether the profiled compaction threshold is reached.
pub fn threshold_reached(dead: u64, total: u64) -> bool {
    dead * THRESHOLD_COMPACTION_DENOMINATOR >= total * THRESHOLD_COMPACTION_NUMERATOR && total > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hit_rate_is_pinned_in_percent() {
        let mut metrics = MetricsPool::default();
        assert_eq!(
            metrics.rate_hit(),
            0,
            "nothing interned: zero, not a division by zero"
        );
        metrics.creations = 3;
        metrics.shared = 1;
        assert_eq!(
            metrics.rate_hit(),
            25,
            "1 share of 4 interning events is 25%"
        );
        metrics.creations = 0;
        metrics.shared = 2;
        assert_eq!(metrics.rate_hit(), 100, "only shares: 100%");
    }

    #[test]
    fn the_compaction_threshold_is_pinned_at_the_boundary() {
        assert!(
            threshold_reached(1, 4),
            "dead x 4 >= total fires at equality"
        );
        assert!(
            !threshold_reached(1, 5),
            "below the boundary it does not fire"
        );
        assert!(!threshold_reached(0, 0), "an empty pool never compacts");
    }
}
