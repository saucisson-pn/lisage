//! HSDD tower benches (M2-16, issue #28): the hierarchical decision
//! diagrams of the Paris school installed as a tower instance
//! pattern over the blind pool - no mechanism added to the kernel
//! (the C6 discipline): a controller, a key algebra and structural
//! reads around the pool.
//!
//! Model: the philosophers ring, regular case (golden thread,
//! n = 3..=8). The storage claim mirrored from HSDD on regular models
//! (Hamez, Thierry-Mieg, Kordon, ATPN 2008): the module - the
//! philosopher automaton, its (pc, left) cells - is compiled once
//! under one anchor; the ring is a single set-valued instantiation
//! arc (the mask of the n positions) pointing at the module root.
//! The flat prototype of the same reachability set grows with n; the
//! tower stores one edge per n. The cardinal |R_n| is computed over
//! the tower - path traversal of the module, adjacency coupling of
//! consecutive cells, circular trace - polynomial in n, without
//! expanding the product; the numbers reproduce the golden thread
//! (20/56/152/416/1136/3104), cross-checked against the rebuild
//! oracle ([`crate::philosophers`]).
//!
//! The two reduction toggles stay off (the HSDD-1 decision of the
//! original repository): the single arc of the ring is semantic -
//! the instantiation record - and a collapse rule would erase it;
//! the tower carries no implicit default arc. Re-carried scope: the
//! storage and fold core, the benches as they exist. The
//! transduction chains across the fragment boundary (HSDD-5) and
//! the saturation schedulers (HSDD-6) of the original repository
//! stay in the backlog - the module-local events and their
//! fixpoints are not re-carried here.

use lisage_core::arena::Arena;
use lisage_core::interface::{
    Anchor, ArcRun, Controller, ControllerId, Fingerprint, Form, KeyAlgebra, Level, NodeId, Pool,
    PoolError,
};
use lisage_core::observer::NoOperationObserver;

/// Nominal identity of the tower reading: data of the pool instance,
/// never the computed fingerprint.
pub const CONTROLLER_ID_TOWER: ControllerId = ControllerId(0x4853_4444);

/// Level of the `pc` variable of the module.
pub const LEVEL_PC: u32 = 0;
/// Level of the `left` fork variable of the module.
pub const LEVEL_LEFT: u32 = 1;
/// Level of the instantiation selector of the ring (the HSDD in-arc
/// level).
pub const LEVEL_INSTANCE: u32 = 2;
/// Bound of the ring size. The instantiation arc key carries n as
/// plain data (one u64), not a bitmask - the HSDD-spike bitmask limit
/// of 63 positions is lifted; the only remaining bound is the key width
/// and the PNML place count (4n places).
pub const LIMIT_POSITIONS: u64 = 1 << 20;
/// `pc` value: think.
pub const THINK: u64 = 0;
/// `pc` value: hungry.
pub const HUNGRY: u64 = 1;
/// `pc` value: eat.
pub const EAT: u64 = 2;
/// Fork state: free (held by nobody).
pub const FREE: u64 = 0;
/// Fork state: held by the local philosopher.
pub const HELD: u64 = 1;
/// Fork state: taken by the previous philosopher.
pub const PREVIOUS: u64 = 2;
/// Cardinality of a `pc` or `left` level: {think, hungry, eat}.
pub const CARDINALITY_LOCAL: u64 = 3;
/// Cardinality of the instantiation level (metadata only): the ring
/// sizes the arc keys can carry.
pub const CARDINALITY_INSTANCES: u64 = LIMIT_POSITIONS;

/// Designated default key of the reading: the tower keeps
/// R-absorption off, so no edge ever reads it.
pub const DEFAULT_KEY: u64 = 0;
/// Expected |R_n| (golden thread, cross-checked against
/// `crate::philosophers` in the tests).
pub const RING_COUNTS: &[(u64, u64)] =
    &[(3, 20), (4, 56), (5, 152), (6, 416), (7, 1136), (8, 3104)];

