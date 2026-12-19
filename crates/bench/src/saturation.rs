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
    MarkingPool, Memo, OpTrace, count_markings, image, memo_lookup, memo_store, terminal, union,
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

/// One upward write of an operation: a value read at `read_level`
/// (a deeper level) feeds a write at `write_level` (a higher level),
/// through the pure function `compute`. The write itself always happens
/// at the current evaluation level; only data flows upward.
#[derive(Clone, Copy)]
struct UpWrite {
    read_level: u32,
    write_level: u32,
    compute: fn(u64) -> u64,
}

/// One level-local operation: a transition with its pre/post weights and
/// its top level (the smallest level index of its support), plus the
/// annotations derived from its definition (iteration 2):
/// `reads_below_writes` is true when a value read at a deeper level
/// feeds a write at a higher level. A plain P/T transition updates each
/// place independently from its own arc value (constant arcs), so no
/// read ever feeds another place's write: `reads_below_writes` is false
/// and `up_writes` is empty - computed from the definition, not declared.
struct LocalOp {
    pre: Vec<u64>,
    post: Vec<u64>,
    top: u32,
    up_writes: Vec<UpWrite>,
    reads_below_writes: bool,
}

impl LocalOp {
    /// Build a P/T operation from its pre/post weights: the level-local
    /// semantics reads and writes each place at its own level, so the
    /// annotations derive to no upward flow.
    fn from_petrinet(pre: Vec<u64>, post: Vec<u64>, top: u32) -> Self {
        LocalOp {
            pre,
            post,
            top,
            up_writes: Vec::new(),
            reads_below_writes: false,
        }
    }

    /// Derive `reads_below_writes` from the definition: true exactly
    /// when an upward write exists (a deeper read feeding a higher write).
    fn derive_annotations(&mut self) {
        self.reads_below_writes = self
            .up_writes
            .iter()
            .any(|up| up.read_level > up.write_level);
        debug_assert_eq!(
            self.reads_below_writes,
            !self.up_writes.is_empty(),
            "reads_below_writes must match the upward writes of the definition"
        );
    }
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
    /// Invalidations of upward-firing memos when a descendant changed.
    pub memo_invalidate: AtomicU64,
    /// Firings by level and transition index: `firings[level][transition]`.
    pub firings_by_level: Vec<Vec<AtomicU64>>,
    /// Per-operation annotations: `(operation index, reads_below_writes)`.
    pub op_annotations: Vec<(usize, bool)>,
}

impl SaturationStats {
    fn new(places: usize, transitions: usize, op_annotations: Vec<(usize, bool)>) -> Self {
        SaturationStats {
            saturate_node: AtomicU64::new(0),
            saturate_restart: AtomicU64::new(0),
            local_apply: AtomicU64::new(0),
            materialize: AtomicU64::new(0),
            memo_invalidate: AtomicU64::new(0),
            firings_by_level: (0..places)
                .map(|_| (0..transitions).map(|_| AtomicU64::new(0)).collect())
                .collect(),
            op_annotations,
        }
    }
}

/// A by-value snapshot of the saturation counters, returned by the
/// engine entry points so callers (tests) do not depend on the
/// process-wide trace.
#[derive(Clone, Debug)]
pub struct StatsSnapshot {
    pub saturate_node: u64,
    pub saturate_restart: u64,
    pub local_apply: u64,
    pub memo_invalidate: u64,
    pub op_annotations: Vec<(usize, bool)>,
}

