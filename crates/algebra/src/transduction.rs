//! The attributed transductions (M2-7, issue #19): the fold over a
//! declared query semiring, the construction merge, the filter, the
//! lookup and the relabel, over the DD pool of the [`Pool`] port
//! (ADR-0103). The corpus encoding is the universe sweep of the map
//! schema (M2-6, issue #18): one presence level then one value level
//! per key, the absent edge spelled by its own key, and every level
//! of the axis a path does not mention reading free - the implicit
//! maps enter the aggregation by their cardinality (statement A4).
//!
//! The fold (specification sections 3 and 5): a terminal weighs by
//! the semiring base (T-TERM), a node aggregates its edges by
//! `combine` in the declared order of the axis (T-NODE), and a level
//! crossed without mention contributes through `expand` - the pair
//! (presence, value) of a free key weighing `1 + |Val|`, the map
//! universe of M2-6. The missing edge reads the default payload: the
//! weight of the implicit continuation is `expand` of
//! `base(default_payload)`. The memoization is transient per call,
//! keyed on the operation and the node (L1, L3): the computed tables
//! become pool-shared at M2-11 (issue #23), where the reading
//! `Fingerprint` enters the memo key alongside the argument.
//!
//! The merge is the declared construction merge: idempotent, because
//! hash-consing is the Bool choice (A5, C7, L3) - writing one set
//! twice merges onto the same node, and the writing multiplicity is
//! not a reading of the stored form. The non-idempotent merge of the
//! weighted instance is the ADD/MTBDD horizon (M5-4), declared here
//! and delivered there.
//!
//! The filter resolves its verdict at the value level of the axis key
//! (specification section 4) and applies it at the presence level; a
//! path that crossed the axis without mentioning it is expanded there
//! first (T-EXPAND). The lookup walks seek, extract, stop
//! (specification section 6.3): the inherited channel rebuilds the
//! structure above the axis, the synthesized channel carries the
//! fragment of the readings - the flat instance of the second-order
//! DD fragment of D1, its DD nesting arriving with the multi-axis
//! transductions - and the graft is the annotation of the
//! continuations below the axis, the dual coding of specification
//! section 8. The missing key annotates `None`, the default payload
//! of the result pool: the absent edge stays absorbable and
//! collapsable (open question 3). The relabel is the key-level map:
//! a bijective renaming of the arc keys of one level.
//!
//! The arcs of the resolved forms are runs of the storage port
//! (M2-11, issue #23): the helpers read them through the run API,
//! the rebuilt forms cross back at the intern seams.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Debug;

use crate::interface::{Anchor, ArcRun, Controller, Form, Level, NodeId, Pool};

/// The anchor of the transduction writings: every form the
/// transductions intern lands at one fixed anchor, so the unique
/// table shares the corpus nodes and the handles stay comparable.
pub const ANCHOR: Anchor = Anchor(0);

/// One key of the map axis: its presence level (`k?`), the spellings
/// of the present and absent edges, its value level (`val`) and the
/// declared value universe, in canonical order.
#[derive(Clone)]
pub struct MapKeyAxis<Key> {
    /// Presence level of the key.
    pub presence: Level,
    /// Spelling of the present edge.
    pub present: Key,
    /// Spelling of the absent edge.
    pub absent: Key,
    /// Value level of the key.
    pub value: Level,
    /// The value universe, in the declared (canonical) order.
    pub values: Vec<Key>,
}

/// The map axis of the corpus encoding: the keys in swept order, each
/// with its presence and value level. A level of the axis that a path
/// does not mention reads free.
#[derive(Clone)]
pub struct MapAxis<Key> {
    entries: Vec<MapKeyAxis<Key>>,
    positions: BTreeMap<Level, (usize, bool)>,
}

impl<Key: Ord + Clone> MapAxis<Key> {
    /// Declares the axis: the entries in swept order, their levels
    /// distinct, their universes nonempty, their edge spellings
    /// distinct.
    pub fn new(entries: Vec<MapKeyAxis<Key>>) -> Self {
        let mut positions = BTreeMap::new();
        for (index, entry) in entries.iter().enumerate() {
            assert!(
                !entry.values.is_empty(),
                "the value universe of a key is nonempty"
            );
            assert!(entry.present != entry.absent, "the edge spellings differ");
            for level in [entry.presence, entry.value] {
                assert!(
                    positions
                        .insert(level, (index, level == entry.value))
                        .is_none(),
                    "the levels of the axis are distinct"
                );
            }
        }
        MapAxis { entries, positions }
    }

    /// The number of keys of the axis.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the axis holds no key.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The declared entries, in swept order.
    pub fn entries(&self) -> &[MapKeyAxis<Key>] {
        &self.entries
    }

    /// The entry of `index`, in swept order.
    pub fn entry(&self, index: usize) -> &MapKeyAxis<Key> {
        &self.entries[index]
    }

    /// The position of `level`: the key index and whether the level is
    /// the value level of that key.
    pub fn position(&self, level: &Level) -> Option<(usize, bool)> {
        self.positions.get(level).copied()
    }
}

/// The query semiring of the fold (specification section 5, A5): the
/// declared reading the fold aggregates over. `base` weighs a
/// terminal (T-TERM), `combine` aggregates the edges of a node in the
/// axis order (T-NODE), `expand` weighs a level crossed without
/// mention (A4: the cardinality of the crossed universe enters).
pub trait Semiring: Send + Sync {
    /// Weight of the fold.
    type Weight: Clone + PartialEq + Debug;
    /// Payload of the terminals of the pool.
    type Payload;

    /// The weight of a terminal.
    fn base(&self, payload: &Self::Payload) -> Self::Weight;

    /// The aggregation of the edge weights, in the axis order.
    fn combine(&self, weights: &[Self::Weight]) -> Self::Weight;

    /// The weight of a level crossed without mention.
    fn expand(&self, factor: u64, weight: &Self::Weight) -> Self::Weight;
}

/// The counting semiring (N, +, x) of specification section 5: the
/// payload is the Bool acceptance, the base of the accepted terminal
/// is one, the aggregation is the sum.
pub struct Counting;

impl Semiring for Counting {
    type Weight = u64;
    type Payload = bool;

    fn base(&self, payload: &bool) -> u64 {
        u64::from(*payload)
    }

    fn combine(&self, weights: &[u64]) -> u64 {
        weights.iter().sum()
    }

    fn expand(&self, factor: u64, weight: &u64) -> u64 {
        factor * weight
    }
}

/// The existence semiring (Bool, or, and) of specification section 5:
/// the base of the accepted terminal is true, the aggregation is the
/// disjunction.
pub struct Existence;

impl Semiring for Existence {
    type Weight = bool;
    type Payload = bool;

    fn base(&self, payload: &bool) -> bool {
        *payload
    }

    fn combine(&self, weights: &[bool]) -> bool {
        weights.iter().copied().any(|weight| weight)
    }

    fn expand(&self, _factor: u64, weight: &bool) -> bool {
        *weight
    }
}

/// The edge kinds of the presence-value encoding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ArcKind {
    Present,
    Absent,
    Value,
}

/// The fold of `root` over the query semiring (T-TERM, T-NODE, A4):
/// the weight of the denoted set under the declared reading. The
/// levels the swept paths do not mention contribute their free
/// factors, so the fold reads the universe, not the spelling (L2).
pub fn fold<P, C, S>(
    pool: &P,
    controller: &C,
    semiring: &S,
    axis: &MapAxis<P::Key>,
    root: NodeId,
) -> S::Weight
where
    P: Pool,
    C: Controller<Key = P::Key, Payload = P::Payload>,
    S: Semiring<Payload = P::Payload>,
    P::Key: Ord + Clone,
{
    let mut context = FoldContext {
        pool,
        controller,
        semiring,
        axis,
        memo: HashMap::new(),
    };
    let form = pool
        .resolve(root)
        .expect("the pool resolves interned nodes");
    match form {
        Form::Terminal(payload) => {
            let mut weight = semiring.base(&payload);
            context.expand_free(&mut weight, 0, axis.len());
            weight
        }
        Form::Node { level, .. } => {
            let (index, _) = axis
                .position(&level)
                .expect("the axis covers the folded levels");
            let mut weight = context.node_weight(root);
            context.expand_free(&mut weight, 0, index);
            weight
        }
    }
}

/// The counting fold over (N, +, x): the cardinality of the denoted
/// set, the free universes included.
pub fn count<P, C>(pool: &P, controller: &C, axis: &MapAxis<P::Key>, root: NodeId) -> u64
where
    P: Pool<Payload = bool>,
    C: Controller<Key = P::Key, Payload = bool>,
    P::Key: Ord + Clone,
{
    fold(pool, controller, &Counting, axis, root)
}

/// The existence fold over (Bool, or, and): whether the denoted set
/// holds an accepted path.
pub fn exists<P, C>(pool: &P, controller: &C, axis: &MapAxis<P::Key>, root: NodeId) -> bool
where
    P: Pool<Payload = bool>,
    C: Controller<Key = P::Key, Payload = bool>,
    P::Key: Ord + Clone,
{
    fold(pool, controller, &Existence, axis, root)
}

/// The fold state: the transient memo, keyed on the node (the
/// operation owns its table, L3).
struct FoldContext<'a, P: Pool, C: Controller, S: Semiring> {
    pool: &'a P,
    controller: &'a C,
    semiring: &'a S,
    axis: &'a MapAxis<P::Key>,
    memo: HashMap<NodeId, S::Weight>,
}

impl<P: Pool, C: Controller<Key = P::Key, Payload = P::Payload>, S: Semiring<Payload = P::Payload>>
    FoldContext<'_, P, C, S>