/// Typed error of the tower reads (causes preserved).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ErrorHsdd {
    /// The read node is not an instantiation node.
    RootNotInstance(NodeId),
    /// The read node is not a module node.
    RootNotModule(NodeId),
    /// A cell of the module is not a (pc, left) pair.
    UnexpectedTerminal(NodeId),
    /// The ring size is outside the instantiation bound.
    RingSizeOutOfRange(u64),
    /// The certificate describes a chain (empty closure): the tower
    /// represents a closed ring only, a chain has no wrap-around pair.
    ChainWithoutClosure,
    /// The library verify mode failed (flat round over the net):
    /// detail carried as text, cause preserved by the caller.
    VerifyFailed(String),
    /// Error propagated from the pool port.
    Pool(PoolError),
}

impl std::fmt::Display for ErrorHsdd {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErrorHsdd::RootNotInstance(node) => {
                write!(formatter, "node {node:?} is not an instantiation node")
            }
            ErrorHsdd::RootNotModule(node) => {
                write!(formatter, "node {node:?} is not a module node")
            }
            ErrorHsdd::UnexpectedTerminal(node) => {
                write!(
                    formatter,
                    "node {node:?} is terminal where a cell was expected"
                )
            }
            ErrorHsdd::RingSizeOutOfRange(size) => {
                write!(
                    formatter,
                    "ring size {size} outside the instantiation bound"
                )
            }
            ErrorHsdd::ChainWithoutClosure => {
                write!(formatter, "chain without closure: not a closed ring")
            }
            ErrorHsdd::VerifyFailed(detail) => {
                write!(formatter, "tower verify failed: {detail}")
            }
            ErrorHsdd::Pool(error) => write!(formatter, "pool error: {error}"),
        }
    }
}

impl std::error::Error for ErrorHsdd {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ErrorHsdd::Pool(error) => Some(error),
            _ => None,
        }
    }
}

impl From<PoolError> for ErrorHsdd {
    fn from(error: PoolError) -> Self {
        ErrorHsdd::Pool(error)
    }
}

/// Key algebra of the tower (the set-valued in-arc as a key):
/// `pc`/`left` levels carry the atom keys; the instantiation level
/// carries a set of positions (bitmask of the held positions), the
/// normal form already canonical. The pool stays blind: it only
/// routes opaque u64 keys.
pub struct TowerKeys;

impl KeyAlgebra for TowerKeys {
    type Key = u64;

    fn normal_form(&self, key: &u64) -> u64 {
        *key
    }

    fn cardinality(&self, level: Level) -> u64 {
        match level.0 {
            LEVEL_PC | LEVEL_LEFT => CARDINALITY_LOCAL,
            _ => CARDINALITY_INSTANCES,
        }
    }

    fn default(&self, _level: Level) -> u64 {
        DEFAULT_KEY
    }

    fn sweep_levels(&self) -> u32 {
        LEVEL_INSTANCE + 1
    }
}

/// Controller of the tower instance: the module levels and the
/// instantiation level in one pool. The two reduction toggles stay
/// off (the HSDD-1 decision of the original repository):
/// - `collapse_active` off: the ring node has one arc by
///   construction (all positions instantiated at once) - the
///   instantiation edge is semantic, not redundant;
/// - `default_active` off: no implicit default arc on the tower.
pub struct TowerController {
    keys: TowerKeys,
}

impl TowerController {
    /// New controller over the tower algebra.
    pub fn new() -> Self {
        TowerController { keys: TowerKeys }
    }
}

impl Default for TowerController {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller for TowerController {
    type Key = u64;
    type Payload = bool;
    type Argument = ();
    type Keys = TowerKeys;

    fn fingerprint(&self) -> Fingerprint {
        let collapse_active = false;
        let default_active = false;
        let generalized_absorption = false;
        let default_designation = DEFAULT_KEY;
        Fingerprint::compose(
            collapse_active,
            default_active,
            generalized_absorption,
            None,
            default_designation,
            None,
        )
    }

    fn keys(&self) -> &TowerKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn collapse_active(&self) -> bool {
        false
    }

    fn default_active(&self) -> bool {
        false
    }
}

/// One cell of the module: the local state of one philosopher.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Cell {
    /// `pc` of the philosopher: think / hungry / eat.
    pub pc: u64,
    /// State of the left fork: free / held / previous.
    pub left: u64,
}

