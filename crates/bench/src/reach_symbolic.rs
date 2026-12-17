//! Symbolic reachability lane over the pool (M11-8, issue #167): the
//! reachable-state space of a bounded P/T net as an integer-keyed DD
//! interned in the pool - one variable per place, the arc key is the
//! token count of the place (not restricted to 0/1, so bounded non
//! 1-safe nets are covered). One image pass per transition (the
//! enabledness test reads the original arc value, never a net
//! delta), union of the images, fixpoint until a sterile round.
//! The result is cross-checked against the explicit oracle
//! ([`crate::charges::reachable_count`]) before it is reported.

use std::collections::HashMap;

/// FNV-1a hasher: the memo maps are keyed by interned node ids, a plain
/// integer hash is enough and much cheaper than the default SipHash.
#[derive(Default)]
pub struct FnvHasher(u64);

impl std::hash::Hasher for FnvHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100000001b3);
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

pub type Memo<K> = HashMap<K, NodeId, std::hash::BuildHasherDefault<FnvHasher>>;

// ---------------------------------------------------------------------------
// Ablation switches (iteration 4, issue #167): environment flags read
// once per process. The defaults are the historical behavior; a switch
// only activates or deactivates an existing reduction or cache, it
// never changes the semantics of the lane.
// ---------------------------------------------------------------------------

/// Parse an on/off environment flag; `None` when unset or unreadable.
fn ablation_switch(name: &str) -> Option<bool> {
    match std::env::var(name).as_deref() {
        Ok("on") | Ok("1") | Ok("true") => Some(true),
        Ok("off") | Ok("0") | Ok("false") => Some(false),
        _ => None,
    }
}

/// REACH_MEMO=off turns every memo table into a pass-through: the same
/// computation runs, uncached. The memos are pure caches keyed by
/// interned nodes, so the results are identical.
pub(crate) fn memo_enabled() -> bool {
    static SWITCH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SWITCH.get_or_init(|| ablation_switch("REACH_MEMO").unwrap_or(true))
}

/// Memo lookup honoring the REACH_MEMO switch.
#[inline]
pub(crate) fn memo_lookup<K, V, S>(memo: &HashMap<K, V, S>, key: &K) -> Option<V>
where
    K: Eq + std::hash::Hash,
    V: Copy,
    S: std::hash::BuildHasher,
{
    if memo_enabled() {
        memo.get(key).copied()
    } else {
        None
    }
}

/// Memo store honoring the REACH_MEMO switch.
#[inline]
pub(crate) fn memo_store<K, V, S>(memo: &mut HashMap<K, V, S>, key: K, value: V)
where
    K: Eq + std::hash::Hash,
    S: std::hash::BuildHasher,
{
    if memo_enabled() {
        memo.insert(key, value);
    }
}

// Operation trace export (M11-8, issue #167): per-op counters, dumped as
// one JSON line on stderr when REACH_STATS=1.
#[derive(Default)]
pub struct OpStats {
    pub calls: std::sync::atomic::AtomicU64,
    pub hits: std::sync::atomic::AtomicU64,
    pub nodes: std::sync::atomic::AtomicU64,
    pub nanos: std::sync::atomic::AtomicU64,
}

pub struct OpTrace {
    pub image: OpStats,
    pub union: OpStats,
    pub difference: OpStats,
    pub rounds: std::sync::atomic::AtomicU64,
}

impl OpTrace {
    pub fn global() -> &'static OpTrace {
        static TRACE: std::sync::OnceLock<OpTrace> = std::sync::OnceLock::new();
        TRACE.get_or_init(|| OpTrace {
            image: OpStats::default(),
            union: OpStats::default(),
            difference: OpStats::default(),
            rounds: std::sync::atomic::AtomicU64::new(0),
        })
    }
}

pub fn trace_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("REACH_STATS").is_ok())
}

