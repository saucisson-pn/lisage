//! Saturation engine for the PNML reachability lane (issue #167 follow-up):
//! a third reachability engine next to `frontier` (default) and `relprod`,
//! founded on level-local operations wrapped in a bottom-up fixpoint.
//!
//! Each transition tau becomes a level-local operation: it fires only at
//! nodes of level `Top(tau)` - the highest place of its support, i.e. the
//! smallest level index in `R(tau) union W(tau)` - and its guards and
//! writes execute in a single descent along the path (atomic multi-level
//! firing), never as independent global passes. At a node of level l the
//! engine iterates the operations of `Top = l` until local stability, then
//! saturates the children before returning (post-order: a node is saturated
//! for its current upper context before the parent iteration uses it).
//! There is no global round loop: the saturated root once is the fixpoint.
//!
//! Two variants behind a selector: `Jacobi` (sum of the images, unioned
//! before re-injection) and `Chained` (Gauss-Seidel, immediate
//! re-injection after each firing).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use lisage_core::arena::Arena;
use lisage_core::interface::{ArcRun, Form, Level, NodeId, Pool};
use lisage_core::observer::NoOperationObserver;
use lisage_core::transduction::ANCHOR;

use crate::confrontation::ChargeError;
use crate::pnml::{NetworkPetri, NodeId as PetriNode};
use crate::reach_symbolic::{
    MarkingController, MarkingPool, Memo, OpTrace, count_markings, image, terminal, union,
};

/// Safety bound of the local fixpoint: a bounded net converges in far
/// fewer local iterations; an unbounded one is refused with a typed error.
const BOUND_LOCAL_ITERATIONS: u32 = 1_000_000;

/// Selector between the two saturation variants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SaturationVariant {
    /// Sum of the images of all level operations, unioned before
    /// re-injection.
    Jacobi,
    /// Gauss-Seidel: immediate re-injection after each firing.
    Chained,
}

/// One level-local operation: a transition with its pre/post weights and
/// its top level (the smallest level index of its support).
struct LocalOp {
    pre: Vec<u64>,
    post: Vec<u64>,
    top: u32,
}

/// Saturation-only counters, dumped with the op trace when REACH_STATS=1.
pub struct SaturationStats {
    /// Entries into the saturation of a node.
    pub saturate_node: AtomicU64,
    /// Re-saturations after a child was modified.
    pub saturate_restart: AtomicU64,
    /// Applications of one operation at one node (the memo unit).
    pub local_apply: AtomicU64,
    /// Materializations of a collapsed level (inverse of the collapse).
    pub materialize: AtomicU64,
    /// Firings by level and transition index: `firings[level][transition]`.
    pub firings_by_level: Vec<Vec<AtomicU64>>,
}

impl SaturationStats {
    fn new(places: usize, transitions: usize) -> Self {
        SaturationStats {
            saturate_node: AtomicU64::new(0),
            saturate_restart: AtomicU64::new(0),
            local_apply: AtomicU64::new(0),
            materialize: AtomicU64::new(0),
            firings_by_level: (0..places)
                .map(|_| (0..transitions).map(|_| AtomicU64::new(0)).collect())
                .collect(),
        }
    }
}

/// Process-wide saturation trace, sized by the first engine run and read
/// by the driver when it dumps the v2 op trace.
pub struct SaturationTrace {
    stats: std::sync::Mutex<Option<Box<SaturationStats>>>,
}

impl SaturationTrace {
    pub fn global() -> &'static SaturationTrace {
        static TRACE: std::sync::OnceLock<SaturationTrace> = std::sync::OnceLock::new();
        TRACE.get_or_init(|| SaturationTrace {
            stats: std::sync::Mutex::new(None),
        })
    }

    fn install(&self, stats: SaturationStats) {
        *self.stats.lock().expect("saturation trace lock") = Some(Box::new(stats));
    }

    /// The installed stats, if the saturation engine ran.
    pub fn stats(&self) -> Option<std::sync::MutexGuard<'_, Option<Box<SaturationStats>>>> {
        let guard = self.stats.lock().expect("saturation trace lock");
        guard.is_some().then_some(guard)
    }
}

/// Per-operation image memos (persistent: interned nodes make an entry
/// valid forever), plus the union and saturation memos.
struct SaturationMemos {
    image_memos: Vec<Memo<NodeId>>,
    union_memo: Memo<(NodeId, NodeId)>,
    saturate_memo: Memo<NodeId>,
}