/// New pool for a tower installation.
pub fn pool_tower() -> Arena<TowerController> {
    Arena::new(
        CONTROLLER_ID_TOWER,
        TowerController::new(),
        Box::new(NoOperationObserver),
    )
}

/// Builds the module once: the philosopher automaton as the set of
/// its legal cells (0, free), (0, previous), (1, free),
/// (1, previous), (2, held) - five cells, shared by every position
/// and every n. Returns the module root.
pub fn build_module(pool: &mut Arena<TowerController>, anchor: Anchor) -> NodeId {
    let held = pool.intern(anchor, Form::Terminal(true));
    let lefts_free_or_previous = pool.intern(
        anchor,
        Form::Node {
            level: Level(LEVEL_LEFT),
            arcs: ArcRun::from_pairs([(FREE, held), (PREVIOUS, held)]),
        },
    );
    let left_held = pool.intern(
        anchor,
        Form::Node {
            level: Level(LEVEL_LEFT),
            arcs: ArcRun::from_pairs([(HELD, held)]),
        },
    );
    pool.intern(
        anchor,
        Form::Node {
            level: Level(LEVEL_PC),
            arcs: ArcRun::from_pairs([
                (THINK, lefts_free_or_previous),
                (HUNGRY, lefts_free_or_previous),
                (EAT, left_held),
            ]),
        },
    )
}

/// Builds the ring for n positions: one instantiation node whose
/// single arc key is the set of the n positions (the HSDD in-arc),
/// target the module root. One node per distinct n; the module is
/// never duplicated.
pub fn build_ring(
    pool: &mut Arena<TowerController>,
    anchor: Anchor,
    module: NodeId,
    n: u64,
) -> Result<NodeId, ErrorHsdd> {
    if n == 0 || n > LIMIT_POSITIONS {
        return Err(ErrorHsdd::RingSizeOutOfRange(n));
    }
    // The arc carries n as data, not as a bitmask: "n is arc data, not
    // structure" (issue #167 spec). The pool routes the opaque key.
    Ok(pool.intern(
        anchor,
        Form::Node {
            level: Level(LEVEL_INSTANCE),
            arcs: ArcRun::from_pairs([(n, module)]),
        },
    ))
}

/// Reads the instance level of a ring root: the ring size n carried
/// by the arc key, and the module root it points at.
pub fn read_ring(pool: &Arena<TowerController>, ring: NodeId) -> Result<(u64, NodeId), ErrorHsdd> {
    let Form::Node { level, arcs } = pool.resolve(ring)? else {
        return Err(ErrorHsdd::RootNotInstance(ring));
    };
    if level.0 != LEVEL_INSTANCE {
        return Err(ErrorHsdd::RootNotInstance(ring));
    }
    let Some((mask, module)) = arcs.iter().next() else {
        return Err(ErrorHsdd::RootNotInstance(ring));
    };
    Ok((*mask, *module))
}

/// Reads the cells of the module by path traversal (structural
/// read, no expansion of the product): the module is a set diagram
/// over (pc, left), each path is one cell.
pub fn read_cells(pool: &Arena<TowerController>, module: NodeId) -> Result<Vec<Cell>, ErrorHsdd> {
    let Form::Node { level, arcs } = pool.resolve(module)? else {
        return Err(ErrorHsdd::RootNotModule(module));
    };
    if level.0 != LEVEL_PC {
        return Err(ErrorHsdd::RootNotModule(module));
    }
    let mut cells = Vec::new();
    for (pc, left_root) in arcs.iter() {
        let Form::Node {
            level: level_left,
            arcs: arcs_left,
        } = pool.resolve(*left_root)?
        else {
            return Err(ErrorHsdd::UnexpectedTerminal(*left_root));
        };
        if level_left.0 != LEVEL_LEFT {
            return Err(ErrorHsdd::RootNotModule(*left_root));
        }
        for (left, _) in arcs_left.iter() {
            cells.push(Cell {
                pc: *pc,
                left: *left,
            });
        }
    }
    cells.sort();
    cells.dedup();
    Ok(cells)
}

