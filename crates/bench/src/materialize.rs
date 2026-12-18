//! Iteration 5 - materialization and dematerialization of the sweep
//! closure (issue #167 lineage).
//!
//! The sweep (`tower_reach::saturate_ring_bottom_up`) computes the
//! reachability closure of a replicated-module ring and counts it, but
//! discards the working data: the per-position allowed-cell sets. This
//! module turns that data into a first-class, queryable form:
//!
//! - [`materialize`] interns one sheet node per position in the tower
//!   pool (level [`LEVEL_SHEET`]); the sheet content is exactly the
//!   position's allowed-cell bitmask - no second encoding. Identical
//!   masks hash-cons to the same node, so the distinct-sheet count
//!   measures positional symmetry directly.
//! - [`dematerialize`] is provenance-based only: it returns the
//!   original tower handle (NodeId equality) iff the set is untouched;
//!   any Boolean / image / EX operation marks the form dirty and
//!   dematerialize returns `None`. It never synthesizes - searching for
//!   a recipe generating an arbitrary set is explicitly out of
//!   contract (a "guessing" dematerialize is a review finding).
//! - Queryable operations: membership (O(n) legality walk over the
//!   sheets, positive and negative answers, no enumeration), bounded
//!   prefix-driven enumeration, count (the circular trace, equal to
//!   the sweep count by construction), image (one module-local event,
//!   one position or all), EX (the transposed sweep: reversed event
//!   images, symmetric pair legality), and pointwise union /
//!   intersection / complement over aligned sheets.
//!
//! Assembly over `lisage-core`: everything lives in the bench crate,
//! on the existing tower pool; no core change.

use std::collections::HashSet;

use lisage_core::arena::Arena;
use lisage_core::interface::{ArcRun, Form, Level, NodeId, Pool};
use lisage_core::transduction::ANCHOR;

use crate::hsdd::{ErrorHsdd, TowerController, build_module, build_ring, count_ring};
use crate::saturation::SaturationVariant;
use crate::tower_reach::{
    closure_sets, module_cells_by_saturation, module_events_mapped, ring_adjacency,
};

/// Level of the interned sheet nodes in the tower pool (the module
/// levels are 0..=2; sheets live above them, at the fragment level).
pub const LEVEL_SHEET: u32 = 3;

/// Provenance record of a materialized form: the tower it came from
/// (module, n, event set, initial state) carried as structure, plus the
/// handle of the tower DD node. Never a side table.
#[derive(Clone, Debug)]
pub struct TowerProvenance {
    /// Ring size (number of positions).
    pub n: u64,
    /// Module cells derived by the saturation engine, (pc, left).
    pub cells: Vec<(u64, u64)>,
    /// Pairwise legality (the coupling matrix), symmetric for the ring.
    pub adjacent: Vec<Vec<bool>>,
    /// Module-local events (the sweep's event set).
    pub events: Vec<(usize, usize)>, // (source cell, target cell) token moves
    /// Handle of the tower DD the form was materialized from.
    pub tower_root: NodeId,
    /// Engine variant used for the module derivation.
    pub variant: SaturationVariant,
}

/// A materialized set: one interned sheet per position, plus the
/// decoded masks (the sheets' content) and the provenance.
#[derive(Clone, Debug)]
pub struct Materialized {
    /// Provenance of the form; present but void once `dirty`.
    pub provenance: TowerProvenance,
    /// One interned sheet node per position.
    pub sheets: Vec<NodeId>,
    /// Decoded sheet content: the allowed-cell bitmask per position.
    pub masks: Vec<u32>,
    /// Number of distinct sheet nodes (positional symmetry measure).
    pub distinct_sheets: u64,
    /// True once any Boolean / image / EX operation touched the set:
    /// provenance is broken and dematerialize returns None.
    pub dirty: bool,
}

/// Intern one sheet (an allowed-cell bitmask) as a first-class node at
/// [`LEVEL_SHEET`]. Returns the node and whether it was a hash-cons hit.
pub fn intern_sheet(pool: &mut Arena<TowerController>, mask: u32) -> (NodeId, bool) {
    let held = pool.intern(ANCHOR, Form::Terminal(true));
    let arcs: Vec<(u64, NodeId)> = (0..32)
        .filter(|bit| mask & (1 << bit) != 0)
        .map(|bit| (bit as u64, held))
        .collect();
    let before = pool.node_count();
    let node = pool.intern(
        ANCHOR,
        Form::Node {
            level: Level(LEVEL_SHEET),
            arcs: ArcRun::from_pairs(arcs),
        },
    );
    let hit = pool.node_count() == before;
    (node, hit)
}

