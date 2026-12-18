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
///
/// Precondition: the underlying net is a genuine ring of `n` replicated
/// 4-place modules. This function trusts `n` - it cannot check it.
/// Deriving `n` from a net must go through [`decompose`] (structural
/// detection), never from the place count alone. Kept for tests and
/// internal tooling.
pub fn reach_tower_unchecked(n: u64) -> Result<TowerReach, ErrorHsdd> {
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

/// Reachability over the tower representation, consuming the certificate
/// of [`decompose`]: `n` is read from the certificate, never trusted
/// from the caller. A chain certificate (empty closure) is refused.
pub fn reach_tower(certificate: &RingDecomposition) -> Result<TowerReach, ErrorHsdd> {
    if certificate.chain {
        return Err(ErrorHsdd::ChainWithoutClosure);
    }
    reach_tower_unchecked(certificate.positions)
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
    let (module_size, n, signatures, ring) = module_signatures(network)?;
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
        Some((module_size, n))
    } else {
        None
    }
}

/// Shift-normalized arc signatures of every module of `network`, plus
/// the ring-coupling flag (every arc connects modules k and k±1 only).
/// Returns `(module_size, n, signatures, ring)` - the raw material of
/// ring detection; `detect_ring_modules` adds the uniformity check.
fn module_signatures(
    network: &crate::pnml::NetworkPetri,
) -> Option<(usize, u64, Vec<Vec<String>>, bool)> {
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
    Some((module_size, n as u64, signatures, ring))
}

/// Canonical philosophers ring (n = 4): the reference module signature.
/// A detected ring qualifies for the tower only when its module cells
/// match this template's semantics, not just its shape.
const CANONICAL_RING_PNML: &str = include_str!("../models/philosophers-n4.pnml");

/// Typed error of the tower decomposition gate (step 1 of the
/// tower-hardening track): loud and early, never a silent count.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DecompositionError {
    /// A place or transition id carries no trailing decimal index, or
    /// the place count is not a multiple of the module count.
    NotIndexed,
    /// A transition's support reaches a module at distance >= 2: the
    /// net is not decomposable into neighbor-coupled modules. This is
    /// the loud refusal - never a silent count.
    NonLocalFootprint { transition: String, support: Vec<usize> },
    /// The net is partitionable but not a uniform ring of 4-place
    /// modules matching the canonical cell module.
    WrongModuleSize(usize),
    /// Modules do not share one shift-normalized arc signature.
    NonUniformModules,
    /// The module semantics differ from the canonical philosophers
    /// template.
    SemanticMismatch,
}

impl std::fmt::Display for DecompositionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecompositionError::NotIndexed => {
                write!(formatter, "ids without module indices / indivisible place count")
            }
            DecompositionError::NonLocalFootprint { transition, support } => {
                write!(
                    formatter,
                    "non-local footprint on transition {transition} (module support {support:?})"
                )
            }
            DecompositionError::WrongModuleSize(size) => {
                write!(formatter, "module size {size} != 4 (the tower's cell encoding)")
            }
            DecompositionError::NonUniformModules => {
                write!(formatter, "modules do not share one arc signature")
            }
            DecompositionError::SemanticMismatch => {
                write!(formatter, "module semantics differ from the canonical ring template")
            }
        }
    }
}

impl std::error::Error for DecompositionError {}

/// Class of one transition in module coordinates (step 1 gate).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TransitionClass {
    /// Support within {k-1, k, k+1}: module-local or adjacent coupling.
    Local,
    /// An arc crosses the first/last module seam (modules 0 and n-1):
    /// the ring closure operation.
    Closure,
}

/// Classification of every transition of the net, in O(|T|), in module
/// coordinates. The closure set is derived from the actual arcs crossing
/// the 0/n-1 seam, never from `n`; an empty closure means the net is a
/// chain, reported via `chain`.
#[derive(Clone, Debug)]
pub struct TransitionClassification {
    /// Places per module.
    pub module_size: usize,
    /// Number of modules (n).
    pub positions: u64,
    /// (transition id, module index) classified Local.
    pub local: Vec<(String, u64)>,
    /// (transition id, module index) classified Closure.
    pub closure: Vec<(String, u64)>,
    /// True when the closure set is empty: the net is a chain.
    pub chain: bool,
}

