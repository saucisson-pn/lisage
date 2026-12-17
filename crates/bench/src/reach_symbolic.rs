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
struct FnvHasher(u64);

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

type Memo<K> = HashMap<K, NodeId, std::hash::BuildHasherDefault<FnvHasher>>;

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
        Fingerprint::compose(true, false, false, None, 0, None)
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
    memo: &mut Memo<NodeId>,
) -> NodeId {
    if let Some(&cached) = memo.get(&node) {
        return cached;
    }
    let result = match pool.resolve(node).expect("the lane interns only live nodes") {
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
                pairs.push((u32::try_from(next_value).expect("token bound exceeded"), child_image));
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
    memo.insert(node, result);
    result
}

/// Union of two DD nodes: the merge walks the shallower level first,
/// a missing arc on one side reads as the false terminal.
fn union(
    pool: &mut MarkingPool,
    left: NodeId,
    right: NodeId,
    memo: &mut Memo<(NodeId, NodeId)>,
) -> NodeId {
    if let Some(&cached) = memo.get(&(left, right)) {
        return cached;
    }
    let false_terminal = terminal(pool, false);
    let result = match (
        pool.resolve(left).expect("the lane interns only live nodes"),
        pool.resolve(right).expect("the lane interns only live nodes"),
    ) {
        (Form::Terminal(a), Form::Terminal(b)) => terminal(pool, a || b),
        (Form::Terminal(false), _) => right,
        (_, Form::Terminal(false)) => left,
        (Form::Terminal(true), _) | (_, Form::Terminal(true)) => terminal(pool, true),
        (Form::Node { level: la, arcs: aa }, Form::Node { level: lb, arcs: ab }) => {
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
                    pool.intern(ANCHOR, Form::Node { level: la, arcs: ArcRun::from_pairs(pairs) })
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
                    pool.intern(ANCHOR, Form::Node { level: lb, arcs: ArcRun::from_pairs(pairs) })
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
                    pool.intern(ANCHOR, Form::Node { level: la, arcs: ArcRun::from_pairs(pairs) })
                }
            }
        }
    };
    memo.insert((left, right), result);
    result
}

/// Difference `left \ right`: the genuinely new states of a round.
fn difference(
    pool: &mut MarkingPool,
    left: NodeId,
    right: NodeId,
    memo: &mut Memo<(NodeId, NodeId)>,
) -> NodeId {
    if left == right {
        return terminal(pool, false);
    }
    if let Some(&cached) = memo.get(&(left, right)) {
        return cached;
    }
    let false_terminal = terminal(pool, false);
    let result = match (
        pool.resolve(left).expect("the lane interns only live nodes"),
        pool.resolve(right).expect("the lane interns only live nodes"),
    ) {
        (_, Form::Terminal(true)) => false_terminal,
        (Form::Terminal(false), _) => false_terminal,
        (Form::Terminal(true), _) => left,
        (_, Form::Terminal(false)) => left,
        (Form::Node { level: la, arcs: aa }, Form::Node { level: lb, arcs: ab }) => {
            if la < lb {
                let pairs = aa
                    .iter()
                    .map(|(key, child)| (*key, difference(pool, *child, right, memo)))
                    .filter(|(_, child)| *child != false_terminal)
                    .collect::<Vec<_>>();
                if pairs.is_empty() {
                    false_terminal
                } else {
                    pool.intern(ANCHOR, Form::Node { level: la, arcs: ArcRun::from_pairs(pairs) })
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
                    pool.intern(ANCHOR, Form::Node { level: la, arcs: ArcRun::from_pairs(pairs) })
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
                    pool.intern(ANCHOR, Form::Node { level: la, arcs: ArcRun::from_pairs(pairs) })
                }
            }
        }
    };
    memo.insert((left, right), result);
    result
}

