//! Symbolic reachability lane over the pool (M11-8, issue #167): the
//! reachable-state space of a bounded P/T net as an integer-keyed DD
//! interned in the pool - one variable per place, the arc key is the
//! token count of the place (not restricted to 0/1, so bounded non
//! 1-safe nets are covered). One image pass per transition (the
//! enabledness test reads the original arc value, never a net
//! delta), union of the images, fixpoint until a sterile round.
//! The caller cross-checks the result against the explicit oracle
//! ([`crate::charges::reachable_count`]) after the symbolic computation,
//! outside the measured block.

use std::collections::HashMap;

/// FNV-1a 64-bit prime: the memo hasher's multiplier.
const FNV_PRIME: u64 = 0x100000001b3;

/// FNV-1a hasher: the memo maps are keyed by interned node ids, a plain
/// integer hash is enough and much cheaper than the default SipHash.
#[derive(Default)]
struct FnvHasher(u64);

impl std::hash::Hasher for FnvHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(FNV_PRIME);
        }
    }
    fn write_u32(&mut self, value: u32) {
        self.write(&value.to_le_bytes());
    }
    fn write_u64(&mut self, value: u64) {
        self.write(&value.to_le_bytes());
    }
    fn write_usize(&mut self, value: usize) {
        self.write(&value.to_le_bytes());
    }
}

/// Memo map of the lane: node-id keys, FNV-hashed.
type Memo<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<FnvHasher>>;

use lisage_core::arena::Arena;
use lisage_core::interface::{
    ArcRun, Controller, Fingerprint, Form, KeyAlgebra, Level, NodeId, Pool,
};
use lisage_core::observer::NoOperationObserver;
use lisage_core::transduction::ANCHOR;

use crate::confrontation::ChargeError;
use crate::pnml::{NetworkPetri, NodeId as PetriNode};

/// Upper bound of the arc keys: token counts stay far below it on every
/// bounded model the lane accepts; the bound only feeds the key
/// algebra's rank/unrank.
const TOKEN_BOUND: u32 = u32::MAX;

/// Safety bound of the fixpoint loop: a bounded net converges in far
/// fewer rounds; an unbounded one is refused with a typed error rather
/// than looping forever.
const BOUND_ITERATIONS: u32 = 1_000_000;

/// Guard of the fixpoint rounds: an unbounded net is refused with a typed
/// error rather than looping forever. A named function so the tests pin the
/// boundary (a `>` -> `>=` mutant refuses exactly BOUND_ITERATIONS rounds).
fn check_round_bound(iterations: u32) -> Result<(), ChargeError> {
    if iterations > BOUND_ITERATIONS {
        return Err(ChargeError::GuardViolated {
            charge: crate::confrontation::Charge::PnmlReach.label(),
            detail: format!(
                "symbolic saturation did not converge in {BOUND_ITERATIONS} rounds (unbounded net?)"
            ),
        });
    }
    Ok(())
}

/// Controller identity of the lane's pool: the single controller.
const POOL_CONTROLLER_ID: u64 = 0;

/// Default-payload designation of the lane's fingerprint: the false
/// terminal is the default payload (ADR-0103 item 9).
const DEFAULT_DESIGNATION: u64 = 0;

/// Maximum place count of the symbolic lane (guard: one DD level per
/// place; the heaviest charge of the lane sits far below).
const MAXIMUM_SYMBOLIC_PLACES: usize = 1024;

/// Guard of the symbolic engines: the place count must lie in
/// `1..=MAXIMUM_SYMBOLIC_PLACES`. A named function so the tests pin the
/// boundary (a `>` -> `>=` mutant refuses exactly MAXIMUM_SYMBOLIC_PLACES).
fn check_place_count(places: usize) -> Result<(), ChargeError> {
    if places == 0 || places > MAXIMUM_SYMBOLIC_PLACES {
        return Err(ChargeError::InvalidInput {
            detail: format!("bad place count (p={places})"),
        });
    }
    Ok(())
}

/// Key algebra of an integer-keyed DD over `number_variables` levels:
/// level l is place l, the arc keys are the token counts 0..=TOKEN_BOUND.
#[derive(Clone)]
pub struct MarkingKeys {
    number_variables: u32,
}

impl KeyAlgebra for MarkingKeys {
    type Key = u32;

    fn normal_form(&self, key: &u32) -> u32 {
        *key
    }

    fn cardinality(&self, _level: Level) -> u64 {
        u64::from(TOKEN_BOUND) + 1
    }

    fn default(&self, _level: Level) -> u32 {
        0
    }

    fn rank(&self, _level: Level, key: &u32) -> Option<u64> {
        Some(u64::from(*key))
    }

    fn unrank(&self, _level: Level, rank: u64) -> Option<u32> {
        u32::try_from(rank).ok()
    }

    fn sweep_levels(&self) -> u32 {
        self.number_variables
    }
}