/// Step-1 gate: classify every transition of `network` in module
/// coordinates. Any transition whose support reaches a module at distance
/// >= 2 is an immediate explicit error, never a silent count.
pub fn classify_transitions(
    network: &crate::pnml::NetworkPetri,
) -> Result<TransitionClassification, DecompositionError> {
    use crate::pnml::NodeId;
    let place_count = network.place_count();
    let place_indices: Vec<Option<usize>> = network
        .places
        .iter()
        .map(|place| identifier_index(&place.identifier.0))
        .collect();
    let n = place_indices
        .iter()
        .max()
        .copied()
        .flatten()
        .ok_or(DecompositionError::NotIndexed)?
        + 1;
    if n < 3 || !place_count.is_multiple_of(n) || place_indices.iter().any(|i| i.is_none()) {
        return Err(DecompositionError::NotIndexed);
    }
    let module_size = place_count / n;
    let place_modules: Vec<usize> = place_indices.iter().map(|i| i.unwrap_or(0)).collect();
    let endpoint_module = |id: &NodeId| -> Option<usize> {
        match id {
            NodeId::Place(p) => network.place_index(p).and_then(|i| place_modules.get(i).copied()),
            NodeId::Transition(t) => identifier_index(&t.0),
        }
    };
    let mut local = Vec::new();
    let mut closure = Vec::new();
    for transition in &network.transitions {
        let Some(k) = identifier_index(&transition.identifier.0) else {
            return Err(DecompositionError::NotIndexed);
        };
        let mut support = vec![k];
        let mut crosses_seam = false;
        let own_node = NodeId::Transition(transition.identifier.clone());
        for arc in &network.arcs {
            let touches = arc.source == own_node || arc.target == own_node;
            if !touches {
                continue;
            }
            let other = if arc.source == own_node {
                endpoint_module(&arc.target)
            } else {
                endpoint_module(&arc.source)
            };
            let Some(j) = other else {
                return Err(DecompositionError::NotIndexed);
            };
            support.push(j);
            if (k == 0 && j == n - 1) || (k == n - 1 && j == 0) {
                crosses_seam = true;
            }
        }
        support.sort_unstable();
        support.dedup();
        let local_support = support.iter().all(|&j| {
            let distance = (j + n - k) % n;
            distance <= 1 || distance == n - 1
        });
        if !local_support {
            return Err(DecompositionError::NonLocalFootprint {
                transition: transition.identifier.0.clone(),
                support,
            });
        }
        let entry = (transition.identifier.0.clone(), k as u64);
        if crosses_seam {
            closure.push(entry);
        } else {
            local.push(entry);
        }
    }
    let chain = closure.is_empty();
    Ok(TransitionClassification {
        module_size,
        positions: n as u64,
        local,
        closure,
        chain,
    })
}

/// The certificate of the tower decomposition (step 2): `n` is an
/// output of the structural analysis, never an input. Consumed by
/// [`reach_tower`] and [`saturate_ring_bottom_up`].
#[derive(Clone, Debug)]
pub struct RingDecomposition {
    /// Places per module (4: the tower's cell encoding).
    pub module_size: usize,
    /// Number of ring positions (n) - an output of `decompose`.
    pub positions: u64,
    /// (transition id, module index) classified Local.
    pub local_ops: Vec<(String, u64)>,
    /// (transition id, module index) classified Closure - the arcs
    /// crossing the 0/n-1 seam, derived from the net, not from `n`.
    pub closure_ops: Vec<(String, u64)>,
    /// True when the closure set is empty: the net is a chain, not a
    /// ring. Consumers must refuse it (a chain has no wrap-around).
    pub chain: bool,
    /// Sorted shift-normalized arc signature of module 0.
    pub module_signature: Vec<String>,
}

