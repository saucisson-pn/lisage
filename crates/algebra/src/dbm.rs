//! The difference bound matrices (M2-13, issue #25): the keys of the
//! continuous delta over the timed readings - the constraints
//! x_i - x_j <= c in matrix form, the variable 0 the null clock
//! x_0 = 0. The canonical writing is the closed matrix (the tightest
//! implied bounds, the Floyd-Warshall shortest paths over the
//! constraint graph); the inconsistent spellings share the one
//! canonical empty matrix, the designated default of the
//! continuous delta, the payload false (D_delta, statement A8). The region axes of the key contract weigh the closed
//! matrices over the box of the free variables: the coverage
//! enumerates the box, the measure counts its points inside the
//! region, the intersection closes the pointwise-min of the bounds.
//!
//! The decision-diagram literature reads the same keys: the CDD of
//! Larsen and the DDD of Møller and Andersen both carry difference
//! constraints symbolically (the DDD as matrices, non canonical in
//! itself - the closure here is the canonical writing); the name
//! collision of the two acronyms is the literature's own, the keys
//! are the same at this grain (state of the art, section 5). The
//! original never delivered the fragment (issue #85 of its backlog,
//! checked by search): this module is a new delivery, not a re-port.
//! The strict inequalities and the polyhedral measures stay the
//! ADD/MTBDD candidate (M5-4, roadmap section 9).

use crate::interface::{KeyAlgebra, Level};

/// The infinity bound: every finite constraint stays far below it,
/// the saturating closure never crosses it.
const INF: i64 = 1 << 40;

/// A difference bound matrix: the constraints x_i - x_j <= bounds over
/// `dimension` variables, the variable 0 the null clock x_0 = 0 of
/// the timed readings. The canonical writing of a spelling is its
/// [`Dbm::closure`]; the inconsistent spellings close to the one
/// [`Dbm::empty`] matrix, the designated default.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Dbm {
    /// Number of variables (the null clock included).
    dimension: usize,
    /// Row-major bounds: the constraint
    /// x_i - x_j <= bounds[i * dimension + j].
    bounds: Vec<i64>,
}

impl Dbm {
    /// The unconstrained matrix: the zero diagonal, infinity
    /// elsewhere.
    pub fn unconstrained(dimension: usize) -> Dbm {
        let mut bounds = vec![INF; dimension * dimension];
        for i in 0..dimension {
            bounds[i * dimension + i] = 0;
        }
        Dbm { dimension, bounds }
    }

    /// The canonical empty matrix: the -1 diagonal (x_i - x_i <= -1,
    /// no point satisfies it), infinity elsewhere. It is the
    /// designated default and the canonical writing of every
    /// inconsistent spelling.
    pub fn empty(dimension: usize) -> Dbm {
        let mut bounds = vec![INF; dimension * dimension];
        for i in 0..dimension {
            bounds[i * dimension + i] = -1;
        }
        Dbm { dimension, bounds }
    }

    /// The spelling with one more constraint x_i - x_j <= bound; the
    /// bound is overwritten, the canonical writing follows from the
    /// closure.
    pub fn with(&self, i: usize, j: usize, bound: i64) -> Dbm {
        let mut spelling = self.clone();
        assert!(
            i < self.dimension && j < self.dimension,
            "the indices stay inside"
        );
        spelling.bounds[i * self.dimension + j] = bound;
        spelling
    }

    /// The closed matrix: the tightest implied bounds, the
    /// Floyd-Warshall shortest paths over the constraint graph. An
    /// inconsistent spelling (a negative diagonal once closed) reads
    /// the canonical empty matrix - the closure is idempotent on
    /// both ends.
    pub fn closure(&self) -> Dbm {
        let n = self.dimension;
        let mut d = self.bounds.clone();
        for k in 0..n {
            for i in 0..n {
                let dik = d[i * n + k];
                for j in 0..n {
                    let walked = dik.saturating_add(d[k * n + j]);
                    if walked < d[i * n + j] {
                        d[i * n + j] = walked;
                    }
                }
            }
        }
        if (0..n).any(|i| d[i * n + i] < 0) {
            return Dbm::empty(n);
        }
        Dbm {
            dimension: n,
            bounds: d,
        }
    }

    /// True when the region holds no point: an inconsistent closure
    /// (a negative diagonal). A raw spelling must close first.
    pub fn is_empty(&self) -> bool {
        (0..self.dimension).any(|i| self.bounds[i * self.dimension + i] < 0)
    }

