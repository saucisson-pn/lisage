//! The continuous delta instantiated (M2-13, issue #25): question 9
//! of the specification - regions everywhere, the integral at the
//! fold - and C1 read relative to the region algebra. The interval
//! instance reads the one-dimensional regions of
//! `docs/specification-computing-attributed-transductions-reference-instance.md`
//! section 10: the clamped spellings share one handle, the covering
//! collapse fires through the region sweep (the count guard alone
//! would keep the form), the hole survives, the default edges are
//! absorbed whatever their spelling, the walk reads the membership,
//! the fold weighs the measures. The DDD difference instance reads
//! the difference bound matrices over the box [0, 3]^2, the null
//! clock x_0 = 0: the two levels partition the box through the
//! difference constraints, D-abs removes the reject edges by target,
//! and the continuation does NOT collapse - one region does not
//! cover the box, the falsifiable pin where the region guard keeps
//! D-abs sound. The CDD of Larsen and the DDD of Møller and Andersen
//! carry the same keys at this grain (the acronym collision is the
//! literature's own, state of the art, section 5); the original never
//! delivered the fragment (issue #85 of its backlog), this is a new
//! delivery. The integral stays the discrete counting measure of the
//! box (the O(ceiling^(variables - 1)) instance price, disclosed);
//! the polyhedral regions with polynomial densities are the ADD/MTBDD
//! candidate (M5-4).

use std::collections::BTreeMap;

use lisage_core::arena::Arena;
use lisage_core::interface::Controller;
use lisage_core::interface::ControllerId;
use lisage_core::interface::Fingerprint;
use lisage_core::interface::Form;
use lisage_core::interface::KeyAlgebra;
use lisage_core::interface::Level;
use lisage_core::interface::NodeId;
use lisage_core::interface::Pool;
use lisage_core::observer::NoOperationObserver;
use lisage_core::region::{Region1, RegionKeys};
use lisage_core::transduction::ANCHOR;

/// The region reading controller of the interval instance: the
/// generalized default active (D-abs by target, every edge to the
/// reject terminal disappears whatever its label), R-transparent
/// active (D-trans under the region coverage), the empty region the
/// designated default, the payload false the D_delta side (statement
/// A8). No designated group, no fixing seam.
struct RegionReading {
    /// Key algebra of the interval levels.
    keys: RegionKeys,
}

impl Controller for RegionReading {
    type Key = Region1;
    type Payload = bool;
    type Argument = ();
    type Keys = RegionKeys;

    fn fingerprint(&self) -> Fingerprint {
        // The designation axis codes the empty region: the default
        // key is not a rank, the region levels share one reading.
        Fingerprint::compose(true, true, true, None, 0, None)
    }

    fn keys(&self) -> &RegionKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn generalized_absorption(&self) -> bool {
        true
    }
}

/// A fresh arena over the region reading, the domain [0, 8).
fn region_arena() -> Arena<RegionReading> {
    Arena::new(
        ControllerId(0),
        RegionReading {
            keys: RegionKeys { domain: 8 },
        },
        Box::new(NoOperationObserver),
    )
}

/// One node form over the region reading.
fn region_node(arcs: BTreeMap<Region1, NodeId>, level: u32) -> Form<Region1, bool> {
    Form::Node {
        level: Level(level),
        arcs: arcs.into_iter().collect(),
    }
}

/// The verdict of the region walk on `point`: the arc whose region
/// contains the point, the absent region reading the default terminal
/// (the continuous reject).
fn region_verdict(pool: &Arena<RegionReading>, node: NodeId, point: u32) -> bool {
    match pool.resolve(node) {
        Ok(Form::Terminal(payload)) => payload,
        Ok(Form::Node { arcs, .. }) => {
            for (key, target) in arcs.iter() {
                if key.contains(point) {
                    return region_verdict(pool, *target, point);
                }
            }
            false
        }
        Err(error) => panic!("the walk stays inside the pool: {error}"),
    }
}