/// Step-2 certificate: partition + transition classification (step 1) +
/// the ring checks (uniform signatures, module size 4, semantic
/// anchor against the canonical philosophers module). A chain returns
/// `Ok` with `chain = true` (reported, not an error); anything else
/// that is not a uniform ring of 4-place modules is an explicit error.
pub fn decompose(
    network: &crate::pnml::NetworkPetri,
) -> Result<RingDecomposition, DecompositionError> {
    let classification = classify_transitions(network)?;
    let (_, _, signatures, _) =
        module_signatures(network).ok_or(DecompositionError::NotIndexed)?;
    let mut module0 = signatures.first().cloned().unwrap_or_default();
    module0.sort();
    let certificate = RingDecomposition {
        module_size: classification.module_size,
        positions: classification.positions,
        local_ops: classification.local,
        closure_ops: classification.closure,
        chain: classification.chain,
        module_signature: module0,
    };
    if certificate.chain {
        // A chain is a reportable outcome, not a ring: the consumers
        // refuse it, the caller announces the fallback.
        return Ok(certificate);
    }
    // classify_transitions already refused every non-local footprint,
    // so the arcs are neighbor-only here by construction.
    let (module_size, _n, signatures, _ring) =
        module_signatures(network).ok_or(DecompositionError::NotIndexed)?;
    if module_size != 4 {
        return Err(DecompositionError::WrongModuleSize(module_size));
    }
    let mut sorted: Vec<Vec<String>> = signatures
        .into_iter()
        .map(|mut s| {
            s.sort();
            s
        })
        .collect();
    let first = sorted.first().cloned().ok_or(DecompositionError::NotIndexed)?;
    if !sorted.iter_mut().all(|s| *s == first) {
        return Err(DecompositionError::NonUniformModules);
    }
    let template = crate::pnml::NetworkPetri::from_pnml(&crate::pnml::PnmlDocument(
        CANONICAL_RING_PNML.to_string(),
    ))
    .map_err(|_| DecompositionError::SemanticMismatch)?;
    let (_, _, template_signatures, template_ring) =
        module_signatures(&template).ok_or(DecompositionError::NotIndexed)?;
    if !template_ring {
        return Err(DecompositionError::SemanticMismatch);
    }
    let mut template_sorted: Vec<Vec<String>> = template_signatures
        .into_iter()
        .map(|mut s| {
            s.sort();
            s
        })
        .collect();
    let template_first = template_sorted
        .first()
        .cloned()
        .ok_or(DecompositionError::NotIndexed)?;
    if !template_sorted.iter_mut().all(|s| *s == template_first)
        || sorted.first().cloned() != Some(template_first)
    {
        return Err(DecompositionError::SemanticMismatch);
    }
    Ok(certificate)
}

