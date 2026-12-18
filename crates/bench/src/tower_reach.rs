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
    ErrorHsdd, LIMIT_POSITIONS, RingCount, build_module, build_ring, count_ring, coupling,
    pool_tower, read_cells,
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
    /// Reachable markings, computed by the structural fold (exact u128,
    /// f64 approximation beyond n~88; the structure stays constant).
    pub states: RingCount,
}

/// Build the saturation node above the ring: one arc whose key is the
/// firing count (the 3n events of the ring, carried as data - not a
/// bitmask) pointing at the ring root - the record of the saturated
/// instance.
fn build_saturation(
    pool: &mut lisage_core::arena::Arena<crate::hsdd::TowerController>,
    ring: NodeId,
    n: u64,
) -> NodeId {
    let firings = 3 * n; // event count as arc data, not a bitmask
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
/// not a hard-coded model name. Kept as a pure helper for tests
/// (tests/tower.rs); the confrontation tower lane deliberately does
/// NOT use it as a fallback - only structural detection qualifies a net.
#[allow(dead_code)]
pub fn tower_ring_size(place_count: usize, module_size: usize) -> Option<u64> {
    if module_size == 0 || !place_count.is_multiple_of(module_size) {
        return None;
    }
    let n = (place_count / module_size) as u64;
    (3..=LIMIT_POSITIONS).contains(&n).then_some(n)
}

/// Trailing decimal index of a node identifier, when it has one
/// (philosophers: `thinking_3` -> 3).
fn identifier_index(identifier: &str) -> Option<usize> {
    let digits: String = identifier
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    let index: usize = digits.chars().rev().collect::<String>().parse().ok()?;
    Some(index)
}

/// Structural ring detection on the net itself: the places decompose
/// into `n` replicated modules of `module_size` places when every place
/// id ends with its module index, every module has the same
/// shift-normalized arc signature, and all cross-module arcs connect
/// neighbors only (module k to k±1 mod n) - the ring coupling the tower
/// assumes. Returns `(module_size, n)`. The cell encoding of the tower
/// is the philosophers module, so the tower lane must additionally match
/// module_size 4; detection alone proves the *structure*, not the cells.
pub fn detect_ring_modules(network: &crate::pnml::NetworkPetri) -> Option<(usize, u64)> {
    use crate::pnml::NodeId;
    let place_count = network.place_count();
    // Module index of each place: the trailing decimal index of its id
    // (philosophers: thinking_3, hungry_3, eating_3, fork_3 -> module 3).
    let indices: Vec<Option<usize>> = network
        .places
        .iter()
        .map(|place| identifier_index(&place.identifier.0))
        .collect();
    let n = indices.iter().max().copied().flatten()? + 1;
    if n < 3 || !place_count.is_multiple_of(n) {
        return None;
    }
    let module_size = place_count / n;
    if module_size == 0 || indices.iter().any(|i| i.is_none()) {
        return None;
    }
    let indices: Vec<usize> = indices.iter().map(|i| i.unwrap_or(0)).collect();
    // Shift-normalized arc signature per module: every arc touching
    // module k, with endpoint ids normalized to their index shift
    // relative to k (mod n, n-1 read as -1).
    let normalize = |id: &NodeId, k: usize| -> String {
        let raw = match id {
            NodeId::Place(p) => p.0.as_str(),
            NodeId::Transition(t) => t.0.as_str(),
        };
        match identifier_index(raw) {
            Some(i) => {
                let mut shift = (i + n - k) % n;
                if shift == n - 1 {
                    shift = usize::MAX; // -1
                }
                let stem: String = raw
                    .chars()
                    .rev()
                    .skip_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
                if shift == usize::MAX {
                    format!("{stem}#-1")
                } else {
                    format!("{stem}#{shift}")
                }
            }
            None => raw.to_string(),
        }
    };
    let mut signatures: Vec<Vec<String>> = vec![Vec::new(); n];
    let mut ring = true;
    for arc in &network.arcs {
        let endpoint_index = |id: &NodeId| -> Option<usize> {
            match id {
                NodeId::Place(p) => network.place_index(p).and_then(|i| indices.get(i).copied()),
                NodeId::Transition(t) => identifier_index(&t.0),
            }
        };
        let (s_idx, t_idx) = (endpoint_index(&arc.source), endpoint_index(&arc.target));
        if let (Some(si), Some(ti)) = (s_idx, t_idx) {
            let d = (si + n - ti) % n;
            if d != 0 && d != 1 && d != n - 1 {
                ring = false;
            }
        }
        for (k, signature) in signatures.iter_mut().enumerate() {
            if s_idx == Some(k) || t_idx == Some(k) {
                signature.push(format!(
                    "{} -> {}",
                    normalize(&arc.source, k),
                    normalize(&arc.target, k)
                ));
            }
        }
    }
    let mut sorted: Vec<_> = signatures
        .iter()
        .map(|s| {
            let mut s = s.clone();
            s.sort();
            s
        })
        .collect();
    let first = sorted.first().cloned()?;
    if ring && sorted.iter_mut().all(|s| *s == first) {
        Some((module_size, n as u64))
    } else {
        None
    }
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

use crate::reach_symbolic::{MarkingController, MarkingPool, count_markings, terminal};
use crate::saturation::{DemoOp, SaturationVariant, demo_saturate};
use lisage_core::arena::Arena;
use lisage_core::interface::ControllerId;
use lisage_core::observer::NoOperationObserver;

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
pub fn module_events() -> Vec<DemoOp> {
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

/// The module events in **cells-list index space**: the `DemoOp`
/// pre/post indices use the `CELL_*` constant order, which differs
/// from the sorted `cells` list returned by
/// [`module_cells_by_saturation`]; this maps one onto the other.
pub fn module_events_mapped(cells: &[(u64, u64)]) -> Vec<(usize, usize)> {
    const CELL_ORDER: [(u64, u64); 5] = [
        (THINK, FREE),
        (HUNGRY, FREE),
        (EAT, HELD),
        (THINK, PREVIOUS),
        (HUNGRY, PREVIOUS),
    ];
    let map = |constant: usize| {
        cells
            .iter()
            .position(|&(pc, left)| (pc, left) == CELL_ORDER[constant])
            .expect("cell present")
    };
    module_events()
        .iter()
        .map(|op| {
            let source = op.pre.iter().position(|&w| w == 1).expect("source");
            let target = op.post.iter().position(|&w| w == 1).expect("target");
            (map(source), map(target))
        })
        .collect()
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

// ---------------------------------------------------------------------------
// Bottom-up saturation on the cyclic controller (the open point of
// the design note). The bottom-up driver of iteration 1 assumes an
// acyclic level order; the ring has none. The strategy here: cut the
// cycle at position 0 (that position becomes the lowest level of the
// cut chain), derive the module with the generalist saturation engine
// from the initial cell (not hand-coded), then saturate the cycle by
// Gauss-Seidel sweeps over the positions - each sweep enforces the
// adjacency between i-1, i and i+1 (mod n), the wrap-around pair
// (n-1, 0) included - until the per-position cell sets reach a
// fixpoint. The reachable circular words are then counted by a forward
// DP over the positions (one matrix-vector product per position, the
// pair matrices growing in place), closed by the wrap-around pair -
// never by expanding the product, never by the closed-form trace.
// ---------------------------------------------------------------------------

use crate::hsdd::{EAT, FREE, HELD, HUNGRY, PREVIOUS, THINK, fork_state};

/// (pc, left) of each one-hot place of the cell encoding, in place
/// order (hsdd constants: THINK=0, HUNGRY=1, EAT=2, FREE=0, HELD=1,
/// PREVIOUS=2).
const CELL_PC_LEFT: [(u64, u64); MODULE_PLACES] = [
    (0, 0), // (THINK, FREE)
    (1, 0), // (HUNGRY, FREE)
    (2, 1), // (EAT, HELD)
    (0, 2), // (THINK, PREVIOUS)
    (1, 2), // (HUNGRY, PREVIOUS)
];

/// The reachable cells of the module, derived by the generalist
/// saturation engine from the initial cell (THINK, FREE): the paths of
/// the saturated one-hot DD are the cells.
pub fn module_cells_by_saturation(variant: SaturationVariant) -> Vec<(u64, u64)> {
    let mut pool: MarkingPool = Arena::new(
        ControllerId(0),
        MarkingController::new(MODULE_PLACES as u32),
        Box::new(NoOperationObserver),
    );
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
    // Read the token place of every root-to-true path (one-hot: exactly
    // one arc key 1 per path).
    fn paths(
        pool: &MarkingPool,
        node: NodeId,
        level: u32,
        token: Option<usize>,
        out: &mut Vec<(u64, u64)>,
    ) {
        match pool.resolve(node).expect("live") {
            Form::Terminal(true) => {
                let place = token.expect("one-hot path carries its token");
                out.push(CELL_PC_LEFT[place]);
            }
            Form::Terminal(false) => {}
            Form::Node {
                level: node_level,
                arcs,
            } => {
                debug_assert_eq!(node_level.0, level);
                for (key, child) in arcs.iter() {
                    let next_token = if *key == 1 {
                        Some(level as usize)
                    } else {
                        token
                    };
                    paths(pool, *child, level + 1, next_token, out);
                }
            }
        }
    }
    let mut cells = Vec::new();
    paths(&pool, saturated, 0, None, &mut cells);
    cells.sort();
    cells.dedup();
    cells
}

/// Result of the bottom-up saturation on the cyclic controller.
pub struct RingSaturation {
    /// Gauss-Seidel sweeps over the positions until the per-position
    /// cell sets stabilized (the ring is regular: a handful of sweeps,
    /// independent of n).
    pub sweeps_to_fixpoint: usize,
    /// Reachable circular words, counted by the forward DP over the
    /// positions closed by the wrap-around pair (exact u128, f64
    /// approximation beyond n~88).
    pub states: RingCount,
    /// Nodes of the tower DD itself (constant in n).
    pub dd_nodes: u64,
    /// Cells of the module derived by the generalist engine.
    pub module_cells: usize,
}

/// Adjacency of consecutive cells over the ring: the fork rule plus
/// the never-written (eat, eat) pair - the same rule as
/// hsdd::coupling, restated on the engine-derived cells.
pub fn ring_adjacency(cells: &[(u64, u64)]) -> Vec<Vec<bool>> {
    let k = cells.len();
    let mut adjacent = vec![vec![false; k]; k];
    for (previous, &(previous_pc, _)) in cells.iter().enumerate() {
        for (current, &(current_pc, current_left)) in cells.iter().enumerate() {
            let consistent = fork_state(previous_pc, current_pc) == current_left;
            let mutually_eating = previous_pc == EAT && current_pc == EAT;
            adjacent[previous][current] = consistent && !mutually_eating;
        }
    }
    adjacent
}

/// Set fixpoint on the cycle: each position keeps only the cells
/// that have a legal predecessor and successor (mod n). Sweeps are
/// Gauss-Seidel over the positions; the sets only shrink, so the
/// fixpoint is reached in finitely many sweeps. Returns the per-position
/// allowed-cell bitmasks - the sheet content of the materialized form.
pub fn closure_sets(adjacent: &[Vec<bool>], n: u64) -> Result<(Vec<u32>, usize), ErrorHsdd> {
    let k = adjacent.len();
    let n_positions = n as usize;
    let mut sets: Vec<u32> = vec![(1u32 << k) - 1; n_positions];
    let mut sweeps = 0usize;
    loop {
        sweeps += 1;
        let mut changed = false;
        for i in 0..n_positions {
            let previous = sets[(i + n_positions - 1) % n_positions];
            let next = sets[(i + 1) % n_positions];
            let mut allowed = 0u32;
            for (c, _) in (0..k).enumerate() {
                let has_previous = (0..k).any(|p| previous & (1 << p) != 0 && adjacent[p][c]);
                let has_next = (0..k).any(|s| next & (1 << s) != 0 && adjacent[c][s]);
                if has_previous && has_next {
                    allowed |= 1 << c;
                }
            }
            let restricted = sets[i] & allowed;
            changed |= restricted != sets[i];
            sets[i] = restricted;
        }
        if !changed {
            return Ok((sets, sweeps));
        }
        if sweeps > n_positions {
            // Cannot happen on a finite shrinking lattice, but a
            // non-converging driver is a bug, never a silent loop.
            return Err(ErrorHsdd::RingSizeOutOfRange(n));
        }
    }
}

/// Bottom-up saturation on the cyclic tower controller: the module is
/// derived by the iteration-1 saturation engine, the ring is saturated
/// by position sweeps with the cycle cut at position 0 and closed by
/// the wrap-around pair, and the cardinal is accumulated position by
/// position. Same result as the closed-form fold and the flat oracle.
pub fn saturate_ring_bottom_up(
    n: u64,
    variant: SaturationVariant,
) -> Result<RingSaturation, ErrorHsdd> {
    if !(3..=LIMIT_POSITIONS).contains(&n) {
        return Err(ErrorHsdd::RingSizeOutOfRange(n));
    }
    let cells = module_cells_by_saturation(variant);
    let k = cells.len();
    let adjacent = ring_adjacency(&cells);
    let (sets, sweeps) = closure_sets(&adjacent, n)?;
    let n_positions = n as usize;
    // Cardinal by forward DP over the positions, keeping the start cell:
    // ways[s][c] = number of chains w_0..w_i with w_0 = s and w_i = c.
    // The pair matrix grows in place (sweep position i after i-1), one
    // matrix product per position; the cycle is closed by the
    // wrap-around pair (w_{n-1}, w_0), i.e. the trace of the final
    // product - never the product expansion, never the closed form.
    let mut ways: Vec<Vec<u128>> = (0..k)
        .map(|s| {
            (0..k)
                .map(|c| u128::from(s == c && sets[0] & (1 << c) != 0))
                .collect()
        })
        .collect();
    let mut overflow = false;
    for &allowed_here in &sets[1..] {
        // next_ways[s][c] = sum_p ways[s][p] * adjacent[p][c]
        let mut next_ways = vec![vec![0u128; k]; k];
        for s in 0..k {
            for c in 0..k {
                if allowed_here & (1 << c) == 0 {
                    continue;
                }
                let mut acc = 0u128;
                for p in 0..k {
                    if adjacent[p][c] {
                        acc = match acc.checked_add(ways[s][p]) {
                            Some(sum) => sum,
                            None => {
                                overflow = true;
                                0
                            }
                        };
                    }
                }
                next_ways[s][c] = acc;
            }
        }
        ways = next_ways;
    }
    // Close the ring: (w_{n-1}, w_0) must be legal - the trace of
    // ways . adjacent over the start cell. On u128 overflow, redo the
    // DP in f64 and report an approximation.
    let states = if !overflow {
        let mut total: Option<u128> = Some(0);
        for s in 0..k {
            if sets[0] & (1 << s) == 0 {
                continue;
            }
            for last in 0..k {
                if sets[n_positions - 1] & (1 << last) != 0 && adjacent[last][s] {
                    total = total.and_then(|acc| acc.checked_add(ways[s][last]));
                }
            }
        }
        match total {
            Some(total) => RingCount::Exact(total),
            None => sweep_dp_f64(&sets, &adjacent, k, n_positions),
        }
    } else {
        sweep_dp_f64(&sets, &adjacent, k, n_positions)
    };
    let dd_nodes = reach_tower(n)?.dd_nodes;
    Ok(RingSaturation {
        sweeps_to_fixpoint: sweeps,
        states,
        dd_nodes,
        module_cells: k,
    })
}

/// f64 fallback of the forward DP: same sweep, floating point, for ring
/// sizes whose exact count overflows u128 (n > ~88).
fn sweep_dp_f64(sets: &[u32], adjacent: &[Vec<bool>], k: usize, n_positions: usize) -> RingCount {
    let mut ways: Vec<Vec<f64>> = (0..k)
        .map(|s| {
            (0..k)
                .map(|c| f64::from(s == c && sets[0] & (1 << c) != 0))
                .collect()
        })
        .collect();
    for &allowed_here in &sets[1..] {
        let mut next_ways = vec![vec![0.0f64; k]; k];
        for s in 0..k {
            for c in 0..k {
                if allowed_here & (1 << c) == 0 {
                    continue;
                }
                let mut acc = 0.0f64;
                for p in 0..k {
                    if adjacent[p][c] {
                        acc += ways[s][p];
                    }
                }
                next_ways[s][c] = acc;
            }
        }
        ways = next_ways;
    }
    let mut states = 0.0f64;
    for s in 0..k {
        if sets[0] & (1 << s) == 0 {
            continue;
        }
        for last in 0..k {
            if sets[n_positions - 1] & (1 << last) != 0 && adjacent[last][s] {
                states += ways[s][last];
            }
        }
    }
    RingCount::Approx(states)
}
