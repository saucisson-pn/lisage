//! The one-dimensional region algebra (M2-13, issue #25): the keys of
//! the continuous delta read regions, not points - one inclusive
//! integer segment, or the empty region, the canonical default. The
//! key contract declares the region axes on the controller side
//! (specification 10, question 9): the coverage of R-transparent
//! weighs the union of the arcs' regions (one interval spans the
//! whole level alone, where the point reading counts the arcs), the
//! fold weighs the measure of each region under the counting
//! semiring (the integral, at this grain the discrete points), the
//! intersection guards the well-typedness of the arcs' partition.
//! The pool stays blind (ADR-0103, draft): it routes on the canonical
//! forms, never on the regions.
//!
//! The original never delivered the fragments (issues #83 and #85 of
//! its backlog, checked by search: only the documents mention them):
//! this module is a new delivery, not a re-port. The polyhedral
//! regions with polynomial densities stay the ADD/MTBDD candidate
//! (M5-4, roadmap section 9).

use crate::interface::{KeyAlgebra, Level};

/// A one-dimensional region over the integer points: the empty
/// region, or one inclusive segment [start, end]. The empty region
/// is the canonical default D^def of the region levels (the payload
/// carries the D_delta side, statement A8).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Region1 {
    /// The empty region: the canonical default.
    Empty,
    /// The inclusive integer segment [start, end].
    Segment {
        /// First point of the segment.
        start: u32,
        /// Last point of the segment.
        end: u32,
    },
}

impl Region1 {
    /// True when the region contains `point`. The membership stays a
    /// method of the key type, not of the contract: the pool never
    /// reads it, the walking side does.
    pub fn contains(&self, point: u32) -> bool {
        match self {
            Region1::Empty => false,
            Region1::Segment { start, end } => *start <= point && point <= *end,
        }
    }
}

/// Key algebra of the one-dimensional regions (M2-13, issue #25): the
/// inclusive integer segments of the domain [0, domain), the empty
/// region the canonical default. The region axes override the point
/// reading of the contract: the coverage is the union sweep, the
/// measure the segment length, the intersection the segment overlap.
pub struct RegionKeys {
    /// Exclusive bound of every level's domain: [0, domain).
    pub domain: u32,
}

impl KeyAlgebra for RegionKeys {
    type Key = Region1;

    /// Canonical writing of a segment: clamped to the level's domain,
    /// the inverted and the fully out-of-domain spellings the empty
    /// region. Two spellings of one region share one writing, or
    /// hash-consing would violate C1.
    fn normal_form(&self, key: &Region1) -> Region1 {
        match key {
            Region1::Empty => Region1::Empty,
            Region1::Segment { start, end } => {
                if start > end || *start >= self.domain {
                    return Region1::Empty;
                }
                Region1::Segment {
                    start: *start,
                    end: (*end).min(self.domain - 1),
                }
            }
        }
    }

    /// Measure of the level's whole domain: the counting semiring
    /// weighs the points (question 9). The fold admissibility
    /// condition A4 reads the same number as the point levels.
    fn cardinality(&self, _level: Level) -> u64 {
        self.domain as u64
    }

    /// The empty region is the designated default D^def of the
    /// continuous delta.
    fn default(&self, _level: Level) -> Region1 {
        Region1::Empty
    }

    /// Coverage of the level's domain by the union of the regions: the
    /// sweep from 0, one interval able to span the whole level alone.
    /// The point reading counts the arcs; the region reading weighs
    /// their union (the R-transparent guard, issue #25).
    fn covers(&self, _level: Level, keys: &[Region1]) -> bool {
        let mut spans: Vec<(u32, u32)> = keys
            .iter()
            .filter_map(|key| match key {
                Region1::Segment { start, end } => Some((*start, *end)),
                Region1::Empty => None,
            })
            .collect();
        spans.sort_unstable();
        let mut reached = 0u32;
        for (start, end) in spans {
            if start > reached {
                return false;
            }
            reached = reached.max(end + 1);
        }
        reached >= self.domain
    }

    /// Measure of a region under the counting semiring: the length of
    /// the segment, zero for the empty region. The fold as an
    /// integral (question 9) weighs each arc by its region's measure
    /// at this grain - the discrete counting measure, the polyhedral
    /// densities are the ADD/MTBDD candidate (M5-4).
    fn measure(&self, _level: Level, key: &Region1) -> u64 {
        match key {
            Region1::Empty => 0,
            Region1::Segment { start, end } => (end - start + 1) as u64,
        }
    }