/// Fork rule of the golden thread: the `left` fork of a position,
/// read from the program counter of the position and of its
/// predecessor.
pub fn fork_state(previous_program_counter: u64, current_program_counter: u64) -> u64 {
    if current_program_counter == EAT {
        HELD
    } else if previous_program_counter == EAT {
        PREVIOUS
    } else {
        FREE
    }
}

/// Adjacency coupling of consecutive cells over the ring: legal
/// pairs are the pairs whose `left` state is consistent with the
/// `pc` pair (and the physical exclusion of two adjacent eaters).
pub fn coupling(cells: &[Cell]) -> Vec<Vec<u64>> {
    let mut matrix = vec![vec![0u64; cells.len()]; cells.len()];
    for (index, previous) in cells.iter().enumerate() {
        for (position, current) in cells.iter().enumerate() {
            let consistent = fork_state(previous.pc, current.pc) == current.left;
            let mutually_eating = previous.pc == EAT && current.pc == EAT;
            matrix[index][position] = u64::from(consistent && !mutually_eating);
        }
    }
    matrix
}

/// |Ring_n| by circular trace of the coupling matrix (exponentiation
/// by squaring): polynomial in n and in the number of cells - the
/// tower is never expanded into the product.
/// The reachable count of a ring: exact in u128 while it fits
/// (|R_n| ~ 2.74^n overflows u128 around n=88), approximate in f64 beyond
/// (the trace field stays a JSON number; the exactness is visible from
/// the spelling).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RingCount {
    Exact(u128),
    Approx(f64),
}

impl RingCount {
    /// The count as f64 (exact value when Exact, for growth checks).
    pub fn value_f64(&self) -> f64 {
        match self {
            RingCount::Exact(value) => *value as f64,
            RingCount::Approx(value) => *value,
        }
    }
}

impl std::fmt::Display for RingCount {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RingCount::Exact(value) => write!(formatter, "{value}"),
            RingCount::Approx(value) => write!(formatter, "{value:e}"),
        }
    }
}

/// |Ring_n| by circular trace of the coupling matrix
/// (exponentiation by squaring), exact in u128 with an f64 fallback
/// when the exact count overflows u128.
pub fn count_ring(matrix: &[Vec<u64>], n: u64) -> RingCount {
    let size = matrix.len();
    // Exact pass in u128 with checked arithmetic; on overflow, redo the
    // exponentiation in f64 and report an approximation.
    let mut result = identity_matrix(size);
    let mut base: Vec<Vec<u128>> = matrix
        .iter()
        .map(|row| row.iter().map(|value| u128::from(*value)).collect())
        .collect();
    let mut exponent = n;
    let mut overflow = false;
    while exponent > 0 && !overflow {
        if exponent & 1 == 1 {
            match multiply_matrix_checked(&result, &base) {
                Some(product) => result = product,
                None => overflow = true,
            }
        }
        if !overflow {
            match multiply_matrix_checked(&base, &base) {
                Some(product) => base = product,
                None => overflow = true,
            }
        }
        exponent >>= 1;
    }
    if !overflow {
        let mut total: Option<u128> = Some(0);
        for index in 0..size {
            total = total.and_then(|acc| acc.checked_add(result[index][index]));
        }
        if let Some(total) = total {
            return RingCount::Exact(total);
        }
    }
    // f64 fallback: same exponentiation, floating point.
    let mut result = identity_matrix_f64(size);
    let mut base: Vec<Vec<f64>> = matrix
        .iter()
        .map(|row| row.iter().map(|value| *value as f64).collect())
        .collect();
    let mut exponent = n;
    while exponent > 0 {
        if exponent & 1 == 1 {
            result = multiply_matrix_f64(&result, &base);
        }
        base = multiply_matrix_f64(&base, &base);
        exponent >>= 1;
    }
    RingCount::Approx((0..size).map(|index| result[index][index]).sum())
}

/// Checked u128 matrix product: `None` on overflow.
fn multiply_matrix_checked(left: &[Vec<u128>], right: &[Vec<u128>]) -> Option<Vec<Vec<u128>>> {
    let size = left.len();
    let mut product = vec![vec![0u128; size]; size];
    for row in 0..size {
        for column in 0..size {
            let mut acc = 0u128;
            for index in 0..size {
                acc = acc.checked_add(left[row][index].checked_mul(right[index][column])?)?;
            }
            product[row][column] = acc;
        }
    }
    Some(product)
}