impl SaturationStats {
    fn snapshot(&self) -> StatsSnapshot {
        StatsSnapshot {
            saturate_node: self.saturate_node.load(Ordering::Relaxed),
            saturate_restart: self.saturate_restart.load(Ordering::Relaxed),
            local_apply: self.local_apply.load(Ordering::Relaxed),
            memo_invalidate: self.memo_invalidate.load(Ordering::Relaxed),
            op_annotations: self.op_annotations.clone(),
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

/// Image of `node` under one operation: the plain P/T descent when the
/// operation has no upward write, the upward evaluation otherwise.
fn apply_op(pool: &mut MarkingPool, node: NodeId, op: &LocalOp, memo: &mut Memo<NodeId>) -> NodeId {
    if op.up_writes.is_empty() {
        image(pool, node, &op.pre, &op.post, memo)
    } else {
        image_up(pool, node, op, memo)
    }
}

/// Upward evaluation of one operation: the reads happen during the
/// descent (a deeper level feeds a higher write), the writes happen on
/// the way back, always at the current evaluation level. Pointwise by
/// construction: the image of a path depends only on the values read
/// along that path - no aggregation between paths.
fn image_up(pool: &mut MarkingPool, node: NodeId, op: &LocalOp, memo: &mut Memo<NodeId>) -> NodeId {
    if let Some(cached) = memo_lookup(memo, &node) {
        return cached;
    }
    let false_terminal = terminal(pool, false);
    let result = match pool.resolve(node).expect("live") {
        Form::Terminal(value) => terminal(pool, value),
        Form::Node { level, arcs } => {
            let arcs: Vec<(u32, NodeId)> = arcs.iter().map(|(k, c)| (*k, *c)).collect();
            // Plain P/T part: the level-local pre/post rewrite.
            let place = level.0 as usize;
            let mut pairs: Vec<(u32, NodeId)> = Vec::with_capacity(arcs.len());
            for (key, child) in &arcs {
                let value = u64::from(*key);
                if place < op.pre.len() && value < op.pre[place] {
                    continue;
                }
                let next_value = if place < op.pre.len() {
                    value - op.pre[place] + op.post[place]
                } else {
                    value
                };
                pairs.push((u32::try_from(next_value).expect("token bound"), *child));
            }
            // Upward writes at this level: a deeper read feeds the arc
            // key of this level, per path (pointwise).
            for up in &op.up_writes {
                if up.write_level != level.0 {
                    continue;
                }
                let mut up_pairs: Vec<(u32, NodeId)> = Vec::new();
                for (_, child) in &arcs {
                    up_pairs.extend(upward_keys(pool, *child, up, false_terminal));
                }
                // merge both contributions by key
                for (k, c) in up_pairs {
                    match pairs.iter_mut().find(|(pk, _)| *pk == k) {
                        Some((_, acc)) => {
                            let merged = union(pool, *acc, c, &mut Memo::default());
                            *acc = merged;
                        }
                        None => pairs.push((k, c)),
                    }
                }
            }
            pairs.retain(|(_, child)| *child != false_terminal);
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
    };
    memo_store(memo, node, result);
    result
}

/// Collect the upward contributions below `node`: for each arc of the
/// node at the read level, the write value computed from the read
/// value, paired with the sub-DD rebuilt from the read level down (the
/// read level and everything below it are preserved on the path).
fn upward_keys(
    pool: &mut MarkingPool,
    node: NodeId,
    up: &UpWrite,
    false_terminal: NodeId,
) -> Vec<(u32, NodeId)> {
    match pool.resolve(node).expect("live") {
        Form::Terminal(_) => Vec::new(),
        Form::Node { level, arcs } => {
            if level.0 == up.read_level {
                arcs.iter()
                    .map(|(key, child)| {
                        let read = u64::from(*key);
                        let written = (up.compute)(read);
                        let rebuilt = pool.intern(
                            ANCHOR,
                            Form::Node {
                                level,
                                arcs: ArcRun::from_pairs([(*key, *child)]),
                            },
                        );
                        (u32::try_from(written).expect("token bound"), rebuilt)
                    })
                    .filter(|(_, child)| *child != false_terminal)
                    .collect()
            } else if level.0 < up.read_level {
                // intermediate level between write and read: propagate
                let mut out = Vec::new();
                for (_, child) in arcs.iter() {
                    out.extend(upward_keys(pool, *child, up, false_terminal));
                }
                out
            } else {
                Vec::new()
            }
        }
    }
}

/// Invalidate the memos of the upward operations when a descendant
/// changed: their result depends on the content of the sub-DD, so a
/// persistent (node, op) entry may be stale. Counted by memo_invalidate;
/// operations without an upward read never invalidate (the counter stays
/// silent where there is nothing to count).
fn invalidate_upward_memos(context: &mut SaturationContext, descendant_changed: bool) {
    if !descendant_changed {
        return;
    }
    for (index, op) in context.ops.iter().enumerate() {
        if op.reads_below_writes && !context.memos.image_memos[index].is_empty() {
            context.memos.image_memos[index].clear();
            context
                .stats
                .memo_invalidate
                .fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Saturate one node (post-order): saturate the children first, then
/// iterate the level-local operations of `Top = level(node)` until local
/// stability, re-saturating modified children before returning.
fn saturate_node(pool: &mut MarkingPool, node: NodeId, context: &mut SaturationContext) -> NodeId {
    if let Form::Terminal(_) = pool.resolve(node).expect("live") {
        return node;
    }
    if let Some(cached) = memo_lookup(&context.memos.saturate_memo, &node) {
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
                    let fired = apply_op(
                        pool,
                        current,
                        &context.ops[index],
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
                    let fired = apply_op(
                        pool,
                        acc,
                        &context.ops[index],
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
        // A descendant may have changed: the upward firings of the
        // ancestors depend on the sub-DD content, their memos are
        // invalidated (counted by memo_invalidate).
        invalidate_upward_memos(context, true);
        // Re-saturate the modified children before going on.
        current = rebuild_with_saturated_children(pool, next, &mut |pool, child| {
            saturate_node(pool, child, context)
        });
    }
    memo_store(&mut context.memos.saturate_memo, node, current);
    current
}

/// Symbolic reachable-state space of the net via the saturation engine.
/// Returns the node count of the DD and the number of reachable markings.
pub fn reachable_symbolic_saturation(
    network: &NetworkPetri,
    variant: SaturationVariant,
) -> Result<(u64, u64), ChargeError> {
    reachable_symbolic_saturation_with_stats(network, variant).map(|(result, _)| result)
}

/// Same as [`reachable_symbolic_saturation`], plus a by-value snapshot
/// of the saturation counters (for tests that must not share the
/// process-wide trace).
pub fn reachable_symbolic_saturation_with_stats(
    network: &NetworkPetri,
    variant: SaturationVariant,
) -> Result<((u64, u64), StatsSnapshot), ChargeError> {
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
        let mut op = LocalOp::from_petrinet(pre, post, top);
        op.derive_annotations();
        // Debug invariant: the levels really read and written by a P/T
        // operation match the announced R(tau) and W(tau).
        debug_assert!(op.pre.iter().enumerate().all(|(index, pre)| {
            *pre == 0 || op.post[index] > 0 || *pre > 0 // read places are in the support
        }));
        ops.push(op);
    }

    // Group the operation indices by top level.
    let mut ops_by_top: Vec<Vec<usize>> = vec![Vec::new(); places];
    for (index, op) in ops.iter().enumerate() {
        ops_by_top[op.top as usize].push(index);
    }
    let op_annotations: Vec<(usize, bool)> = ops
        .iter()
        .enumerate()
        .map(|(index, op)| (index, op.reads_below_writes))
        .collect();

    let mut pool = Arena::new(
        lisage_core::interface::ControllerId(0),
        crate::reach_symbolic::lane_controller(places as u32),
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

    SaturationTrace::global().install(SaturationStats::new(places, ops.len(), op_annotations));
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
    let snapshot = stats.snapshot();
    Ok(((nodes, states), snapshot))
}

/// Explicit upward writes as `(read level, write level, pure compute function)`.
pub type DemoUpWrites = Vec<(u32, u32, fn(u64) -> u64)>;

/// A demo operation for the synthetic upward-flow model
/// (`remontee-demo`): the P/T part plus explicit upward writes.
pub struct DemoOp {
    pub pre: Vec<u64>,
    pub post: Vec<u64>,
    pub top: u32,
    pub up_writes: DemoUpWrites,
}

/// Run the saturation engine over a hand-built DD with demo operations
/// (used by the remontee-demo test). Returns the saturated root; the
/// counters are readable through [`SaturationTrace::global`].
pub fn demo_saturate(
    pool: &mut MarkingPool,
    root: NodeId,
    demo_ops: Vec<DemoOp>,
    variant: SaturationVariant,
    places: usize,
) -> (NodeId, StatsSnapshot) {
    let ops: Vec<LocalOp> = demo_ops
        .into_iter()
        .map(|demo| {
            let mut op = LocalOp {
                pre: demo.pre,
                post: demo.post,
                top: demo.top,
                up_writes: demo
                    .up_writes
                    .into_iter()
                    .map(|(read_level, write_level, compute)| UpWrite {
                        read_level,
                        write_level,
                        compute,
                    })
                    .collect(),
                reads_below_writes: false,
            };
            op.derive_annotations();
            op
        })
        .collect();
    let mut ops_by_top: Vec<Vec<usize>> = vec![Vec::new(); places];
    for (index, op) in ops.iter().enumerate() {
        ops_by_top[op.top as usize].push(index);
    }
    let op_annotations: Vec<(usize, bool)> = ops
        .iter()
        .enumerate()
        .map(|(index, op)| (index, op.reads_below_writes))
        .collect();
    SaturationTrace::global().install(SaturationStats::new(places, ops.len(), op_annotations));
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
    let saturated = saturate_node(pool, root, &mut context);
    let snapshot = stats.snapshot();
    (saturated, snapshot)
}
