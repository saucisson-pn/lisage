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
use lisage_core::dbm::{Dbm, DbmKeys};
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
/// The DBM reading controller of the difference instance: the same
/// reading axes as the region instance over the difference bound
/// matrices - D-abs by target, D-trans under the box coverage, the
/// canonical empty matrix the designated default, the payload false.
struct DbmReading {
    /// Key algebra of the difference levels.
    keys: DbmKeys,
}

impl Controller for DbmReading {
    type Key = Dbm;
    type Payload = bool;
    type Argument = ();
    type Keys = DbmKeys;

    fn fingerprint(&self) -> Fingerprint {
        // The designation axis codes the canonical empty matrix.
        Fingerprint::compose(true, true, true, None, 0, None)
    }

    fn keys(&self) -> &DbmKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn generalized_absorption(&self) -> bool {
        true
    }
}

/// A fresh arena over the DBM reading, the box [0, 4)^2 of the two
/// free variables.
fn dbm_arena() -> Arena<DbmReading> {
    Arena::new(
        ControllerId(0),
        DbmReading {
            keys: DbmKeys {
                variables: 3,
                ceiling: 4,
            },
        },
        Box::new(NoOperationObserver),
    )
}

/// The box of the instance: the closed region [0, 3]^2 of the two
/// free variables, x_0 = 0 the null clock.
fn box_dbm() -> Dbm {
    Dbm::unconstrained(3)
        .with(1, 0, 3)
        .with(2, 0, 3)
        .with(0, 1, 0)
        .with(0, 2, 0)
}

/// One node form over the DBM reading.
fn dbm_node(arcs: BTreeMap<Dbm, NodeId>, level: u32) -> Form<Dbm, bool> {
    Form::Node {
        level: Level(level),
        arcs: arcs.into_iter().collect(),
    }
}

/// The verdict of the difference walk on `point` (the null clock
/// first): the arc whose region contains the point, the absent
/// region reading the default terminal (the continuous reject).
fn dbm_verdict(pool: &Arena<DbmReading>, node: NodeId, point: &[i64]) -> bool {
    match pool.resolve(node) {
        Ok(Form::Terminal(payload)) => payload,
        Ok(Form::Node { arcs, .. }) => {
            for (key, target) in arcs.iter() {
                if key.contains(point) {
                    return dbm_verdict(pool, *target, point);
                }
            }
            false
        }
        Err(error) => panic!("the walk stays inside the pool: {error}"),
    }
}

/// The integral fold over the difference diagram: the accept terminal
/// weighs the measure of the accumulated region - the closed
/// intersection of the constraints along the path - under the
/// counting semiring of the box, the reject terminal nothing.
fn dbm_integral(pool: &Arena<DbmReading>, node: NodeId, accumulated: &Dbm, keys: &DbmKeys) -> u64 {
    match pool.resolve(node) {
        Ok(Form::Terminal(payload)) => {
            if payload {
                keys.measure(Level(0), accumulated)
            } else {
                0
            }
        }
        Ok(Form::Node { arcs, .. }) => arcs
            .iter()
            .map(|(key, target)| dbm_integral(pool, *target, &accumulated.intersect(key), keys))
            .sum(),
        Err(error) => panic!("the fold stays inside the pool: {error}"),
    }
}