/// Environment key enabling the operation trace export (one JSON line
/// on stderr at the end of a run).
const TRACE_ENVIRONMENT_KEY: &str = "REACH_STATISTICS";

/// Per-operation counters of the trace export: calls, memo hits
/// and nanoseconds spent.
#[derive(Default)]
pub struct OperationStats {
    pub calls: std::sync::atomic::AtomicU64,
    pub hits: std::sync::atomic::AtomicU64,
    pub nanos: std::sync::atomic::AtomicU64,
}

/// Global operation trace of the lane: one counter set per operator,
/// plus the fixpoint round count.
pub struct OperationTrace {
    pub image: OperationStats,
    pub union: OperationStats,
    pub difference: OperationStats,
    pub rounds: std::sync::atomic::AtomicU64,
}

impl OperationTrace {
    /// The global trace instance.
    pub fn global() -> &'static OperationTrace {
        static TRACE: std::sync::OnceLock<OperationTrace> = std::sync::OnceLock::new();
        TRACE.get_or_init(|| OperationTrace {
            image: OperationStats::default(),
            union: OperationStats::default(),
            difference: OperationStats::default(),
            rounds: std::sync::atomic::AtomicU64::new(0),
        })
    }
}

/// Whether the operation trace export is enabled (REACH_STATISTICS set).
pub fn trace_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var(TRACE_ENVIRONMENT_KEY).is_ok())
}