/// f64 matrix product (approximate path).
fn multiply_matrix_f64(left: &[Vec<f64>], right: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let size = left.len();
    let mut product = vec![vec![0.0f64; size]; size];
    for row in 0..size {
        for column in 0..size {
            let mut acc = 0.0f64;
            for index in 0..size {
                acc += left[row][index] * right[index][column];
            }
            product[row][column] = acc;
        }
    }
    product
}

/// Identity matrix of the f64 trace exponentiation.
fn identity_matrix_f64(size: usize) -> Vec<Vec<f64>> {
    (0..size)
        .map(|row| (0..size).map(|column| f64::from(row == column)).collect())
        .collect()
}

/// Identity matrix of the trace exponentiation.
fn identity_matrix(size: usize) -> Vec<Vec<u128>> {
    (0..size)
        .map(|index| {
            (0..size)
                .map(|position| u128::from(index == position))
                .collect()
        })
        .collect()
}

/// Product of two square matrices over u128.
fn multiply_matrix(left: &[Vec<u128>], right: &[Vec<u128>]) -> Vec<Vec<u128>> {
    let size = left.len();
    let mut product = vec![vec![0u128; size]; size];
    for (index, row) in left.iter().enumerate() {
        for (position, _) in row.iter().enumerate() {
            let mut sum = 0u128;
            for slot in 0..size {
                sum += row[slot] * right[slot][position];
            }
            product[index][position] = sum;
        }
    }
    product
}

/// Cardinality of the state alphabet {think, hungry, eat} of the
/// enumeration oracle.
const CARDINALITY_STATES: u64 = 3;

/// Reference words of the golden thread (the enumeration oracle):
/// circular words over {think, hungry, eat} without two adjacent
/// eaters.
pub fn words_reference(n: u64) -> Vec<Vec<u64>> {
    let n = n as usize;
    let mut words = Vec::new();
    for packed in 0u64..CARDINALITY_STATES.pow(n as u32) {
        let mut word = vec![0u64; n];
        let mut rest = packed;
        for slot in &mut word {
            *slot = rest % CARDINALITY_STATES;
            rest /= CARDINALITY_STATES;
        }
        let circular_ok = (0..n).all(|index| !(word[index] == EAT && word[(index + 1) % n] == EAT));
        if circular_ok {
            words.push(word);
        }
    }
    words
}

