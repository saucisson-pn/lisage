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
//! mark-and-sweep garbage collection and the profiled compaction with its remap
//! (`biplan`) land in the next commit. The pool stays blind: the accumulated channel history
//! never enters storage, it lives on the edges, carried by the
//! caller. The section base of each node - the reading convention of
//! its stored form, a per-node structural datum like its level - is
//! remembered so a chain that lands on an existing node returns the
//! argument that node's form reads through; it is not a
//! channel-history term.
//!
//! The trace vocabulary of M2-9 is frozen (ten events, ADR-0104,
//! draft), so it narrates nothing: it returns its `StatsCollection`.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;
use std::mem::size_of;

use lisage_algebra::class_bits::TERMINAL_CLASS;
use lisage_algebra::interface::{
    Anchor, ArcRun, ChannelTerm, Controller, ControllerId, FixingRejection, Form, Handle,
    KeyAlgebra, Level, NodeId, Pool, PoolError,
};
use lisage_algebra::reduction::{self, Reduced};

use crate::biplan::{IndexLevels, MetricsPool, Plan, StatsCollection, threshold_reached};
use crate::classes::{ClassArenaDyn, ClassMap, ClassMetrics, mark_of, new_arena, set_mark};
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
    /// Interning and garbage-collection counters.
    metrics: MetricsPool,
    /// Remapping table of the last compaction, keyed by the old
    /// `NodeId`: `remap[old] = Some(new)`, `None` for a collected slot.
    remap: BTreeMap<NodeId, Option<NodeId>>,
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
            remap: BTreeMap::new(),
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

    /// Pool metrics: the interning counters and the garbage-collection counters.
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

    /// Remapping table of the last compaction, keyed by the old
    /// `NodeId`: `remap[old] = Some(new)`, `None` for a collected
    /// slot. Empty when the last garbage collection did not compact.
    pub fn last_remap(&self) -> &BTreeMap<NodeId, Option<NodeId>> {
        &self.remap
    }

    /// End-to-end memory per live node in bytes (MEM-14 counter): the
    /// unique table + the class arenas + the shadow index, over the
    /// live node count.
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

    /// Mark-and-sweep garbage collection from the given roots: the unreachable nodes
    /// become tombstones (removed from the unique table and the
    /// shadow index); when the dead threshold is reached, the
    /// profiled compaction runs and fills the remap table. Silent by
    /// construction: the trace vocabulary of M2-9 is frozen, the
    /// statistics travel in the returned `StatsCollection`.
    pub fn collect_garbage(&mut self, roots: &[NodeId]) -> StatsCollection {
        let class_bits = self.class_map.class_bits;
        // Marking: one bitmap per class arena, one bit per slot
        // (MEM-10); the children read through the arena contract - the
        // exact classes store the arcs inline, no form is rebuilt.
        let mut marks: Vec<Option<Vec<u64>>> = self
            .arenas
            .iter()
            .map(|arena| arena.as_ref().map(|arena| arena.empty_marks()))
            .collect();
        let mut stack: Vec<NodeId> = roots.to_vec();
        while let Some(node) = stack.pop() {
            let (class, index) = node.decode(class_bits);
            let Some(Some(words)) = marks.get_mut(class as usize) else {
                continue;
            };
            if mark_of(words, index) {
                continue;
            }
            set_mark(words, index);
            if let Some(arena) = self.arena_of(class) {
                stack.extend(arena.targets(index));
            }
        }
        let mark_bytes: u64 = marks
            .iter()
            .flatten()
            .map(|words| words.len() as u64 * size_of::<u64>() as u64)
            .sum();
        let total = self.node_count() as u64;
        // Sweep: the unmarked live slots tombstone.
        let mut collected = 0u64;
        for class in 0..self.class_map.number_classes() {
            let Some(arena) = self
                .arenas
                .get_mut(class as usize)
                .and_then(|arena| arena.as_mut())
            else {
                continue;
            };
            let words = marks[class as usize]
                .as_ref()
                .expect("the marks were allocated per arena");
            collected += arena.sweep(words);
        }
        // The dead records leave the unique table, the terminal
        // singletons and the shadow index.
        let arenas = &self.arenas;
        let is_live = move |node: NodeId| -> bool {
            let (class, index) = node.decode(class_bits);
            arenas
                .get(class as usize)
                .and_then(|arena| arena.as_ref())
                .is_some_and(|arena| arena.is_live(index))
        };
        self.unique.retain(&is_live);
        self.terminals.retain(|_, node| is_live(*node));
        for nodes in self.index_levels.values_mut() {
            nodes.retain(|node| is_live(*node));
        }
        let live = self.live() as u64;
        let compaction = threshold_reached(collected, total);
        if compaction {
            self.remap = self.compacter();
        } else {
            self.remap.clear();
            // Page rendering: an emptied class releases its slabs, the
            // slot count staying as the high-water mark - no index is
            // recycled outside the remap protocol (MEM-10).
            for arena in self.arenas.iter_mut().flatten() {
                if arena.live_count() == 0 {
                    arena.release_pages();
                }
            }
        }
        self.metrics.collections += 1;
        self.metrics.live = live;
        self.metrics.dead += collected;
        if compaction {
            self.metrics.compactions += 1;
        }
        StatsCollection {
            live,
            collected,
            compaction,
            mark_bytes,
        }
    }

    /// Compaction: every class arena drops its tombstones and the
    /// full remap is built first, so the stored arc targets of the
    /// kept entries rewrite through it (an entry that kept the stale
    /// ids would point at recycled slots), and the unique table is
    /// rebuilt from its records - the hash-consing key embeds the arc
    /// targets, which the remap just rewrote, so the stale hash tags
    /// would send a re-intern to the wrong bucket, duplicate the
    /// node and break C1. Reserved for the `collect_garbage` path, which has
    /// already dropped the dead records.
    fn compacter(&mut self) -> BTreeMap<NodeId, Option<NodeId>> {
        let class_bits = self.class_map.class_bits;
        // Phase 1: compact every class, build the full remap.
        let mut remap: BTreeMap<NodeId, Option<NodeId>> = BTreeMap::new();
        for class in 0..self.class_map.number_classes() {
            let Some(arena) = self
                .arenas
                .get_mut(class as usize)
                .and_then(|arena| arena.as_mut())
            else {
                continue;
            };
            let index_remap = arena.compact();
            for (old_index, new_index) in index_remap.into_iter().enumerate() {
                let old = NodeId::encode(class, old_index as u32, class_bits);
                remap.insert(
                    old,
                    new_index.map(|new| NodeId::encode(class, new, class_bits)),
                );
            }
        }
        // Phase 2: rewrite the stored arc targets of the kept entries.
        let rewrite =
            |node: NodeId| -> NodeId { remap.get(&node).copied().flatten().unwrap_or(node) };
        for arena in self.arenas.iter_mut().flatten() {
            arena.remap_targets(&rewrite);
        }
        // Phase 3: rebuild the unique table - every surviving record
        // re-hashed from the remapped stored form.
        let mut rebuilt = TableUnique::new();
        for (anchor, old) in self.unique.records() {
            let Some(new) = remap.get(&old).copied().flatten() else {
                continue; // a dead record: the sweep already dropped it
            };
            let form = self.resolve(new).expect("the remapped node resolves");
            let hash = hash_key(anchor, &form);
            rebuilt.insert(hash, anchor, new);
        }
        self.unique = rebuilt;
        // Phase 4: the terminal singletons, the shadow index and the
        // bases follow the remap.
        let terminals = std::mem::take(&mut self.terminals);
        for (payload, node) in terminals {
            let new = remap.get(&node).copied().flatten().unwrap_or(node);
            self.terminals.insert(payload, new);
        }
        for nodes in self.index_levels.values_mut() {
            *nodes = nodes
                .iter()
                .map(|node| remap.get(node).copied().flatten().unwrap_or(*node))
                .collect();
        }
        let bases = std::mem::take(&mut self.bases);
        for (node, base) in bases {
            if let Some(Some(new)) = remap.get(&node) {
                self.bases.insert(*new, base);
            }
        }
        remap
    }

    /// Decode a `NodeId` into `(class, index)` with the effective
    /// width.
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

    /// The chain over (form, channel history): the raw-argument entry,
    /// kept as the Shift shim of [`Arena::create_term`] (ADR-0114) so
    /// existing controllers compile unchanged.
    pub fn create(
        &mut self,
        history: &C::Argument,
        anchor: Anchor,
        form: Form<C::Key, C::Payload>,
    ) -> (Handle, C::Argument) {
        self.create_term(&ChannelTerm::Shift(history.clone()), anchor, form)
            .expect("R-fix: a Shift term is servable under FixingPolicy::Off")
    }

    /// The full entry (ADR-0114 decision): the chain over (form,
    /// channel term). R-fix at the seam consumes the term carried by
    /// the incoming edge - under `Off` a Shift passes through, a Fixing
    /// is a typed rejection replacing the former assertion - then the
    /// pool-side chain. Returns the handle and the channel argument of
    /// the incoming edge: for a Shift, the section base of the landed
    /// node composed onto the fixed term, so the reading
    /// `section_arcs` of the stored form through the returned argument
    /// restitutes the submitted keys in the caller's frame; for a
    /// Fixing, the pinned constant itself - the fixing erases the
    /// accumulation, and erasing a non-neutral base emits
    /// [`ReductionRule::Fix`] at the seam.
    pub fn create_term(
        &mut self,
        term: &ChannelTerm<C::Argument>,
        anchor: Anchor,
        form: Form<C::Key, C::Payload>,
    ) -> Result<(Handle, C::Argument), FixingRejection> {
        let fixed = reduction::fix(self.controller.fixing_policy(), term)?;
        let (node, base) = self.chain(anchor, form);
        let argument = match (&fixed, base) {
            (ChannelTerm::Fixing(constant), base) => {
                if let Some(base) = &base {
                    let group = self
                        .controller
                        .cycle_group()
                        .expect("a section base implies the designated group");
                    if !group.is_neutral(base) {
                        let handle = self.handle_of(node, anchor);
                        self.observer.on_event(&CoreEvent::Reduce {
                            rule: ReductionRule::Fix,
                            handle,
                        });
                    }
                }
                constant.clone()
            }
            (ChannelTerm::Shift(fixed_argument), None) => fixed_argument.clone(),
            (ChannelTerm::Shift(fixed_argument), Some(base)) => self
                .controller
                .cycle_group()
                .expect("a section base implies the designated group")
                .compose(fixed_argument, &base),
        };
        Ok((self.handle_of(node, anchor), argument))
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
        // PERF: with collapse off, transparent would only clone the
        // store - intern the absorbed form directly, same semantics.
        let (landed, collapsed, shared) = if self.controller.collapse_active() {
            match reduction::transparent(
                &absorbed,
                level,
                self.controller.keys(),
                self.default_terminal(),
                true,
            ) {
                Reduced::Collapse(target) => (target, true, false),
                Reduced::Form(reduced) => {
                    let (node, shared) = self.intern_reduced(anchor, level, base.clone(), reduced);
                    (node, false, shared)
                }
            }
        } else {
            let (node, shared) = self.intern_reduced(anchor, level, base.clone(), absorbed);
            (node, false, shared)
        };
        // Narration in chain order: the rules that fired, then the
        // outcome of the table. The pool never relies on the observer.
        if !collapsed && base.is_some() {
            let handle = self.handle_of(landed, anchor);
            self.observer.on_event(&CoreEvent::Reduce {
                rule: ReductionRule::Section,
                handle,
            });
        }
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
        // PERF: the base alone comes from section_base, which groups
        // may compute streaming without building the candidate maps.
        let base = if skeleton.is_empty() {
            group.neutral()
        } else {
            group.section_base(&skeleton)
        };
        // PERF: when the base is neutral the stored form is already
        // the canonical representative - skip the invert+section_arcs
        // rebuild of the whole map.
        if group.is_neutral(&base) {
            return (Some(base), canonical.clone());
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    use crate::interface::{CycleGroup, Fingerprint, FixingPolicy, KeyAlgebra};
    use crate::observer::NoOperationObserver;
    use std::sync::Arc;
    use std::sync::Mutex;

    /// Key algebra of the test universe: three keys, default 0. No
    /// rank (M2-11): this universe stays on the catch-all path, the
    /// M2-5 pins ride on it.
    struct TestKeys;

    impl KeyAlgebra for TestKeys {
        type Key = u8;

        fn normal_form(&self, key: &u8) -> u8 {
            *key % 3
        }

        fn cardinality(&self, _level: Level) -> u64 {
            3
        }

        fn default(&self, _level: Level) -> u8 {
            0
        }
    }

    /// Ranked key algebra over the card-3 universe (M2-11): every key
    /// narrows, so the degrees route into the exact classes.
    struct RankedKeys;

    impl KeyAlgebra for RankedKeys {
        type Key = u8;

        fn normal_form(&self, key: &u8) -> u8 {
            *key % 3
        }

        fn cardinality(&self, _level: Level) -> u64 {
            3
        }

        fn default(&self, _level: Level) -> u8 {
            0
        }

        fn rank(&self, _level: Level, key: &u8) -> Option<u64> {
            Some(u64::from(*key))
        }

        fn unrank(&self, _level: Level, rank: u64) -> Option<u8> {
            (rank < 3).then_some(rank as u8)
        }
    }

    /// Ranked key algebra over the card-5 cell universe of the
    /// garbage-collection
    /// corpus (M2-11): the five legal cells spell their own rank.
    struct CellKeys;

    impl KeyAlgebra for CellKeys {
        type Key = u8;

        fn normal_form(&self, key: &u8) -> u8 {
            *key % 5
        }

        fn cardinality(&self, _level: Level) -> u64 {
            5
        }

        fn default(&self, _level: Level) -> u8 {
            0
        }

        fn rank(&self, _level: Level, key: &u8) -> Option<u64> {
            Some(u64::from(*key))
        }

        fn unrank(&self, _level: Level, rank: u64) -> Option<u8> {
            (rank < 5).then_some(rank as u8)
        }
    }

    /// Open-domain key algebra (M2-11): the cardinality of the
    /// continuum, no rank, no lossless narrowing - the catch-all path
    /// without loss.
    struct OpenTestKeys;

    impl KeyAlgebra for OpenTestKeys {
        type Key = u8;

        fn normal_form(&self, key: &u8) -> u8 {
            *key
        }

        fn cardinality(&self, _level: Level) -> u64 {
            u64::MAX
        }

        fn default(&self, _level: Level) -> u8 {
            0
        }
    }

    /// Shift group of the test universe: Z_3 acting on the keys.
    struct TestGroup;

    impl CycleGroup for TestGroup {
        type Key = u8;
        type Argument = i64;

        fn identity(&self) -> u64 {
            0x5445_5354
        }

        fn apply(&self, argument: &i64, key: &u8) -> u8 {
            ((i64::from(*key) + *argument).rem_euclid(3)) as u8
        }

        fn compose(&self, left: &i64, right: &i64) -> i64 {
            left + right
        }

        fn neutral(&self) -> i64 {
            0
        }

        fn is_neutral(&self, argument: &i64) -> bool {
            *argument == 0
        }

        fn invert(&self, argument: &i64) -> Option<i64> {
            Some(-*argument)
        }

        fn section_arcs(
            &self,
            argument: &i64,
            arcs: &BTreeMap<u8, NodeId>,
        ) -> BTreeMap<u8, NodeId> {
            arcs.iter()
                .map(|(key, target)| (self.apply(argument, key), *target))
                .collect()
        }

        fn rebase(&self, arcs: &BTreeMap<u8, NodeId>) -> (i64, BTreeMap<u8, NodeId>) {
            reduction::rebase_over(self, &[0, 1, 2], arcs)
        }
    }

    /// Reading controller of the test instances: the designated-group
    /// axis, the three reduction flags, the fixing policy.
    struct TestController {
        designated: bool,
        transparent: bool,
        absorb: bool,
        generalized: bool,
        fixing: FixingPolicy,
        keys: TestKeys,
    }

    impl TestController {
        fn conventional() -> Self {
            TestController {
                designated: true,
                transparent: true,
                absorb: true,
                generalized: true,
                fixing: FixingPolicy::Off,
                keys: TestKeys,
            }
        }

        fn bare() -> Self {
            TestController {
                designated: false,
                transparent: true,
                absorb: true,
                generalized: true,
                fixing: FixingPolicy::Off,
                keys: TestKeys,
            }
        }
    }

    impl Controller for TestController {
        type Key = u8;
        type Payload = bool;
        type Argument = i64;
        type Keys = TestKeys;

        fn fingerprint(&self) -> Fingerprint {
            let group = if self.designated {
                Some(TestGroup.identity())
            } else {
                None
            };
            let fixing_term = match self.fixing {
                FixingPolicy::Off => None,
                _ => Some(0),
            };
            Fingerprint::compose(
                self.transparent,
                self.absorb,
                self.generalized,
                group,
                0,
                fixing_term,
            )
        }

        fn keys(&self) -> &TestKeys {
            &self.keys
        }

        fn default_payload(&self) -> bool {
            false
        }

        fn collapse_active(&self) -> bool {
            self.transparent
        }

        fn default_active(&self) -> bool {
            self.absorb
        }

        fn generalized_absorption(&self) -> bool {
            self.generalized
        }

        fn cycle_group(&self) -> Option<&dyn CycleGroup<Key = u8, Argument = i64>> {
            if self.designated {
                Some(&TestGroup)
            } else {
                None
            }
        }

        fn fixing_policy(&self) -> FixingPolicy {
            self.fixing
        }
    }

    /// Reading controller over the ranked card-3 universe (M2-11):
    /// the conventional chain, the designated group on demand - the
    /// exact classes and the sections exercised on the same universe.
    struct RankedReading {
        designated: bool,
        keys: RankedKeys,
    }

    impl Controller for RankedReading {
        type Key = u8;
        type Payload = bool;
        type Argument = i64;
        type Keys = RankedKeys;

        fn fingerprint(&self) -> Fingerprint {
            let group = if self.designated {
                Some(TestGroup.identity())
            } else {
                None
            };
            Fingerprint::compose(true, true, true, group, 0, None)
        }

        fn keys(&self) -> &RankedKeys {
            &self.keys
        }

        fn default_payload(&self) -> bool {
            false
        }

        fn cycle_group(&self) -> Option<&dyn CycleGroup<Key = u8, Argument = i64>> {
            self.designated.then_some(&TestGroup)
        }
    }

    /// Groupless reading over the card-5 cell universe (M2-11): the
    /// garbage-collection corpus of the two-plane pool - no designated group, so no
    /// section bases, the corpus is all storage.
    struct CorpusReading {
        keys: CellKeys,
    }

    impl Controller for CorpusReading {
        type Key = u8;
        type Payload = bool;
        type Argument = ();
        type Keys = CellKeys;

        fn fingerprint(&self) -> Fingerprint {
            Fingerprint::compose(true, true, true, None, 0, None)
        }

        fn keys(&self) -> &CellKeys {
            &self.keys
        }

        fn default_payload(&self) -> bool {
            false
        }
    }

    /// Groupless reading over the open domain (M2-11): the catch-all
    /// path without loss.
    struct OpenReading {
        keys: OpenTestKeys,
    }

    impl Controller for OpenReading {
        type Key = u8;
        type Payload = bool;
        type Argument = ();
        type Keys = OpenTestKeys;

        fn fingerprint(&self) -> Fingerprint {
            Fingerprint::compose(true, true, true, None, 0, None)
        }

        fn keys(&self) -> &OpenTestKeys {
            &self.keys
        }

        fn default_payload(&self) -> bool {
            false
        }
    }

    /// Observer recording the event names behind a shared mirror, so
    /// the test reads the sequence while the arena owns the observer.
    #[derive(Clone, Default)]
    struct RecordingObserver {
        seen: Arc<Mutex<Vec<&'static str>>>,
    }

    impl Observer for RecordingObserver {
        fn on_event(&self, event: &CoreEvent) {
            let name = match event {
                CoreEvent::Intern { .. } => "intern",
                CoreEvent::Share { .. } => "share",
                CoreEvent::Reduce {
                    rule: ReductionRule::Share,
                    ..
                } => "reduce-share",
                CoreEvent::Reduce {
                    rule: ReductionRule::Transparent,
                    ..
                } => "reduce-transparent",
                CoreEvent::Reduce {
                    rule: ReductionRule::Absorb,
                    ..
                } => "reduce-absorb",
                CoreEvent::Reduce {
                    rule: ReductionRule::Section,
                    ..
                } => "reduce-section",
                &CoreEvent::Reduce {
                    rule: ReductionRule::Fix,
                    ..
                } => "reduce-fix",
            };
            self.seen.lock().expect("observer lock poisoned").push(name);
        }
    }

    fn conventional_arena() -> Arena<TestController> {
        Arena::new(
            ControllerId(0),
            TestController::conventional(),
            Box::new(NoOperationObserver),
        )
    }

    fn ranked_arena(designated: bool) -> Arena<RankedReading> {
        Arena::new(
            ControllerId(0),
            RankedReading {
                designated,
                keys: RankedKeys,
            },
            Box::new(NoOperationObserver),
        )
    }

    fn corpus_arena() -> Arena<CorpusReading> {
        Arena::new(
            ControllerId(0),
            CorpusReading { keys: CellKeys },
            Box::new(NoOperationObserver),
        )
    }

    fn node_form(pairs: &[(u8, u32)]) -> Form<u8, bool> {
        Form::Node {
            level: Level(0),
            arcs: pairs.iter().map(|(k, t)| (*k, NodeId(*t))).collect(),
        }
    }

    fn stored_arcs(form: &Form<u8, bool>) -> BTreeMap<u8, NodeId> {
        match form {
            Form::Node { arcs, .. } => arcs.iter().map(|(key, target)| (*key, *target)).collect(),
            Form::Terminal(_) => BTreeMap::new(),
        }
    }

    /// Semantic pairs of a form, family-agnostic (the dense ordinal
    /// family iterates the same pairs as the sorted run).
    fn pairs_of(form: &Form<u8, bool>) -> Vec<(u8, NodeId)> {
        match form {
            Form::Node { arcs, .. } => arcs.iter().map(|(key, target)| (*key, *target)).collect(),
            Form::Terminal(_) => Vec::new(),
        }
    }

    /// The map corpus of the garbage-collection tests (M2-11): two positions over
    /// the five cells, one presence level and one value level per
    /// position, built bottom-up like the ring corpus of the bench.
    fn build_map(arena: &mut Arena<CorpusReading>, cells: [u8; 2]) -> NodeId {
        let mut current = arena.intern(Anchor(0), Form::Terminal(true));
        for index in [1usize, 0] {
            let value_level = Level(2 * index as u32 + 1);
            let presence_level = Level(2 * index as u32);
            let value = arena.intern(
                Anchor(0),
                Form::Node {
                    level: value_level,
                    arcs: ArcRun::from_pairs([(cells[index], current)]),
                },
            );
            current = arena.intern(
                Anchor(0),
                Form::Node {
                    level: presence_level,
                    arcs: ArcRun::from_pairs([(1, value)]),
                },
            );
        }
        current
    }

    #[test]
    fn new_interns_the_default_terminal_first() {
        let arena = conventional_arena();
        assert_eq!(arena.node_count(), 1);
        assert_eq!(arena.default_terminal(), NodeId(0));
        assert_eq!(arena.resolve(NodeId(0)), Ok(Form::Terminal(false)));
        assert_eq!(
            arena.metrics().terminals,
            1,
            "the default terminal is counted"
        );
    }

    #[test]
    fn terminals_are_pool_wide_singletons() {
        let mut arena = conventional_arena();
        let first = arena.intern(Anchor(1), Form::Terminal(true));
        let second = arena.intern(Anchor(9), Form::Terminal(true));
        assert_eq!(first, NodeId(1));
        assert_eq!(first, second);
        assert_eq!(arena.node_count(), 2);
        assert_eq!(arena.metrics().terminals, 2);
    }

    #[test]
    fn the_same_reduced_form_interns_to_one_node() {
        let mut arena = conventional_arena();
        let first = arena.intern(Anchor(1), node_form(&[(1, 1)]));
        let count = arena.node_count();
        let second = arena.intern(Anchor(1), node_form(&[(1, 1)]));
        assert_eq!(first, second);
        assert_eq!(arena.node_count(), count);
        assert_eq!(arena.unique_len(), 1);
        assert_eq!(arena.metrics().shared, 1, "the share hit is counted");
    }

    #[test]
    fn canonicity_is_relative_to_the_anchor() {
        let mut arena = conventional_arena();
        let first = arena.intern(Anchor(1), node_form(&[(0, 1)]));
        let second = arena.intern(Anchor(2), node_form(&[(0, 1)]));
        assert_ne!(first, second);
        let third = arena.intern(Anchor(2), node_form(&[(0, 1)]));
        assert_eq!(second, third);
    }

    #[test]
    fn two_spellings_share_one_writing() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(0), Form::Terminal(true));
        let spelled = arena.intern(Anchor(1), node_form(&[(4, 1)]));
        let canonical = arena.intern(Anchor(1), node_form(&[(1, 1)]));
        assert_eq!(spelled, canonical);
    }

    #[test]
    fn the_section_merges_the_orbit() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(0), Form::Terminal(true));
        let first = arena.intern(Anchor(1), node_form(&[(1, 1)]));
        let second = arena.intern(Anchor(1), node_form(&[(2, 1)]));
        assert_eq!(first, second);
        assert_eq!(
            arena.resolve(first),
            Ok(node_form(&[(0, 1)])),
            "the stored form is the canonical representative, key 0"
        );
    }

    #[test]
    fn the_skeleton_section_merges_across_the_absorption() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(0), Form::Terminal(true));
        let plain = arena.intern(Anchor(1), node_form(&[(1, 1)]));
        let with_default_edge = arena.intern(Anchor(1), node_form(&[(0, 0), (1, 1)]));
        assert_eq!(plain, with_default_edge);
        let other_default_edge = arena.intern(Anchor(1), node_form(&[(2, 0), (1, 1)]));
        assert_eq!(plain, other_default_edge);
    }

    #[test]
    fn the_absorbed_form_collapses_to_the_default_terminal() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(0), Form::Terminal(true));
        // Whatever the label, an edge to D^def disappears; the empty
        // form is the input of transparency (restoration by target).
        let absorbed = arena.intern(Anchor(1), node_form(&[(2, 0)]));
        assert_eq!(absorbed, NodeId(0));
    }

    #[test]
    fn the_value_side_absorption_keeps_the_labeled_default_edges() {
        let mut controller = TestController::conventional();
        controller.generalized = false;
        let mut arena = Arena::new(ControllerId(0), controller, Box::new(NoOperationObserver));
        arena.intern(Anchor(0), Form::Terminal(true));
        // By value, only the edge at the designated key 0 disappears:
        // the default edge at another label survives (restoration by
        // value, the R-default spelling).
        let absorbed = arena.intern(Anchor(1), node_form(&[(0, 1), (1, 0)]));
        assert_eq!(arena.resolve(absorbed), Ok(node_form(&[(0, 1), (1, 0)])));
    }

    #[test]
    fn the_empty_form_collapses_to_the_default_terminal() {
        let mut arena = conventional_arena();
        let empty = arena.intern(Anchor(1), node_form(&[]));
        assert_eq!(empty, NodeId(0));
    }

    #[test]
    fn the_covered_unanimous_form_collapses_to_its_target() {
        let mut arena = conventional_arena();
        let eating = arena.intern(Anchor(0), Form::Terminal(true));
        let unanimous = arena.intern(Anchor(1), node_form(&[(0, 1), (1, 1), (2, 1)]));
        assert_eq!(unanimous, eating);
    }

    #[test]
    fn the_unanimous_form_that_covers_nothing_survives() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(0), Form::Terminal(true));
        let partial = arena.intern(Anchor(1), node_form(&[(0, 1), (1, 1)]));
        assert_eq!(arena.resolve(partial), Ok(node_form(&[(0, 1), (1, 1)])));
    }

    #[test]
    fn the_transparent_toggle_keeps_the_unanimous_forms() {
        let mut controller = TestController::conventional();
        controller.transparent = false;
        let mut arena = Arena::new(ControllerId(0), controller, Box::new(NoOperationObserver));
        let empty = arena.intern(Anchor(1), node_form(&[]));
        assert_eq!(
            arena.resolve(empty),
            Ok(node_form(&[])),
            "R-transparent off keeps the empty form"
        );
    }

    #[test]
    fn the_absorb_toggle_keeps_the_default_edges() {
        let mut controller = TestController::conventional();
        controller.absorb = false;
        let mut arena = Arena::new(ControllerId(0), controller, Box::new(NoOperationObserver));
        arena.intern(Anchor(0), Form::Terminal(true));
        // A mixed form: the R-transparent guards do not fire, so the
        // default edge survives only because R-absorb is off.
        let kept = arena.intern(Anchor(1), node_form(&[(0, 1), (2, 0)]));
        assert_eq!(
            arena.resolve(kept),
            Ok(node_form(&[(0, 1), (2, 0)])),
            "R-absorb off keeps the edges to D^def"
        );
    }

    #[test]
    fn without_a_group_the_form_is_its_own_section() {
        let controller = TestController::bare();
        let mut arena = Arena::new(ControllerId(0), controller, Box::new(NoOperationObserver));
        arena.intern(Anchor(0), Form::Terminal(true));
        let first = arena.intern(Anchor(1), node_form(&[(1, 1)]));
        let second = arena.intern(Anchor(1), node_form(&[(2, 1)]));
        assert_ne!(
            first, second,
            "without a group, R-share is the trivial orbit"
        );
    }

    #[test]
    fn create_composes_the_section_base_onto_the_history() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(0), Form::Terminal(true));
        // The skeleton with key 1 rebases through the winning argument
        // 2 (1 + 2 = 0 mod 3), so the base is -2 and the edge argument
        // composes the history onto it.
        let (handle, argument) = arena.create(&2, Anchor(1), node_form(&[(1, 1)]));
        assert_eq!(argument, 0);
        let stored = arena.resolve(handle.node).expect("the node is interned");
        let reading = TestGroup.section_arcs(&argument, &stored_arcs(&stored));
        let mut expected = BTreeMap::new();
        expected.insert(0u8, NodeId(1));
        assert_eq!(
            reading, expected,
            "the reading through the edge argument restitutes the submitted keys in the frame"
        );
    }

    #[test]
    fn create_lands_a_collapse_on_the_target_base() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(0), Form::Terminal(true));
        let (child, child_base) = arena.create(&0, Anchor(1), node_form(&[(1, 1)]));
        // A unanimous full-coverage form collapses onto its target:
        // the caller lands on the child, whose stored form reads
        // through the child's own base.
        let (handle, argument) = arena.create(
            &1,
            Anchor(1),
            node_form(&[(0, child.node.0), (1, child.node.0), (2, child.node.0)]),
        );
        assert_eq!(handle.node, child.node);
        assert_eq!(argument, 1 + child_base);
    }

    #[test]
    fn create_is_deterministic_and_idempotent() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(0), Form::Terminal(true));
        let forms = [
            node_form(&[(1, 1)]),
            node_form(&[(0, 0), (1, 1)]),
            node_form(&[(1, 1), (2, 1)]),
            node_form(&[(0, 1), (2, 0)]),
            node_form(&[]),
        ];
        for form in &forms {
            for history in [0i64, 2, -3] {
                let first = arena.create(&history, Anchor(1), form.clone());
                let second = arena.create(&history, Anchor(1), form.clone());
                assert_eq!(first, second, "the chain is deterministic");
                // The chain result is a fixed point: the stored form
                // resubmitted through its own edge argument lands on
                // the same node with the same history.
                let stored = arena.resolve(first.0.node).expect("the node is interned");
                let again = arena.create(&first.1, Anchor(1), stored);
                assert_eq!(again, first, "reduce after reduce is reduce");
            }
        }
    }

    #[test]
    fn create_term_rejects_a_fixing_term_under_off_as_a_typed_error() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(0), Form::Terminal(true));
        let result = arena.create_term(&ChannelTerm::Fixing(3), Anchor(1), node_form(&[(1, 1)]));
        assert_eq!(result, Err(FixingRejection::FixingUnderOff));
    }

    #[test]
    fn create_term_rejects_a_non_off_policy_as_unservable() {
        let mut controller = TestController::conventional();
        controller.fixing = FixingPolicy::PositionFixing;
        let mut arena = Arena::new(ControllerId(0), controller, Box::new(NoOperationObserver));
        let result = arena.create_term(&ChannelTerm::Shift(1), Anchor(1), node_form(&[(1, 1)]));
        assert_eq!(
            result,
            Err(FixingRejection::PolicyUnservable(
                FixingPolicy::PositionFixing
            ))
        );
    }

    #[test]
    fn create_is_the_shift_shim_of_create_term() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(0), Form::Terminal(true));
        // Pinned grid over (form, history x fixing constant), as
        // constants, never sweeps (ADR-0114): the raw-argument entry
        // and the Shift term agree on every cell, and every Fixing
        // constant is rejected under Off.
        let forms = [
            node_form(&[(1, 1)]),
            node_form(&[(0, 1), (2, 0)]),
            node_form(&[]),
        ];
        let histories = [0i64, 2, -3];
        let fixing_constants = [0i64, 5, -1];
        for form in &forms {
            for history in histories {
                let shim = arena.create(&history, Anchor(1), form.clone());
                let termed = arena
                    .create_term(&ChannelTerm::Shift(history), Anchor(1), form.clone())
                    .expect("a Shift term is servable under Off");
                assert_eq!(shim, termed, "create is the Shift shim of create_term");
                for constant in fixing_constants {
                    assert_eq!(
                        arena.create_term(&ChannelTerm::Fixing(constant), Anchor(1), form.clone()),
                        Err(FixingRejection::FixingUnderOff),
                        "Fixing constant {constant} rejected under Off"
                    );
                }
            }
        }
    }

    #[test]
    fn handles_carry_the_controller_and_the_anchor() {
        let controller = TestController::bare();
        let mut arena = Arena::new(ControllerId(7), controller, Box::new(NoOperationObserver));
        let node = arena.intern(Anchor(3), Form::Terminal(true));
        let handle = arena.handle(node, Anchor(3));
        assert_eq!(handle.controller, ControllerId(7));
        assert_eq!(handle.anchor, Anchor(3));
        assert_eq!(handle.node, node);
    }

    #[test]
    fn resolving_an_unknown_node_is_a_typed_error() {
        let arena = conventional_arena();
        assert_eq!(
            arena.resolve(NodeId(99)),
            Err(PoolError::UnknownNode(NodeId(99)))
        );
    }

    #[test]
    fn an_id_of_an_unallocated_class_is_a_typed_error() {
        let arena = conventional_arena();
        let stranger = NodeId::encode(5, 0, 3);
        assert_eq!(
            arena.resolve(stranger),
            Err(PoolError::UnknownNode(stranger)),
            "the class was never allocated: the resolve is a typed error"
        );
    }

    #[test]
    fn the_pool_port_serves_the_arena() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(1), Form::Terminal(true));
        let pool: &mut dyn Pool<Key = u8, Payload = bool> = &mut arena;
        assert_eq!(pool.controller_id(), ControllerId(0));
        assert_eq!(
            pool.class_bits(),
            3,
            "card 3: the window covers the universe"
        );
        let interned = pool.intern(Anchor(2), node_form(&[(1, 1)]));
        assert_eq!(pool.resolve(interned), Ok(node_form(&[(0, 1)])));
        let handle = pool.handle(interned, Anchor(2));
        assert_eq!(handle.node, interned);
        assert_eq!(pool.node_count(), 3);
    }

    #[test]
    fn the_observer_sees_the_chain_in_order() {
        let observer = RecordingObserver::default();
        let mirror = observer.seen.clone();
        let mut arena = Arena::new(
            ControllerId(0),
            TestController::conventional(),
            Box::new(observer),
        );
        arena.intern(Anchor(0), Form::Terminal(true));
        let seen = || -> Vec<&'static str> {
            let seen = mirror.lock().expect("observer lock poisoned");
            seen.clone()
        };
        assert_eq!(seen(), vec!["intern"]);
        mirror.lock().expect("observer lock poisoned").clear();
        arena.intern(Anchor(1), node_form(&[(1, 1)]));
        assert_eq!(seen(), vec!["reduce-section", "intern"]);
        arena.intern(Anchor(1), node_form(&[(1, 1)]));
        assert_eq!(
            seen(),
            vec!["reduce-section", "intern", "reduce-section", "share"]
        );
        mirror.lock().expect("observer lock poisoned").clear();
        arena.intern(Anchor(2), node_form(&[(2, 0)]));
        assert_eq!(seen(), vec!["reduce-absorb", "reduce-transparent"]);
        mirror.lock().expect("observer lock poisoned").clear();
        arena.intern(Anchor(3), node_form(&[(0, 0), (1, 1)]));
        assert_eq!(seen(), vec!["reduce-section", "reduce-absorb", "intern"]);
    }

    // ------------------------------------------------------------------
    // M2-11 (issue #23): the two-plane storage
    // ------------------------------------------------------------------

    #[test]
    fn the_exact_classes_route_the_narrowable_degrees() {
        let mut arena = ranked_arena(false);
        arena.intern(Anchor(0), Form::Terminal(true));
        let node = arena.intern(Anchor(1), node_form(&[(1, 1)]));
        let (class, index) = arena.decode(node);
        assert_eq!(class, 1, "the degree-1 node lands in the exact class 1");
        assert_eq!(
            node,
            NodeId::encode(1, index, 3),
            "the id carries the class bits"
        );
        let second = arena.intern(Anchor(1), node_form(&[(0, 1), (2, 1)]));
        assert_eq!(
            arena.decode(second).0,
            2,
            "the degree-2 node lands in class 2"
        );
        let resolved = arena.resolve(node).expect("the exact entry resolves");
        assert_eq!(
            pairs_of(&resolved),
            vec![(1, NodeId(1))],
            "the keys widen back"
        );
        let Form::Node { arcs, .. } = resolved else {
            panic!("a node form");
        };
        assert!(!arcs.is_dense(), "the owned form is the sorted family");
        assert_eq!(
            arena.resolve(second),
            Ok(node_form(&[(0, 1), (2, 1)])),
            "the narrowed keys widen back to the submitted spelling"
        );
    }

    #[test]
    fn the_layout_toggle_keeps_the_semantics_and_the_counts() {
        let mut on = ranked_arena(false);
        let mut off = ranked_arena(false);
        off.set_layout_inline(false);
        on.intern(Anchor(0), Form::Terminal(true));
        off.intern(Anchor(0), Form::Terminal(true));
        let node_on = on.intern(Anchor(1), node_form(&[(1, 1)]));
        let node_off = off.intern(Anchor(1), node_form(&[(1, 1)]));
        for pool in [&mut on, &mut off] {
            pool.intern(Anchor(1), node_form(&[(0, 1), (2, 1)]));
            pool.intern(Anchor(1), node_form(&[(1, 1)]));
        }
        assert_eq!(on.node_count(), off.node_count(), "MEM-19: same counts");
        assert_eq!(on.decode(node_on).0, 1, "layout on: the exact class");
        assert_eq!(
            off.decode(node_off).0,
            off.class_map().catch_all,
            "layout off: everything in the catch-all"
        );
        assert_eq!(
            pairs_of(&on.resolve(node_on).expect("resolves")),
            pairs_of(&off.resolve(node_off).expect("resolves")),
            "the two layouts hold the same semantic form"
        );
    }

    #[test]
    fn the_catch_all_stores_the_dense_family_when_laid_out_flat() {
        let mut arena = ranked_arena(false);
        arena.set_layout_inline(false);
        arena.intern(Anchor(0), Form::Terminal(true));
        let node = arena.intern(Anchor(1), node_form(&[(0, 1), (1, 1)]));
        assert_eq!(arena.decode(node).0, arena.class_map().catch_all);
        let resolved = arena.resolve(node).expect("the catch-all entry resolves");
        let Form::Node { arcs, .. } = &resolved else {
            panic!("a node form");
        };
        assert!(
            arcs.is_dense(),
            "card 3, 2 arcs: the dense threshold is met"
        );
        assert_eq!(
            pairs_of(&resolved),
            vec![(0, NodeId(1)), (1, NodeId(1))],
            "the dense family iterates the submitted pairs"
        );
        let again = arena.intern(Anchor(1), node_form(&[(0, 1), (1, 1)]));
        assert_eq!(
            again, node,
            "the family choice is part of the key: C1 holds"
        );
    }

    #[test]
    fn the_unranked_universe_stays_on_the_catch_all() {
        let controller = TestController::bare();
        let mut arena = Arena::new(ControllerId(0), controller, Box::new(NoOperationObserver));
        arena.intern(Anchor(0), Form::Terminal(true));
        let node = arena.intern(Anchor(1), node_form(&[(0, 1), (1, 1)]));
        assert_eq!(
            arena.decode(node).0,
            arena.class_map().catch_all,
            "without rank the node keeps the full run"
        );
        let resolved = arena.resolve(node).expect("the catch-all entry resolves");
        let Form::Node { arcs, .. } = &resolved else {
            panic!("a node form");
        };
        assert!(!arcs.is_dense(), "without rank the run stays sorted");
        assert_eq!(pairs_of(&resolved), vec![(0, NodeId(1)), (1, NodeId(1))]);
    }

    #[test]
    fn the_open_domain_keeps_the_full_key_run() {
        let mut arena = Arena::new(
            ControllerId(0),
            OpenReading { keys: OpenTestKeys },
            Box::new(NoOperationObserver),
        );
        arena.intern(Anchor(0), Form::Terminal(true));
        let node = arena.intern(Anchor(1), node_form(&[(7, 1), (9, 1)]));
        assert_eq!(
            arena.class_bits(),
            1,
            "the open domain falls back to the low default width"
        );
        assert_eq!(
            arena.decode(node).0,
            arena.class_map().catch_all,
            "no lossless narrowing: the catch-all class"
        );
        assert_eq!(
            pairs_of(&arena.resolve(node).expect("the catch-all entry resolves")),
            vec![(7, NodeId(1)), (9, NodeId(1))],
            "the full key/value run, no loss"
        );
    }

    #[test]
    fn the_planes_carry_the_nodes_and_the_index() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(0), Form::Terminal(true));
        let node = arena.intern(Anchor(1), node_form(&[(1, 1)]));
        assert_eq!(arena.plan_of(node), Some(Plan::Principal));
        assert_eq!(
            arena.plan_of(arena.default_terminal()),
            Some(Plan::Principal),
            "the terminal singleton sits in the principal plane"
        );
        assert_eq!(arena.index_level(Level(0)), &[node], "the shadow index");
        let moved = arena.intern_plan(Anchor(1), node_form(&[(1, 1)]), Plan::Shadow);
        assert_eq!(moved, node, "the plane move lands on the same node");
        assert_eq!(arena.plan_of(node), Some(Plan::Shadow));
        assert_eq!(
            arena.intern(Anchor(1), node_form(&[(1, 1)])),
            node,
            "the plane move does not change the canonicity"
        );
    }

    #[test]
    fn the_light_gc_tombstones_without_compacting() {
        let mut arena = corpus_arena();
        let root = build_map(&mut arena, [4, 4]);
        let second_live = build_map(&mut arena, [4, 0]);
        let garbage = build_map(&mut arena, [0, 4]);
        assert_eq!(arena.node_count(), 12, "the corpus holds 12 slots");
        let stats = arena.collect_garbage(&[root, second_live, arena.default_terminal()]);
        assert_eq!(
            stats,
            StatsCollection {
                live: 10,
                collected: 2,
                compaction: false,
                mark_bytes: 16,
            },
            "dead x 4 < total: the tombstones stay, no compaction"
        );
        assert!(arena.resolve(root).is_ok(), "the root survives with its id");
        assert!(
            arena.resolve(second_live).is_ok(),
            "the second live chain survives"
        );
        assert_eq!(
            arena.resolve(garbage),
            Err(PoolError::UnknownNode(garbage)),
            "a collected id resolves to the typed error"
        );
        assert_eq!(arena.unique_len(), 8, "the two live chains of 4 nodes");
        assert_eq!(arena.last_remap().len(), 0, "the remap stays empty");
        assert_eq!(arena.metrics().collections, 1);
        assert_eq!(arena.metrics().dead, 2);
        assert_eq!(arena.metrics().live, 10);
    }

    #[test]
    fn the_memory_observability_counters_are_pinned() {
        let mut arena = corpus_arena();
        assert!(arena.layout_inline(), "the inline layout is the default");
        arena.set_layout_inline(false);
        assert!(!arena.layout_inline(), "the toggle flips the layout");
        arena.set_layout_inline(true);

        let root = build_map(&mut arena, [4, 4]);
        assert!(arena.resolve(root).is_ok(), "the map is interned");

        // MEM-14/MEM-19 counters: real values, not the 0/1 mutants.
        assert_eq!(
            arena.unique_len(),
            4,
            "one unique entry per node of the map"
        );
        assert!(
            arena.unique_bytes() >= 8,
            "the unique table holds real records, got {} bytes",
            arena.unique_bytes()
        );
        assert!(
            arena.arenas_bytes() >= 6 * size_of::<NodeId>(),
            "the class arenas hold real slots, got {} bytes",
            arena.arenas_bytes()
        );
        let metrics = arena.class_metrics();
        assert_eq!(metrics.len(), 2, "the terminal class and the exact class");
        assert_eq!((metrics[0].class, metrics[0].live), (0, 2));
        assert_eq!((metrics[1].class, metrics[1].live), (1, 4));

        // The end-to-end counter recomputed here with the same formula:
        // a constant or operator mutant diverges from it.
        let index: usize = arena
            .index_levels
            .values()
            .map(|nodes| nodes.len() * size_of::<NodeId>())
            .sum();
        let expected = (arena.unique_bytes() as f64 + arena.arenas_bytes() as f64 + index as f64)
            / arena.live().max(1) as f64;
        assert_eq!(
            arena.bytes_per_node(),
            expected,
            "the per-node cost is exact"
        );
        assert!(
            arena.bytes_per_node() > 4.0,
            "a live node costs more than its id"
        );
    }

    #[test]
    fn the_creation_and_compaction_counters_are_pinned() {
        let mut arena = corpus_arena();
        let root = build_map(&mut arena, [4, 4]);
        assert!(arena.resolve(root).is_ok(), "the map is interned");
        assert!(
            arena.metrics().creations >= 5,
            "every intern counts a creation, got {}",
            arena.metrics().creations
        );
        assert_eq!(arena.metrics().compactions, 0, "no garbage collection yet");
        build_map(&mut arena, [0, 3]);
        build_map(&mut arena, [1, 2]);
        build_map(&mut arena, [3, 0]);
        let stats = arena.collect_garbage(&[root, arena.default_terminal()]);
        assert!(stats.compaction, "the profiled compaction fires");
        assert_eq!(
            arena.metrics().compactions,
            1,
            "the compaction is counted once"
        );
    }

    #[test]
    fn the_gc_compacts_remaps_and_rebuilds_the_unique_table() {
        let mut arena = corpus_arena();
        let root = build_map(&mut arena, [4, 4]);
        let root_form = arena.resolve(root).expect("the root resolves");
        let garbage = build_map(&mut arena, [0, 3]);
        build_map(&mut arena, [1, 2]);
        build_map(&mut arena, [3, 0]);
        let total = arena.node_count();
        assert_eq!(total, 18, "2 terminals + 4 maps of 4 disjoint nodes");
        let stats = arena.collect_garbage(&[root, arena.default_terminal()]);
        assert_eq!(
            stats,
            StatsCollection {
                live: 6,
                collected: 12,
                compaction: true,
                mark_bytes: 16,
            },
            "dead x 4 >= total: the profiled compaction fires"
        );
        let remap = arena.last_remap();
        assert_eq!(remap.len(), total, "the remap covers every slot");
        let new_root = remap
            .get(&root)
            .and_then(|entry| *entry)
            .expect("the root was kept");
        assert_eq!(
            arena.resolve(garbage),
            Err(PoolError::UnknownNode(garbage)),
            "a collected id is gone from the compacted arena"
        );
        let resolved = arena.resolve(new_root).expect("the remapped root resolves");
        let Form::Node { level, arcs } = resolved else {
            panic!("a node form");
        };
        let Form::Node {
            level: old_level,
            arcs: old_arcs,
        } = root_form
        else {
            panic!("a node form");
        };
        assert_eq!(level, old_level, "the level survives the compaction");
        // Every child id went through the remap: the stored targets
        // were rewritten, none dangles.
        for ((old_key, old_target), (key, target)) in old_arcs.iter().zip(arcs.iter()) {
            assert_eq!(key, old_key);
            assert_eq!(
                remap.get(old_target).copied().flatten(),
                Some(*target),
                "the stored target went through the remap"
            );
        }
        assert_eq!(arena.unique_len(), 4, "the live chain of 4 nodes");
        // The live corpus still walks to its terminal.
        let mut walked = new_root;
        loop {
            match arena.resolve(walked).expect("the walk resolves") {
                Form::Terminal(true) => break,
                Form::Node { arcs, .. } => {
                    walked = *arcs.iter().next().expect("one arc per node").1;
                }
                Form::Terminal(false) => panic!("the walk left the live corpus"),
            }
        }
        // C1 across the rebuilt table: a re-interned map lands on the
        // remapped chain, not on a duplicate.
        let again = build_map(&mut arena, [4, 4]);
        assert_eq!(again, new_root, "the rebuilt unique table hits");
    }

    #[test]
    fn the_compaction_remaps_the_bases_of_the_live_sections() {
        let mut arena = ranked_arena(true);
        arena.intern(Anchor(0), Form::Terminal(true));
        for first in 0..3u8 {
            for second in 0..3u8 {
                if (first, second) == (0, 0) {
                    continue;
                }
                arena.create(&0, Anchor(1), node_form(&[(first, 1), (second, 1)]));
            }
        }
        let (handle, _) = arena.create(&0, Anchor(1), node_form(&[(1, 1)]));
        let live = handle.node;
        let stats = arena.collect_garbage(&[live, arena.default_terminal()]);
        assert!(stats.compaction, "the dead threshold fires the compaction");
        let new_live = arena
            .last_remap()
            .get(&live)
            .and_then(|entry| *entry)
            .expect("the live node was kept");
        assert!(
            arena.bases.contains_key(&new_live),
            "the base holder was remapped with its node"
        );
        for holder in arena.bases.keys() {
            assert!(
                arena.resolve(*holder).is_ok(),
                "every base holder resolves after the remap"
            );
        }
        let stored = arena.resolve(new_live).expect("the live node resolves");
        let base = arena.bases.get(&new_live).copied().flatten().unwrap_or(0);
        let (again, _) = arena.create(&base, Anchor(1), stored);
        assert_eq!(
            again.node, new_live,
            "the chain is deterministic after the remap"
        );
    }
}