where
    P::Key: Ord + Clone,
{
    /// The weight of a non-terminal node: the aggregation of its
    /// edges over the level universe, memoized on the node.
    fn node_weight(&mut self, node: NodeId) -> S::Weight {
        if let Some(weight) = self.memo.get(&node) {
            return weight.clone();
        }
        let form = self
            .pool
            .resolve(node)
            .expect("the pool resolves interned nodes");
        let Form::Node { level, arcs } = form else {
            unreachable!("the fold visits terminals from their parent edge")
        };
        let (index, is_value) = self
            .axis
            .position(&level)
            .expect("the axis covers the folded levels");
        let entry = self.axis.entry(index);
        let weights: Vec<S::Weight> = if is_value {
            entry
                .values
                .iter()
                .map(|value| self.edge_weight(index, ArcKind::Value, value, &arcs))
                .collect()
        } else {
            vec![
                self.edge_weight(index, ArcKind::Present, &entry.present, &arcs),
                self.edge_weight(index, ArcKind::Absent, &entry.absent, &arcs),
            ]
        };
        let weight = self.semiring.combine(&weights);
        self.memo.insert(node, weight.clone());
        weight
    }

    /// The weight of one edge of the node at `index`: the child fold
    /// scaled by the crossed levels, or the default continuation when
    /// the edge is missing.
    fn edge_weight(
        &mut self,
        index: usize,
        kind: ArcKind,
        key: &P::Key,
        arcs: &ArcRun<P::Key>,
    ) -> S::Weight {
        match arcs.get(key) {
            Some(child) => match self
                .pool
                .resolve(*child)
                .expect("the pool resolves interned nodes")
            {
                Form::Terminal(payload) => {
                    let factor = match kind {
                        ArcKind::Present => self.axis.entry(index).values.len() as u64,
                        ArcKind::Absent | ArcKind::Value => 1,
                    };
                    let mut weight = self.semiring.expand(factor, &self.semiring.base(&payload));
                    self.expand_free(&mut weight, index + 1, self.axis.len());
                    weight
                }
                Form::Node { level, .. } => {
                    let (child_index, child_is_value) = self
                        .axis
                        .position(&level)
                        .expect("the axis covers the folded levels");
                    let factor = match kind {
                        ArcKind::Present if child_is_value && child_index == index => 1,
                        ArcKind::Present => self.axis.entry(index).values.len() as u64,
                        ArcKind::Absent | ArcKind::Value => 1,
                    };
                    let mut weight = self.node_weight(*child);
                    weight = self.semiring.expand(factor, &weight);
                    self.expand_free(&mut weight, index + 1, child_index);
                    weight
                }
            },
            None => {
                let mut weight = self.semiring.base(&self.controller.default_payload());
                self.expand_free(&mut weight, index + 1, self.axis.len());
                weight
            }
        }
    }

    /// The free factors of the keys in `[from, to)`: `1 + |Val|` per
    /// key, the map universe of the schema (A4).
    fn expand_free(&self, weight: &mut S::Weight, from: usize, to: usize) {
        for index in from..to {
            let factor = 1 + self.axis.entry(index).values.len() as u64;
            *weight = self.semiring.expand(factor, weight);
        }
    }
}

/// The declared construction merge (A5, C7, L3): the union of the two
/// denoted sets, written back into the pool. Idempotent by
/// hash-consing - the Bool choice: `merge(d, d)` is `d` itself, and
/// the writing multiplicity is not a reading of the stored form. The
/// operands sit at the positions the paths reached; a deeper operand
/// reads free over the levels it crossed, which the pool re-collapses
/// when the wrapper is uniform.
pub fn merge<P, C>(
    pool: &mut P,
    controller: &C,
    axis: &MapAxis<P::Key>,
    left: NodeId,
    right: NodeId,
) -> NodeId
where
    P: Pool,
    C: Controller<Key = P::Key, Payload = P::Payload>,
    P::Key: Ord + Clone,
    P::Payload: PartialEq + Debug,
{
    let mut context = MergeContext {
        pool,
        controller,
        axis,
        memo: HashMap::new(),
    };
    context.merge_pair(left, right)
}

/// The merge state: the transient memo, keyed on the unordered node
/// pair (the operation owns its table, L3).
struct MergeContext<'a, P: Pool, C: Controller> {
    pool: &'a mut P,
    controller: &'a C,
    axis: &'a MapAxis<P::Key>,
    memo: HashMap<(NodeId, NodeId), NodeId>,
}

impl<P: Pool, C: Controller<Key = P::Key, Payload = P::Payload>> MergeContext<'_, P, C>
where
    P::Key: Ord + Clone,
    P::Payload: PartialEq + Debug,
{
    /// The union of two nodes, memoized on the unordered pair.
    fn merge_pair(&mut self, left: NodeId, right: NodeId) -> NodeId {
        if left == right {
            return left;
        }
        let key = if left.0 <= right.0 {
            (left, right)
        } else {
            (right, left)
        };
        if let Some(node) = self.memo.get(&key) {
            return *node;
        }
        let merged = self.merge_pair_uncached(key.0, key.1);
        self.memo.insert(key, merged);
        merged
    }

    fn merge_pair_uncached(&mut self, left: NodeId, right: NodeId) -> NodeId {
        let default = self.controller.default_payload();
        let form_left = self
            .pool
            .resolve(left)
            .expect("the pool resolves interned nodes");
        let form_right = self
            .pool
            .resolve(right)
            .expect("the pool resolves interned nodes");
        match (form_left, form_right) {
            (Form::Terminal(payload), Form::Terminal(other)) => {
                if payload == default {
                    right
                } else if other == default {
                    left
                } else {
                    assert_eq!(
                        payload, other,
                        "the Bool merge is the declared choice; the payload-carried merge lands \
                         with the weighted instance (M5-4)"
                    );
                    left
                }
            }
            (Form::Terminal(payload), Form::Node { .. }) => {
                if payload == default {
                    right
                } else {
                    left
                }
            }
            (Form::Node { .. }, Form::Terminal(payload)) => {
                if payload == default {
                    left
                } else {
                    right
                }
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
                let position_left = self
                    .axis
                    .position(&level_left)
                    .expect("the axis covers the merged levels");
                let position_right = self
                    .axis
                    .position(&level_right)
                    .expect("the axis covers the merged levels");
                if position_left == position_right {
                    self.merge_same_level(level_left, &arcs_left, &arcs_right)
                } else if position_left < position_right {
                    self.merge_across(level_left, position_left, &arcs_left, right)
                } else {
                    self.merge_across(level_right, position_right, &arcs_right, left)
                }
            }
        }
    }

    /// Both operands at one level: the arcs union pointwise, an edge
    /// of one side only is kept, an edge of neither is dead.
    fn merge_same_level(
        &mut self,
        level: Level,
        left: &ArcRun<P::Key>,
        right: &ArcRun<P::Key>,
    ) -> NodeId {
        let mut merged: BTreeMap<P::Key, NodeId> = BTreeMap::new();
        for (key, target) in left {
            let combined = match right.get(key) {
                Some(other) => self.merge_pair(*target, *other),
                None => *target,
            };
            merged.insert(key.clone(), combined);
        }
        for (key, target) in right {
            if !merged.contains_key(key) {
                merged.insert(key.clone(), *target);
            }
        }
        self.pool.intern(
            ANCHOR,
            Form::Node {
                level,
                arcs: merged.into(),
            },
        )
    }

    /// The shallow operand at its level, the deep operand free over
    /// the levels it crossed: the deep node unions under every edge
    /// of the shallow level's universe, a missing edge reading the
    /// deep set alone.
    fn merge_across(
        &mut self,
        level: Level,
        position: (usize, bool),
        shallow: &ArcRun<P::Key>,
        deep: NodeId,
    ) -> NodeId {
        let (index, is_value) = position;
        let mut merged: BTreeMap<P::Key, NodeId> = BTreeMap::new();
        if is_value {
            for value in &self.axis.entry(index).values {
                let target = match shallow.get(value) {
                    Some(child) => self.merge_pair(*child, deep),
                    None => deep,
                };
                merged.insert(value.clone(), target);
            }
        } else {
            let entry = self.axis.entry(index);
            let present = match shallow.get(&entry.present) {
                Some(child) => self.merge_pair(*child, deep),
                None => deep,
            };
            let absent = match shallow.get(&entry.absent) {
                Some(child) => self.merge_pair(*child, deep),
                None => deep,
            };
            merged.insert(entry.present.clone(), present);
            merged.insert(entry.absent.clone(), absent);
        }
        self.pool.intern(
            ANCHOR,
            Form::Node {
                level,
                arcs: merged.into(),
            },
        )
    }
}

/// The filter (specification section 4): the verdict is resolved at
/// the value level of the axis key - `accepted` over the value
/// universe, the absent edge kept only under `accept_absent` - and
/// applied at the presence level. A path that crossed the axis
/// without mentioning it is expanded there first (T-EXPAND): the
/// continuation survives under every accepted value, and under the
/// absent edge when accepted. Everything dead collapses back through
/// the pool chain.
pub fn filter<P, C>(
    pool: &mut P,
    controller: &C,
    axis: &MapAxis<P::Key>,
    key: usize,
    accepted: &[P::Key],
    accept_absent: bool,
    root: NodeId,
) -> NodeId
where
    P: Pool,
    C: Controller<Key = P::Key, Payload = P::Payload>,
    P::Key: Ord + Clone,
    P::Payload: PartialEq,
{
    assert!(key < axis.len(), "the filtered key sits on the axis");
    let universe = &axis.entry(key).values;
    for value in accepted {
        assert!(
            universe.contains(value),
            "the verdict ranges over the axis value universe"
        );
    }
    let mut context = FilterContext {
        pool: &mut *pool,
        controller,
        axis,
        key,
        accepted: accepted.iter().cloned().collect(),
        accept_absent,
        memo: HashMap::new(),
    };
    match context.walk(root) {
        Some(node) => node,
        None => {
            // Everything died: the empty form at the axis presence
            // level, which the pool chain collapses to the default
            // terminal.
            let level = axis.entry(key).presence;
            pool.intern(
                ANCHOR,
                Form::Node {
                    level,
                    arcs: BTreeMap::new().into(),
                },
            )
        }
    }
}