/// Memory trace (issue #167 follow-up): pool metrics plus the entry
/// counts of every memo table, dumped as one JSON line on stderr when
/// REACH_STATS=1. `memos` pairs a label with the entry count of one
/// memo table.
pub(crate) fn dump_memory_trace(pool: &MarkingPool, engine: &str, memos: &[(&str, usize)]) {
    if !trace_enabled() {
        return;
    }
    let metrics = pool.metrics();
    let memo_json = memos
        .iter()
        .map(|(label, len)| format!("{{\"memo\":\"{label}\",\"entries\":{len}}}"))
        .collect::<Vec<_>>()
        .join(",");
    eprintln!(
        "{{\"kind\":\"memory\",\"engine\":\"{engine}\",\"creations\":{},\"shared\":{},\"live\":{},\"dead\":{},\"collections\":{},\"terminals\":{},\"unique_len\":{},\"unique_bytes\":{},\"arenas_bytes\":{},\"bytes_per_node\":{:.1},\"rss_kib\":{},\"hwm_kib\":{},\"memos\":[{memo_json}]}}",
        metrics.creations,
        metrics.shared,
        metrics.live,
        metrics.dead,
        metrics.collections,
        metrics.terminals,
        pool.unique_len(),
        pool.unique_bytes(),
        pool.arenas_bytes(),
        pool.bytes_per_node(),
        current_rss_kib(),
        peak_rss_kib(),
    );
}

/// Current resident set of this process in KiB (VmRSS of
/// /proc/self/status on Linux, 0 elsewhere - never a guess).
fn current_rss_kib() -> u64 {
    proc_status_kib("VmRSS:").unwrap_or(0)
}

/// Peak resident set of this process in KiB (VmHWM), 0 when absent.
fn peak_rss_kib() -> u64 {
    proc_status_kib("VmHWM:").unwrap_or(0)
}

/// One memory counter of /proc/self/status, in KiB.
#[cfg(target_os = "linux")]
fn proc_status_kib(prefix: &str) -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix(prefix) {
            let kib = rest.trim().trim_end_matches("kB").trim();
            return kib.parse::<u64>().ok();
        }
    }
    None
}

/// Non-Linux: the honest report is zero, never a guess.
#[cfg(not(target_os = "linux"))]
fn proc_status_kib(_prefix: &str) -> Option<u64> {
    None
}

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

/// Controller of the integer-keyed DD: boolean payload, same reading
/// axes as the classic BDD controller (collapse active, absorb off).
pub struct MarkingController {
    keys: MarkingKeys,
    collapse: bool,
    default_active: bool,
}

impl MarkingController {
    /// Controller for `number_variables` ordered places, with the
    /// historical reductions: collapse active, default off.
    pub fn new(number_variables: u32) -> Self {
        MarkingController::with_reductions(number_variables, true, false)
    }

    /// Controller with explicit reduction switches (ablation factor,
    /// iteration 4): `collapse` is the transparency reduction,
    /// `default_active` the implicit default arc (vanishing terminals).
    pub fn with_reductions(number_variables: u32, collapse: bool, default_active: bool) -> Self {
        MarkingController {
            keys: MarkingKeys { number_variables },
            collapse,
            default_active,
        }
    }
}

/// Controller of the reach lane under the ablation switches:
/// REACH_COLLAPSE (default on) and REACH_DEFAULT (default off) select
/// the reductions; the defaults reproduce the historical controller.
pub fn lane_controller(number_variables: u32) -> MarkingController {
    static COLLAPSE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static DEFAULT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let collapse = *COLLAPSE.get_or_init(|| ablation_switch("REACH_COLLAPSE").unwrap_or(true));
    let default_active = *DEFAULT.get_or_init(|| ablation_switch("REACH_DEFAULT").unwrap_or(false));
    MarkingController::with_reductions(number_variables, collapse, default_active)
}

impl Controller for MarkingController {
    type Key = u32;
    type Payload = bool;
    type Argument = ();
    type Keys = MarkingKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(true, false, false, None, 0, None)
    }

    fn keys(&self) -> &MarkingKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn collapse_active(&self) -> bool {
        self.collapse
    }

    fn default_active(&self) -> bool {
        self.default_active
    }
}

/// The pool of the lane: an integer-keyed DD arena.
pub type MarkingPool = Arena<MarkingController>;

pub fn terminal(pool: &mut MarkingPool, value: bool) -> NodeId {
    pool.intern(ANCHOR, Form::Terminal(value))
}