/// Reference cardinal |R_n| by enumeration (the oracle of the tests).
pub fn count_words_reference(n: u64) -> u64 {
    words_reference(n).len() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::philosophers;
    use lisage_core::bdd::count_nodes;
    use lisage_core::transduction::ANCHOR;

    /// The pool variant of the error exposes the pool error as its
    /// source, a plain variant does not (pins the
    /// `ErrorHsdd::Pool(error)` arm of `Error::source` against the
    /// delete-arm mutant, which would report no source at all).
    #[test]
    fn the_pool_variant_exposes_its_source() {
        let wrapped = ErrorHsdd::from(PoolError::UnknownNode(NodeId(7)));
        assert!(
            std::error::Error::source(&wrapped).is_some(),
            "the pool error is the source"
        );
        let plain = ErrorHsdd::RingSizeOutOfRange(99);
        assert!(
            std::error::Error::source(&plain).is_none(),
            "a plain variant has no source"
        );
    }

    /// The tower controller runs with collapse and default reduction
    /// off (pins `collapse_active` against the always-true mutant,
    /// which would claim the collapse is active).
    #[test]
    fn the_tower_controller_collapses_nothing() {
        let controller = TowerController::new();
        assert!(!controller.collapse_active());
        assert!(!controller.default_active());
    }

    #[test]
    fn the_module_holds_its_five_cells() {
        let mut pool = pool_tower();
        let module = build_module(&mut pool, ANCHOR);
        assert_eq!(
            count_nodes(&pool, module).expect("the pool resolves its own nodes"),
            4,
            "the pc node, the two left nodes, the true terminal"
        );
        let cells = read_cells(&pool, module).expect("the module reads back");
        assert_eq!(cells.len(), 5);
        assert_eq!(
            cells[0],
            Cell {
                pc: THINK,
                left: FREE
            }
        );
        assert_eq!(
            cells[4],
            Cell {
                pc: EAT,
                left: HELD
            }
        );
    }

    #[test]
    fn the_ring_is_one_semantic_edge_per_size() {
        let mut pool = pool_tower();
        let module = build_module(&mut pool, ANCHOR);
        for n in 3..=7u64 {
            let ring = build_ring(&mut pool, ANCHOR, module, n).expect("the ring builds");
            let (size, target) = read_ring(&pool, ring).expect("the ring reads back");
            assert_eq!(size, n, "the arc key carries the ring size n as data");
            assert_eq!(target, module, "the module is never duplicated");
            assert_eq!(
                count_nodes(&pool, ring).expect("the pool resolves its own nodes"),
                5,
                "the ring over the four nodes of the module"
            );
        }
    }

    #[test]
    fn one_pool_holds_the_module_and_five_rings() {
        let mut pool = pool_tower();
        let module = build_module(&mut pool, ANCHOR);
        for n in 3..=7u64 {
            build_ring(&mut pool, ANCHOR, module, n).expect("the ring builds");
        }
        assert_eq!(
            pool.node_count(),
            10,
            "the two terminals, the three module nodes, the five rings"
        );
    }

    #[test]
    fn the_reinterned_module_is_a_hash_hit() {
        let mut pool = pool_tower();
        let first = build_module(&mut pool, ANCHOR);
        let created = pool.node_count();
        let second = build_module(&mut pool, ANCHOR);
        assert_eq!(first, second);
        assert_eq!(pool.node_count(), created, "nothing is interned twice (C1)");
    }

    #[test]
    fn a_ring_size_outside_the_bound_is_a_typed_error() {
        let mut pool = pool_tower();
        let module = build_module(&mut pool, ANCHOR);
        assert_eq!(
            build_ring(&mut pool, ANCHOR, module, 0),
            Err(ErrorHsdd::RingSizeOutOfRange(0))
        );
        assert_eq!(
            build_ring(&mut pool, ANCHOR, module, LIMIT_POSITIONS + 1),
            Err(ErrorHsdd::RingSizeOutOfRange(LIMIT_POSITIONS + 1))
        );
    }

    #[test]
    fn the_fork_state_follows_the_pc_pair() {
        assert_eq!(fork_state(THINK, EAT), HELD);
        assert_eq!(fork_state(EAT, THINK), PREVIOUS);
        assert_eq!(fork_state(THINK, THINK), FREE);
        assert_eq!(fork_state(EAT, HUNGRY), PREVIOUS);
    }

    #[test]
    fn the_coupling_trace_reproduces_the_golden_counts() {
        let mut pool = pool_tower();
        let module = build_module(&mut pool, ANCHOR);
        let cells = read_cells(&pool, module).expect("the module reads back");
        let matrix = coupling(&cells);
        for (n, expected) in RING_COUNTS {
            assert_eq!(
                count_ring(&matrix, *n),
                RingCount::Exact(u128::from(*expected)),
                "n = {n}"
            );
            assert_eq!(
                count_words_reference(*n),
                *expected,
                "the enumeration oracle agrees, n = {n}"
            );
        }
    }

    #[test]
    fn the_tower_counts_match_the_rebuild_oracle() {
        let mut pool = pool_tower();
        let module = build_module(&mut pool, ANCHOR);
        let cells = read_cells(&pool, module).expect("the module reads back");
        let matrix = coupling(&cells);
        for n in 3..=8u32 {
            let counted = count_ring(&matrix, u64::from(n));
            assert_eq!(
                counted,
                RingCount::Exact(u128::from(philosophers::fold_count(n))),
                "fold oracle, n = {n}"
            );
            assert_eq!(
                counted,
                RingCount::Exact(u128::from(
                    philosophers::reachability(n as usize).len() as u64
                )),
                "reachability oracle, n = {n}"
            );
        }
    }
}