/// The DDD difference over the box: the two levels partition through
/// the difference constraints (x - y <= 1 or x - y >= 2, then
/// y - x <= 2 or y - x >= 3), D-abs removes the reject edges by
/// target, and the continuation does NOT collapse - one region does
/// not cover the box, the falsifiable pin where the region guard
/// keeps D-abs sound. The walk agrees with the naive predicate on
/// every point of the box, the integral weighs the intersection.
#[test]
fn test_ddd_the_difference_partitions_the_box() {
    let mut pool = dbm_arena();
    let accept = pool.create(&(), ANCHOR, Form::Terminal(true)).0.node;
    let reject = pool.default_terminal();
    let boxm = box_dbm();
    // Level 1: y - x <= 2 accepts, y - x >= 3 rejects.
    let one = pool
        .create(
            &(),
            ANCHOR,
            dbm_node(
                BTreeMap::from([(boxm.with(2, 1, 2), accept), (boxm.with(1, 2, -3), reject)]),
                1,
            ),
        )
        .0
        .node;
    // Level 0: x - y <= 1 continues, x - y >= 2 rejects.
    let root = pool
        .create(
            &(),
            ANCHOR,
            dbm_node(
                BTreeMap::from([(boxm.with(1, 2, 1), one), (boxm.with(2, 1, -2), reject)]),
                0,
            ),
        )
        .0
        .node;
    assert_eq!(
        pool.node_count(),
        4,
        "the two terminals, the root, the continuation"
    );
    assert_eq!(pool.metrics().terminals, 2);
    // D-abs removed the reject edges by target; the region keys stay.
    let root_arcs = match pool.resolve(root) {
        Ok(Form::Node { arcs, .. }) => arcs,
        _ => panic!("the root survives"),
    };
    assert_eq!(
        root_arcs.len(),
        1,
        "D-abs removed the reject edge of the root"
    );
    assert_eq!(
        root_arcs.get(&boxm.with(1, 2, 1).closure()).copied(),
        Some(one)
    );
    let one_arcs = match pool.resolve(one) {
        Ok(Form::Node { arcs, .. }) => arcs,
        _ => panic!("the continuation survives"),
    };
    assert_eq!(
        one_arcs.len(),
        1,
        "D-abs removed the reject edge of the continuation"
    );
    assert_eq!(
        one_arcs.get(&boxm.with(2, 1, 2).closure()).copied(),
        Some(accept)
    );
    // THE pin: the continuation does not collapse - y - x <= 2 alone
    // covers 15 of the 16 points of the box, the region guard blocks
    // the unanimous collapse the count guard would have allowed on a
    // small universe.
    assert!(
        matches!(pool.resolve(one), Ok(Form::Node { .. })),
        "one region does not cover the box, the collapse is blocked"
    );
    // The membership differential: the walk agrees with the naive
    // predicate on every point of the box.
    for x in 0..4i64 {
        for y in 0..4i64 {
            let expected = x - y <= 1 && y - x <= 2;
            assert_eq!(
                dbm_verdict(&pool, root, &[0, x, y]),
                expected,
                "x = {x}, y = {y}"
            );
        }
    }
    // The integral: the measure of the accumulated intersection
    // equals the naive count of the accepted points.
    let keys = DbmKeys {
        variables: 3,
        ceiling: 4,
    };
    let mut naive = 0u64;
    for x in 0..4i64 {
        for y in 0..4i64 {
            if x - y <= 1 && y - x <= 2 {
                naive += 1;
            }
        }
    }
    assert_eq!(naive, 12);
    assert_eq!(dbm_integral(&pool, root, &boxm.closure(), &keys), naive);
}

/// C1 over the difference matrices: the redundant spelling (the
/// implied bound x - y <= 3) and the inconsistent spellings (both
/// closing to the canonical empty) share their handles - the
/// hash-consing follows the closure, never the spelling. The
/// canonical empty is the designated default key, yet its explicit
/// arc survives: its target is not the default terminal.
#[test]
fn test_ddd_the_redundant_and_inconsistent_spellings_share_their_handles() {
    let mut pool = dbm_arena();
    let accept = pool.create(&(), ANCHOR, Form::Terminal(true)).0.node;
    // A surviving continuation: y - x <= 0 covers 10 of the 16
    // points, the collapse is blocked.
    let child = pool
        .create(
            &(),
            ANCHOR,
            dbm_node(BTreeMap::from([(box_dbm().with(2, 1, 0), accept)]), 1),
        )
        .0
        .node;
    assert!(matches!(pool.resolve(child), Ok(Form::Node { .. })));
    // The redundant spelling: x - y <= 3 is implied by the box.
    let first = pool
        .create(
            &(),
            ANCHOR,
            dbm_node(
                BTreeMap::from([
                    (box_dbm().with(1, 2, 3), child),
                    (box_dbm().with(1, 2, -3), accept),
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
            dbm_node(
                BTreeMap::from([(box_dbm(), child), (box_dbm().with(1, 2, -3), accept)]),
                0,
            ),
        )
        .0
        .node;
    assert_eq!(
        first, second,
        "C1: the redundant spelling shares the handle"
    );
    // The inconsistent spellings: both close to the canonical empty.
    let third = pool
        .create(
            &(),
            ANCHOR,
            dbm_node(
                BTreeMap::from([
                    (box_dbm().with(1, 2, -99), child),
                    (box_dbm().with(1, 2, -3), accept),
                ]),
                0,
            ),
        )
        .0
        .node;
    let fourth = pool
        .create(
            &(),
            ANCHOR,
            dbm_node(
                BTreeMap::from([
                    (box_dbm().with(1, 2, -5).with(2, 1, -5), child),
                    (box_dbm().with(1, 2, -3), accept),
                ]),
                0,
            ),
        )
        .0
        .node;
    assert_eq!(third, fourth, "C1: the canonical empty is one region");
    // The canonical empty is the default key, and the explicit arc
    // survives (its target is not the default terminal).
    let keys = DbmKeys {
        variables: 3,
        ceiling: 4,
    };
    assert_eq!(
        keys.normal_form(&box_dbm().with(1, 2, -99)),
        keys.default(Level(0))
    );
    assert!(matches!(pool.resolve(third), Ok(Form::Node { .. })));
}