/// The filter state.
struct FilterContext<'a, P: Pool, C: Controller> {
    pool: &'a mut P,
    controller: &'a C,
    axis: &'a MapAxis<P::Key>,
    key: usize,
    accepted: BTreeSet<P::Key>,
    accept_absent: bool,
    memo: HashMap<NodeId, Option<NodeId>>,
}

impl<P: Pool, C: Controller<Key = P::Key, Payload = P::Payload>> FilterContext<'_, P, C>
where
    P::Key: Ord + Clone,
    P::Payload: PartialEq,
{
    /// Whether a node is the dead continuation.
    fn is_dead(&self, node: NodeId) -> bool {
        matches!(
            &self.pool.resolve(node),
            Ok(Form::Terminal(payload)) if *payload == self.controller.default_payload()
        )
    }

    /// The accepted values, in the axis order.
    fn live_values(&self) -> Vec<P::Key> {
        self.axis
            .entry(self.key)
            .values
            .iter()
            .filter(|value| self.accepted.contains(*value))
            .cloned()
            .collect()
    }

    /// The filtered image of one node: `None` when everything below
    /// died.
    fn walk(&mut self, node: NodeId) -> Option<NodeId> {
        if let Some(seen) = self.memo.get(&node) {
            return *seen;
        }
        let form = self
            .pool
            .resolve(node)
            .expect("the pool resolves interned nodes");
        let result = match form {
            Form::Terminal(payload) => {
                if payload == self.controller.default_payload() {
                    None
                } else {
                    Some(self.expand_at_axis(node))
                }
            }
            Form::Node { level, arcs } => {
                let (index, is_value) = self
                    .axis
                    .position(&level)
                    .expect("the axis covers the filtered levels");
                if index < self.key {
                    let mut rebuilt: BTreeMap<P::Key, NodeId> = BTreeMap::new();
                    for (edge, child) in &arcs {
                        if let Some(new_child) = self.dispatch(*child) {
                            rebuilt.insert(edge.clone(), new_child);
                        }
                    }
                    if rebuilt.is_empty() {
                        None
                    } else {
                        Some(self.pool.intern(
                            ANCHOR,
                            Form::Node {
                                level,
                                arcs: rebuilt.into(),
                            },
                        ))
                    }
                } else if index == self.key {
                    if is_value {
                        self.filter_value(level, &arcs)
                    } else {
                        self.filter_presence(level, &arcs)
                    }
                } else {
                    Some(self.expand_at_axis(node))
                }
            }
        };
        self.memo.insert(node, result);
        result
    }

    /// The child of a rebuilt level above the axis: recursed when it
    /// sits at or above the axis, expanded when it crossed it free.
    fn dispatch(&mut self, child: NodeId) -> Option<NodeId> {
        if self.is_dead(child) {
            return None;
        }
        let form = self
            .pool
            .resolve(child)
            .expect("the pool resolves interned nodes");
        match form {
            Form::Terminal(_) => Some(self.expand_at_axis(child)),
            Form::Node { level, .. } => {
                let (index, _) = self
                    .axis
                    .position(&level)
                    .expect("the axis covers the filtered levels");
                if index <= self.key {
                    self.walk(child)
                } else {
                    Some(self.expand_at_axis(child))
                }
            }
        }
    }

    /// The axis presence level: the verdict applied. The present edge
    /// survives filtered at the value level, the absent edge only
    /// under `accept_absent`.
    fn filter_presence(&mut self, level: Level, arcs: &ArcRun<P::Key>) -> Option<NodeId> {
        let entry = self.axis.entry(self.key);
        let mut rebuilt: BTreeMap<P::Key, NodeId> = BTreeMap::new();
        if let Some(child) = arcs.get(&entry.present)
            && !self.is_dead(*child)
            && let Some(value_side) = self.filter_present_side(*child)
        {
            rebuilt.insert(entry.present.clone(), value_side);
        }
        if self.accept_absent
            && let Some(child) = arcs.get(&entry.absent)
            && !self.is_dead(*child)
        {
            rebuilt.insert(entry.absent.clone(), *child);
        }
        if rebuilt.is_empty() {
            None
        } else {
            Some(self.pool.intern(
                ANCHOR,
                Form::Node {
                    level,
                    arcs: rebuilt.into(),
                },
            ))
        }
    }

    /// The present side of the axis: the value level, explicit or
    /// collapsed over a deeper continuation (T-EXPAND).
    fn filter_present_side(&mut self, child: NodeId) -> Option<NodeId> {
        let form = self
            .pool
            .resolve(child)
            .expect("the pool resolves interned nodes");
        match form {
            Form::Terminal(payload) => {
                if payload == self.controller.default_payload() {
                    None
                } else {
                    self.expand_values_over(child)
                }
            }
            Form::Node { level, arcs } => {
                let (index, is_value) = self
                    .axis
                    .position(&level)
                    .expect("the axis covers the filtered levels");
                if index == self.key && is_value {
                    self.filter_value(level, &arcs)
                } else {
                    self.expand_values_over(child)
                }
            }
        }
    }

    /// The explicit value level of the axis: the accepted edges kept,
    /// their continuations referenced as they stand (the same pool,
    /// the levels below unchanged).
    fn filter_value(&mut self, level: Level, arcs: &ArcRun<P::Key>) -> Option<NodeId> {
        let mut rebuilt: BTreeMap<P::Key, NodeId> = BTreeMap::new();
        for (value, child) in arcs {
            if self.accepted.contains(value) && !self.is_dead(*child) {
                rebuilt.insert(value.clone(), *child);
            }
        }
        if rebuilt.is_empty() {
            None
        } else {
            Some(self.pool.intern(
                ANCHOR,
                Form::Node {
                    level,
                    arcs: rebuilt.into(),
                },
            ))
        }
    }

    /// T-EXPAND of a continuation that crossed the axis free: the axis
    /// presence level rebuilt, the continuation under every accepted
    /// value and under the absent edge when accepted.
    fn expand_at_axis(&mut self, continuation: NodeId) -> NodeId {
        let entry = self.axis.entry(self.key);
        let mut arcs: BTreeMap<P::Key, NodeId> = BTreeMap::new();
        if let Some(value_side) = self.expand_values_over(continuation) {
            arcs.insert(entry.present.clone(), value_side);
        }
        if self.accept_absent {
            arcs.insert(entry.absent.clone(), continuation);
        }
        self.pool.intern(
            ANCHOR,
            Form::Node {
                level: entry.presence,
                arcs: arcs.into(),
            },
        )
    }

    /// The value level expanded over the accepted values, the
    /// continuation referenced under each of them.
    fn expand_values_over(&mut self, continuation: NodeId) -> Option<NodeId> {
        let live = self.live_values();
        if live.is_empty() {
            return None;
        }
        let level = self.axis.entry(self.key).value;
        let mut arcs: BTreeMap<P::Key, NodeId> = BTreeMap::new();
        for value in live {
            arcs.insert(value, continuation);
        }
        Some(self.pool.intern(
            ANCHOR,
            Form::Node {
                level,
                arcs: arcs.into(),
            },
        ))
    }
}

/// The synthesized attribute of the lookup (specification section
/// 6.3): the readings the looked-up key may take below the current
/// point - the flat set of possible values, `absent` when the
/// missing-key case occurs. This is the flat instance of the
/// second-order DD fragment of D1; its DD nesting arrives with the
/// multi-axis transductions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fragment<Key> {
    /// The absent reading occurs (the `None` terminal of the result).
    pub absent: bool,
    /// The values that occur.
    pub values: BTreeSet<Key>,
}

impl<Key: Ord + Clone> Fragment<Key> {
    /// The aggregation of the fragments below one point (phi-aggr).
    pub fn union(&mut self, other: &Fragment<Key>) {
        self.absent |= other.absent;
        for value in &other.values {
            self.values.insert(value.clone());
        }
    }
}

/// The lookup (specification section 6.3, the Spec-tau of the
/// operation: each map of the input receives its reading of `key`):
/// seek above the axis - the inherited channel rebuilds, the
/// fragments aggregate - extract at the axis - the graft annotates
/// the continuations with their readings - stop below, and expand
/// first the paths that crossed the axis free (T-EXPAND). The result
/// lives in the output pool, whose payload is the reading: `Some(v)`
/// under the value `v`, `None` on the absent edge, the default
/// algebra of the result (open question 3), so the absent edge stays
/// absorbable and collapsable there.
///
/// The input must denote a live corpus: the empty corpus has no
/// functional reading on the `Option` pool, and the caller checks
/// liveness (the known limitation of M2-7).
pub fn lookup<P, Q, C>(
    input: &P,
    controller: &C,
    output: &mut Q,
    axis: &MapAxis<P::Key>,
    key: usize,
    root: NodeId,
) -> (NodeId, Fragment<P::Key>)
where
    P: Pool,
    C: Controller<Key = P::Key, Payload = P::Payload>,
    Q: Pool<Key = P::Key, Payload = Option<P::Key>>,
    P::Key: Ord + Clone + Default,
    P::Payload: PartialEq,
{
    assert!(key < axis.len(), "the looked-up key sits on the axis");
    let mut context = LookupContext {
        input,
        controller,
        output,
        axis,
        key,
        walk_memo: HashMap::new(),
        annotate_memo: BTreeMap::new(),
        terminals: BTreeMap::new(),
    };
    let (rebuilt, fragment) = context.walk(root).expect(
        "the lookup reads a live corpus: the empty corpus has no functional reading on \
         the Option pool (the caller checks liveness, M2-7 known limitation)",
    );
    (rebuilt, fragment)
}