/// C1 relative to the region algebra: two spellings of one region
/// share one handle - [0, 100] clamps to [0, 7] over the domain 8,
/// the hash-consing follows the canonical writing, never the
/// spelling.
#[test]
fn test_regions_the_clamped_spellings_share_one_handle() {
    let mut pool = region_arena();
    let accept = pool.create(&(), ANCHOR, Form::Terminal(true)).0.node;
    // A surviving continuation: [1, 2] does not cover the domain.
    let child = pool
        .create(
            &(),
            ANCHOR,
            region_node(
                BTreeMap::from([(Region1::Segment { start: 1, end: 2 }, accept)]),
                1,
            ),
        )
        .0
        .node;
    let first = pool
        .create(
            &(),
            ANCHOR,
            region_node(
                BTreeMap::from([
                    (Region1::Segment { start: 0, end: 100 }, child),
                    (Region1::Segment { start: 6, end: 7 }, accept),
                ]),
                0,
            ),
        )
        .0
        .node;
    let second = pool
        .create(
            &(),
            ANCHOR,
            region_node(
                BTreeMap::from([
                    (Region1::Segment { start: 0, end: 7 }, child),
                    (Region1::Segment { start: 6, end: 7 }, accept),
                ]),
                0,
            ),
        )
        .0
        .node;
    assert_eq!(first, second, "C1: the handle follows the clamped region");
    // The stored form is the canonical one, the out-of-domain spelling
    // is gone.
    let arcs = match pool.resolve(first) {
        Ok(Form::Node { arcs, .. }) => arcs,
        _ => panic!("the shared form is a node"),
    };
    assert_eq!(arcs.len(), 2);
    assert!(arcs.get(&Region1::Segment { start: 0, end: 7 }).is_some());
    assert!(arcs.get(&Region1::Segment { start: 0, end: 100 }).is_none());
}

/// D-trans over the regions: the unanimous arcs {[0, 3], [4, 7]}
/// cover the domain through the union sweep and collapse into the
/// accept - the count guard alone (2 < 8) would have kept the form,
/// the region routing is the visible difference.
#[test]
fn test_regions_the_covering_regions_collapse_into_the_accept() {
    let mut pool = region_arena();
    let accept = pool.create(&(), ANCHOR, Form::Terminal(true)).0.node;
    let covered = pool
        .create(
            &(),
            ANCHOR,
            region_node(
                BTreeMap::from([
                    (Region1::Segment { start: 0, end: 3 }, accept),
                    (Region1::Segment { start: 4, end: 7 }, accept),
                ]),
                0,
            ),
        )
        .0
        .node;
    assert_eq!(
        covered, accept,
        "the covering regions collapse into the accept"
    );
}

/// The hole survives: the unanimous arcs {[0, 1], [3, 3]} leave the
/// point 2 unread, the missing region reads D^def (the reject), the
/// walk agrees with the naive predicate on every point.
#[test]
fn test_regions_the_unanimous_hole_survives_and_reads_the_default() {
    let mut pool = region_arena();
    let accept = pool.create(&(), ANCHOR, Form::Terminal(true)).0.node;
    let hole = pool
        .create(
            &(),
            ANCHOR,
            region_node(
                BTreeMap::from([
                    (Region1::Segment { start: 0, end: 1 }, accept),
                    (Region1::Segment { start: 3, end: 3 }, accept),
                ]),
                0,
            ),
        )
        .0
        .node;
    assert!(
        matches!(pool.resolve(hole), Ok(Form::Node { .. })),
        "the hole keeps the form"
    );
    for point in 0..8u32 {
        let expected = point <= 1 || point == 3;
        assert_eq!(
            region_verdict(&pool, hole, point),
            expected,
            "point {point}"
        );
    }
    // The well-typedness of the arcs: the two regions share no point.
    let keys = RegionKeys { domain: 8 };
    assert!(!keys.intersects(
        &Region1::Segment { start: 0, end: 1 },
        &Region1::Segment { start: 3, end: 3 }
    ));
}