/// Image of `node` under one transition: at a place level, an arc
/// below the pre weight kills the path (the transition is not enabled),
/// otherwise the arc key is rewritten to `value - pre + post`.
pub(crate) fn image(
    pool: &mut MarkingPool,
    node: NodeId,
    pre: &[u64],
    post: &[u64],
    memo: &mut Memo<NodeId>,
) -> NodeId {
    let trace = trace_enabled();
    let t0 = trace.then(std::time::Instant::now);
    if trace {
        OpTrace::global()
            .image
            .calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    if let Some(cached) = memo_lookup(memo, &node) {
        if trace {
            OpTrace::global()
                .image
                .hits
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        return cached;
    }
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
                let child_image = image(pool, *child, pre, post, memo);
                if child_image == terminal(pool, false) {
                    continue; // dead arc: R-absorb is off, prune it by hand
                }
                pairs.push((
                    u32::try_from(next_value).expect("token bound exceeded"),
                    child_image,
                ));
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
    memo_store(memo, node, result);
    if trace {
        OpTrace::global().image.nanos.fetch_add(
            t0.expect("traced").elapsed().as_nanos() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    result
}

/// Union of two DD nodes: the merge walks the shallower level first,
/// a missing arc on one side reads as the false terminal.
pub fn union(
    pool: &mut MarkingPool,
    left: NodeId,
    right: NodeId,
    memo: &mut Memo<(NodeId, NodeId)>,
) -> NodeId {
    let trace = trace_enabled();
    let t0 = trace.then(std::time::Instant::now);
    if trace {
        OpTrace::global()
            .union
            .calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    if left == right {
        return left; // hash-consed ids: A union A is O(1)
    }
    if let Some(cached) = memo_lookup(memo, &(left, right)) {
        if trace {
            OpTrace::global()
                .union
                .hits
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        return cached;
    }
    let false_terminal = terminal(pool, false);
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
                level: la,
                arcs: aa,
            },
            Form::Node {
                level: lb,
                arcs: ab,
            },
        ) => {
            let false_terminal = false_terminal;
            if la < lb {
                let pairs = aa
                    .iter()
                    .map(|(key, child)| (*key, union(pool, *child, right, memo)))
                    .filter(|(_, child)| *child != false_terminal)
                    .collect::<Vec<_>>();
                if pairs.is_empty() {
                    false_terminal
                } else {
                    pool.intern(
                        ANCHOR,
                        Form::Node {
                            level: la,
                            arcs: ArcRun::from_pairs(pairs),
                        },
                    )
                }
            } else if lb < la {
                let pairs = ab
                    .iter()
                    .map(|(key, child)| (*key, union(pool, left, *child, memo)))
                    .filter(|(_, child)| *child != false_terminal)
                    .collect::<Vec<_>>();
                if pairs.is_empty() {
                    false_terminal
                } else {
                    pool.intern(
                        ANCHOR,
                        Form::Node {
                            level: lb,
                            arcs: ArcRun::from_pairs(pairs),
                        },
                    )
                }
            } else {
                let mut keys: Vec<u32> = aa.keys().chain(ab.keys()).copied().collect();
                keys.sort_unstable();
                keys.dedup();
                let pairs = keys
                    .into_iter()
                    .map(|key| {
                        let child_left = aa.get(&key).copied().unwrap_or(false_terminal);
                        let child_right = ab.get(&key).copied().unwrap_or(false_terminal);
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
                            level: la,
                            arcs: ArcRun::from_pairs(pairs),
                        },
                    )
                }
            }
        }
    };
    memo_store(memo, (left, right), result);
    if trace {
        OpTrace::global().union.nanos.fetch_add(
            t0.expect("traced").elapsed().as_nanos() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    result
}

/// Difference `left \ right`: the genuinely new states of a round.
fn difference(
    pool: &mut MarkingPool,
    left: NodeId,
    right: NodeId,
    memo: &mut Memo<(NodeId, NodeId)>,
) -> NodeId {
    let trace = trace_enabled();
    let t0 = trace.then(std::time::Instant::now);
    if trace {
        OpTrace::global()
            .difference
            .calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    if left == right {
        return terminal(pool, false);
    }
    if let Some(cached) = memo_lookup(memo, &(left, right)) {
        if trace {
            OpTrace::global()
                .difference
                .hits
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        return cached;
    }
    let false_terminal = terminal(pool, false);
    let result = match (
        pool.resolve(left)
            .expect("the lane interns only live nodes"),
        pool.resolve(right)
            .expect("the lane interns only live nodes"),
    ) {
        (_, Form::Terminal(true)) => false_terminal,
        (Form::Terminal(false), _) => false_terminal,
        (Form::Terminal(true), _) => left,
        (_, Form::Terminal(false)) => left,
        (
            Form::Node {
                level: la,
                arcs: aa,
            },
            Form::Node {
                level: lb,
                arcs: ab,
            },
        ) => {
            if la < lb {
                let pairs = aa
                    .iter()
                    .map(|(key, child)| (*key, difference(pool, *child, right, memo)))
                    .filter(|(_, child)| *child != false_terminal)
                    .collect::<Vec<_>>();
                if pairs.is_empty() {
                    false_terminal
                } else {
                    pool.intern(
                        ANCHOR,
                        Form::Node {
                            level: la,
                            arcs: ArcRun::from_pairs(pairs),
                        },
                    )
                }
            } else if lb < la {
                let pairs = aa
                    .iter()
                    .map(|(key, child)| (*key, difference(pool, left, *child, memo)))
                    .filter(|(_, child)| *child != false_terminal)
                    .collect::<Vec<_>>();
                // left \ node at deeper level: every arc of left survives
                // (right cannot constrain below its own level).
                if pairs.is_empty() {
                    false_terminal
                } else {
                    pool.intern(
                        ANCHOR,
                        Form::Node {
                            level: la,
                            arcs: ArcRun::from_pairs(pairs),
                        },
                    )
                }
            } else {
                let mut keys: Vec<u32> = aa.keys().chain(ab.keys()).copied().collect();
                keys.sort_unstable();
                keys.dedup();
                let pairs = keys
                    .into_iter()
                    .map(|key| {
                        let child_left = aa.get(&key).copied().unwrap_or(false_terminal);
                        let child_right = ab.get(&key).copied().unwrap_or(false_terminal);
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
                            level: la,
                            arcs: ArcRun::from_pairs(pairs),
                        },
                    )
                }
            }
        }
    };
    memo_store(memo, (left, right), result);
    if trace {
        OpTrace::global().difference.nanos.fetch_add(
            t0.expect("traced").elapsed().as_nanos() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    result
}

/// Number of complete paths from `node` to the true terminal: one path
/// per reachable marking.
pub(crate) fn count_markings(
    pool: &MarkingPool,
    node: NodeId,
    memo: &mut HashMap<NodeId, u64, std::hash::BuildHasherDefault<FnvHasher>>,
) -> u64 {
    if let Some(cached) = memo_lookup(memo, &node) {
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
    memo_store(memo, node, counted);
    counted
}

/// Merged image of `node` under ALL transitions in one memoized descent:
/// `image_sum(node) = union_t image_t(node)`, but each node of the input is
/// resolved once and every transition is applied at that node (the
/// per-transition child images stay memoized and shared across rounds).
/// Replaces the per-round `T` separate image descents plus `T-1` unions of
/// accumulated DDs by a single descent with per-node key-grouped unions.
fn image_sum(
    pool: &mut MarkingPool,
    node: NodeId,
    weights: &[(Vec<u64>, Vec<u64>)],
    image_memos: &mut [Memo<NodeId>],
    union_memo: &mut Memo<(NodeId, NodeId)>,
    sum_memo: &mut Memo<NodeId>,
) -> NodeId {
    if let Some(cached) = memo_lookup(sum_memo, &node) {
        if trace_enabled() {
            OpTrace::global()
                .image
                .hits
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        return cached;
    }
    if trace_enabled() {
        OpTrace::global()
            .image
            .calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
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
                    let child_image = image(pool, *child, pre, post, &mut image_memos[index]);
                    if child_image == false_terminal {
                        continue;
                    }
                    let next_key = u32::try_from(next_value).expect("token bound exceeded");
                    match by_key.iter_mut().find(|(k, _)| *k == next_key) {
                        Some((_, acc)) => {
                            *acc = union(pool, *acc, child_image, union_memo);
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
    memo_store(sum_memo, node, result);
    result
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
    if places > 1024 {
        return Err(ChargeError::InvalidInput {
            detail: format!("too many places for the lane (p={places})"),
        });
    }

    // Pre/post weights per transition, one row per place.
    let mut weights: Vec<(Vec<u64>, Vec<u64>)> = Vec::with_capacity(network.transition_count());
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

    let mut pool = Arena::new(
        lisage_core::interface::ControllerId(0),
        lane_controller(places as u32),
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

    // Fixpoint over a frontier: only the newly reached markings are
    // imaged each round. The image memo (per transition) and the union
    // memo persist across rounds - nodes are interned, so a memo entry
    // stays valid forever and every node is processed once per
    // transition in total, not once per round.
    let mut reachable = initial;
    let mut frontier = initial;
    let mut image_memos: Vec<Memo<NodeId>> = weights.iter().map(|_| Memo::default()).collect();
    let mut union_memo: Memo<(NodeId, NodeId)> = Memo::default();
    let mut difference_memo: Memo<(NodeId, NodeId)> = Memo::default();
    let mut sum_memo: Memo<NodeId> = Memo::default();
    let mut iterations = 0u32;
    loop {
        iterations += 1;
        if trace_enabled() {
            OpTrace::global()
                .rounds
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        if iterations > BOUND_ITERATIONS {
            return Err(ChargeError::GuardViolated {
                charge: crate::confrontation::Charge::PnmlReach.label(),
                detail: format!(
                    "symbolic saturation did not converge in {BOUND_ITERATIONS} rounds (unbounded net?)"
                ),
            });
        }
        let image_union = if merged {
            image_sum(
                &mut pool,
                frontier,
                &weights,
                &mut image_memos,
                &mut union_memo,
                &mut sum_memo,
            )
        } else {
            let mut image_union = terminal(&mut pool, false);
            for (index, (pre, post)) in weights.iter().enumerate() {
                let image = image(&mut pool, frontier, pre, post, &mut image_memos[index]);
                image_union = union(&mut pool, image_union, image, &mut union_memo);
            }
            image_union
        };
        let next = union(&mut pool, reachable, image_union, &mut union_memo);
        if next == reachable {
            break;
        }
        // The next frontier is exactly the newly reached markings.
        frontier = difference(&mut pool, next, reachable, &mut difference_memo);
        reachable = next;
    }

    let mut memo: HashMap<NodeId, u64, std::hash::BuildHasherDefault<FnvHasher>> =
        HashMap::default();
    let states = count_markings(&pool, reachable, &mut memo);
    let nodes =
        lisage_core::bdd::count_nodes(&pool, reachable).map_err(|error| ChargeError::Wrapped {
            detail: "node count failed".to_string(),
            source: Box::new(error),
        })?;
    let engine = if merged { "merged" } else { "frontier" };
    dump_memory_trace(
        &pool,
        engine,
        &[
            ("image", image_memos.iter().map(Memo::len).sum()),
            ("union", union_memo.len()),
            ("difference", difference_memo.len()),
            ("image_sum", sum_memo.len()),
        ],
    );
    Ok((nodes, states))
}

// ---------------------------------------------------------------------------
// Relprod engine: merged transition relation over 2p interleaved levels
// (level 2i = current place i, 2i+1 = next place i), then per round
// image = rename_nxt_to_cur(exists_cur(relation AND frontier)).
// ---------------------------------------------------------------------------

type PairMemo = Memo<(NodeId, NodeId)>;

fn and(pool: &mut MarkingPool, left: NodeId, right: NodeId, memo: &mut PairMemo) -> NodeId {
    if left == right {
        return left;
    }
    if let Some(cached) = memo_lookup(memo, &(left, right)) {
        return cached;
    }
    let false_terminal = terminal(pool, false);
    let result = match (
        pool.resolve(left).expect("live"),
        pool.resolve(right).expect("live"),
    ) {
        (Form::Terminal(a), Form::Terminal(b)) => terminal(pool, a && b),
        (Form::Terminal(false), _) | (_, Form::Terminal(false)) => false_terminal,
        (Form::Terminal(true), _) => right,
        (_, Form::Terminal(true)) => left,
        (
            Form::Node {
                level: la,
                arcs: aa,
            },
            Form::Node {
                level: lb,
                arcs: ab,
            },
        ) => {
            if la < lb {
                let pairs = aa
                    .iter()
                    .map(|(k, c)| (*k, and(pool, *c, right, memo)))
                    .filter(|(_, c)| *c != false_terminal)
                    .collect::<Vec<_>>();
                if pairs.is_empty() {
                    false_terminal
                } else {
                    pool.intern(
                        ANCHOR,
                        Form::Node {
                            level: la,
                            arcs: ArcRun::from_pairs(pairs),
                        },
                    )
                }
            } else if lb < la {
                let pairs = ab
                    .iter()
                    .map(|(k, c)| (*k, and(pool, left, *c, memo)))
                    .filter(|(_, c)| *c != false_terminal)
                    .collect::<Vec<_>>();
                if pairs.is_empty() {
                    false_terminal
                } else {
                    pool.intern(
                        ANCHOR,
                        Form::Node {
                            level: lb,
                            arcs: ArcRun::from_pairs(pairs),
                        },
                    )
                }
            } else {
                let mut keys: Vec<u32> = aa.keys().chain(ab.keys()).copied().collect();
                keys.sort_unstable();
                keys.dedup();
                let pairs = keys
                    .into_iter()
                    .map(|k| {
                        let cl = aa.get(&k).copied().unwrap_or(false_terminal);
                        let cr = ab.get(&k).copied().unwrap_or(false_terminal);
                        (k, and(pool, cl, cr, memo))
                    })
                    .filter(|(_, c)| *c != false_terminal)
                    .collect::<Vec<_>>();
                if pairs.is_empty() {
                    false_terminal
                } else {
                    pool.intern(
                        ANCHOR,
                        Form::Node {
                            level: la,
                            arcs: ArcRun::from_pairs(pairs),
                        },
                    )
                }
            }
        }
    };
    memo_store(memo, (left, right), result);
    result
}

/// Existentially quantify the current (even) levels: result over the next
/// (odd) levels only.
fn exists_cur(pool: &mut MarkingPool, node: NodeId, memo: &mut Memo<NodeId>) -> NodeId {
    if let Some(cached) = memo_lookup(memo, &node) {
        return cached;
    }
    let false_terminal = terminal(pool, false);
    let result = match pool.resolve(node).expect("live") {
        Form::Terminal(v) => terminal(pool, v),
        Form::Node { level, arcs } => {
            if level.0 % 2 == 0 {
                // current level: OR over the arcs
                let mut acc = false_terminal;
                let mut um = Memo::default();
                for (_, child) in arcs.iter() {
                    let child_ex = exists_cur(pool, *child, memo);
                    acc = union(pool, acc, child_ex, &mut um);
                }
                acc
            } else {
                let pairs = arcs
                    .iter()
                    .map(|(k, c)| (*k, exists_cur(pool, *c, memo)))
                    .filter(|(_, c)| *c != false_terminal)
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
    memo_store(memo, node, result);
    result
}

/// Rename the next levels (2i+1) onto the current levels (2i).
fn rename_nxt_to_cur(pool: &mut MarkingPool, node: NodeId, memo: &mut Memo<NodeId>) -> NodeId {
    if let Some(cached) = memo_lookup(memo, &node) {
        return cached;
    }
    let false_terminal = terminal(pool, false);
    let result = match pool.resolve(node).expect("live") {
        Form::Terminal(v) => terminal(pool, v),
        Form::Node { level, arcs } => {
            let new_level = if level.0 % 2 == 1 {
                Level(level.0 - 1)
            } else {
                level
            }; // 2i+1 -> 2i
            let pairs = arcs
                .iter()
                .map(|(k, c)| (*k, rename_nxt_to_cur(pool, *c, memo)))
                .filter(|(_, c)| *c != false_terminal)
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
    memo_store(memo, node, result);
    result
}

/// Symbolic reachability via the merged relation (relprod engine).
pub fn reachable_symbolic_relprod(network: &NetworkPetri) -> Result<(u64, u64), ChargeError> {
    let places = network.place_count();
    if places == 0 || places > 1024 {
        return Err(ChargeError::InvalidInput {
            detail: format!("bad place count (p={places})"),
        });
    }
    let p = places;
    let mut weights: Vec<(Vec<u64>, Vec<u64>)> = Vec::with_capacity(network.transition_count());
    for transition in &network.transitions {
        let mut pre = vec![0u64; p];
        let mut post = vec![0u64; p];
        for arc in &network.arcs {
            let (place, is_pre) = match (&arc.source, &arc.target) {
                (PetriNode::Place(id), PetriNode::Transition(t)) if t == &transition.identifier => {
                    (id, true)
                }
                (PetriNode::Transition(t), PetriNode::Place(id)) if t == &transition.identifier => {
                    (id, false)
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
    // Per-place upper bound of the reachable markings.
    let total_post: Vec<u64> = (0..p)
        .map(|i| weights.iter().map(|(_, post)| post[i]).sum())
        .collect();
    let bound: Vec<u64> = (0..p)
        .map(|i| network.places[i].initial_marking + total_post[i])
        .collect();

    let mut pool = Arena::new(
        lisage_core::interface::ControllerId(0),
        lane_controller(2 * p as u32),
        Box::new(NoOperationObserver),
    );

    // Merged relation over the interleaved levels.
    let mut relation = terminal(&mut pool, false);
    let mut rel_memo: PairMemo = Memo::default();
    for (pre, post) in &weights {
        let mut node = terminal(&mut pool, true);
        for i in (0..p).rev() {
            let false_terminal = terminal(&mut pool, false);
            let mut cur_arcs: Vec<(u32, NodeId)> = Vec::new();
            for v in 0..=bound[i] {
                let nv = if v < pre[i] {
                    false_terminal // not enabled
                } else {
                    let nv = v - pre[i] + post[i];
                    pool.intern(
                        ANCHOR,
                        Form::Node {
                            level: Level(2 * i as u32 + 1),
                            arcs: ArcRun::from_pairs([(u32::try_from(nv).unwrap(), node)]),
                        },
                    )
                };
                if nv != false_terminal {
                    cur_arcs.push((u32::try_from(v).unwrap(), nv));
                }
            }
            if cur_arcs.is_empty() {
                node = false_terminal;
            } else {
                node = pool.intern(
                    ANCHOR,
                    Form::Node {
                        level: Level(2 * i as u32),
                        arcs: ArcRun::from_pairs(cur_arcs),
                    },
                );
            }
        }
        relation = union(&mut pool, relation, node, &mut rel_memo);
    }

    // Initial marking over the current (even) levels.
    let mut initial = terminal(&mut pool, true);
    for i in (0..p).rev() {
        let m = u32::try_from(network.places[i].initial_marking).unwrap();
        initial = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(2 * i as u32),
                arcs: ArcRun::from_pairs([(m, initial)]),
            },
        );
    }

    // Fixpoint over a frontier.
    let mut reachable = initial;
    let mut frontier = initial;
    let mut union_memo: PairMemo = Memo::default();
    // Persistent across rounds: nodes are interned, so a memo entry stays
    // valid forever (same trick as the per-transition engine).
    let mut and_memo: PairMemo = Memo::default();
    let mut ex_memo: Memo<NodeId> = Memo::default();
    let mut rn_memo: Memo<NodeId> = Memo::default();
    let mut diff_memo: PairMemo = Memo::default();
    let mut iterations = 0u32;
    loop {
        iterations += 1;
        if iterations > BOUND_ITERATIONS {
            return Err(ChargeError::GuardViolated {
                charge: crate::confrontation::Charge::PnmlReach.label(),
                detail: "relprod saturation did not converge".to_string(),
            });
        }
        let conj = and(&mut pool, relation, frontier, &mut and_memo);
        let quantified = exists_cur(&mut pool, conj, &mut ex_memo);
        let image = rename_nxt_to_cur(&mut pool, quantified, &mut rn_memo);
        let next = union(&mut pool, reachable, image, &mut union_memo);
        if next == reachable {
            break;
        }
        frontier = difference(&mut pool, next, reachable, &mut diff_memo);
        reachable = next;
    }

    let mut memo: HashMap<NodeId, u64, std::hash::BuildHasherDefault<FnvHasher>> =
        HashMap::default();
    let states = count_markings(&pool, reachable, &mut memo);
    let nodes =
        lisage_core::bdd::count_nodes(&pool, reachable).map_err(|e| ChargeError::Wrapped {
            detail: "node count failed".to_string(),
            source: Box::new(e),
        })?;
    dump_memory_trace(
        &pool,
        "relprod",
        &[
            ("relation_union", rel_memo.len()),
            ("and", and_memo.len()),
            ("exists_cur", ex_memo.len()),
            ("rename", rn_memo.len()),
            ("union", union_memo.len()),
            ("difference", diff_memo.len()),
        ],
    );
    Ok((nodes, states))
}