/// Records one memo hit of `stats` in the global trace, when enabled.
fn trace_hit(stats: &OperationStats) {
    if trace_enabled() {
        stats
            .hits
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Records one call of `stats` in the global trace, when enabled.
fn trace_call(stats: &OperationStats, started: Option<std::time::Instant>) {
    if !trace_enabled() {
        return;
    }
    stats
        .calls
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(started) = started {
        stats.nanos.fetch_add(
            started.elapsed().as_nanos() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}

/// Controller of the integer-keyed DD: boolean payload, same reading
/// axes as the classic BDD controller (collapse active, absorb off).
pub struct MarkingController {
    keys: MarkingKeys,
}

impl MarkingController {
    /// Controller for `number_variables` ordered places.
    pub fn new(number_variables: u32) -> Self {
        MarkingController {
            keys: MarkingKeys { number_variables },
        }
    }
}

impl Controller for MarkingController {
    type Key = u32;
    type Payload = bool;
    type Argument = ();
    type Keys = MarkingKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(true, false, false, None, DEFAULT_DESIGNATION, None)
    }

    fn keys(&self) -> &MarkingKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn collapse_active(&self) -> bool {
        true
    }

    fn default_active(&self) -> bool {
        false
    }
}

/// The pool of the lane: an integer-keyed DD arena.
pub type MarkingPool = Arena<MarkingController>;

fn terminal(pool: &mut MarkingPool, value: bool) -> NodeId {
    pool.intern(ANCHOR, Form::Terminal(value))
}

/// Image of `node` under one transition: at a place level, an arc
/// below the pre weight kills the path (the transition is not enabled),
/// otherwise the arc key is rewritten to `value - pre + post`.
fn image(
    pool: &mut MarkingPool,
    node: NodeId,
    pre: &[u64],
    post: &[u64],
    memo: &mut Memo<NodeId, NodeId>,
) -> Result<NodeId, ChargeError> {
    if let Some(&cached) = memo.get(&node) {
        trace_hit(&OperationTrace::global().image);
        return Ok(cached);
    }
    let started = trace_enabled().then(std::time::Instant::now);
    let result = match pool
        .resolve(node)
        .expect("the lane interns only live nodes")
    {
        Form::Terminal(value) => terminal(pool, value),
        Form::Node { level, arcs } => {
            let place = level.0 as usize;
            let mut pairs: Vec<(u32, NodeId)> = Vec::with_capacity(arcs.len());
            for (key, child) in arcs.iter() {
                let value = u64::from(*key);
                if place < pre.len() && value < pre[place] {
                    continue; // not enough tokens: the path dies
                }
                let next_value = if place < pre.len() {
                    value - pre[place] + post[place]
                } else {
                    value
                };
                let child_image = image(pool, *child, pre, post, memo)?;
                if child_image == terminal(pool, false) {
                    continue; // dead arc: R-absorb is off, prune it by hand
                }
                let next_key =
                    u32::try_from(next_value).map_err(|_| ChargeError::GuardViolated {
                        charge: crate::confrontation::Charge::PnmlReach.label(),
                        detail: format!(
                            "token count {next_value} exceeds the key bound on place {place}"
                        ),
                    })?;
                pairs.push((next_key, child_image));
            }
            if pairs.is_empty() {
                terminal(pool, false)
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
    trace_call(&OperationTrace::global().image, started);
    memo.insert(node, result);
    Ok(result)
}

/// Merged image of `node` under ALL transitions in one memoized descent:
/// `image_sum(node) = union_t image_t(node)`, but each node of the input
/// is resolved once and every transition is applied at that node (the
/// per-transition child images stay memoized and shared across rounds).
fn image_sum(
    pool: &mut MarkingPool,
    node: NodeId,
    weights: &[(Vec<u64>, Vec<u64>)],
    image_memos: &mut [Memo<NodeId, NodeId>],
    union_memo: &mut Memo<(NodeId, NodeId), NodeId>,
    sum_memo: &mut Memo<NodeId, NodeId>,
) -> Result<NodeId, ChargeError> {
    if let Some(&cached) = sum_memo.get(&node) {
        trace_hit(&OperationTrace::global().image);
        return Ok(cached);
    }
    let started = trace_enabled().then(std::time::Instant::now);
    let false_terminal = terminal(pool, false);
    let result = match pool
        .resolve(node)
        .expect("the lane interns only live nodes")
    {
        Form::Terminal(value) => terminal(pool, value),
        Form::Node { level, arcs } => {
            let place = level.0 as usize;
            // group the produced arcs by rewritten key: several transitions
            // may rewrite the same source key to the same value with
            // different successors, those successors are unioned.
            let mut by_key: Vec<(u32, NodeId)> = Vec::new();
            for (key, child) in arcs.iter() {
                let value = u64::from(*key);
                for (index, (pre, post)) in weights.iter().enumerate() {
                    if place < pre.len() && value < pre[place] {
                        continue; // not enough tokens on this place
                    }
                    let next_value = if place < pre.len() {
                        value - pre[place] + post[place]
                    } else {
                        value
                    };
                    let child_image = image(pool, *child, pre, post, &mut image_memos[index])?;
                    if child_image == false_terminal {
                        continue;
                    }
                    let next_key =
                        u32::try_from(next_value).map_err(|_| ChargeError::GuardViolated {
                            charge: crate::confrontation::Charge::PnmlReach.label(),
                            detail: format!(
                                "token count {next_value} exceeds the key bound on place {place}"
                            ),
                        })?;
                    match by_key.iter_mut().find(|(k, _)| *k == next_key) {
                        Some((_, accumulated)) => {
                            *accumulated = union(pool, *accumulated, child_image, union_memo);
                        }
                        None => by_key.push((next_key, child_image)),
                    }
                }
            }
            by_key.retain(|(_, child)| *child != false_terminal);
            if by_key.is_empty() {
                false_terminal
            } else {
                pool.intern(
                    ANCHOR,
                    Form::Node {
                        level,
                        arcs: ArcRun::from_pairs(by_key),
                    },
                )
            }
        }
    };
    sum_memo.insert(node, result);
    trace_call(&OperationTrace::global().image, started);
    Ok(result)
}

/// Union when the node side sits at a shallower level than `other`: every
/// arc of the node is unioned with the whole `other` (a missing arc on
/// the other side reads as the false terminal).
fn union_shallower(
    pool: &mut MarkingPool,
    level: Level,
    arcs: &ArcRun<u32>,
    other: NodeId,
    memo: &mut Memo<(NodeId, NodeId), NodeId>,
) -> NodeId {
    let false_terminal = terminal(pool, false);
    let pairs = arcs
        .iter()
        .map(|(key, child)| (*key, union(pool, *child, other, memo)))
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

/// Union of two nodes at the same level: arc keys merged, per-key union.
fn union_same_level(
    pool: &mut MarkingPool,
    level: Level,
    arcs_left: &ArcRun<u32>,
    arcs_right: &ArcRun<u32>,
    memo: &mut Memo<(NodeId, NodeId), NodeId>,
) -> NodeId {
    let false_terminal = terminal(pool, false);
    let mut keys: Vec<u32> = arcs_left.keys().chain(arcs_right.keys()).copied().collect();
    keys.sort_unstable();
    keys.dedup();
    let pairs = keys
        .into_iter()
        .map(|key| {
            let child_left = arcs_left.get(&key).copied().unwrap_or(false_terminal);
            let child_right = arcs_right.get(&key).copied().unwrap_or(false_terminal);
            (key, union(pool, child_left, child_right, memo))
        })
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

/// Union of two DD nodes: the merge walks the shallower level first,
/// a missing arc on one side reads as the false terminal.
fn union(
    pool: &mut MarkingPool,
    left: NodeId,
    right: NodeId,
    memo: &mut Memo<(NodeId, NodeId), NodeId>,
) -> NodeId {
    if left == right {
        return left; // hash-consed ids: A union A is O(1)
    }
    if let Some(&cached) = memo.get(&(left, right)) {
        trace_hit(&OperationTrace::global().union);
        return cached;
    }
    let started = trace_enabled().then(std::time::Instant::now);
    let result = match (
        pool.resolve(left)
            .expect("the lane interns only live nodes"),
        pool.resolve(right)
            .expect("the lane interns only live nodes"),
    ) {
        (Form::Terminal(a), Form::Terminal(b)) => terminal(pool, a || b),
        (Form::Terminal(false), _) => right,
        (_, Form::Terminal(false)) => left,
        (Form::Terminal(true), _) | (_, Form::Terminal(true)) => terminal(pool, true),
        (
            Form::Node {
                level: level_left,
                arcs: arcs_left,
            },
            Form::Node {
                level: level_right,
                arcs: arcs_right,
            },
        ) => {
            if level_left < level_right {
                union_shallower(pool, level_left, &arcs_left, right, memo)
            } else if level_right < level_left {
                union_shallower(pool, level_right, &arcs_right, left, memo)
            } else {
                union_same_level(pool, level_left, &arcs_left, &arcs_right, memo)
            }
        }
    };
    memo.insert((left, right), result);
    trace_call(&OperationTrace::global().union, started);
    result
}

/// Complement of a DD node (the payloads are boolean): flips every
/// terminal payload. Needed by `difference` for the top-minus-node case.
fn complement(pool: &mut MarkingPool, node: NodeId, memo: &mut Memo<NodeId, NodeId>) -> NodeId {
    if let Some(&cached) = memo.get(&node) {
        return cached;
    }
    let result = match pool
        .resolve(node)
        .expect("the lane interns only live nodes")
    {
        Form::Terminal(value) => terminal(pool, !value),
        Form::Node { level, arcs } => {
            let pairs = arcs
                .iter()
                .map(|(key, child)| (*key, complement(pool, *child, memo)))
                .collect::<Vec<_>>();
            pool.intern(
                ANCHOR,
                Form::Node {
                    level,
                    arcs: ArcRun::from_pairs(pairs),
                },
            )
        }
    };
    memo.insert(node, result);
    result
}

/// Difference when the two nodes sit at different levels: the deeper
/// node's arcs are each differenced against the shallower whole (a
/// missing arc on the shallower side reads as the false terminal).
fn difference_shallower(
    pool: &mut MarkingPool,
    level: Level,
    arcs: &ArcRun<u32>,
    other: NodeId,
    memo: &mut Memo<(NodeId, NodeId), NodeId>,
) -> NodeId {
    let false_terminal = terminal(pool, false);
    let pairs = arcs
        .iter()
        .map(|(key, child)| (*key, difference(pool, *child, other, memo)))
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

/// Difference of two nodes at the same level: arc keys merged, per-key
/// difference.
fn difference_same_level(
    pool: &mut MarkingPool,
    level: Level,
    arcs_left: &ArcRun<u32>,
    arcs_right: &ArcRun<u32>,
    memo: &mut Memo<(NodeId, NodeId), NodeId>,
) -> NodeId {
    let false_terminal = terminal(pool, false);
    let mut keys: Vec<u32> = arcs_left.keys().chain(arcs_right.keys()).copied().collect();
    keys.sort_unstable();
    keys.dedup();
    let pairs = keys
        .into_iter()
        .map(|key| {
            let child_left = arcs_left.get(&key).copied().unwrap_or(false_terminal);
            let child_right = arcs_right.get(&key).copied().unwrap_or(false_terminal);
            (key, difference(pool, child_left, child_right, memo))
        })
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

/// Difference `left \ right`: the genuinely new states of a round.
fn difference(
    pool: &mut MarkingPool,
    left: NodeId,
    right: NodeId,
    memo: &mut Memo<(NodeId, NodeId), NodeId>,
) -> NodeId {
    if left == right {
        return terminal(pool, false);
    }
    if let Some(&cached) = memo.get(&(left, right)) {
        trace_hit(&OperationTrace::global().difference);
        return cached;
    }
    let started = trace_enabled().then(std::time::Instant::now);
    let result = match (
        pool.resolve(left)
            .expect("the lane interns only live nodes"),
        pool.resolve(right)
            .expect("the lane interns only live nodes"),
    ) {
        (_, Form::Terminal(true)) => terminal(pool, false),
        (Form::Terminal(false), _) => terminal(pool, false),
        (_, Form::Terminal(false)) => left,
        (Form::Terminal(true), _) => {
            // top \ node = complement of the node; the complement memo is
            // local to this case (it fires once per round at most).
            let mut complement_memo: Memo<NodeId, NodeId> = Memo::default();
            complement(pool, right, &mut complement_memo)
        }
        (
            Form::Node {
                level: level_left,
                arcs: arcs_left,
            },
            Form::Node {
                level: level_right,
                arcs: arcs_right,
            },
        ) => {
            if level_left != level_right {
                difference_shallower(pool, level_left, &arcs_left, right, memo)
            } else {
                difference_same_level(pool, level_left, &arcs_left, &arcs_right, memo)
            }
        }
    };
    memo.insert((left, right), result);
    trace_call(&OperationTrace::global().difference, started);
    result
}

/// Number of complete paths from `node` to the true terminal: one path
/// per reachable marking.
fn count_markings(pool: &MarkingPool, node: NodeId, memo: &mut Memo<NodeId, u64>) -> u64 {
    if let Some(&cached) = memo.get(&node) {
        return cached;
    }
    let counted = match pool
        .resolve(node)
        .expect("the lane interns only live nodes")
    {
        Form::Terminal(true) => 1,
        Form::Terminal(false) => 0,
        Form::Node { arcs, .. } => arcs
            .iter()
            .map(|(_, child)| count_markings(pool, *child, memo))
            .sum(),
    };
    memo.insert(node, counted);
    counted
}

/// Pre/post weights per transition: one (pre, post) row of per-place
/// arc weights per transition.
type TransitionWeights = Vec<(Vec<u64>, Vec<u64>)>;

/// Pre/post weights per transition, one row per place.
fn transition_weights(network: &NetworkPetri) -> Result<TransitionWeights, ChargeError> {
    let places = network.place_count();
    let mut weights: TransitionWeights = Vec::with_capacity(network.transition_count());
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
        weights.push((pre, post));
    }
    Ok(weights)
}

/// Initial marking of the net: a full path, one arc per place.
fn initial_marking(pool: &mut MarkingPool, network: &NetworkPetri) -> Result<NodeId, ChargeError> {
    let places = network.place_count();
    let mut initial = terminal(pool, true);
    for index in (0..places).rev() {
        let marking = u32::try_from(network.places[index].initial_marking).map_err(|_| {
            ChargeError::InvalidInput {
                detail: format!("initial marking too large on place {index}"),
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
    Ok(initial)
}

/// Fixpoint over a frontier: only the newly reached markings are imaged
/// each round. The image memos (per transition) and the union memo
/// persist across rounds - nodes are interned, so a memo entry stays
/// valid forever and every node is processed once per transition in
/// total, not once per round.
fn fixpoint(
    pool: &mut MarkingPool,
    weights: &[(Vec<u64>, Vec<u64>)],
    initial: NodeId,
    merged: bool,
) -> Result<NodeId, ChargeError> {
    let mut reachable = initial;
    let mut frontier = initial;
    let mut image_memos: Vec<Memo<NodeId, NodeId>> =
        weights.iter().map(|_| Memo::default()).collect();
    let mut union_memo: Memo<(NodeId, NodeId), NodeId> = Memo::default();
    let mut difference_memo: Memo<(NodeId, NodeId), NodeId> = Memo::default();
    let mut sum_memo: Memo<NodeId, NodeId> = Memo::default();
    let mut iterations = 0u32;
    loop {
        iterations += 1;
        check_round_bound(iterations)?;
        if trace_enabled() {
            OperationTrace::global()
                .rounds
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        let image_union = if merged {
            image_sum(
                pool,
                frontier,
                weights,
                &mut image_memos,
                &mut union_memo,
                &mut sum_memo,
            )?
        } else {
            let mut image_union = terminal(pool, false);
            for (index, (pre, post)) in weights.iter().enumerate() {
                let image = image(pool, frontier, pre, post, &mut image_memos[index])?;
                image_union = union(pool, image_union, image, &mut union_memo);
            }
            image_union
        };
        let next = union(pool, reachable, image_union, &mut union_memo);
        if next == reachable {
            break;
        }
        // The next frontier is exactly the newly reached markings.
        frontier = difference(pool, next, reachable, &mut difference_memo);
        reachable = next;
    }
    Ok(reachable)
}

/// Symbolic reachable-state space of the net: returns the node count
/// of the DD and the number of reachable markings.
pub fn reachable_symbolic(network: &NetworkPetri) -> Result<(u64, u64), ChargeError> {
    reachable_symbolic_impl(network, false)
}

/// Same frontier fixpoint, but each round applies one merged image descent
/// (`image_sum`) instead of one image per transition plus accumulated
/// unions (`REACH_ENGINE=merged`).
pub fn reachable_symbolic_merged(network: &NetworkPetri) -> Result<(u64, u64), ChargeError> {
    reachable_symbolic_impl(network, true)
}

fn reachable_symbolic_impl(
    network: &NetworkPetri,
    merged: bool,
) -> Result<(u64, u64), ChargeError> {
    let places = network.place_count();
    if places == 0 {
        return Err(ChargeError::InvalidInput {
            detail: "PNML net without places".to_string(),
        });
    }
    check_place_count(places).map_err(|_| ChargeError::InvalidInput {
        detail: format!("too many places for the lane (p={places})"),
    })?;

    let weights = transition_weights(network)?;
    let mut pool = Arena::new(
        lisage_core::interface::ControllerId(POOL_CONTROLLER_ID),
        MarkingController::new(places as u32),
        Box::new(NoOperationObserver),
    );
    let initial = initial_marking(&mut pool, network)?;
    let reachable = fixpoint(&mut pool, &weights, initial, merged)?;

    let mut memo: Memo<NodeId, u64> = Memo::default();
    let states = count_markings(&pool, reachable, &mut memo);
    let nodes =
        lisage_core::bdd::count_nodes(&pool, reachable).map_err(|error| ChargeError::Wrapped {
            detail: "node count failed".to_string(),
            source: Box::new(error),
        })?;
    Ok((nodes, states))
}

// ---------------------------------------------------------------------------
// Relprod engine: merged transition relation over 2p interleaved levels
// (level 2i = current place i, 2i+1 = next place i), then per round
// image = rename_next_to_current(exists_current(relation AND frontier)).
// ---------------------------------------------------------------------------

/// Pair-keyed memo of the binary operators.
type PairMemo = Memo<(NodeId, NodeId), NodeId>;

/// DD levels per place in the relprod engine's interleaved layout:
/// level 2i = current marking of place i, 2i+1 = next marking.
const LEVELS_PER_PLACE: u32 = 2;

/// Number of DD levels of the relprod engine for `places` places (two
/// interleaved levels per place). A named function so the tests pin it.
fn relprod_levels(places: usize) -> u32 {
    LEVELS_PER_PLACE * places as u32
}

/// Conjunction when the two nodes sit at different levels: the deeper
/// node's arcs are each conjoined with the shallower whole.
fn and_shallower(
    pool: &mut MarkingPool,
    level: Level,
    arcs: &ArcRun<u32>,
    other: NodeId,
    memo: &mut PairMemo,
) -> NodeId {
    let false_terminal = terminal(pool, false);
    let pairs = arcs
        .iter()
        .map(|(key, child)| (*key, and(pool, *child, other, memo)))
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

/// Conjunction of two nodes at the same level: arc keys merged, per-key
/// conjunction.
fn and_same_level(
    pool: &mut MarkingPool,
    level: Level,
    arcs_left: &ArcRun<u32>,
    arcs_right: &ArcRun<u32>,
    memo: &mut PairMemo,
) -> NodeId {
    let false_terminal = terminal(pool, false);
    let mut keys: Vec<u32> = arcs_left.keys().chain(arcs_right.keys()).copied().collect();
    keys.sort_unstable();
    keys.dedup();
    let pairs = keys
        .into_iter()
        .map(|key| {
            let child_left = arcs_left.get(&key).copied().unwrap_or(false_terminal);
            let child_right = arcs_right.get(&key).copied().unwrap_or(false_terminal);
            (key, and(pool, child_left, child_right, memo))
        })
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

/// Conjunction of two DD nodes.
fn and(pool: &mut MarkingPool, left: NodeId, right: NodeId, memo: &mut PairMemo) -> NodeId {
    if left == right {
        return left;
    }
    if let Some(&cached) = memo.get(&(left, right)) {
        return cached;
    }
    let result = match (
        pool.resolve(left)
            .expect("the lane interns only live nodes"),
        pool.resolve(right)
            .expect("the lane interns only live nodes"),
    ) {
        (Form::Terminal(a), Form::Terminal(b)) => terminal(pool, a && b),
        (Form::Terminal(false), _) | (_, Form::Terminal(false)) => terminal(pool, false),
        (Form::Terminal(true), _) => right,
        (_, Form::Terminal(true)) => left,
        (
            Form::Node {
                level: level_left,
                arcs: arcs_left,
            },
            Form::Node {
                level: level_right,
                arcs: arcs_right,
            },
        ) => {
            if level_left < level_right {
                and_shallower(pool, level_left, &arcs_left, right, memo)
            } else if level_right < level_left {
                and_shallower(pool, level_right, &arcs_right, left, memo)
            } else {
                and_same_level(pool, level_left, &arcs_left, &arcs_right, memo)
            }
        }
    };
    memo.insert((left, right), result);
    result
}

/// Existentially quantify the current (even) levels: the result lives
/// over the next (odd) levels only.
fn exists_current(pool: &mut MarkingPool, node: NodeId, memo: &mut Memo<NodeId, NodeId>) -> NodeId {
    if let Some(&cached) = memo.get(&node) {
        return cached;
    }
    let false_terminal = terminal(pool, false);
    let result = match pool
        .resolve(node)
        .expect("the lane interns only live nodes")
    {
        Form::Terminal(value) => terminal(pool, value),
        Form::Node { level, arcs } => {
            if level.0 % LEVELS_PER_PLACE == 0 {
                // current level: union over the arcs
                let mut accumulated = false_terminal;
                let mut union_memo_local: PairMemo = Memo::default();
                for (_, child) in arcs.iter() {
                    let child_exists = exists_current(pool, *child, memo);
                    accumulated = union(pool, accumulated, child_exists, &mut union_memo_local);
                }
                accumulated
            } else {
                let pairs = arcs
                    .iter()
                    .map(|(key, child)| (*key, exists_current(pool, *child, memo)))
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
        }
    };
    memo.insert(node, result);
    result
}

/// Rename the next levels (2i+1) onto the current levels (2i).
fn rename_next_to_current(
    pool: &mut MarkingPool,
    node: NodeId,
    memo: &mut Memo<NodeId, NodeId>,
) -> NodeId {
    if let Some(&cached) = memo.get(&node) {
        return cached;
    }
    let false_terminal = terminal(pool, false);
    let result = match pool
        .resolve(node)
        .expect("the lane interns only live nodes")
    {
        Form::Terminal(value) => terminal(pool, value),
        Form::Node { level, arcs } => {
            let new_level = if level.0 % LEVELS_PER_PLACE == 1 {
                Level(level.0 - 1) // 2i+1 -> 2i
            } else {
                level
            };
            let pairs = arcs
                .iter()
                .map(|(key, child)| (*key, rename_next_to_current(pool, *child, memo)))
                .filter(|(_, child)| *child != false_terminal)
                .collect::<Vec<_>>();
            if pairs.is_empty() {
                false_terminal
            } else {
                pool.intern(
                    ANCHOR,
                    Form::Node {
                        level: new_level,
                        arcs: ArcRun::from_pairs(pairs),
                    },
                )
            }
        }
    };
    memo.insert(node, result);
    result
}

/// One transition's relation block over the interleaved levels: for every
/// current marking value v of place i, the next value v - pre + post when
/// the transition is enabled on v, nothing otherwise.
fn relation_block(
    pool: &mut MarkingPool,
    pre: &[u64],
    post: &[u64],
    bound: &[u64],
    places: usize,
) -> Result<NodeId, ChargeError> {
    let mut node = terminal(pool, true);
    for i in (0..places).rev() {
        let false_terminal = terminal(pool, false);
        let mut current_arcs: Vec<(u32, NodeId)> = Vec::new();
        for value in 0..=bound[i] {
            let next_node = if value < pre[i] {
                false_terminal // not enabled
            } else {
                let next_value = value - pre[i] + post[i];
                let next_key =
                    u32::try_from(next_value).map_err(|_| ChargeError::GuardViolated {
                        charge: crate::confrontation::Charge::PnmlReach.label(),
                        detail: format!(
                            "token count {next_value} exceeds the key bound on place {i}"
                        ),
                    })?;
                pool.intern(
                    ANCHOR,
                    Form::Node {
                        level: Level(LEVELS_PER_PLACE * i as u32 + 1),
                        arcs: ArcRun::from_pairs([(next_key, node)]),
                    },
                )
            };
            if next_node != false_terminal {
                let current_key = u32::try_from(value).map_err(|_| ChargeError::GuardViolated {
                    charge: crate::confrontation::Charge::PnmlReach.label(),
                    detail: format!("token count {value} exceeds the key bound on place {i}"),
                })?;
                current_arcs.push((current_key, next_node));
            }
        }
        node = if current_arcs.is_empty() {
            false_terminal
        } else {
            pool.intern(
                ANCHOR,
                Form::Node {
                    level: Level(LEVELS_PER_PLACE * i as u32),
                    arcs: ArcRun::from_pairs(current_arcs),
                },
            )
        };
    }
    Ok(node)
}

/// Symbolic reachability via the merged relation (relprod engine).
pub fn reachable_symbolic_relprod(network: &NetworkPetri) -> Result<(u64, u64), ChargeError> {
    let places = network.place_count();
    check_place_count(places)?;
    let weights = transition_weights(network)?;

    // Per-place upper bound of the reachable markings.
    let total_post: Vec<u64> = (0..places)
        .map(|i| weights.iter().map(|(_, post)| post[i]).sum())
        .collect();
    let bound: Vec<u64> = (0..places)
        .map(|i| network.places[i].initial_marking + total_post[i])
        .collect();

    let mut pool = Arena::new(
        lisage_core::interface::ControllerId(POOL_CONTROLLER_ID),
        MarkingController::new(relprod_levels(places)),
        Box::new(NoOperationObserver),
    );

    // Merged relation over the interleaved levels.
    let mut relation = terminal(&mut pool, false);
    let mut relation_memo: PairMemo = Memo::default();
    for (pre, post) in &weights {
        let node = relation_block(&mut pool, pre, post, &bound, places)?;
        relation = union(&mut pool, relation, node, &mut relation_memo);
    }

    // Initial marking over the current (even) levels.
    let mut initial = terminal(&mut pool, true);
    for i in (0..places).rev() {
        let marking = u32::try_from(network.places[i].initial_marking).map_err(|_| {
            ChargeError::InvalidInput {
                detail: format!("initial marking too large on place {i}"),
            }
        })?;
        initial = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(LEVELS_PER_PLACE * i as u32),
                arcs: ArcRun::from_pairs([(marking, initial)]),
            },
        );
    }

    // Fixpoint over a frontier, and/exists/rename per round.
    let mut reachable = initial;
    let mut frontier = initial;
    let mut union_memo: PairMemo = Memo::default();
    // Persistent across rounds: nodes are interned, so a memo entry stays
    // valid forever (same trick as the per-transition engine).
    let mut and_memo: PairMemo = Memo::default();
    let mut exists_memo: Memo<NodeId, NodeId> = Memo::default();
    let mut rename_memo: Memo<NodeId, NodeId> = Memo::default();
    let mut difference_memo: PairMemo = Memo::default();
    let mut iterations = 0u32;
    loop {
        iterations += 1;
        check_round_bound(iterations).map_err(|_| ChargeError::GuardViolated {
            charge: crate::confrontation::Charge::PnmlReach.label(),
            detail: "relprod saturation did not converge".to_string(),
        })?;
        let conjunction = and(&mut pool, relation, frontier, &mut and_memo);
        let quantified = exists_current(&mut pool, conjunction, &mut exists_memo);
        let image = rename_next_to_current(&mut pool, quantified, &mut rename_memo);
        let next = union(&mut pool, reachable, image, &mut union_memo);
        if next == reachable {
            break;
        }
        frontier = difference(&mut pool, next, reachable, &mut difference_memo);
        reachable = next;
    }

    let mut memo: Memo<NodeId, u64> = Memo::default();
    let states = count_markings(&pool, reachable, &mut memo);
    let nodes =
        lisage_core::bdd::count_nodes(&pool, reachable).map_err(|error| ChargeError::Wrapped {
            detail: "node count failed".to_string(),
            source: Box::new(error),
        })?;
    Ok((nodes, states))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lisage_core::interface::KeyAlgebra;
    use std::hash::Hasher;

    /// FNV-1a 64 of "hello" is pinned: the memo hasher must stay the
    /// canonical FNV-1a (a `^` -> `&` mutant changes it).
    #[test]
    fn round_bound_boundary_is_pinned() {
        assert!(check_round_bound(BOUND_ITERATIONS).is_ok());
        assert!(matches!(
            check_round_bound(BOUND_ITERATIONS + 1).unwrap_err(),
            ChargeError::GuardViolated { .. }
        ));
    }

    #[test]
    fn place_count_boundary_is_pinned() {
        assert!(check_place_count(0).is_err());
        assert!(check_place_count(MAXIMUM_SYMBOLIC_PLACES).is_ok());
        assert!(check_place_count(MAXIMUM_SYMBOLIC_PLACES + 1).is_err());
    }

    #[test]
    fn relprod_levels_are_twice_the_places() {
        assert_eq!(relprod_levels(24), 48);
        assert_eq!(relprod_levels(1), 2);
    }

    #[test]
    fn fnv_hasher_is_canonical_fnv1a() {
        let mut hasher = FnvHasher::default();
        hasher.write(b"hello");
        assert_eq!(hasher.finish(), 0xa837_5b79_486d_6cd8);
    }

    /// The key algebra ranks keys by their own value.
    #[test]
    fn marking_keys_rank_unrank_roundtrip() {
        let keys = MarkingKeys {
            number_variables: 4,
        };
        assert_eq!(keys.default(Level(0)), 0);
        assert_eq!(keys.rank(Level(2), &7), Some(7));
        assert_eq!(keys.unrank(Level(2), 7), Some(7));
        assert_eq!(keys.unrank(Level(2), u64::from(u32::MAX) + 1), None);
    }

    /// union of nodes at different levels keeps the shallower level's
    /// arcs and unions the successors (the la < lb branch).
    #[test]
    fn union_across_levels_merges_correctly() {
        let mut pool = Arena::new(
            lisage_core::interface::ControllerId(0),
            MarkingController::new(2),
            Box::new(NoOperationObserver),
        );
        let true_t = terminal(&mut pool, true);
        let false_t = terminal(&mut pool, false);
        // right: level-1 node 1 -> true
        let right = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(1),
                arcs: ArcRun::from_pairs([(1, true_t)]),
            },
        );
        // left: level-0 node with arcs 0 -> false, 2 -> true
        let left = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: ArcRun::from_pairs([(0, false_t), (2, true_t)]),
            },
        );
        let mut memo: PairMemo = PairMemo::default();
        let merged = union(&mut pool, left, right, &mut memo);
        let mut count_memo: HashMap<NodeId, u64, std::hash::BuildHasherDefault<FnvHasher>> =
            HashMap::default();
        // markings: (0, *) with level-1 value 1 -> true, and (2, *) -> true:
        // paths: 0->1 (via right), 2->1 (right), 2->... left's arc 2->true
        // merged = level0 {0: union(false, right)=right, 2: union(true, right)=true}
        // count = paths: 0->1->true (1) + 2->true (1) = 2
        assert_eq!(count_markings(&pool, merged, &mut count_memo), 2);
    }
}