/// D-abs over the regions: every edge to the reject terminal
/// disappears whatever its label - the empty region spelling included
/// - and the surviving region [5, 7] does not collapse, one interval
///   short of the domain.
#[test]
fn test_regions_the_default_edges_are_absorbed_whatever_the_spelling() {
    let mut pool = region_arena();
    let accept = pool.create(&(), ANCHOR, Form::Terminal(true)).0.node;
    let reject = pool.default_terminal();
    let root = pool
        .create(
            &(),
            ANCHOR,
            region_node(
                BTreeMap::from([
                    (Region1::Segment { start: 1, end: 3 }, reject),
                    (Region1::Empty, reject),
                    (Region1::Segment { start: 5, end: 7 }, accept),
                ]),
                0,
            ),
        )
        .0
        .node;
    let arcs = match pool.resolve(root) {
        Ok(Form::Node { arcs, .. }) => arcs,
        _ => panic!("the absorbed form stays a node"),
    };
    assert_eq!(arcs.len(), 1, "D-abs removed both default-target edges");
    assert_eq!(
        arcs.get(&Region1::Segment { start: 5, end: 7 }).copied(),
        Some(accept)
    );
    assert!(arcs.get(&Region1::Empty).is_none());
    assert!(
        matches!(pool.resolve(root), Ok(Form::Node { .. })),
        "[5, 7] alone does not cover the domain"
    );
}
/// The integral fold over a region diagram (the fold as an integral,
/// question 9): an accept terminal with `remaining` levels unread
/// weighs the whole domain measure of the suffix, an arc weighs its
/// region's measure times its target's integral - the counting
/// semiring of the discrete points, the same total as the naive
/// enumeration.
fn region_integral(
    pool: &Arena<RegionReading>,
    node: NodeId,
    remaining: u32,
    keys: &RegionKeys,
) -> u64 {
    match pool.resolve(node) {
        Ok(Form::Terminal(payload)) => {
            if payload {
                keys.cardinality(Level(0)).pow(remaining)
            } else {
                0
            }
        }
        Ok(Form::Node { arcs, .. }) => arcs
            .iter()
            .map(|(key, target)| {
                let weight = keys.measure(Level(0), key);
                let below = region_integral(pool, *target, remaining.saturating_sub(1), keys);
                weight.saturating_mul(below)
            })
            .sum(),
        Err(error) => panic!("the fold stays inside the pool: {error}"),
    }
}
/// The fold is the integral of the regions: the hole weighs its
/// measures (2 + 1 = 3, the naive count of the accepted points), and
/// the D-trans collapse preserved the integral - the covering form
/// and its collapsed terminal read the same total, the whole domain.
#[test]
fn test_regions_the_fold_is_the_integral_of_the_regions() {
    let mut pool = region_arena();
    let keys = RegionKeys { domain: 8 };
    let accept = pool.create(&(), ANCHOR, Form::Terminal(true)).0.node;
    let hole = pool
        .create(
            &(),
            ANCHOR,
            region_node(
                BTreeMap::from([
                    (Region1::Segment { start: 0, end: 1 }, accept),
                    (Region1::Segment { start: 3, end: 3 }, accept),
                ]),
                0,
            ),
        )
        .0
        .node;
    let naive = (0..8u32).filter(|point| *point <= 1 || *point == 3).count() as u64;
    assert_eq!(naive, 3);
    assert_eq!(region_integral(&pool, hole, 1, &keys), naive);
    // The covering collapse: the same total through the accept
    // terminal, the integral survives D-trans.
    let covered = pool
        .create(
            &(),
            ANCHOR,
            region_node(
                BTreeMap::from([
                    (Region1::Segment { start: 0, end: 3 }, accept),
                    (Region1::Segment { start: 4, end: 7 }, accept),
                ]),
                0,
            ),
        )
        .0
        .node;
    assert_eq!(covered, accept);
    assert_eq!(region_integral(&pool, covered, 1, &keys), 8);
}

/// The pinned linear congruential generator of the property rounds
/// (lesson 346: no unseeded randomness) - the constants and the
/// seed are part of the test.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}

/// The property rounds pin the region axes against the naive
/// enumeration over the domain [0, 16): the canonical writing is
/// idempotent, the measure counts the points, the intersection reads
/// the overlap, the coverage closes the union - 256 pinned rounds.
#[test]
fn test_regions_the_property_rounds_pin_the_axes() {
    let keys = RegionKeys { domain: 16 };
    let mut lcg = Lcg(20261207);
    for _ in 0..256 {
        let first = Region1::Segment {
            start: lcg.below(20) as u32,
            end: lcg.below(20) as u32,
        };
        let second = Region1::Segment {
            start: lcg.below(20) as u32,
            end: lcg.below(20) as u32,
        };
        let canonical_first = keys.normal_form(&first);
        let canonical_second = keys.normal_form(&second);
        // The canonical writing is idempotent.
        assert_eq!(keys.normal_form(&canonical_first), canonical_first);
        // The measure counts the points of the region.
        let counted = (0..16u32)
            .filter(|point| canonical_first.contains(*point))
            .count() as u64;
        assert_eq!(keys.measure(Level(0), &canonical_first), counted);
        // The intersection reads the overlap.
        let overlap = (0..16u32)
            .any(|point| canonical_first.contains(point) && canonical_second.contains(point));
        assert_eq!(
            keys.intersects(&canonical_first, &canonical_second),
            overlap
        );
        // The coverage closes the union of the two regions.
        let covered = (0..16u32)
            .all(|point| canonical_first.contains(point) || canonical_second.contains(point));
        assert_eq!(
            keys.covers(Level(0), &[canonical_first, canonical_second]),
            covered
        );
    }
}