/// One walked node: the rebuilt node and its synthesized fragment.
type WalkMemoEntry<Key> = Option<(NodeId, Fragment<Key>)>;

/// The lookup state: the walk memo, the per-payload annotation memos
/// and the output terminals.
struct LookupContext<'a, P: Pool, Q: Pool, C: Controller> {
    input: &'a P,
    controller: &'a C,
    output: &'a mut Q,
    axis: &'a MapAxis<P::Key>,
    key: usize,
    walk_memo: HashMap<NodeId, WalkMemoEntry<P::Key>>,
    annotate_memo: BTreeMap<(NodeId, Option<P::Key>), Option<NodeId>>,
    terminals: BTreeMap<Option<P::Key>, NodeId>,
}

impl<P, Q, C> LookupContext<'_, P, Q, C>
where
    P: Pool,
    Q: Pool<Key = P::Key, Payload = Option<P::Key>>,
    C: Controller<Key = P::Key, Payload = P::Payload>,
    P::Key: Ord + Clone + Default,
    P::Payload: PartialEq,
{
    /// The output terminal of a reading.
    fn terminal(&mut self, payload: &Option<P::Key>) -> NodeId {
        if let Some(node) = self.terminals.get(payload) {
            return *node;
        }
        let node = self.output.intern(ANCHOR, Form::Terminal(payload.clone()));
        self.terminals.insert(payload.clone(), node);
        node
    }

    /// Whether an input node is the dead continuation.
    fn is_dead(&self, node: NodeId) -> bool {
        matches!(
            &self.input.resolve(node),
            Ok(Form::Terminal(payload)) if *payload == self.controller.default_payload()
        )
    }

    /// One point of the walk: the rebuilt continuation and the
    /// fragment below it, `None` when everything below died.
    fn walk(&mut self, node: NodeId) -> Option<(NodeId, Fragment<P::Key>)> {
        if let Some(seen) = self.walk_memo.get(&node) {
            return seen.clone();
        }
        let form = self
            .input
            .resolve(node)
            .expect("the pool resolves interned nodes");
        let result = match form {
            Form::Terminal(payload) => {
                if payload == self.controller.default_payload() {
                    None
                } else {
                    Some(self.expand_at_axis(node))
                }
            }
            Form::Node { level, arcs } => {
                let (index, is_value) = self
                    .axis
                    .position(&level)
                    .expect("the axis covers the looked-up levels");
                if index < self.key {
                    let mut rebuilt: BTreeMap<P::Key, NodeId> = BTreeMap::new();
                    let mut fragment = Fragment::default();
                    for (edge, child) in &arcs {
                        if let Some((new_child, child_fragment)) = self.dispatch(*child) {
                            rebuilt.insert(edge.clone(), new_child);
                            fragment.union(&child_fragment);
                        }
                    }
                    if rebuilt.is_empty() {
                        None
                    } else {
                        let rebuilt = self.output.intern(
                            ANCHOR,
                            Form::Node {
                                level,
                                arcs: rebuilt.into(),
                            },
                        );
                        Some((rebuilt, fragment))
                    }
                } else if index == self.key {
                    if is_value {
                        self.extract_value(level, &arcs)
                    } else {
                        self.extract_presence(level, &arcs)
                    }
                } else {
                    Some(self.expand_at_axis(node))
                }
            }
        };
        self.walk_memo.insert(node, result.clone());
        result
    }

    /// The child of a rebuilt level above the axis.
    fn dispatch(&mut self, child: NodeId) -> Option<(NodeId, Fragment<P::Key>)> {
        if self.is_dead(child) {
            return None;
        }
        let form = self
            .input
            .resolve(child)
            .expect("the pool resolves interned nodes");
        match form {
            Form::Terminal(_) => Some(self.expand_at_axis(child)),
            Form::Node { level, .. } => {
                let (index, _) = self
                    .axis
                    .position(&level)
                    .expect("the axis covers the looked-up levels");
                if index <= self.key {
                    self.walk(child)
                } else {
                    Some(self.expand_at_axis(child))
                }
            }
        }
    }

    /// The axis presence level: the present side grafted per value,
    /// the absent side annotated `None`.
    fn extract_presence(
        &mut self,
        level: Level,
        arcs: &ArcRun<P::Key>,
    ) -> Option<(NodeId, Fragment<P::Key>)> {
        let entry = self.axis.entry(self.key);
        let mut rebuilt: BTreeMap<P::Key, NodeId> = BTreeMap::new();
        let mut fragment = Fragment::default();
        if let Some(child) = arcs.get(&entry.present)
            && !self.is_dead(*child)
            && let Some((value_side, present_fragment)) = self.extract_present_side(*child)
        {
            rebuilt.insert(entry.present.clone(), value_side);
            fragment.union(&present_fragment);
        }
        if let Some(child) = arcs.get(&entry.absent)
            && !self.is_dead(*child)
            && let Some(absent_side) = self.annotate(&None, *child)
        {
            rebuilt.insert(entry.absent.clone(), absent_side);
            fragment.absent = true;
        }
        if rebuilt.is_empty() {
            None
        } else {
            let rebuilt = self.output.intern(
                ANCHOR,
                Form::Node {
                    level,
                    arcs: rebuilt.into(),
                },
            );
            Some((rebuilt, fragment))
        }
    }

    /// The present side of the axis: the value level, explicit or
    /// collapsed over the continuation (T-EXPAND), the graft per
    /// value (the annotation of the continuation with its reading).
    fn extract_present_side(&mut self, child: NodeId) -> Option<(NodeId, Fragment<P::Key>)> {
        let form = self
            .input
            .resolve(child)
            .expect("the pool resolves interned nodes");
        match form {
            Form::Terminal(payload) => {
                if payload == self.controller.default_payload() {
                    None
                } else {
                    self.expand_values(child)
                }
            }
            Form::Node { level, arcs } => {
                let (index, is_value) = self
                    .axis
                    .position(&level)
                    .expect("the axis covers the looked-up levels");
                if index == self.key && is_value {
                    self.extract_value(level, &arcs)
                } else {
                    self.expand_values(child)
                }
            }
        }
    }

    /// The explicit value level of the axis: the graft - each edge
    /// annotated with its reading, the fragment the edge values.
    fn extract_value(
        &mut self,
        level: Level,
        arcs: &ArcRun<P::Key>,
    ) -> Option<(NodeId, Fragment<P::Key>)> {
        let mut rebuilt: BTreeMap<P::Key, NodeId> = BTreeMap::new();
        let mut fragment = Fragment::default();
        for (value, continuation) in arcs {
            let payload = Some(value.clone());
            if let Some(annotated) = self.annotate(&payload, *continuation) {
                rebuilt.insert(value.clone(), annotated);
                fragment.values.insert(value.clone());
            }
        }
        if rebuilt.is_empty() {
            None
        } else {
            let rebuilt = self.output.intern(
                ANCHOR,
                Form::Node {
                    level,
                    arcs: rebuilt.into(),
                },
            );
            Some((rebuilt, fragment))
        }
    }

    /// T-EXPAND of a continuation that crossed the axis free: the
    /// axis rebuilt in the output, the continuation annotated per
    /// value and `None` on the absent edge.
    fn expand_at_axis(&mut self, continuation: NodeId) -> (NodeId, Fragment<P::Key>) {
        let entry = self.axis.entry(self.key);
        let mut rebuilt: BTreeMap<P::Key, NodeId> = BTreeMap::new();
        let mut fragment = Fragment::default();
        if let Some((value_side, present_fragment)) = self.expand_values(continuation) {
            rebuilt.insert(entry.present.clone(), value_side);
            fragment.union(&present_fragment);
        }
        let none = None;
        if let Some(absent_side) = self.annotate(&none, continuation) {
            rebuilt.insert(entry.absent.clone(), absent_side);
            fragment.absent = true;
        }
        let expanded = self.output.intern(
            ANCHOR,
            Form::Node {
                level: entry.presence,
                arcs: rebuilt.into(),
            },
        );
        (expanded, fragment)
    }

    /// The value level expanded over the universe, the continuation
    /// annotated per value.
    fn expand_values(&mut self, continuation: NodeId) -> Option<(NodeId, Fragment<P::Key>)> {
        let entry = self.axis.entry(self.key);
        let mut rebuilt: BTreeMap<P::Key, NodeId> = BTreeMap::new();
        let mut fragment = Fragment::default();
        for value in &entry.values {
            let payload = Some(value.clone());
            if let Some(annotated) = self.annotate(&payload, continuation) {
                rebuilt.insert(value.clone(), annotated);
                fragment.values.insert(value.clone());
            }
        }
        if rebuilt.is_empty() {
            None
        } else {
            let rebuilt = self.output.intern(
                ANCHOR,
                Form::Node {
                    level: entry.value,
                    arcs: rebuilt.into(),
                },
            );
            Some((rebuilt, fragment))
        }
    }

    /// The graft (specification section 8, the dual coding): the
    /// continuation copied into the output, every terminal annotated
    /// with `payload`, the dead paths dropped - they are not maps of
    /// the corpus and carry no reading.
    fn annotate(&mut self, payload: &Option<P::Key>, node: NodeId) -> Option<NodeId> {
        let memo_key = (node, payload.clone());
        if let Some(seen) = self.annotate_memo.get(&memo_key) {
            return *seen;
        }
        let form = self
            .input
            .resolve(node)
            .expect("the pool resolves interned nodes");
        let result = match form {
            Form::Terminal(terminal) => {
                if terminal == self.controller.default_payload() {
                    None
                } else {
                    Some(self.terminal(payload))
                }
            }
            Form::Node { level, arcs } => {
                let mut rebuilt: BTreeMap<P::Key, NodeId> = BTreeMap::new();
                for (edge, child) in &arcs {
                    if let Some(new_child) = self.annotate(payload, *child) {
                        rebuilt.insert(edge.clone(), new_child);
                    }
                }
                if rebuilt.is_empty() {
                    None
                } else {
                    Some(self.output.intern(
                        ANCHOR,
                        Form::Node {
                            level,
                            arcs: rebuilt.into(),
                        },
                    ))
                }
            }
        };
        self.annotate_memo.insert(memo_key, result);
        result
    }
}

