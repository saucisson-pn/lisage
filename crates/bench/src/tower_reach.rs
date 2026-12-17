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
