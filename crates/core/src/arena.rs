//! Arena (M2-5, issue #17, amended at M2-11, issue #23): the
//! hash-consed pool implementing the `Pool` port - canonical storage
//! keyed on (controller, anchor, reduced form), the SOCLE reduction
//! chain executing at every node-form handle creation, children
//! before parents (ADR-0102, draft): R-fix at the seam on the
//! incoming edge, R-section through the designated group (the base
//! argument rising onto the incoming edge), R-absorb, R-transparent,
//! R-share at the unique table.
//!
//! Amended at M2-11 (issue #23, statement C5): the storage becomes
//! the two-plane pool - the `NodeId` split into tag bits, class bits
//! and index bits, one arena per class behind the object-safe
//! contract of `classes` (the exact degrees inline at the stride
//! `8·d + header`, ADR-0106 proposed), the unique table without form
//! clone (`unique`, MEM-14) and the shadow-plane level index. The
//! mark-and-sweep GC and the profiled compaction with its remap
//! (`biplan`) land in the next commit. The pool stays blind: the accumulated channel history
//! never enters storage, it lives on the edges, carried by the
//! caller. The section base of each node - the reading convention of
//! its stored form, a per-node structural datum like its level - is
//! remembered so a chain that lands on an existing node returns the
//! argument that node's form reads through; it is not a
//! channel-history term.
//!
//! The trace vocabulary of M2-9 is frozen (ten events, ADR-0104,
//! draft), so the gc narrates nothing: it returns its `StatsGc`.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;
use std::mem::size_of;

use lisage_algebra::class_bits::TERMINAL_CLASS;
use lisage_algebra::interface::{
    Anchor, ArcRun, Controller, ControllerId, CycleGroup, Form, Handle, KeyAlgebra, Level, NodeId,
    Pool, PoolError,
};
use lisage_algebra::reduction::{self, Reduced};

use crate::biplan::{IndexLevels, MetricsPool, Plan};
use crate::classes::{ClassArenaDyn, ClassMap, ClassMetrics, new_arena};
use crate::observer::{CoreEvent, Observer, ReductionRule};
use crate::unique::{TableUnique, hash_key};

/// Per-class arenas behind the object-safe contract (M2-11): exact
/// classes hold monomorphic inline entries, the terminal class and
/// the catch-all hold the `NodeEntry` with the full form.
type Arenas<C> =
    Vec<Option<Box<dyn ClassArenaDyn<<C as Controller>::Keys, <C as Controller>::Payload>>>>;

/// Arena: canonical, content-addressed storage of forms. One arena
/// per controller; the nominal `ControllerId` is data of the instance,
/// constant per pool and out of the hash-consing key.
/// The unique-table key: an anchor paired with its form.
type UniqueKey<C> = (
    Anchor,
    Form<<C as Controller>::Key, <C as Controller>::Payload>,
);

pub struct Arena<C: Controller> {
    /// Nominal identity of the owning controller.
    controller_id: ControllerId,
    /// The owning controller: its key algebra decides the canonical
    /// writings, its guards gate the chain.
    controller: C,
    /// Narration port (ADR-0103, decision 9): the pool never relies
    /// on it.
    observer: Box<dyn Observer>,
    /// Frozen class map (MEM-9): class bits + index bits of the
    /// `NodeId`, derived from the key algebra and frozen here.
    class_map: ClassMap,
    /// Per-class arenas, created lazily.
    arenas: Arenas<C>,
    /// Unique table (MEM-14, R-share): open addressing of
    /// `(hash, anchor, NodeId)` - the semantic form is compared
    /// through the stored entry, never cloned into the key.
    unique: TableUnique,
    /// Terminal singletons, keyed by payload only: the anchor does
    /// not enter terminal canonicity.
    terminals: HashMap<C::Payload, NodeId>,
    /// Section base of each node (R-section): the argument its stored
    /// form reads through, held by the sectioned nodes - `None` for
    /// terminals and for forms created without a designated group.
    /// A `BTreeMap`: the compaction remaps the held keys.
    bases: BTreeMap<NodeId, Option<C::Argument>>,
    /// Shadow-plane index: the live nodes of each level.
    index_levels: IndexLevels,
    /// Interning and GC counters.
    metrics: MetricsPool,
    /// Layout toggle (MEM-19): `true` = inline exact-class entries;
    /// `false` = every node in the catch-all class. Same node counts
    /// either way (C1): only the container differs. Set before any
    /// interning.
    layout_inline: bool,
}