/// The relabel (the key-level map): the arc keys of one level renamed
/// by the bijective `renames`, everything else rebuilt unchanged. The
/// declared levels strictly decrease along the paths, so the renamed
/// level occurs once per path and its children never hold it again.
/// A bijection of the keys preserves every cardinality: the fold is
/// invariant.
pub fn relabel<P>(
    pool: &mut P,
    axis: &MapAxis<P::Key>,
    level: Level,
    renames: &[(P::Key, P::Key)],
    root: NodeId,
) -> NodeId
where
    P: Pool,
    P::Key: Ord + Clone + Default,
{
    let entry = axis
        .entries()
        .iter()
        .find(|entry| entry.presence == level || entry.value == level)
        .expect("the relabeled level sits on the axis");
    let universe: Vec<&P::Key> = if entry.presence == level {
        vec![&entry.present, &entry.absent]
    } else {
        entry.values.iter().collect()
    };
    let mut sources = BTreeSet::new();
    for (from, to) in renames {
        assert!(sources.insert(from.clone()), "the renames are injective");
        assert!(
            universe.contains(&to),
            "the renames stay inside the level universe"
        );
    }
    let mut context = RelabelContext {
        pool,
        level,
        renames,
        memo: HashMap::new(),
    };
    context.walk(root)
}

/// The relabel state.
struct RelabelContext<'a, P: Pool> {
    pool: &'a mut P,
    level: Level,
    renames: &'a [(P::Key, P::Key)],
    memo: HashMap<NodeId, NodeId>,
}