/// Rebuild `node` with its children replaced by their saturated images.
fn rebuild_with_saturated_children(
    pool: &mut MarkingPool,
    node: NodeId,
    saturate: &mut dyn FnMut(&mut MarkingPool, NodeId) -> NodeId,
) -> NodeId {
    let Form::Node { level, arcs } = pool.resolve(node).expect("live") else {
        return node;
    };
    let false_terminal = terminal(pool, false);
    let pairs = arcs
        .iter()
        .map(|(key, child)| (*key, saturate(pool, *child)))
        .filter(|(_, child)| *child != false_terminal)
        .collect::<Vec<_>>();
    if pairs.is_empty() {
        false_terminal
    } else {
        pool.intern(
            ANCHOR,
            Form::Node {
                level,
                arcs: ArcRun::from_pairs(pairs),
            },
        )
    }
}

/// Shared context of the saturation recursion.
struct SaturationContext<'a> {
    ops_by_top: &'a [Vec<usize>],
    ops: &'a [LocalOp],
    variant: SaturationVariant,
    memos: &'a mut SaturationMemos,
    stats: &'a SaturationStats,
}

/// Saturate one node (post-order): saturate the children first, then
/// iterate the level-local operations of `Top = level(node)` until local
/// stability, re-saturating modified children before returning.
fn saturate_node(pool: &mut MarkingPool, node: NodeId, context: &mut SaturationContext) -> NodeId {
    if let Form::Terminal(_) = pool.resolve(node).expect("live") {
        return node;
    }
    if let Some(&cached) = context.memos.saturate_memo.get(&node) {
        return cached;
    }
    context.stats.saturate_node.fetch_add(1, Ordering::Relaxed);
    let level = match pool.resolve(node).expect("live") {
        Form::Node { level, .. } => level.0,
        Form::Terminal(_) => return node,
    };
    // Post-order: the children are saturated before the local fixpoint.
    let node = rebuild_with_saturated_children(pool, node, &mut |pool, child| {
        saturate_node(pool, child, context)
    });
    let local_ops = context
        .ops_by_top
        .get(level as usize)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut iterations = 0u32;
    let mut current = node;
    loop {
        iterations += 1;
        if iterations > BOUND_LOCAL_ITERATIONS {
            panic!("saturation local fixpoint did not converge at level {level}");
        }
        let next = match context.variant {
            SaturationVariant::Jacobi => {
                // Sum of the images, unioned before re-injection.
                let mut sum = terminal(pool, false);
                for &index in local_ops {
                    context.stats.local_apply.fetch_add(1, Ordering::Relaxed);
                    context.stats.firings_by_level[level as usize][index]
                        .fetch_add(1, Ordering::Relaxed);
                    let fired = image(
                        pool,
                        current,
                        &context.ops[index].pre,
                        &context.ops[index].post,
                        &mut context.memos.image_memos[index],
                    );
                    sum = union(pool, sum, fired, &mut context.memos.union_memo);
                }
                union(pool, current, sum, &mut context.memos.union_memo)
            }
            SaturationVariant::Chained => {
                // Gauss-Seidel: immediate re-injection after each firing.
                let mut acc = current;
                for &index in local_ops {
                    context.stats.local_apply.fetch_add(1, Ordering::Relaxed);
                    context.stats.firings_by_level[level as usize][index]
                        .fetch_add(1, Ordering::Relaxed);
                    let fired = image(
                        pool,
                        acc,
                        &context.ops[index].pre,
                        &context.ops[index].post,
                        &mut context.memos.image_memos[index],
                    );
                    acc = union(pool, acc, fired, &mut context.memos.union_memo);
                }
                acc
            }
        };
        if next == current {
            break;
        }
        context
            .stats
            .saturate_restart
            .fetch_add(1, Ordering::Relaxed);
        // Re-saturate the modified children before going on.
        current = rebuild_with_saturated_children(pool, next, &mut |pool, child| {
            saturate_node(pool, child, context)
        });
    }
    context.memos.saturate_memo.insert(node, current);
    current
}