/// Checked tower entry point: the number of ring positions of `network`,
/// but only when the net is *structurally* a ring of replicated modules
/// of 4 places (shifted-signature detection) AND its module semantics
/// match the canonical philosophers cell module. Returns `None` for
/// every other net - a place count divisible by 4 is NOT a ring, and
/// feeding such an `n` to `reach_tower` / `saturate_ring_bottom_up`
/// would count a closure on a non-ring (measured wrong on egfr-020:
/// 23168 vs the true 4200). Callers deriving `n` from a net must go
/// through here, not from `place_count`.
pub fn tower_ring_positions(network: &crate::pnml::NetworkPetri) -> Option<u64> {
    decompose(network)
        .ok()
        .filter(|certificate| !certificate.chain)
        .map(|certificate| certificate.positions)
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
/// fold for the ring cardinal. Consumes the certificate of
/// [`decompose`]; a chain certificate is refused.
pub fn reach_tower_saturated(
    certificate: &RingDecomposition,
    variant: SaturationVariant,
) -> Result<TowerReach, ErrorHsdd> {
    let module_cells = module_by_saturation(variant);
    let mut reach = reach_tower(certificate)?;
    reach.residual_diversity = module_cells;
    Ok(reach)
}

/// Raw-n variant of [`reach_tower_saturated`], kept for tests and
/// internal tooling; the contract is the one of [`reach_tower_unchecked`].
#[allow(dead_code)]
pub fn reach_tower_saturated_unchecked(
    n: u64,
    variant: SaturationVariant,
) -> Result<TowerReach, ErrorHsdd> {
    reach_tower_saturated(
        &RingDecomposition {
            module_size: 4,
            positions: n,
            local_ops: Vec::new(),
            closure_ops: Vec::new(),
            chain: false,
            module_signature: Vec::new(),
        },
        variant,
    )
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

/// One Gauss-Seidel sweep over the positions WITHOUT the wrap-around:
/// each position keeps only the cells that have a legal predecessor
/// and successor among positions 0..n-1 (the bounds see only inward).
fn sweep_open_chain(sets: &mut [u32], adjacent: &[Vec<bool>]) {
    let k = adjacent.len();
    let n_positions = sets.len();
    for i in 0..n_positions {
        let previous = if i == 0 {
            u32::MAX // the open end: no constraint from the left bound
        } else {
            sets[i - 1]
        };
        let next = if i + 1 == n_positions {
            u32::MAX // the open end: no constraint from the right bound
        } else {
            sets[i + 1]
        };
        let mut allowed = 0u32;
        for (c, _) in (0..k).enumerate() {
            let has_previous = (0..k).any(|p| previous & (1 << p) != 0 && adjacent[p][c]);
            let has_next = (0..k).any(|s| next & (1 << s) != 0 && adjacent[c][s]);
            if has_previous && has_next {
                allowed |= 1 << c;
            }
        }
        sets[i] &= allowed;
    }
}

/// The closure phase (step 3): the explicit set derived from the arcs
/// crossing the first/last module seam, applied AT THE BOUNDS. With the
/// seam active, positions 0 and n-1 constrain each other through the
/// wrap-around pair; with an empty closure (a chain) the phase is a
/// no-op and the net is an open chain. Returns whether anything changed.
fn apply_closure_at_bounds(sets: &mut [u32], adjacent: &[Vec<bool>], seam_active: bool) -> bool {
    if !seam_active || sets.len() < 2 {
        return false;
    }
    let k = adjacent.len();
    let n_positions = sets.len();
    let first = sets[0];
    let last = sets[n_positions - 1];
    let mut changed = false;
    // Position 0 sees its left neighbor = position n-1 (the seam).
    let mut allowed0 = 0u32;
    for (c, _) in (0..k).enumerate() {
        let has_previous = (0..k).any(|p| last & (1 << p) != 0 && adjacent[p][c]);
        let has_next = (0..k).any(|s| sets[1] & (1 << s) != 0 && adjacent[c][s]);
        if has_previous && has_next {
            allowed0 |= 1 << c;
        }
    }
    let restricted0 = first & allowed0;
    changed |= restricted0 != first;
    sets[0] = restricted0;
    // Position n-1 sees its right neighbor = position 0 (the seam).
    let mut allowed_last = 0u32;
    for (c, _) in (0..k).enumerate() {
        let has_previous = (0..k).any(|p| sets[n_positions - 2] & (1 << p) != 0 && adjacent[p][c]);
        let has_next = (0..k).any(|s| sets[0] & (1 << s) != 0 && adjacent[c][s]);
        if has_previous && has_next {
            allowed_last |= 1 << c;
        }
    }
    let restricted_last = last & allowed_last;
    changed |= restricted_last != last;
    sets[n_positions - 1] = restricted_last;
    changed
}

/// Set fixpoint on the cycle, phased (step 3): each round is one
/// open-chain sweep followed by the explicit closure phase at the
/// bounds; the loop stops when a full round changes nothing. The sets
/// only shrink, so the fixpoint is reached in finitely many rounds.
/// `seam_active` comes from the certificate's closure set (the actual
/// arcs crossing the 0/n-1 seam), never from `n`. Returns the
/// per-position allowed-cell bitmasks and the round count.
pub fn closure_sets_phased(
    adjacent: &[Vec<bool>],
    n: u64,
    seam_active: bool,
) -> Result<(Vec<u32>, usize), ErrorHsdd> {
    let k = adjacent.len();
    let n_positions = n as usize;
    let mut sets: Vec<u32> = vec![(1u32 << k) - 1; n_positions];
    let mut rounds = 0usize;
    loop {
        rounds += 1;
        let before = sets.clone();
        sweep_open_chain(&mut sets, adjacent);
        apply_closure_at_bounds(&mut sets, adjacent, seam_active);
        if sets == before {
            return Ok((sets, rounds));
        }
        if rounds > n_positions {
            // Cannot happen on a finite shrinking lattice, but a
            // non-converging driver is a bug, never a silent loop.
            return Err(ErrorHsdd::RingSizeOutOfRange(n));
        }
    }
}

/// Legacy wrap-inside-the-sweep fixpoint (pre-step-3), kept for the
/// differential test: same fixpoint, closure folded into the sweep.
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
/// Consumes the certificate of [`decompose`]; a chain certificate is
/// refused.
pub fn saturate_ring_bottom_up(
    certificate: &RingDecomposition,
    variant: SaturationVariant,
) -> Result<RingSaturation, ErrorHsdd> {
    if certificate.chain {
        return Err(ErrorHsdd::ChainWithoutClosure);
    }
    // Step 3: the closure is an explicit phase of the loop, active iff
    // the certificate's closure set (the actual arcs crossing the 0/n-1
    // seam) is non-empty.
    let seam_active = !certificate.closure_ops.is_empty();
    saturate_ring_bottom_up_phased(certificate.positions, seam_active, variant)
}

/// Raw-n variant, kept for tests and internal tooling. The contract
/// is the one of [`reach_tower_unchecked`]: `n` must come from
/// [`decompose`], never from the place count alone. Assumes a closed
/// ring (seam active) - the legacy wrap-inside-the-sweep fixpoint.
pub fn saturate_ring_bottom_up_unchecked(
    n: u64,
    variant: SaturationVariant,
) -> Result<RingSaturation, ErrorHsdd> {
    saturate_ring_bottom_up_phased(n, true, variant)
}

/// Outcome of the library-level verify mode (step 4): the tower count
/// re-checked by one flat symbolic round over the actual net, fail if
/// any new state appears. Independent of the bench oracle gate.
#[derive(Clone, Debug)]
pub struct TowerVerification {
    /// Tower (sweep) count.
    pub tower_states: RingCount,
    /// Flat symbolic count over the same net.
    pub flat_states: u64,
    /// True when both counts agree.
    pub verified: bool,
}

/// Verify mode (step 4): after the fixpoint, re-apply every transition of
/// the net through the flat encoder (one flat symbolic round) and fail
/// if the flat lane sees any state the tower count does not cover.
/// Behind a flag by the caller; this function is the flag's body.
pub fn verify_tower_against_net(
    certificate: &RingDecomposition,
    network: &crate::pnml::NetworkPetri,
    variant: SaturationVariant,
) -> Result<TowerVerification, ErrorHsdd> {
    let sweep = saturate_ring_bottom_up(certificate, variant)?;
    let (_nodes, flat_states) = crate::reach_symbolic::reachable_symbolic(network)
        .map_err(|error| ErrorHsdd::VerifyFailed(error.to_string()))?;
    let verified = match sweep.states {
        RingCount::Exact(value) => value == u128::from(flat_states),
        RingCount::Approx(_) => false, // f64 approximation never verifies exactly
    };
    Ok(TowerVerification {
        tower_states: sweep.states,
        flat_states,
        verified,
    })
}

/// The sweep with the closure as an explicit phase at the bounds.
fn saturate_ring_bottom_up_phased(
    n: u64,
    seam_active: bool,
    variant: SaturationVariant,
) -> Result<RingSaturation, ErrorHsdd> {
    if !(3..=LIMIT_POSITIONS).contains(&n) {
        return Err(ErrorHsdd::RingSizeOutOfRange(n));
    }
    let cells = module_cells_by_saturation(variant);
    let k = cells.len();
    let adjacent = ring_adjacency(&cells);
    let (sets, sweeps) = closure_sets_phased(&adjacent, n, seam_active)?;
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
    let dd_nodes = reach_tower_unchecked(n)?.dd_nodes;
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