/// Materialize the sweep closure of the ring of `n` positions: run the
/// same set fixpoint as the sweep, intern one sheet per position, and
/// record the provenance (the tower handle). Build cost is the sweep's
/// fixpoint plus one intern per position - the fold is the same work.
pub fn materialize(
    pool: &mut Arena<TowerController>,
    n: u64,
    variant: SaturationVariant,
) -> Result<Materialized, ErrorHsdd> {
    if !(3..=crate::hsdd::LIMIT_POSITIONS).contains(&n) {
        return Err(ErrorHsdd::RingSizeOutOfRange(n));
    }
    // The tower handle: module + ring in this pool.
    let module = build_module(pool, ANCHOR);
    let tower_root = build_ring(pool, ANCHOR, module, n)?;

    let cells = module_cells_by_saturation(variant);
    let adjacent = ring_adjacency(&cells);
    let (sets, _sweeps) = closure_sets(&adjacent, n)?;

    let events: Vec<(usize, usize)> = module_events_mapped(&cells);

    let mut sheets = Vec::with_capacity(n as usize);
    let mut distinct = HashSet::new();
    for &mask in &sets {
        let (node, _hit) = intern_sheet(pool, mask);
        distinct.insert(node);
        sheets.push(node);
    }
    Ok(Materialized {
        provenance: TowerProvenance {
            n,
            cells,
            adjacent,
            events,
            tower_root,
            variant,
        },
        masks: sets,
        sheets,
        distinct_sheets: distinct.len() as u64,
        dirty: false,
    })
}

/// Dematerialize, provenance-based only: if the form is untouched,
/// return the original tower handle; otherwise `None`. No synthesis,
/// ever - see the module doc.
pub fn dematerialize(materialized: &Materialized) -> Option<NodeId> {
    if materialized.dirty {
        None
    } else {
        Some(materialized.provenance.tower_root)
    }
}

/// Re-intern the sheets of a mask vector (canonical form precedes any
/// memo use; identical masks share nodes) and build the derived form.
fn assemble(
    pool: &mut Arena<TowerController>,
    provenance: TowerProvenance,
    masks: Vec<u32>,
    dirty: bool,
) -> Materialized {
    let mut sheets = Vec::with_capacity(masks.len());
    let mut distinct = HashSet::new();
    for &mask in &masks {
        let (node, _hit) = intern_sheet(pool, mask);
        distinct.insert(node);
        sheets.push(node);
    }
    Materialized {
        provenance,
        masks,
        sheets,
        distinct_sheets: distinct.len() as u64,
        dirty,
    }
}

/// Pointwise Boolean operation over aligned sheets. The result stays
/// materialized and canonical, with broken provenance.
fn boolean(
    pool: &mut Arena<TowerController>,
    left: &Materialized,
    right: &Materialized,
    op: impl Fn(u32, u32) -> u32,
) -> Result<Materialized, ErrorHsdd> {
    if left.provenance.n != right.provenance.n {
        return Err(ErrorHsdd::RingSizeOutOfRange(left.provenance.n));
    }
    let masks: Vec<u32> = left
        .masks
        .iter()
        .zip(&right.masks)
        .map(|(&a, &b)| op(a, b))
        .collect();
    Ok(assemble(pool, left.provenance.clone(), masks, true))
}

/// Union of two materialized sets (pointwise over the sheets).
pub fn union(
    pool: &mut Arena<TowerController>,
    left: &Materialized,
    right: &Materialized,
) -> Result<Materialized, ErrorHsdd> {
    boolean(pool, left, right, |a, b| a | b)
}

/// Intersection of two materialized sets (pointwise over the sheets).
pub fn intersection(
    pool: &mut Arena<TowerController>,
    left: &Materialized,
    right: &Materialized,
) -> Result<Materialized, ErrorHsdd> {
    boolean(pool, left, right, |a, b| a & b)
}

/// Complement with respect to the full local-state product universe.
/// CTL-style use intersects with the reachable set first; the complement
/// alone is the full universe minus the set.
pub fn complement(pool: &mut Arena<TowerController>, set: &Materialized) -> Materialized {
    let k = set.provenance.cells.len();
    let full = (1u32 << k) - 1;
    let masks: Vec<u32> = set.masks.iter().map(|&m| full ^ m).collect();
    assemble(pool, set.provenance.clone(), masks, true)
}

/// Membership: O(n) legality walk through the sheets - cell per position
/// must be in the position's sheet and every cyclic pair must be legal.
/// No enumeration under the hood; positive and negative answers both.
pub fn membership(set: &Materialized, marking: &[u32]) -> bool {
    let n = set.provenance.n as usize;
    if marking.len() != n {
        return false;
    }
    let k = set.provenance.cells.len();
    for (i, &cell) in marking.iter().enumerate() {
        if cell as usize >= k || set.masks[i] & (1 << cell) == 0 {
            return false;
        }
    }
    let adjacent = &set.provenance.adjacent;
    for i in 0..n {
        let previous = marking[(i + n - 1) % n] as usize;
        let current = marking[i] as usize;
        if !adjacent[previous][current] {
            return false;
        }
    }
    true
}

