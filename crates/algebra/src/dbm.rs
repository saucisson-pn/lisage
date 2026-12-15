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