    /// True when `point` satisfies every bound, `point[0]` the null
    /// clock's value. The membership stays a method of the key type,
    /// not of the contract: the pool never reads it, the walking side
    /// does.
    pub fn contains(&self, point: &[i64]) -> bool {
        assert_eq!(
            point.len(),
            self.dimension,
            "the point names every variable"
        );
        for i in 0..self.dimension {
            for j in 0..self.dimension {
                if point[i].saturating_sub(point[j]) > self.bounds[i * self.dimension + j] {
                    return false;
                }
            }
        }
        true
    }

    /// The intersection with `other`: the pointwise-min of the
    /// bounds, closed. The convex keys close under the intersection -
    /// the unions lose the normal form, which is why they stay out
    /// (question 9).
    pub fn intersect(&self, other: &Dbm) -> Dbm {
        assert_eq!(
            self.dimension, other.dimension,
            "the matrices name the same variables"
        );
        let bounds = self
            .bounds
            .iter()
            .zip(other.bounds.iter())
            .map(|(left, right)| (*left).min(*right))
            .collect();
        Dbm {
            dimension: self.dimension,
            bounds,
        }
        .closure()
    }
}

/// Key algebra of the difference bound matrices (M2-13, issue #25):
/// the closed matrices over the box [0, ceiling)^(variables - 1) of
/// the free variables, the null clock x_0 = 0 the reference of every
/// difference. The canonical empty matrix is the designated default.
/// The region axes override the point reading at the instance grain:
/// the coverage enumerates the box (every point read by an explicit
/// edge), the measure counts the box points inside the region, the
/// intersection closes the pointwise-min - the O(ceiling^(variables -
/// 1)) cost of the two first is the instance price of this grain,
/// disclosed; the polyhedral measures are the ADD/MTBDD candidate
/// (M5-4).
pub struct DbmKeys {
    /// Number of variables, the null clock included.
    pub variables: usize,
    /// Exclusive bound of each free variable's box: [0, ceiling).
    pub ceiling: i64,
}

impl DbmKeys {
    /// Every point of the box, the null clock first, in order: the
    /// enumeration the coverage and the measure walk.
    fn box_points(&self) -> Vec<Vec<i64>> {
        let free = self.variables.saturating_sub(1);
        let mut points = vec![Vec::<i64>::new()];
        for _ in 0..free {
            let mut next = Vec::new();
            for prefix in &points {
                for value in 0..self.ceiling {
                    let mut point = prefix.clone();
                    point.push(value);
                    next.push(point);
                }
            }
            points = next;
        }
        points
            .into_iter()
            .map(|values| {
                let mut point = vec![0i64];
                point.extend(values);
                point
            })
            .collect()
    }
}

impl KeyAlgebra for DbmKeys {
    type Key = Dbm;

    /// Canonical writing of a spelling: its closure - two spellings
    /// of one region share one writing, or hash-consing would
    /// violate C1.
    fn normal_form(&self, key: &Dbm) -> Dbm {
        key.closure()
    }

    /// Measure of the level's whole domain: the box under the
    /// counting semiring (question 9).
    fn cardinality(&self, _level: Level) -> u64 {
        let free = self.variables.saturating_sub(1) as u32;
        (self.ceiling.max(0) as u64).pow(free)
    }

    /// The canonical empty matrix is the designated default D^def.
    fn default(&self, _level: Level) -> Dbm {
        Dbm::empty(self.variables)
    }

    /// Coverage of the level's domain by the union of the regions:
    /// every point of the box read by an explicit edge (the
    /// R-transparent guard, issue #25). The point reading counts the
    /// arcs; the region reading enumerates the box.
    fn covers(&self, _level: Level, keys: &[Dbm]) -> bool {
        self.box_points()
            .into_iter()
            .all(|point| keys.iter().any(|key| key.contains(&point)))
    }

    /// Measure of a region under the counting semiring: the box
    /// points it holds (the fold as an integral, question 9).
    fn measure(&self, _level: Level, key: &Dbm) -> u64 {
        self.box_points()
            .into_iter()
            .filter(|point| key.contains(point))
            .count() as u64
    }