/// Number of complete paths from `node` to the true terminal: one path
/// per reachable marking.
fn count_markings(
    pool: &MarkingPool,
    node: NodeId,
    memo: &mut HashMap<NodeId, u64, std::hash::BuildHasherDefault<FnvHasher>>,
) -> u64 {
    if let Some(&cached) = memo.get(&node) {
        return cached;
    }
    let counted = match pool.resolve(node).expect("the lane interns only live nodes") {
        Form::Terminal(true) => 1,
        Form::Terminal(false) => 0,
        Form::Node { arcs, .. } => arcs.iter().map(|(_, child)| count_markings(pool, *child, memo)).sum(),
    };
    memo.insert(node, counted);
    counted
}

/// Symbolic reachable-state space of the net: returns the node count
/// of the DD and the number of reachable markings.
pub fn reachable_symbolic(
    network: &NetworkPetri,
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
        MarkingController::new(places as u32),
        Box::new(NoOperationObserver),
    );

    // Initial marking: a full path, one arc per place.
    let mut initial = terminal(&mut pool, true);
    for index in (0..places).rev() {
        let marking = u32::try_from(network.places[index].initial_marking)
            .map_err(|_| ChargeError::InvalidInput {
                detail: format!("initial marking too large on place {}", index),
            })?;
        initial = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(index as u32),
                arcs: ArcRun::from_pairs([(marking, initial)]),
            },
        );
    }

    let dbg = std::env::var("REACH_DEBUG").is_ok();
    let t0 = std::time::Instant::now();
    // Fixpoint over a frontier: only the newly reached markings are
    // imaged each round. The image memo (per transition) and the union
    // memo persist across rounds - nodes are interned, so a memo entry
    // stays valid forever and every node is processed once per
    // transition in total, not once per round.
    let mut reachable = initial;
    let mut frontier = initial;
    let mut image_memos: Vec<Memo<NodeId>> =
        weights.iter().map(|_| Memo::default()).collect();
    let mut union_memo: Memo<(NodeId, NodeId)> = Memo::default();
    let mut difference_memo: Memo<(NodeId, NodeId)> = Memo::default();
    let mut iterations = 0u32;
    loop {
        iterations += 1;
        if iterations > BOUND_ITERATIONS {
            return Err(ChargeError::GuardViolated {
                charge: crate::confrontation::Charge::PnmlReach.label(),
                detail: format!("symbolic saturation did not converge in {BOUND_ITERATIONS} rounds (unbounded net?)"),
            });
        }
        let mut image_union = terminal(&mut pool, false);
        for (index, (pre, post)) in weights.iter().enumerate() {
            let image = image(&mut pool, frontier, pre, post, &mut image_memos[index]);
            image_union = union(&mut pool, image_union, image, &mut union_memo);
        }
        let next = union(&mut pool, reachable, image_union, &mut union_memo);
        if std::env::var("REACH_DEBUG").is_ok() {
            let mut m: HashMap<NodeId, u64, std::hash::BuildHasherDefault<FnvHasher>> = HashMap::default();
            eprintln!("DBG round {iterations}: markings={} pool_nodes={} img_memo={} union_memo={}",
                count_markings(&pool, next, &mut m), pool.node_count(),
                image_memos.iter().map(|m| m.len()).sum::<usize>(), union_memo.len());
        }
        if next == reachable {
            break;
        }
        // The next frontier is exactly the newly reached markings.
        frontier = difference(&mut pool, next, reachable, &mut difference_memo);
        reachable = next;
    }

    if dbg {
        eprintln!("DBG fixpoint: {:?} iterations={iterations} pool_nodes={}", t0.elapsed(), pool.node_count());
    }
    let mut memo: HashMap<NodeId, u64, std::hash::BuildHasherDefault<FnvHasher>> = HashMap::default();
    let states = count_markings(&pool, reachable, &mut memo);
    let nodes = lisage_core::bdd::count_nodes(&pool, reachable).map_err(|error| ChargeError::Wrapped {
        detail: "node count failed".to_string(),
        source: Box::new(error),
    })?;
    Ok((nodes, states))
}