/// Symbolic reachable-state space of the net via the saturation engine.
/// Returns the node count of the DD and the number of reachable markings.
pub fn reachable_symbolic_saturation(
    network: &NetworkPetri,
    variant: SaturationVariant,
) -> Result<(u64, u64), ChargeError> {
    let places = network.place_count();
    if places == 0 {
        return Err(ChargeError::InvalidInput {
            detail: "PNML net without places".to_string(),
        });
    }
    if places > 1024 {
        return Err(ChargeError::InvalidInput {
            detail: format!("too many places for the lane (p={places})"),
        });
    }

    // Pre/post weights per transition, one row per place, plus the top
    // level: the smallest level index of the support (the highest place).
    let mut ops: Vec<LocalOp> = Vec::with_capacity(network.transition_count());
    for transition in &network.transitions {
        let mut pre = vec![0u64; places];
        let mut post = vec![0u64; places];
        for arc in &network.arcs {
            let (place, is_pre) = match (&arc.source, &arc.target) {
                (PetriNode::Place(identifier), PetriNode::Transition(target))
                    if target == &transition.identifier =>
                {
                    (identifier, true)
                }
                (PetriNode::Transition(target), PetriNode::Place(identifier))
                    if target == &transition.identifier =>
                {
                    (identifier, false)
                }
                _ => continue,
            };
            let Some(index) = network.place_index(place) else {
                return Err(ChargeError::InvalidInput {
                    detail: format!("arc on unknown place {}", place.0),
                });
            };
            if is_pre {
                pre[index] += 1;
            } else {
                post[index] += 1;
            }
        }
        let top = (0..places)
            .find(|&index| pre[index] > 0 || post[index] > 0)
            .map(|index| index as u32)
            .ok_or_else(|| ChargeError::InvalidInput {
                detail: format!(
                    "transition {} has an empty support",
                    transition.identifier.0
                ),
            })?;
        ops.push(LocalOp { pre, post, top });
    }

    // Group the operation indices by top level.
    let mut ops_by_top: Vec<Vec<usize>> = vec![Vec::new(); places];
    for (index, op) in ops.iter().enumerate() {
        ops_by_top[op.top as usize].push(index);
    }

    let mut pool = Arena::new(
        lisage_core::interface::ControllerId(0),
        MarkingController::new(places as u32),
        Box::new(NoOperationObserver),
    );

    // Initial marking: a full path, one arc per place.
    let mut initial = terminal(&mut pool, true);
    for index in (0..places).rev() {
        let marking = u32::try_from(network.places[index].initial_marking).map_err(|_| {
            ChargeError::InvalidInput {
                detail: format!("initial marking too large on place {}", index),
            }
        })?;
        initial = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(index as u32),
                arcs: ArcRun::from_pairs([(marking, initial)]),
            },
        );
    }

    SaturationTrace::global().install(SaturationStats::new(places, ops.len()));
    let stats_guard = SaturationTrace::global().stats().expect("just installed");
    let stats: &SaturationStats = stats_guard.as_ref().expect("just installed");
    let mut memos = SaturationMemos {
        image_memos: ops.iter().map(|_| Memo::default()).collect(),
        union_memo: Memo::default(),
        saturate_memo: Memo::default(),
    };
    let mut context = SaturationContext {
        ops_by_top: &ops_by_top,
        ops: &ops,
        variant,
        memos: &mut memos,
        stats,
    };
    let saturated = saturate_node(&mut pool, initial, &mut context);

    // The difference counter must stay at zero in this engine: no
    // difference is ever computed here.
    debug_assert_eq!(
        OpTrace::global().difference.calls.load(Ordering::Relaxed),
        0,
        "the saturation engine never computes a difference"
    );

    crate::reach_symbolic::dump_memory_trace(
        &pool,
        match variant {
            SaturationVariant::Jacobi => "saturation-jacobi",
            SaturationVariant::Chained => "saturation-chained",
        },
        &[
            ("image", memos.image_memos.iter().map(Memo::len).sum()),
            ("union", memos.union_memo.len()),
            ("saturate", memos.saturate_memo.len()),
        ],
    );
    let mut memo: HashMap<
        NodeId,
        u64,
        std::hash::BuildHasherDefault<crate::reach_symbolic::FnvHasher>,
    > = HashMap::default();
    let states = count_markings(&pool, saturated, &mut memo);
    let nodes =
        lisage_core::bdd::count_nodes(&pool, saturated).map_err(|error| ChargeError::Wrapped {
            detail: "node count failed".to_string(),
            source: Box::new(error),
        })?;
    Ok((nodes, states))
}