impl<P: Pool> RelabelContext<'_, P>
where
    P::Key: Ord + Clone + Default,
{
    /// The image of one node: renamed at the target level, rebuilt
    /// with walked children elsewhere, terminals unchanged.
    fn walk(&mut self, node: NodeId) -> NodeId {
        if let Some(seen) = self.memo.get(&node) {
            return *seen;
        }
        let form = self
            .pool
            .resolve(node)
            .expect("the pool resolves interned nodes");
        let result = match form {
            Form::Terminal(_) => node,
            Form::Node { level, arcs } => {
                if level == self.level {
                    let mut rebuilt: BTreeMap<P::Key, NodeId> = BTreeMap::new();
                    for (key, child) in &arcs {
                        let renamed = match self.renames.iter().find(|(from, _)| from == key) {
                            Some((_, to)) => to.clone(),
                            None => key.clone(),
                        };
                        rebuilt.insert(renamed, *child);
                    }
                    self.pool.intern(
                        ANCHOR,
                        Form::Node {
                            level,
                            arcs: rebuilt.into(),
                        },
                    )
                } else {
                    let mut rebuilt: BTreeMap<P::Key, NodeId> = BTreeMap::new();
                    for (key, child) in &arcs {
                        rebuilt.insert(key.clone(), self.walk(*child));
                    }
                    self.pool.intern(
                        ANCHOR,
                        Form::Node {
                            level,
                            arcs: rebuilt.into(),
                        },
                    )
                }
            }
        };
        self.memo.insert(node, result);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::ANCHOR;
    use super::Fragment;
    use super::MapAxis;
    use super::MapKeyAxis;
    use crate::interface::Controller;
    use crate::interface::Fingerprint;
    use crate::interface::KeyAlgebra;
    use crate::interface::Pool;
    use crate::interface::{Anchor, Form, Handle, Level, NodeId, PoolError};
    use std::collections::{BTreeMap, HashMap};
    use std::fmt::Debug;

    /// A blind pool for the property tests: no reduction chain, the
    /// forms stored as submitted, so the properties pin the semantics
    /// of the transductions, not the reductions of `lisage-core`
    /// (those run in the per-statement bench suites).
    struct NaivePool<Payload: Clone + PartialEq + Eq + std::hash::Hash + Debug + Send + Sync> {
        nodes: Vec<Form<u8, Payload>>,
        unique: HashMap<Form<u8, Payload>, NodeId>,
    }

    impl<Payload: Clone + PartialEq + Eq + std::hash::Hash + Debug + Send + Sync> NaivePool<Payload> {
        fn new() -> Self {
            NaivePool {
                nodes: Vec::new(),
                unique: HashMap::new(),
            }
        }
    }

    impl<Payload: Clone + PartialEq + Eq + std::hash::Hash + Debug + Send + Sync> Pool
        for NaivePool<Payload>
    {
        type Key = u8;
        type Payload = Payload;

        fn controller_id(&self) -> crate::interface::ControllerId {
            crate::interface::ControllerId(0)
        }

        fn intern(&mut self, _anchor: Anchor, form: Form<u8, Payload>) -> NodeId {
            if let Some(node) = self.unique.get(&form) {
                return *node;
            }
            let node = NodeId(self.nodes.len() as u32);
            self.unique.insert(form.clone(), node);
            self.nodes.push(form);
            node
        }

        fn resolve(&self, node: NodeId) -> Result<Form<u8, Payload>, PoolError> {
            self.nodes
                .get(node.0 as usize)
                .cloned()
                .ok_or(PoolError::UnknownNode(node))
        }

        fn handle(&self, node: NodeId, anchor: Anchor) -> Handle {
            Handle {
                controller: crate::interface::ControllerId(0),
                anchor,
                node,
            }
        }

        fn node_count(&self) -> usize {
            self.nodes.len()
        }
    }

    /// Key algebra of the property axis: two keys per level, both
    /// kinds.
    struct TestKeys;

    impl KeyAlgebra for TestKeys {
        type Key = u8;

        fn normal_form(&self, key: &u8) -> u8 {
            *key
        }

        fn cardinality(&self, _level: Level) -> u64 {
            2
        }

        fn default(&self, _level: Level) -> u8 {
            0
        }
    }

    /// The corpus reading of the property tests.
    struct TestController {
        keys: TestKeys,
    }

    impl Controller for TestController {
        type Key = u8;
        type Payload = bool;
        type Argument = ();
        type Keys = TestKeys;

        fn fingerprint(&self) -> Fingerprint {
            Fingerprint::compose(true, true, false, None, 0, None)
        }

        fn keys(&self) -> &TestKeys {
            &self.keys
        }

        fn default_payload(&self) -> bool {
            false
        }
    }

    fn test_controller() -> TestController {
        TestController { keys: TestKeys }
    }

    /// The property axis: two keys, two values each - the universe of
    /// the specification's example S.
    fn test_axis() -> MapAxis<u8> {
        MapAxis::new(vec![
            MapKeyAxis {
                presence: Level(0),
                present: 1,
                absent: 0,
                value: Level(1),
                values: vec![0, 1],
            },
            MapKeyAxis {
                presence: Level(2),
                present: 1,
                absent: 0,
                value: Level(3),
                values: vec![0, 1],
            },
        ])
    }

    /// The single-map diagram of a total assignment: bottom-up, one
    /// presence and one value level per key.
    fn map_diagram(
        pool: &mut NaivePool<bool>,
        axis: &MapAxis<u8>,
        cells: &[(usize, u8)],
    ) -> NodeId {
        let mut child = pool.intern(ANCHOR, Form::Terminal(true));
        for (index, value) in cells.iter().rev() {
            let entry = axis.entry(*index);
            let value_node = pool.intern(
                ANCHOR,
                Form::Node {
                    level: entry.value,
                    arcs: BTreeMap::from([(*value, child)]).into(),
                },
            );
            child = pool.intern(
                ANCHOR,
                Form::Node {
                    level: entry.presence,
                    arcs: BTreeMap::from([(entry.present, value_node)]).into(),
                },
            );
        }
        child
    }

    /// The diagram of a map whose `absent_key` entry is absent.
    fn absent_diagram(
        pool: &mut NaivePool<bool>,
        axis: &MapAxis<u8>,
        absent_key: usize,
        cells: &[(usize, u8)],
    ) -> NodeId {
        let entry = axis.entry(absent_key);
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        let mut child = pool.intern(
            ANCHOR,
            Form::Node {
                level: entry.presence,
                arcs: BTreeMap::from([(entry.absent, top)]).into(),
            },
        );
        for (index, value) in cells.iter().rev() {
            let entry = axis.entry(*index);
            let value_node = pool.intern(
                ANCHOR,
                Form::Node {
                    level: entry.value,
                    arcs: BTreeMap::from([(*value, child)]).into(),
                },
            );
            child = pool.intern(
                ANCHOR,
                Form::Node {
                    level: entry.presence,
                    arcs: BTreeMap::from([(entry.present, value_node)]).into(),
                },
            );
        }
        child
    }

    /// The example S of specification section 6.4: {a=1, b=0; a=0,
    /// b=0}, the two maps merged - one explicited path through the
    /// collapsed a-level, yet two members.
    fn spec_s(pool: &mut NaivePool<bool>, axis: &MapAxis<u8>) -> NodeId {
        let controller = test_controller();
        let first = map_diagram(pool, axis, &[(0, 0), (1, 0)]);
        let second = map_diagram(pool, axis, &[(0, 1), (1, 0)]);
        super::merge(pool, &controller, axis, first, second)
    }

    /// The functional reading of a diagram: the payload the assignment
    /// reaches, `None` when the path breaks. The levels the structure
    /// collapsed past read free or present-implied, per their kind.
    fn reads(
        pool: &NaivePool<bool>,
        axis: &MapAxis<u8>,
        assignment: &[(usize, Option<u8>)],
        root: NodeId,
    ) -> Option<bool> {
        let mut node = root;
        for (index, choice) in assignment {
            let entry = axis.entry(*index);
            node = match pool
                .resolve(node)
                .expect("the pool resolves interned nodes")
            {
                Form::Terminal(payload) => return Some(payload),
                Form::Node { level, arcs } => {
                    if level == entry.presence {
                        let arc = match choice {
                            Some(_) => entry.present,
                            None => entry.absent,
                        };
                        let target = *arcs.get(&arc)?;
                        match choice {
                            Some(value) => match pool.resolve(target).expect("resolved") {
                                Form::Terminal(payload) => return Some(payload),
                                Form::Node { level, arcs } => {
                                    if level == entry.value {
                                        *arcs.get(value)?
                                    } else {
                                        target
                                    }
                                }
                            },
                            None => target,
                        }
                    } else if level == entry.value {
                        let value = (*choice)?;
                        *arcs.get(&value)?
                    } else {
                        // The key was crossed free: every reading accepted.
                        node
                    }
                }
            };
        }
        match pool.resolve(node).expect("resolved") {
            Form::Terminal(payload) => Some(payload),
            Form::Node { .. } => panic!("the assignment covered the whole axis"),
        }
    }

    #[test]
    fn the_axis_covers_its_levels() {
        let axis = test_axis();
        assert_eq!(axis.len(), 2);
        assert_eq!(axis.position(&Level(0)), Some((0, false)));
        assert_eq!(axis.position(&Level(1)), Some((0, true)));
        assert_eq!(axis.position(&Level(2)), Some((1, false)));
        assert_eq!(axis.position(&Level(3)), Some((1, true)));
        assert_eq!(axis.position(&Level(4)), None);
    }

    #[test]
    fn the_fold_reads_the_spec_example_s() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let s = spec_s(&mut pool, &axis);
        // One explicited path through the a-level, yet two members:
        // the a-value is free, its cardinality enters (A4).
        assert_eq!(super::count(&pool, &controller, &axis, s), 2);
        assert!(super::exists(&pool, &controller, &axis, s));
        // The fold is pure: a second call reads the same weight.
        assert_eq!(super::count(&pool, &controller, &axis, s), 2);
    }

    #[test]
    fn the_fold_reads_two_physical_spellings_alike() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        // The merged spelling keeps the a-value level explicit.
        let merged = spec_s(&mut pool, &axis);
        // The collapsed spelling jumps the a-value level: the free
        // factor replaces it.
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        let value_b = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(3),
                arcs: BTreeMap::from([(0u8, top)]).into(),
            },
        );
        let presence_b = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(2),
                arcs: BTreeMap::from([(1u8, value_b)]).into(),
            },
        );
        let collapsed = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(1u8, presence_b)]).into(),
            },
        );
        // Two physical spellings of one set, one weight: the fold
        // reads the universe, not the spelling (L2).
        assert_eq!(super::count(&pool, &controller, &axis, merged), 2);
        assert_eq!(super::count(&pool, &controller, &axis, collapsed), 2);
    }

    #[test]
    fn the_fold_counts_the_free_universe() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let accepting = pool.intern(ANCHOR, Form::Terminal(true));
        let rejecting = pool.intern(ANCHOR, Form::Terminal(false));
        // The accepting root: every key free, (1 + 2) x (1 + 2) maps.
        assert_eq!(super::count(&pool, &controller, &axis, accepting), 9);
        // The rejecting root: no map.
        assert_eq!(super::count(&pool, &controller, &axis, rejecting), 0);
        assert!(!super::exists(&pool, &controller, &axis, rejecting));
    }

    #[test]
    fn the_fold_applies_the_root_factor() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        // A diagram rooted at the b-presence level: the a-key sits
        // below the root and reads free - 1 + 2 maps of a.
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        let value_b = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(3),
                arcs: BTreeMap::from([(0u8, top)]).into(),
            },
        );
        let presence_b = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(2),
                arcs: BTreeMap::from([(1u8, value_b)]).into(),
            },
        );
        assert_eq!(super::count(&pool, &controller, &axis, presence_b), 3);
        assert!(super::exists(&pool, &controller, &axis, presence_b));
    }

    #[test]
    fn the_terminal_edges_carry_their_crossed_factors() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        // a present, everything below free: 2 x 3 maps.
        let a_present = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(1u8, top)]).into(),
            },
        );
        assert_eq!(super::count(&pool, &controller, &axis, a_present), 6);
        // a absent, b free: 3 maps.
        let a_absent = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(0u8, top)]).into(),
            },
        );
        assert_eq!(super::count(&pool, &controller, &axis, a_absent), 3);
        // a = 0, b free: 3 maps.
        let a_zero = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(1),
                arcs: BTreeMap::from([(0u8, top)]).into(),
            },
        );
        assert_eq!(super::count(&pool, &controller, &axis, a_zero), 3);
    }

    #[test]
    fn the_merge_memoizes_on_the_unordered_pair() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let first = map_diagram(&mut pool, &axis, &[(0, 0), (1, 0)]);
        let second = map_diagram(&mut pool, &axis, &[(0, 0), (1, 1)]);
        // Tier-1 mutation pin (ADR-0112): the memo key orders the pair
        // by raw id, so both argument orders must land on the same node.
        assert_eq!(
            super::merge(&mut pool, &controller, &axis, first, second),
            super::merge(&mut pool, &controller, &axis, second, first),
            "the merge memo is keyed on the unordered pair"
        );
    }

    #[test]
    fn the_merge_is_idempotent_and_additive_on_disjoints() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let first = map_diagram(&mut pool, &axis, &[(0, 0), (1, 0)]);
        let second = map_diagram(&mut pool, &axis, &[(0, 0), (1, 1)]);
        let again = map_diagram(&mut pool, &axis, &[(0, 0), (1, 0)]);
        // Hash-consing is the Bool choice: writing one set twice
        // merges onto the same node.
        assert_eq!(
            super::merge(&mut pool, &controller, &axis, first, again),
            first,
            "the construction merge is idempotent"
        );
        // Disjoint operands add: 1 + 1 = 2.
        let union = super::merge(&mut pool, &controller, &axis, first, second);
        assert_eq!(super::count(&pool, &controller, &axis, union), 2);
        assert_eq!(
            super::count(&pool, &controller, &axis, union),
            super::count(&pool, &controller, &axis, first)
                + super::count(&pool, &controller, &axis, second)
        );
        // Overlapping operands do not add: the multiplicity is not a
        // reading of the stored form.
        let overlap = super::merge(&mut pool, &controller, &axis, first, first);
        assert_eq!(super::count(&pool, &controller, &axis, overlap), 1);
        // The existential summary is homomorphic under the merge.
        let exists_first = super::exists(&pool, &controller, &axis, first);
        let exists_second = super::exists(&pool, &controller, &axis, second);
        assert_eq!(
            super::exists(&pool, &controller, &axis, union),
            exists_first || exists_second
        );
    }

    #[test]
    fn the_filter_reads_the_preimage() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let s = spec_s(&mut pool, &axis);
        // The verdict is resolved at the value level: both maps of S
        // hold b = 0.
        let kept = super::filter(&mut pool, &controller, &axis, 1, &[0], false, s);
        assert_eq!(super::count(&pool, &controller, &axis, kept), 2);
        assert_eq!(
            reads(&pool, &axis, &[(0, Some(0)), (1, Some(0))], kept),
            Some(true)
        );
        assert_eq!(
            reads(&pool, &axis, &[(0, Some(1)), (1, Some(0))], kept),
            Some(true)
        );
        // No map of S holds b = 1.
        let none = super::filter(&mut pool, &controller, &axis, 1, &[1], false, s);
        assert_eq!(super::count(&pool, &controller, &axis, none), 0);
        assert!(!super::exists(&pool, &controller, &axis, none));
        // The absent edge survives only under accept_absent.
        let partial = absent_diagram(&mut pool, &axis, 1, &[(0, 0)]);
        let without_absent = super::filter(&mut pool, &controller, &axis, 1, &[0], false, partial);
        assert_eq!(super::count(&pool, &controller, &axis, without_absent), 0);
        let with_absent = super::filter(&mut pool, &controller, &axis, 1, &[0], true, partial);
        assert_eq!(super::count(&pool, &controller, &axis, with_absent), 1);
        assert_eq!(
            reads(&pool, &axis, &[(0, Some(0)), (1, None)], with_absent),
            Some(true)
        );
    }

    #[test]
    fn the_filter_expands_the_crossed_axis() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        // The full universe crossed free: T-EXPAND at the axis, the
        // rest staying free - 3 x 1 = 3 maps with b = 0.
        let restricted = super::filter(&mut pool, &controller, &axis, 1, &[0], false, top);
        assert_eq!(super::count(&pool, &controller, &axis, restricted), 3);
        assert_eq!(
            reads(&pool, &axis, &[(0, Some(1)), (1, Some(0))], restricted),
            Some(true)
        );
        assert_eq!(
            reads(&pool, &axis, &[(0, Some(1)), (1, Some(1))], restricted),
            None
        );
        // With the absent edge accepted: 3 + 3 maps.
        let with_absent = super::filter(&mut pool, &controller, &axis, 1, &[0], true, top);
        assert_eq!(super::count(&pool, &controller, &axis, with_absent), 6);
        assert_eq!(
            reads(&pool, &axis, &[(0, None), (1, None)], with_absent),
            Some(true)
        );
    }

    #[test]
    fn the_lookup_is_functional_over_the_corpus() {
        let axis = test_axis();
        let mut input = NaivePool::new();
        let controller = test_controller();
        let s = spec_s(&mut input, &axis);
        let mut output = NaivePool::new();
        let (result, fragment) = super::lookup(&input, &controller, &mut output, &axis, 0, s);
        // The graft: each map receives its reading of the key.
        assert_eq!(
            reads_option(&output, &axis, &[(0, Some(0)), (1, Some(0))], result),
            Some(Some(0))
        );
        assert_eq!(
            reads_option(&output, &axis, &[(0, Some(1)), (1, Some(0))], result),
            Some(Some(1))
        );
        // The synthesized fragment: the values that occur.
        assert_eq!(
            fragment,
            Fragment {
                absent: false,
                values: [0, 1].into()
            }
        );
        // The second key of S: every map reads 0.
        let (result_b, fragment_b) = super::lookup(&input, &controller, &mut output, &axis, 1, s);
        assert_eq!(
            reads_option(&output, &axis, &[(0, Some(0)), (1, Some(0))], result_b),
            Some(Some(0))
        );
        assert_eq!(
            fragment_b,
            Fragment {
                absent: false,
                values: [0].into()
            }
        );
    }

    #[test]
    fn the_lookup_reads_none_on_the_missing_key() {
        let axis = test_axis();
        let mut input = NaivePool::new();
        let controller = test_controller();
        let partial = absent_diagram(&mut input, &axis, 1, &[(0, 0)]);
        let mut output = NaivePool::new();
        let (result, fragment) = super::lookup(&input, &controller, &mut output, &axis, 1, partial);
        assert_eq!(
            reads_option(&output, &axis, &[(0, Some(0)), (1, None)], result),
            Some(None),
            "the absent edge is annotated None, the default algebra of the result"
        );
        assert!(fragment.absent, "the fragment carries the missing-key case");
    }

    #[test]
    fn the_lookup_expands_the_crossed_axis() {
        let axis = test_axis();
        let mut input = NaivePool::new();
        let controller = test_controller();
        let top = input.intern(ANCHOR, Form::Terminal(true));
        let mut output = NaivePool::new();
        let (result, fragment) = super::lookup(&input, &controller, &mut output, &axis, 1, top);
        // The free axis: every reading occurs.
        assert_eq!(
            fragment,
            Fragment {
                absent: true,
                values: [0, 1].into()
            },
            "the crossed axis reads every value and the absent case"
        );
        assert_eq!(
            reads_option(&output, &axis, &[(0, Some(0)), (1, Some(1))], result),
            Some(Some(1))
        );
        assert_eq!(
            reads_option(&output, &axis, &[(0, Some(1)), (1, None)], result),
            Some(None)
        );
        assert_eq!(
            reads_option(&output, &axis, &[(0, None), (1, None)], result),
            Some(None)
        );
    }

    #[test]
    fn the_relabel_is_the_pointwise_image() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let first = map_diagram(&mut pool, &axis, &[(0, 0), (1, 0)]);
        // The a-value key 0 renamed to 1 at the a-value level: the
        // arc keys are the image, the children unchanged.
        let image = super::relabel(&mut pool, &axis, Level(1), &[(0u8, 1u8)], first);
        assert_eq!(
            super::count(&pool, &controller, &axis, image),
            super::count(&pool, &controller, &axis, first),
            "a bijection of the keys preserves the cardinality"
        );
        // The image reads the renamed keys: the old reading at a = 0
        // is the new reading at a = 1.
        assert_eq!(
            reads(&pool, &axis, &[(0, Some(0)), (1, Some(0))], image),
            None
        );
        assert_eq!(
            reads(&pool, &axis, &[(0, Some(1)), (1, Some(0))], image),
            Some(true)
        );
    }

    /// The functional reading of a lookup result: the annotated
    /// payload the assignment reaches.
    fn reads_option(
        pool: &NaivePool<Option<u8>>,
        axis: &MapAxis<u8>,
        assignment: &[(usize, Option<u8>)],
        root: NodeId,
    ) -> Option<Option<u8>> {
        let mut node = root;
        for (index, choice) in assignment {
            let entry = axis.entry(*index);
            node = match pool
                .resolve(node)
                .expect("the pool resolves interned nodes")
            {
                Form::Terminal(payload) => return Some(payload),
                Form::Node { level, arcs } => {
                    if level == entry.presence {
                        let arc = match choice {
                            Some(_) => entry.present,
                            None => entry.absent,
                        };
                        let target = *arcs.get(&arc)?;
                        match choice {
                            Some(value) => match pool.resolve(target).expect("resolved") {
                                Form::Terminal(payload) => return Some(payload),
                                Form::Node { level, arcs } => {
                                    if level == entry.value {
                                        *arcs.get(value)?
                                    } else {
                                        target
                                    }
                                }
                            },
                            None => target,
                        }
                    } else if level == entry.value {
                        let value = (*choice)?;
                        *arcs.get(&value)?
                    } else {
                        // The key was crossed free: every reading accepted.
                        node
                    }
                }
            };
        }
        match pool.resolve(node).expect("resolved") {
            Form::Terminal(payload) => Some(payload),
            Form::Node { .. } => panic!("the assignment covered the whole axis"),
        }
    }

    /// Tier-1 mutation pin (ADR-0112): an empty axis is empty, a
    /// populated one is not.
    #[test]
    fn the_axis_emptiness_pin() {
        assert!(MapAxis::<u8>::new(vec![]).is_empty());
        assert!(!test_axis().is_empty());
        assert_eq!(test_axis().len(), 2);
    }

    /// Tier-1 mutation pin (ADR-0112): the merge of terminals follows
    /// the default-payload rule on both argument orders, and a diagram
    /// merged with the dead terminal keeps the diagram.
    #[test]
    fn the_merge_terminal_rule_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let t = pool.intern(ANCHOR, Form::Terminal(true));
        let f = pool.intern(ANCHOR, Form::Terminal(false));
        // default_payload is false: the live terminal wins, either order.
        assert_eq!(super::merge(&mut pool, &controller, &axis, t, f), t);
        assert_eq!(super::merge(&mut pool, &controller, &axis, f, t), t);
        // A diagram merged with the dead terminal keeps the diagram.
        let diagram = map_diagram(&mut pool, &axis, &[(0, 0), (1, 0)]);
        assert_eq!(
            super::merge(&mut pool, &controller, &axis, diagram, f),
            diagram
        );
        assert_eq!(
            super::merge(&mut pool, &controller, &axis, f, diagram),
            diagram
        );
    }

    /// Tier-1 mutation pin (ADR-0112): the merge of roots at different
    /// levels descends the deeper side, on both argument orders.
    #[test]
    fn the_merge_across_levels_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let shallow = map_diagram(&mut pool, &axis, &[(1, 0)]); // root at presence level 2
        let deep = map_diagram(&mut pool, &axis, &[(0, 1), (1, 0)]); // root at level 0
        for union in [
            super::merge(&mut pool, &controller, &axis, shallow, deep),
            super::merge(&mut pool, &controller, &axis, deep, shallow),
        ] {
            assert_eq!(
                reads(&pool, &axis, &[(0, Some(1)), (1, Some(0))], union),
                Some(true)
            );
            assert_eq!(
                reads(&pool, &axis, &[(0, Some(0)), (1, Some(0))], union),
                Some(true)
            );
            assert_eq!(
                reads(&pool, &axis, &[(0, Some(1)), (1, Some(1))], union),
                None
            );
        }
    }

    /// Tier-1 mutation pin (ADR-0112): the fold counts a child sitting at
    /// the value level of ANOTHER key with that key's value count, not 1.
    #[test]
    fn the_fold_crossed_value_level_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        // b = 0 fixed at the value level of key 1, reached straight from
        // the presence level of key 0: the a-value stays free.
        let value_b = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(3),
                arcs: BTreeMap::from([(0u8, top)]).into(),
            },
        );
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(1u8, value_b)]).into(),
            },
        );
        // a free (2 values), b = 0: two maps.
        assert_eq!(super::count(&pool, &controller, &axis, root), 2);
    }

    /// Tier-1 mutation pin (ADR-0112): relabeling a level outside the
    /// axis is rejected; the entry lookup compares presence AND value.
    #[test]
    #[should_panic(expected = "the relabeled level sits on the axis")]
    fn the_relabel_off_axis_is_rejected() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let first = map_diagram(&mut pool, &axis, &[(0, 0), (1, 0)]);
        let _ = super::relabel(&mut pool, &axis, Level(4), &[(0u8, 1u8)], first);
    }

    /// Tier-1 mutation pin (ADR-0112): the lookup of a present key on
    /// the example S extracts the value side; the dead continuation
    /// reads nothing.
    #[test]
    fn the_lookup_extracts_the_present_side_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let mut out = NaivePool::new();
        let s = spec_s(&mut pool, &axis);
        let (root, fragment) = super::lookup(&pool, &controller, &mut out, &axis, 1, s);
        // b is fixed to 0 in both maps of S: the fragment carries only 0.
        assert_eq!(fragment.values, std::collections::BTreeSet::from([0u8]));
        assert!(!fragment.absent, "every map of S holds b");
        assert!(super::exists(&pool, &controller, &axis, root));
    }

    /// Tier-1 mutation pin (ADR-0112): the filter reads the dead
    /// terminal as the dead continuation - filtering to a value the
    /// diagram never holds yields the empty diagram.
    #[test]
    fn the_filter_dead_terminal_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        // One map with a = 0, b free (two readings).
        let root = map_diagram(&mut pool, &axis, &[(0, 0)]);
        let kept = super::filter(&mut pool, &controller, &axis, 0, &[0], false, root);
        assert_eq!(
            super::count(&pool, &controller, &axis, kept),
            3,
            "b stays free: absent, 0, 1"
        );
        // Filtering to a value the diagram never holds yields the dead
        // continuation: zero maps, not an error.
        let none = super::filter(&mut pool, &controller, &axis, 0, &[1], false, root);
        assert_eq!(super::count(&pool, &controller, &axis, none), 0);
        assert!(!super::exists(&pool, &controller, &axis, none));
    }

    /// Arc keys of a node form, for structural pins.
    fn arc_keys(pool: &NaivePool<bool>, node: NodeId) -> Vec<u8> {
        match pool.resolve(node).expect("resolved") {
            Form::Node { arcs, .. } => arcs.iter().map(|(key, _)| *key).collect(),
            Form::Terminal(_) => Vec::new(),
        }
    }

    /// Tier-1 mutation pin (ADR-0112): the filter drops dead edges -
    /// a dead value leaf and a dead present terminal both yield the
    /// empty form.
    #[test]
    fn the_filter_drops_dead_edges_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let dead = pool.intern(ANCHOR, Form::Terminal(false));
        let value_a = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(1),
                arcs: BTreeMap::from([(0u8, dead)]).into(),
            },
        );
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(1u8, value_a)]).into(),
            },
        );
        let kept = super::filter(&mut pool, &controller, &axis, 0, &[0], false, root);
        assert!(
            arc_keys(&pool, kept).is_empty(),
            "the dead value edge is dropped"
        );
        let root2 = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(1u8, dead)]).into(),
            },
        );
        let kept2 = super::filter(&mut pool, &controller, &axis, 0, &[0], false, root2);
        assert!(
            arc_keys(&pool, kept2).is_empty(),
            "the dead present side is dropped"
        );
    }

    /// Tier-1 mutation pin (ADR-0112): a present child sitting at the
    /// value level of ANOTHER key is expanded, not filtered - the
    /// `index == key && is_value` guard.
    #[test]
    fn the_filter_crossed_value_level_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        let value_b = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(3),
                arcs: BTreeMap::from([(0u8, top)]).into(),
            },
        );
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(1u8, value_b)]).into(),
            },
        );
        let kept = super::filter(&mut pool, &controller, &axis, 0, &[0], false, root);
        assert_eq!(
            super::count(&pool, &controller, &axis, kept),
            1,
            "the single map a=0, b=0 survives the a=0 filter"
        );
    }

    /// Tier-1 mutation pin (ADR-0112): the lookup reads a corpus whose
    /// present child is the dead terminal as no reading at all.
    #[test]
    #[should_panic(expected = "the lookup reads a live corpus")]
    fn the_lookup_of_a_dead_present_side_panics() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let mut out = NaivePool::new();
        let dead = pool.intern(ANCHOR, Form::Terminal(false));
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(1u8, dead)]).into(),
            },
        );
        let _ = super::lookup(&pool, &controller, &mut out, &axis, 0, root);
    }

    /// Tier-1 mutation pin (ADR-0112): the relabel universe of a value
    /// level is the value set, not the presence pair - renaming to a
    /// value outside {present, absent} is accepted.
    #[test]
    fn the_relabel_value_universe_pin() {
        let axis = MapAxis::new(vec![
            MapKeyAxis {
                presence: Level(0),
                present: 1,
                absent: 0,
                value: Level(1),
                values: vec![0, 1, 2],
            },
            MapKeyAxis {
                presence: Level(2),
                present: 1,
                absent: 0,
                value: Level(3),
                values: vec![0, 1],
            },
        ]);
        let mut pool = NaivePool::new();
        let first = map_diagram(&mut pool, &axis, &[(0, 0), (1, 0)]);
        // 2 is a value of the a-value level, not a presence key: accepted.
        let image = super::relabel(&mut pool, &axis, Level(1), &[(0u8, 2u8)], first);
        assert_eq!(
            reads(&pool, &axis, &[(0, Some(2)), (1, Some(0))], image),
            Some(true)
        );
    }

    /// Tier-1 mutation pin (ADR-0112): a diagram merged with a dead
    /// terminal keeps the diagram ONLY in the (Node, Terminal) branch -
    /// the terminal is interned last so its id orders after the node.
    #[test]
    fn the_merge_node_terminal_branch_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let diagram = map_diagram(&mut pool, &axis, &[(0, 0), (1, 0)]);
        let dead = pool.intern(ANCHOR, Form::Terminal(false)); // interned after: higher id
        assert_eq!(
            super::merge(&mut pool, &controller, &axis, diagram, dead),
            diagram,
            "(Node, Terminal(default)) keeps the node"
        );
        let live = pool.intern(ANCHOR, Form::Terminal(true)); // interned last
        assert_eq!(
            super::merge(&mut pool, &controller, &axis, diagram, live),
            live,
            "(Node, Terminal(live)) keeps the terminal"
        );
    }

    /// Tier-1 mutation pin (ADR-0112): a LIVE terminal on the present
    /// side survives the filter - only the dead one is dropped.
    #[test]
    fn the_filter_keeps_the_live_terminal_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let live = pool.intern(ANCHOR, Form::Terminal(true));
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(1u8, live)]).into(),
            },
        );
        let kept = super::filter(&mut pool, &controller, &axis, 0, &[0], false, root);
        assert_eq!(
            arc_keys(&pool, kept),
            vec![1],
            "the live present side survives"
        );
    }

    /// Tier-1 mutation pin (ADR-0112): the lookup of a dead child
    /// above the looked-up axis is no reading at all.
    #[test]
    #[should_panic(expected = "the lookup reads a live corpus")]
    fn the_lookup_of_a_dead_child_above_the_axis_panics() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let mut out = NaivePool::new();
        let dead = pool.intern(ANCHOR, Form::Terminal(false));
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(1u8, dead)]).into(),
            },
        );
        let _ = super::lookup(&pool, &controller, &mut out, &axis, 1, root);
    }

    /// Tier-1 mutation pin (ADR-0112): the lookup of a LIVE terminal on
    /// the present side reads the whole value universe, not nothing.
    #[test]
    fn the_lookup_of_a_live_terminal_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let mut out = NaivePool::new();
        let live = pool.intern(ANCHOR, Form::Terminal(true));
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(1u8, live)]).into(),
            },
        );
        let (_rebuilt, fragment) = super::lookup(&pool, &controller, &mut out, &axis, 0, root);
        assert_eq!(
            fragment.values,
            std::collections::BTreeSet::from([0u8, 1u8]),
            "a live terminal reads every value of the key"
        );
        assert!(!fragment.absent);
    }

    /// Tier-1 mutation pin (ADR-0112): the lookup present side at the
    /// value level of ANOTHER key is expanded, not extracted.
    #[test]
    fn the_lookup_crossed_value_level_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let mut out = NaivePool::new();
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        let value_b = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(3),
                arcs: BTreeMap::from([(0u8, top)]).into(),
            },
        );
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(1u8, value_b)]).into(),
            },
        );
        let (_rebuilt, fragment) = super::lookup(&pool, &controller, &mut out, &axis, 0, root);
        assert_eq!(
            fragment.values,
            std::collections::BTreeSet::from([0u8, 1u8]),
            "the crossed value level is expanded over the a-values"
        );
    }

    /// A semiring where the dead terminal weighs 1, so the free-factor
    /// range of a MISSING edge is observable (the counting semiring
    /// weighs the dead terminal 0 and hides it).
    struct UnitDead;

    impl super::Semiring for UnitDead {
        type Weight = u64;
        type Payload = bool;

        fn base(&self, _payload: &bool) -> u64 {
            1
        }

        fn combine(&self, weights: &[u64]) -> u64 {
            weights.iter().sum()
        }

        fn expand(&self, factor: u64, weight: &u64) -> u64 {
            factor * weight
        }
    }

    /// Tier-1 mutation pin (ADR-0112): a missing edge weighs the default
    /// continuation expanded over the free keys BELOW the node's index
    /// (`index + 1 .. len`), not from the node's own index.
    #[test]
    fn the_fold_missing_edge_free_range_pin() {
        let axis = test_axis();
        let mut pool = NaivePool::new();
        let controller = test_controller();
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        // a absent, b free; the present edge is missing.
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: BTreeMap::from([(0u8, top)]).into(),
            },
        );
        let weight = super::fold(&pool, &controller, &UnitDead, &axis, root);
        // missing present edge: 1 x (1+2) for the free b; absent edge: 1 x (1+2).
        assert_eq!(weight, 6);
    }
}
