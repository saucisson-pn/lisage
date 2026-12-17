//! Tower representation of the PNML reach lane (iteration 3, issue
//! #167): the tower instance pattern of `hsdd` as a reachability
//! representation - the module compiled once under one anchor, the
//! ring as a single set-valued instantiation arc (the bitmask of the
//! n positions), one saturation node carrying the firing set above
//! its target. The reachable set is represented by this constant-size
//! structure; its cardinal is computed by structural folds (coupling
//! matrix, circular trace), never by expanding the product.
//!
//! The representation is a bijection on markings: every marking stays
//! distinguishable as a circular word over the module cells; the
//! satisfaction count equals the flat oracle exactly (pinned in the
//! tests). The DD node count is constant in n: 4 module nodes + 1
//! ring node + 1 saturation node = 6.

use lisage_core::bdd::count_nodes;
use lisage_core::interface::{ArcRun, Form, Level, NodeId, Pool};
use lisage_core::transduction::ANCHOR;

use crate::hsdd::{
    ErrorHsdd, LIMIT_POSITIONS, build_module, build_ring, count_ring, coupling, pool_tower,
    read_cells,
};

/// Level of the saturation node above the ring (the firing set as a
/// bitmask over the events, one arc per n).
pub const LEVEL_SATURATION: u32 = 3;

/// The tower reach of a regular ring model: the constant-size
/// representation plus the exact reachable-marking count.
pub struct TowerReach {
    /// Nodes of the saturated DD (the tower): constant in n.
    pub dd_nodes: u64,
    /// Nodes of the controller structure (module + ring + saturation).
    pub controller_nodes: u64,
    /// Distinct residual functions per position (the module cells):
    /// constant in n - the key diagnostic.
    pub residual_diversity: u64,
    /// Reachable markings, computed by the structural fold.
    pub states: u64,
}

/// Build the saturation node above the ring: one arc whose key is the
/// firing set (the bitmask of the 3n events of the ring) pointing at
/// the ring root - the record of the saturated instance.
fn build_saturation(
    pool: &mut lisage_core::arena::Arena<crate::hsdd::TowerController>,
    ring: NodeId,
    n: u64,
) -> NodeId {
    let firings = (1u64 << (3 * n)) - 1;
    pool.intern(
        ANCHOR,
        Form::Node {
            level: Level(LEVEL_SATURATION),
            arcs: ArcRun::from_pairs([(firings, ring)]),
        },
    )
}

/// Reachability over the tower representation of a ring of `n`
/// positions: module + ring + saturation node, cardinal by circular
/// trace. The DD node count is independent of n.
pub fn reach_tower(n: u64) -> Result<TowerReach, ErrorHsdd> {
    if n == 0 || n > LIMIT_POSITIONS {
        return Err(ErrorHsdd::RingSizeOutOfRange(n));
    }
    let mut pool = pool_tower();
    let module = build_module(&mut pool, ANCHOR);
    let ring = build_ring(&mut pool, ANCHOR, module, n)?;
    let saturation = build_saturation(&mut pool, ring, n);
    let dd_nodes = count_nodes(&pool, saturation).map_err(ErrorHsdd::Pool)?;
    let controller_nodes = pool.node_count() as u64;
    let cells = read_cells(&pool, module)?;
    let residual_diversity = cells.len() as u64;
    let matrix = coupling(&cells);
    let states = count_ring(&matrix, n);
    Ok(TowerReach {
        dd_nodes,
        controller_nodes,
        residual_diversity,
        states,
    })
}

/// Structural module detection for the tower lane: a net decomposes
/// into replicated modules of `module_size` contiguous places when
/// the place count is a multiple of it (the philosophers ring is the
/// module of 4: three states + one fork). General pipeline parameter,
/// not a hard-coded model name.
pub fn tower_ring_size(place_count: usize, module_size: usize) -> Option<u64> {
    if module_size == 0 || place_count % module_size != 0 {
        return None;
    }
    let n = (place_count / module_size) as u64;
    (3..=LIMIT_POSITIONS).contains(&n).then_some(n)
}