    /// Intersection guard of the region well-typedness: two arcs of
    /// one node share a point only when their segments overlap - the
    /// empty region intersects nothing, itself included (it holds no
    /// point to read twice).
    fn intersects(&self, left: &Region1, right: &Region1) -> bool {
        match (left, right) {
            (Region1::Segment { start: a, end: b }, Region1::Segment { start: c, end: d }) => {
                a <= d && c <= b
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clamped_spellings_share_one_canonical_region() {
        let keys = RegionKeys { domain: 8 };
        assert_eq!(
            keys.normal_form(&Region1::Segment { start: 0, end: 100 }),
            Region1::Segment { start: 0, end: 7 }
        );
        assert_eq!(
            keys.normal_form(&Region1::Segment { start: 0, end: 7 }),
            Region1::Segment { start: 0, end: 7 }
        );
        assert_eq!(
            keys.normal_form(&Region1::Segment { start: 5, end: 10 }),
            Region1::Segment { start: 5, end: 7 }
        );
        assert_eq!(
            keys.normal_form(&Region1::Segment { start: 8, end: 10 }),
            Region1::Empty
        );
        assert_eq!(
            keys.normal_form(&Region1::Segment { start: 3, end: 2 }),
            Region1::Empty
        );
        assert_eq!(keys.normal_form(&Region1::Empty), Region1::Empty);
    }

    #[test]
    fn the_domain_is_the_cardinality_and_the_empty_region_the_default() {
        let keys = RegionKeys { domain: 8 };
        assert_eq!(keys.cardinality(Level(0)), 8);
        assert_eq!(keys.default(Level(0)), Region1::Empty);
    }

    #[test]
    fn one_interval_spans_the_whole_level_alone() {
        let keys = RegionKeys { domain: 8 };
        assert!(keys.covers(Level(0), &[Region1::Segment { start: 0, end: 7 }]));
        assert!(keys.covers(
            Level(0),
            &[
                Region1::Segment { start: 0, end: 3 },
                Region1::Segment { start: 4, end: 7 }
            ]
        ));
        assert!(!keys.covers(
            Level(0),
            &[
                Region1::Segment { start: 0, end: 1 },
                Region1::Segment { start: 3, end: 3 }
            ]
        ));
        assert!(!keys.covers(Level(0), &[Region1::Segment { start: 1, end: 7 }]));
        assert!(!keys.covers(Level(0), &[Region1::Empty]));
        assert!(!keys.covers(Level(0), &[]));
    }

    #[test]
    fn the_measure_weighs_the_segment_length() {
        let keys = RegionKeys { domain: 8 };
        assert_eq!(
            keys.measure(Level(0), &Region1::Segment { start: 2, end: 5 }),
            4
        );
        assert_eq!(
            keys.measure(Level(0), &Region1::Segment { start: 0, end: 7 }),
            8
        );
        assert_eq!(keys.measure(Level(0), &Region1::Empty), 0);
    }

    #[test]
    fn the_intersection_reads_the_segment_overlap() {
        let keys = RegionKeys { domain: 8 };
        assert!(keys.intersects(
            &Region1::Segment { start: 0, end: 3 },
            &Region1::Segment { start: 3, end: 5 }
        ));
        assert!(!keys.intersects(
            &Region1::Segment { start: 0, end: 2 },
            &Region1::Segment { start: 3, end: 5 }
        ));
        assert!(keys.intersects(
            &Region1::Segment { start: 1, end: 4 },
            &Region1::Segment { start: 1, end: 4 }
        ));
        assert!(!keys.intersects(&Region1::Empty, &Region1::Empty));
    }

    #[test]
    fn the_membership_reads_the_segment() {
        assert!(Region1::Segment { start: 2, end: 5 }.contains(2));
        assert!(Region1::Segment { start: 2, end: 5 }.contains(5));
        assert!(!Region1::Segment { start: 2, end: 5 }.contains(1));
        assert!(!Region1::Segment { start: 2, end: 5 }.contains(6));
        assert!(!Region1::Empty.contains(0));
    }
}