/// Cardinality as the circular trace over the sheets - equal to the
/// sweep's count by construction (same coupling matrix, same n).
pub fn count(set: &Materialized) -> crate::hsdd::RingCount {
    let matrix: Vec<Vec<u64>> = set
        .provenance
        .adjacent
        .iter()
        .map(|row| row.iter().map(|&b| u64::from(b)).collect())
        .collect();
    count_ring(&matrix, set.provenance.n)
}

/// Bounded, prefix-driven enumeration: the first `limit` markings in
/// lexicographic order of cell indices, by DFS over the positions with
/// the pair-legality constraint. No global expansion.
pub fn enumerate_first(set: &Materialized, limit: usize) -> Vec<Vec<u32>> {
    let n = set.provenance.n as usize;
    let adjacent = &set.provenance.adjacent;
    let k = set.provenance.cells.len();
    let mut out: Vec<Vec<u32>> = Vec::new();
    let mut current: Vec<u32> = Vec::with_capacity(n);
    fn dfs(
        set: &Materialized,
        adjacent: &[Vec<bool>],
        k: usize,
        position: usize,
        current: &mut Vec<u32>,
        out: &mut Vec<Vec<u32>>,
        limit: usize,
    ) {
        if out.len() >= limit {
            return;
        }
        let n_positions = set.provenance.n as usize;
        if position == n_positions {
            // Close the ring: the wrap-around pair must be legal too.
            if !adjacent[current[n_positions - 1] as usize][current[0] as usize] {
                return;
            }
            out.push(current.clone());
            return;
        }
        for cell in 0..k as u32 {
            if set.masks[position] & (1 << cell) == 0 {
                continue;
            }
            if position > 0 && !adjacent[current[position - 1] as usize][cell as usize] {
                continue;
            }
            current.push(cell);
            dfs(set, adjacent, k, position + 1, current, out, limit);
            current.pop();
            if out.len() >= limit {
                return;
            }
        }
    }
    dfs(set, adjacent, k, 0, &mut current, &mut out, limit);
    out
}

/// Fire one module-local token move `source -> target` on one cell.
fn fire_cell(cell: usize, source: usize, target: usize) -> Option<usize> {
    if cell == source { Some(target) } else { None }
}

/// Image: fire one module-local event at one position or all positions.
/// The result is a materialized set with broken provenance. The masks
/// are the per-position images, restricted by the pair legality (the
/// fired cell's neighbors are unchanged, so the new cell must be legal
/// against them - enforced at membership time; the stored mask is the
/// raw image, the queryable form applies legality).
pub fn image(
    pool: &mut Arena<TowerController>,
    set: &Materialized,
    event: (usize, usize),
    positions: impl Iterator<Item = usize>,
) -> Materialized {
    let mut masks = set.masks.clone();
    for position in positions {
        let mut image_mask = 0u32;
        for cell in 0..set.provenance.cells.len() {
            if set.masks[position] & (1 << cell) != 0
                && let Some(target) = fire_cell(cell, event.0, event.1)
            {
                image_mask |= 1 << target;
            }
        }
        masks[position] = image_mask;
    }
    assemble(pool, set.provenance.clone(), masks, true)
}

/// Predecessor (EX): the transposed sweep. The pair legality is symmetric,
/// so EX of a materialized set is described by per-position predecessor
/// masks: cell c at position i can reach the set iff some event fires c
/// into an allowed cell. Membership in EX additionally requires the fired
/// pair to be legal against the unchanged neighbors.
pub fn ex(pool: &mut Arena<TowerController>, set: &Materialized) -> Materialized {
    let k = set.provenance.cells.len();
    let mut masks = vec![0u32; set.masks.len()];
    for (position, &mask) in set.masks.iter().enumerate() {
        let mut pre = 0u32;
        for cell in 0..k {
            for &(source, target) in &set.provenance.events {
                if fire_cell(cell, source, target) == Some(target) && mask & (1 << target) != 0 {
                    pre |= 1 << cell;
                    break;
                }
            }
        }
        masks[position] = pre;
    }
    assemble(pool, set.provenance.clone(), masks, true)
}

/// Membership in EX(set): a marking is a predecessor iff firing some
/// event at some position lands in the set - i.e. the *result* word is
/// a member of the set. Sound by construction: the result word is checked
/// with the plain membership walk (all sheets, all cyclic pairs).
pub fn ex_membership(set: &Materialized, ex_set: &Materialized, marking: &[u32]) -> bool {
    let n = set.provenance.n as usize;
    if marking.len() != n {
        return false;
    }
    for i in 0..n {
        let cell = marking[i] as usize;
        if ex_set.masks[i] & (1 << cell) == 0 {
            continue;
        }
        for &(source, target) in &set.provenance.events {
            if cell != source || set.masks[i] & (1 << target) == 0 {
                continue;
            }
            let mut result = marking.to_vec();
            result[i] = target as u32;
            if membership(set, &result) {
                return true;
            }
        }
    }
    false
}