impl<C: Controller> Arena<C>
where
    C::Keys: 'static,
    C::Payload: Clone + Eq + Hash + Debug + Send + Sync + 'static,
    C::Key: Clone + Eq + Hash + Ord + Debug + Send + Sync,
    C::Argument: Clone,
{
    /// New arena. The class map is derived from the controller's key
    /// algebra and frozen here; the default terminal (D_delta =
    /// D^def, statement A8) is interned first, `NodeId(0)`: the empty
    /// form of R-transparent collapses to it from the first creation
    /// on, and the chain's guards read it from the start.
    pub fn new(controller_id: ControllerId, controller: C, observer: Box<dyn Observer>) -> Self {
        let class_map = ClassMap::new(controller.keys(), controller.keys().sweep_levels());
        let arenas = (0..class_map.number_classes()).map(|_| None).collect();
        let mut arena = Arena {
            controller_id,
            controller,
            observer,
            class_map,
            arenas,
            unique: TableUnique::new(),
            terminals: HashMap::new(),
            bases: BTreeMap::new(),
            index_levels: IndexLevels::new(),
            metrics: MetricsPool::default(),
            layout_inline: true,
        };
        let payload = arena.controller.default_payload();
        let node = arena.intern_terminal(payload).0;
        debug_assert_eq!(node, NodeId(0), "the default terminal is interned first");
        arena
    }

    /// Owning controller.
    pub fn controller(&self) -> &C {
        &self.controller
    }

    /// The default terminal (D^def, designated payload): the target of
    /// the empty form and of every missing edge. Interned first, it is
    /// `NodeId(0)` by construction.
    pub fn default_terminal(&self) -> NodeId {
        NodeId(0)
    }

    /// Frozen class map of the pool (MEM-9).
    pub fn class_map(&self) -> ClassMap {
        self.class_map
    }

    /// Layout toggle (MEM-19): inline exact-class entries on?
    pub fn layout_inline(&self) -> bool {
        self.layout_inline
    }

    /// Layout toggle (MEM-19): move every node to the catch-all class
    /// (`false`) or back to the exact classes (`true`). Must be set
    /// before any interning: the node ids of the two layouts differ.
    pub fn set_layout_inline(&mut self, active: bool) {
        self.layout_inline = active;
    }

    /// Number of keys in the unique table (MEM-14).
    pub fn unique_len(&self) -> usize {
        self.unique.len()
    }

    /// Memory of the unique table in bytes (MEM-14).
    pub fn unique_bytes(&self) -> usize {
        self.unique.bytes()
    }

    /// Memory of the class arenas alone, in bytes (MEM-19: the
    /// structural counter, without the unique table and the shadow
    /// index).
    pub fn arenas_bytes(&self) -> usize {
        self.arenas
            .iter()
            .flatten()
            .map(|arena| arena.bytes())
            .sum()
    }

    /// Pool metrics: the interning counters and the GC counters.
    pub fn metrics(&self) -> MetricsPool {
        self.metrics
    }

    /// Number of live nodes (the allocated slots minus the
    /// tombstones).
    pub fn live(&self) -> usize {
        self.arenas
            .iter()
            .flatten()
            .map(|arena| arena.live_count() as usize)
            .sum()
    }

    /// Live, peak and slack per class (MEM-17): the instrument that
    /// fixes the boundary of the exact window.
    pub fn class_metrics(&self) -> Vec<ClassMetrics> {
        self.arenas
            .iter()
            .enumerate()
            .filter_map(|(class, arena)| arena.as_ref().map(|arena| arena.metrics(class as u32)))
            .collect()
    }

    /// Live nodes of a level (the shadow-plane index).
    pub fn index_level(&self, level: Level) -> &[NodeId] {
        static EMPTY: &[NodeId] = &[];
        self.index_levels
            .get(&level)
            .map(Vec::as_slice)
            .unwrap_or(EMPTY)
    }

    /// Memory footprint per live node: (unique table + arenas +
    /// shadow index) / live nodes.
    pub fn bytes_per_node(&self) -> f64 {
        let live = self.live().max(1) as f64;
        let unique = self.unique.bytes() as f64;
        let arenas = self.arenas_bytes() as f64;
        let index: usize = self
            .index_levels
            .values()
            .map(|nodes| nodes.len() * size_of::<NodeId>())
            .sum();
        (unique + arenas + index as f64) / live
    }

    /// Plane of a live node.
    pub fn plan_of(&self, node: NodeId) -> Option<Plan> {
        let (class, index) = self.decode(node);
        self.arena_of(class).and_then(|arena| arena.plan_of(index))
    }

    /// Interning into a given plane: on a hash-consing hit the
    /// existing node is returned and moved to `plan`.
    pub fn intern_plan(
        &mut self,
        anchor: Anchor,
        form: Form<C::Key, C::Payload>,
        plan: Plan,
    ) -> NodeId {
        let node = self.chain(anchor, form).0;
        let (class, index) = self.decode(node);
        if let Some(arena) = self
            .arenas
            .get_mut(class as usize)
            .and_then(|arena| arena.as_mut())
        {
            arena.set_plan(index, plan);
        }
        node
    }

    /// Split a `NodeId` into (class, index) at the pool's class width.
    fn decode(&self, node: NodeId) -> (u32, u32) {
        node.decode(self.class_map.class_bits)
    }

    /// Arena of a class, if created.
    fn arena_of(&self, class: u32) -> Option<&dyn ClassArenaDyn<C::Keys, C::Payload>> {
        self.arenas.get(class as usize)?.as_deref()
    }

    /// True when every arc key of the run narrows to its 32-bit
    /// storage form at this level (MEM-16): the node can live in an
    /// exact class.
    fn narrowable(&self, level: Level, arcs: &ArcRun<C::Key>) -> bool {
        let keys = self.controller.keys();
        arcs.iter()
            .all(|(key, _)| keys.narrow(level, key).is_some())
    }

    /// The chain over (form, channel history): R-fix at the seam (the
    /// fixing faces land with the channel terms, carried by no
    /// contract type yet; under `Off` the history passes through),
    /// then the pool-side chain. Returns the handle and the channel
    /// history of the incoming edge: the section base of the landed
    /// node composed onto the fixed history, so the reading
    /// `section_arcs` of the stored form through the returned argument
    /// restitutes the submitted keys in the caller's frame.
    pub fn create(
        &mut self,
        history: &C::Argument,
        anchor: Anchor,
        form: Form<C::Key, C::Payload>,
    ) -> (Handle, C::Argument) {
        let fixed = reduction::fix(self.controller.fixing_policy(), history);
        let (node, base) = self.chain(anchor, form);
        let argument = match base {
            None => fixed,
            Some(base) => self
                .controller
                .cycle_group()
                .expect("a section base implies the designated group")
                .compose(&fixed, &base),
        };
        (self.handle_of(node, anchor), argument)
    }

    /// Handle of `node` at `anchor`, owned by this pool's controller:
    /// the nominal identity is data of the instance, constant per
    /// pool (M2-5, issue #17).
    fn handle_of(&self, node: NodeId, anchor: Anchor) -> Handle {
        Handle {
            controller: self.controller_id,
            anchor,
            node,
        }
    }

    /// Interning of a payload terminal: pool-wide singleton keyed by
    /// payload only. Returns the node and whether the singleton
    /// already existed.
    fn intern_terminal(&mut self, payload: C::Payload) -> (NodeId, bool) {
        if let Some(node) = self.terminals.get(&payload) {
            return (*node, true);
        }
        let keys = self.controller.keys();
        let map = self.class_map;
        let arena = self
            .arenas
            .get_mut(TERMINAL_CLASS as usize)
            .expect("the terminal class is within the frozen map")
            .get_or_insert_with(|| new_arena(TERMINAL_CLASS, &map));
        let index = arena
            .push_form(Plan::Principal, Form::Terminal(payload.clone()), keys)
            .expect("the terminal form is representable in the terminal class");
        let node = NodeId::encode(TERMINAL_CLASS, index, self.class_map.class_bits);
        self.terminals.insert(payload, node);
        self.metrics.terminals += 1;
        self.metrics.creations += 1;
        (node, false)
    }

    /// The chain over a form, channel-free: the blind-pool entry.
    /// Returns the landed node and the section base that rose onto
    /// the incoming edge (`None` when nothing was consumed).
    fn chain(
        &mut self,
        anchor: Anchor,
        form: Form<C::Key, C::Payload>,
    ) -> (NodeId, Option<C::Argument>) {
        match form {
            Form::Terminal(payload) => {
                let (node, shared) = self.intern_terminal(payload);
                self.emit(node, anchor, shared);
                (node, None)
            }
            Form::Node { level, arcs } => self.chain_node(anchor, level, arcs),
        }
    }

    /// The chain over a node form: the canonical writing of the keys,
    /// then R-section, R-absorb, R-transparent; R-share closes at the
    /// unique table (R-fix runs at the seam in `create`).
    fn chain_node(
        &mut self,
        anchor: Anchor,
        level: Level,
        arcs: ArcRun<C::Key>,
    ) -> (NodeId, Option<C::Argument>) {
        // The canonical writing of the keys: two spellings of one key
        // share one writing, or hash-consing would violate C1.
        let keys = self.controller.keys();
        let canonical: BTreeMap<C::Key, NodeId> = arcs
            .into_iter()
            .map(|(key, target)| (keys.normal_form(&key), target))
            .collect();
        // R-section: the pool consults the designated group.
        let (base, sectioned) = self.section(&canonical);
        // R-absorb: every edge to D^def disappears (by target, or by
        // value under the conventional toggle). The seam of the group
        // works on the map; the reduced form crosses back into a run.
        let before = sectioned.len();
        let absorbed: ArcRun<C::Key> = reduction::absorb(
            sectioned.into(),
            level,
            self.controller.keys(),
            self.default_terminal(),
            self.controller.default_active(),
            self.controller.generalized_absorption(),
        );
        let removed = absorbed.len() < before;
        // R-transparent: the empty or unanimous form becomes its
        // target; the reduced form reaches the unique table otherwise.
        let (landed, collapsed, shared) = match reduction::transparent(
            &absorbed,
            level,
            self.controller.keys(),
            self.default_terminal(),
            self.controller.collapse_active(),
        ) {
            Reduced::Collapse(target) => (target, true, false),
            Reduced::Form(reduced) => {
                let (node, shared) = self.intern_reduced(anchor, level, base.clone(), reduced);
                (node, false, shared)
            }
        };
        // Narration in chain order: the rules that fired, then the
        // outcome of the table. The pool never relies on the observer.
        if removed {
            let handle = self.handle_of(landed, anchor);
            self.observer.on_event(&CoreEvent::Reduce {
                rule: ReductionRule::Absorb,
                handle,
            });
        }
        if collapsed {
            let handle = self.handle_of(landed, anchor);
            self.observer.on_event(&CoreEvent::Reduce {
                rule: ReductionRule::Transparent,
                handle,
            });
        }
        if shared {
            self.metrics.shared += 1;
            self.emit(landed, anchor, true);
        } else if !collapsed {
            self.emit(landed, anchor, false);
        }
        let risen = if collapsed {
            // The collapsed form never stored: its section never
            // happened. The caller lands on the target, whose stored
            // form reads through the target's own base, recorded at
            // its creation.
            self.bases.get(&landed).cloned().flatten()
        } else {
            base
        };
        (landed, risen)
    }

    /// R-section over the canonical arcs: the base argument is chosen
    /// on the skeleton (the non-default edges), the same translation
    /// then applied to the whole edge set through the reading
    /// `section_arcs` - the R-section x R-absorb adjacency, where an
    /// absorption that removed the minimal edge would otherwise push
    /// the form off its own canonical section. Without a designated
    /// group the form is its own section (R-share is the trivial
    /// orbit).
    fn section(
        &self,
        canonical: &BTreeMap<C::Key, NodeId>,
    ) -> (Option<C::Argument>, BTreeMap<C::Key, NodeId>) {
        let Some(group) = self.controller.cycle_group() else {
            return (None, canonical.clone());
        };
        let default_terminal = self.default_terminal();
        let skeleton: BTreeMap<C::Key, NodeId> = canonical
            .iter()
            .filter(|(_, target)| **target != default_terminal)
            .map(|(key, target)| (key.clone(), *target))
            .collect();
        let base = if skeleton.is_empty() {
            group.neutral()
        } else {
            group.rebase(&skeleton).0
        };
        let argument = group
            .invert(&base)
            .expect("the designated groups are invertible (statement C9)");
        let sectioned = group.section_arcs(&argument, canonical);
        (Some(base), sectioned)
    }

    /// R-share: the unique table, keyed on (anchor, reduced form) -
    /// the controller is constant per pool and out of the key, the
    /// reduced form is the chain's output, hashed in place (MEM-14),
    /// equality decided through the stored entry (MEM-16). The
    /// family is chosen in normalization: an exact-class node keeps
    /// its sorted run (the dense choice is skipped for the inline
    /// classes, PERF-3), the catch-all chooses the dense ordinal
    /// family when the fill crosses the threshold. Returns the node
    /// and whether the table hit.
    fn intern_reduced(
        &mut self,
        anchor: Anchor,
        level: Level,
        base: Option<C::Argument>,
        arcs: ArcRun<C::Key>,
    ) -> (NodeId, bool) {
        let degree = arcs.len() as u32;
        let exact_inline = self.layout_inline
            && degree >= 1
            && degree <= self.class_map.exact_max
            && self.narrowable(level, &arcs);
        let form = Form::Node {
            level,
            arcs: if exact_inline {
                // PERF-3: the dense family would be dropped by the
                // inline entry, so the choice is deterministic without
                // it - and the stored form stays the sorted run the
                // chain hashed.
                arcs
            } else {
                ArcRun::choose_dense_family(level, self.controller.keys(), arcs)
            },
        };
        let hash = hash_key(anchor, &form);
        let keys = self.controller.keys();
        let same_form = |node: NodeId| {
            let (class, index) = node.decode(self.class_map.class_bits);
            self.arena_of(class)
                .is_some_and(|arena| arena.same_form(index, &form, keys))
        };
        if let Some(node) = self.unique.get(hash, anchor, same_form) {
            return (node, true);
        }
        // MEM-9: the node is routed to the arena of its class (the
        // degree when the keys narrow, the catch-all otherwise), the
        // `NodeId` carrying class bits + index bits.
        let class = if exact_inline {
            degree
        } else {
            self.class_map.catch_all
        };
        let map = self.class_map;
        let arena = self
            .arenas
            .get_mut(class as usize)
            .expect("the class is within the frozen map")
            .get_or_insert_with(|| new_arena(class, &map));
        let index = arena
            .push_form(Plan::Principal, form.clone(), keys)
            .expect("the form is representable in its class");
        let node = NodeId::encode(class, index, self.class_map.class_bits);
        self.index_levels.entry(level).or_default().push(node);
        self.unique.insert(hash, anchor, node);
        if base.is_some() {
            self.bases.insert(node, base);
        }
        self.metrics.creations += 1;
        (node, false)
    }

    /// Emits the R-share outcome: `Share` when the table hit, `Intern`
    /// when the node is fresh.
    fn emit(&self, node: NodeId, anchor: Anchor, shared: bool) {
        let handle = self.handle_of(node, anchor);
        self.observer.on_event(&if shared {
            CoreEvent::Share { handle }
        } else {
            CoreEvent::Intern { handle }
        });
    }
}