    /// Intersection guard of the region well-typedness: the closed
    /// pointwise-min of the bounds is not the canonical empty - two
    /// arcs of one node share a point only when their regions
    /// overlap.
    fn intersects(&self, left: &Dbm, right: &Dbm) -> bool {
        !left.intersect(right).is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The box of the tests: the closed region [0, 3]^2 of the two
    /// free variables, x_0 = 0 the null clock.
    fn box_dbm() -> Dbm {
        Dbm::unconstrained(3)
            .with(1, 0, 3)
            .with(2, 0, 3)
            .with(0, 1, 0)
            .with(0, 2, 0)
    }

    #[test]
    #[allow(clippy::identity_op)] // the literal i * dim + j index arithmetic is intentional
    fn the_closure_tightens_the_implied_bounds() {
        let closed = box_dbm().with(1, 2, 1).closure();
        // x - y <= 1 implies y - x <= 3 through the box (x <= 3,
        // y >= 0); the diagonal stays zero, the closure is
        // idempotent.
        assert_eq!(closed.bounds[2 * 3 + 1], 3);
        assert_eq!(closed.bounds[1 * 3 + 2], 1);
        assert_eq!(closed.bounds[1 * 3 + 1], 0);
        assert_eq!(closed.closure(), closed);
        assert!(!closed.is_empty());
    }

    #[test]
    fn the_redundant_spelling_changes_nothing() {
        // x - y <= 3 is implied by the box: the closure absorbs the
        // redundant bound, the spellings share one canonical matrix.
        assert_eq!(box_dbm().with(1, 2, 3).closure(), box_dbm().closure());
    }

    #[test]
    fn the_inconsistent_spellings_share_the_canonical_empty() {
        let keys = DbmKeys {
            variables: 3,
            ceiling: 4,
        };
        assert_eq!(keys.normal_form(&box_dbm().with(1, 2, -99)), Dbm::empty(3));
        assert_eq!(
            keys.normal_form(&box_dbm().with(1, 2, -5).with(2, 1, -5)),
            Dbm::empty(3)
        );
        assert_eq!(keys.default(Level(0)), Dbm::empty(3));
        // The canonical empty is idempotent under the closure and
        // holds no point.
        assert_eq!(Dbm::empty(3).closure(), Dbm::empty(3));
        assert!(Dbm::empty(3).is_empty());
        assert!(!Dbm::empty(3).contains(&[0, 0, 0]));
    }

    #[test]
    fn the_membership_reads_the_bounds() {
        let r_le1 = box_dbm().with(1, 2, 1).closure();
        assert!(r_le1.contains(&[0, 0, 1]));
        assert!(r_le1.contains(&[0, 1, 0]));
        assert!(!r_le1.contains(&[0, 2, 0]));
        // Outside the box: y = 4 breaks x_2 - x_0 <= 3.
        assert!(!r_le1.contains(&[0, 0, 4]));
        // The box holds every point of [0, 3]^2.
        let closed_box = box_dbm().closure();
        for x in 0..4 {
            for y in 0..4 {
                assert!(closed_box.contains(&[0, x, y]));
            }
        }
    }

    #[test]
    fn the_axes_weigh_the_box() {
        let keys = DbmKeys {
            variables: 3,
            ceiling: 4,
        };
        assert_eq!(keys.cardinality(Level(0)), 16);
        assert_eq!(keys.measure(Level(0), &box_dbm().closure()), 16);
        assert_eq!(
            keys.measure(Level(0), &box_dbm().with(1, 2, 1).closure()),
            13
        );
        assert_eq!(keys.measure(Level(0), &Dbm::empty(3)), 0);
        // The level partitions: x - y <= 1 or x - y >= 2, disjoint.
        assert!(keys.covers(
            Level(0),
            &[
                box_dbm().with(1, 2, 1).closure(),
                box_dbm().with(2, 1, -2).closure()
            ]
        ));
        assert!(!keys.covers(Level(0), &[box_dbm().with(1, 2, 1).closure()]));
        assert!(!keys.covers(Level(0), &[]));
        assert!(!keys.intersects(
            &box_dbm().with(1, 2, 1).closure(),
            &box_dbm().with(2, 1, -2).closure()
        ));
        // The continuation level partitions too: y - x <= 2 or
        // y - x >= 3.
        assert!(!keys.intersects(
            &box_dbm().with(2, 1, 2).closure(),
            &box_dbm().with(1, 2, -3).closure()
        ));
        // The two constraints of the golden path overlap on the
        // twelve-point region.
        assert!(keys.intersects(
            &box_dbm().with(1, 2, 1).closure(),
            &box_dbm().with(2, 1, 2).closure()
        ));
        assert_eq!(
            keys.measure(Level(0), &box_dbm().with(1, 2, 1).with(2, 1, 2).closure()),
            12
        );
    }
}
