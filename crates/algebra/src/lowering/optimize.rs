//! Deterministic, opt-in selection between explicit controller candidates.
//!
//! The selector compares only the supplied candidates with the injected
//! metric. It does not discover candidates and does not claim a global
//! optimum.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use super::{LoweredController, LoweringMode};

type BestCandidate<S, L, C, Score> = Option<(Score, usize, LoweredController<S, L, C>)>;

/// The stable rank of the canonical, unoptimized candidate.
pub const CANONICAL_RANK: usize = 0;

/// A live-node sharing score.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct LiveNodes(pub u64);

/// A unique-table-hit sharing score.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct UniqueTableHits(pub u64);

/// An injected measure of sharing for one lowered controller.
pub trait SharingMetric<S, L, C> {
    /// The ordered score, with lower values preferred.
    type Score: Ord;
    /// The metric error.
    type Error;

    /// Measure one candidate without changing it.
    fn measure(&self, candidate: &LoweredController<S, L, C>) -> Result<Self::Score, Self::Error>;
}

/// One explicitly ranked lowering candidate.
pub struct ControllerCandidate<S, L, C> {
    rank: usize,
    controller: LoweredController<S, L, C>,
}

impl<S, L, C> ControllerCandidate<S, L, C> {
    /// Build a candidate with a stable tie-breaking rank.
    pub fn new(rank: usize, controller: LoweredController<S, L, C>) -> Self {
        Self { rank, controller }
    }

    /// The candidate's stable rank.
    pub fn rank(&self) -> usize {
        self.rank
    }

    /// The retained lowered controller.
    pub fn controller(&self) -> &LoweredController<S, L, C> {
        &self.controller
    }

    /// Consume the candidate into its rank and controller.
    pub fn into_parts(self) -> (usize, LoweredController<S, L, C>) {
        (self.rank, self.controller)
    }
}

/// A failed candidate selection.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum OptimizationError<E> {
    /// Two candidates, including the canonical candidate, share a rank.
    DuplicateRank {
        /// The duplicated stable rank.
        rank: usize,
    },
    /// The injected sharing metric failed.
    Metric(E),
}

/// Select the lowest-scoring candidate, breaking ties by stable rank.
///
/// Disabled mode returns the canonical controller immediately. It does
/// not inspect the candidate list, validate its ranks, or call the metric.
/// Enabled mode always includes the canonical candidate at rank zero.
pub fn select_candidate<S, L, C, M>(
    mode: LoweringMode,
    canonical: LoweredController<S, L, C>,
    candidates: Vec<ControllerCandidate<S, L, C>>,
    metric: &M,
) -> Result<LoweredController<S, L, C>, OptimizationError<M::Error>>
where
    M: SharingMetric<S, L, C>,
{
    if mode == LoweringMode::Disabled {
        return Ok(canonical);
    }

    let mut ranks = BTreeSet::from([CANONICAL_RANK]);
    for candidate in &candidates {
        if !ranks.insert(candidate.rank) {
            return Err(OptimizationError::DuplicateRank {
                rank: candidate.rank,
            });
        }
    }

    let mut ranked = Vec::with_capacity(candidates.len() + 1);
    ranked.push((CANONICAL_RANK, canonical));
    ranked.extend(candidates.into_iter().map(ControllerCandidate::into_parts));

    let mut best: BestCandidate<S, L, C, M::Score> = None;
    for (rank, controller) in ranked {
        let score = metric
            .measure(&controller)
            .map_err(OptimizationError::Metric)?;
        let replace = match &best {
            None => true,
            Some((best_score, best_rank, _)) => match score.cmp(best_score) {
                Ordering::Less => true,
                Ordering::Equal => rank < *best_rank,
                Ordering::Greater => false,
            },
        };
        if replace {
            best = Some((score, rank, controller));
        }
    }

    match best {
        Some((_, _, controller)) => Ok(controller),
        None => unreachable!("the canonical candidate is always ranked"),
    }
}