impl<C: Controller> Pool for Arena<C>
where
    C::Keys: 'static,
    C::Payload: Clone + Eq + Hash + Debug + Send + Sync + 'static,
    C::Key: Clone + Eq + Hash + Ord + Debug + Send + Sync,
    C::Argument: Clone + Send + Sync,
{
    type Key = C::Key;
    type Payload = C::Payload;

    fn controller_id(&self) -> ControllerId {
        self.controller_id
    }

    /// The blind-pool entry: the chain runs channel-free. With a
    /// designated group the section still applies (the pool
    /// canonicalizes the stored form); a caller that needs the
    /// reading argument uses `Arena::create` - the base rises onto
    /// the incoming edge, which the channel-free port does not
    /// carry.
    fn intern(&mut self, anchor: Anchor, form: Form<Self::Key, Self::Payload>) -> NodeId {
        self.chain(anchor, form).0
    }

    fn resolve(&self, node: NodeId) -> Result<Form<Self::Key, Self::Payload>, PoolError> {
        // MEM-16 (ADR-0106, proposed): owned form - an exact-class
        // entry stores the arcs inline, so the form is rebuilt here
        // with the keys widened back from their narrowed storage form.
        let (class, index) = self.decode(node);
        self.arena_of(class)
            .and_then(|arena| arena.to_form(index, self.controller.keys()))
            .ok_or(PoolError::UnknownNode(node))
    }

    fn handle(&self, node: NodeId, anchor: Anchor) -> Handle {
        self.handle_of(node, anchor)
    }

    fn node_count(&self) -> usize {
        self.arenas
            .iter()
            .flatten()
            .map(|arena| arena.slot_count())
            .sum()
    }

    fn class_bits(&self) -> u32 {
        self.class_map.class_bits
    }
}