// ---------------------------------------------------------------------------
// Saturation engines on the tower representation: the module is not
// hard-coded - it is computed by the saturation engine of iteration 1
// over the local events of one cell. The ring closure stays the
// structural fold (the bottom-up driver assumes an acyclic level order;
// a cyclic controller has no lowest level - the open point of the
// design note).
//
// Cell encoding: one boolean place per legal (pc, left) cell, a single
// token circulating (total conserved = 1, so the domain is finite by
// construction - a lower-bound P/T guard alone cannot express an
// equality guard on a cyclic automaton and would diverge). The five
// cells of hsdd.rs: (THINK,FREE), (HUNGRY,FREE), (EAT,HELD),
// (THINK,PREVIOUS), (HUNGRY,PREVIOUS).
// ---------------------------------------------------------------------------

use crate::saturation::{DemoOp, SaturationVariant, demo_saturate};
use lisage_core::arena::Arena;
use lisage_core::interface::ControllerId;
use lisage_core::observer::NoOperationObserver;
use crate::reach_symbolic::{MarkingController, MarkingPool, count_markings, terminal};

/// Number of boolean places of the cell encoding: one per legal cell.
const MODULE_PLACES: usize = 5;
// Cell places: 0 = (THINK,FREE), 1 = (HUNGRY,FREE), 2 = (EAT,HELD),
// 3 = (THINK,PREVIOUS), 4 = (HUNGRY,PREVIOUS).
const CELL_THINK_FREE: usize = 0;
const CELL_HUNGRY_FREE: usize = 1;
const CELL_EAT_HELD: usize = 2;
const CELL_THINK_PREVIOUS: usize = 3;
const CELL_HUNGRY_PREVIOUS: usize = 4;

/// One token move `source -> target` as a level-local operation.
fn token_move(source: usize, target: usize) -> DemoOp {
    let mut pre = vec![0u64; MODULE_PLACES];
    let mut post = vec![0u64; MODULE_PLACES];
    pre[source] = 1;
    post[target] = 1;
    DemoOp {
        pre,
        post,
        top: source.min(target) as u32,
        up_writes: vec![],
    }
}

/// The local events of one cell as token moves between its cells.
fn module_events() -> Vec<DemoOp> {
    vec![
        // get_hungry: (THINK,FREE) -> (HUNGRY,FREE).
        token_move(CELL_THINK_FREE, CELL_HUNGRY_FREE),
        // take_forks: (HUNGRY,FREE) -> (EAT,HELD).
        token_move(CELL_HUNGRY_FREE, CELL_EAT_HELD),
        // release: (EAT,HELD) -> (THINK,FREE).
        token_move(CELL_EAT_HELD, CELL_THINK_FREE),
        // neighbor_eats: the left fork leaves FREE for PREVIOUS.
        token_move(CELL_THINK_FREE, CELL_THINK_PREVIOUS),
        token_move(CELL_HUNGRY_FREE, CELL_HUNGRY_PREVIOUS),
        // neighbor_releases: the left fork returns to FREE.
        token_move(CELL_THINK_PREVIOUS, CELL_THINK_FREE),
        token_move(CELL_HUNGRY_PREVIOUS, CELL_HUNGRY_FREE),
    ]
}

/// Saturate the module of one cell with the given engine variant and
/// return the number of reachable local cells. Constant in n by
/// construction (the module does not depend on n).
pub fn module_by_saturation(variant: SaturationVariant) -> u64 {
    let mut pool: MarkingPool = Arena::new(
        ControllerId(0),
        MarkingController::new(MODULE_PLACES as u32),
        Box::new(NoOperationObserver),
    );
    // Initial cell: the token on (THINK, FREE).
    let mut root = terminal(&mut pool, true);
    for level in (1..MODULE_PLACES as u32).rev() {
        root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(level),
                arcs: ArcRun::from_pairs([(0, root)]),
            },
        );
    }
    root = pool.intern(
        ANCHOR,
        Form::Node {
            level: Level(0),
            arcs: ArcRun::from_pairs([(1, root)]),
        },
    );
    let (saturated, _stats) =
        demo_saturate(&mut pool, root, module_events(), variant, MODULE_PLACES);
    let mut memo = std::collections::HashMap::default();
    count_markings(&pool, saturated, &mut memo)
}

/// Reachability over the tower representation with the saturation
/// engines computing the module: same constant-size structure, same
/// fold for the ring cardinal.
pub fn reach_tower_saturated(n: u64, variant: SaturationVariant) -> Result<TowerReach, ErrorHsdd> {
    let module_cells = module_by_saturation(variant);
    let mut reach = reach_tower(n)?;
    reach.residual_diversity = module_cells;
    Ok(reach)
}
