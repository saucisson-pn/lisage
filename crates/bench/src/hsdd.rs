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
    Controller, ControllerId, Fingerprint, KeyAlgebra, Level, NodeId, PoolError,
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
/// Bound of the instantiation positions (mask of one u64).
pub const LIMIT_POSITIONS: u64 = 63;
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
/// Cardinality of the instantiation level: the masks over the
/// positions.
pub const CARDINALITY_MASKS: u64 = 1 << LIMIT_POSITIONS;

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
            _ => CARDINALITY_MASKS,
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
