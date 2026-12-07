//! Arena (M2-5, issue #17): the hash-consed pool implementing the
//! `Pool` port - canonical storage keyed on (controller, anchor,
//! reduced form), creation order never moved (ADR-0103, draft). The
//! SOCLE reduction chain executes at every node-form handle creation,
//! children before parents (ADR-0102, draft): R-fix at the seam on
//! the incoming edge, R-section through the designated group (the
//! base argument rising onto the incoming edge), R-absorb,
//! R-transparent, R-share at the unique table.
//!
//! The pool stays blind: the accumulated channel history never enters
//! storage, it lives on the edges, carried by the caller. The section
//! base of each node - the reading convention of its stored form, a
//! per-node structural datum like its level - is remembered so a chain
//! that lands on an existing node returns the argument that node's
//! form reads through; it is not a channel-history term.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;

use lisage_algebra::interface::{
    Anchor, ArcRun, Controller, ControllerId, CycleGroup, Form, Handle, KeyAlgebra, Level, NodeId,
    Pool, PoolError,
};
use lisage_algebra::reduction::{self, Reduced};

use crate::observer::{CoreEvent, Observer, ReductionRule};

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
    /// Stored forms, creation order: `NodeId` is the index, never
    /// moved.
    nodes: Vec<Form<C::Key, C::Payload>>,
    /// Unique table (R-share): (anchor, reduced form) -> node.
    unique: HashMap<UniqueKey<C>, NodeId>,
    /// Terminal singletons, keyed by payload only: the anchor does not
    /// enter terminal canonicity.
    terminals: HashMap<C::Payload, NodeId>,
    /// Section base of each node (R-section): the argument its stored
    /// form reads through, `None` for terminals and for forms created
    /// without a designated group.
    bases: Vec<Option<C::Argument>>,
}

impl<C: Controller> Arena<C>
where
    C::Key: Clone + Eq + Hash + Ord + Debug + Send + Sync,
    C::Payload: Clone + Eq + Hash,
    C::Argument: Clone,
{
    /// New arena. The default terminal (D_delta = D^def, statement A8)
    /// is interned first, `NodeId(0)`: the empty form of R-transparent
    /// collapses to it from the first creation on, and the chain's
    /// guards read it from the start.
    pub fn new(controller_id: ControllerId, controller: C, observer: Box<dyn Observer>) -> Self {
        let payload = controller.default_payload();
        let mut arena = Arena {
            controller_id,
            controller,
            observer,
            nodes: Vec::new(),
            unique: HashMap::new(),
            terminals: HashMap::new(),
            bases: Vec::new(),
        };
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
        let node = NodeId(self.nodes.len() as u32);
        self.nodes.push(Form::Terminal(payload.clone()));
        self.bases.push(None);
        self.terminals.insert(payload, node);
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
            self.emit(landed, anchor, true);
        } else if !collapsed {
            self.emit(landed, anchor, false);
        }
        let risen = if collapsed {
            // The collapsed form never stored: its section never
            // happened. The caller lands on the target, whose stored
            // form reads through the target's own base, recorded at
            // its creation.
            self.bases.get(landed.0 as usize).cloned().flatten()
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
    /// reduced form is the chain's output. Returns the node and
    /// whether the table hit.
    fn intern_reduced(
        &mut self,
        anchor: Anchor,
        level: Level,
        base: Option<C::Argument>,
        arcs: ArcRun<C::Key>,
    ) -> (NodeId, bool) {
        let form = Form::Node { level, arcs };
        if let Some(node) = self.unique.get(&(anchor, form.clone())).copied() {
            return (node, true);
        }
        let node = NodeId(self.nodes.len() as u32);
        self.nodes.push(form.clone());
        self.bases.push(base);
        self.unique.insert((anchor, form), node);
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
    C::Key: Clone + Eq + Hash + Ord + Debug + Send + Sync,
    C::Payload: Clone + Eq + Hash + Send + Sync,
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
        self.nodes
            .get(node.0 as usize)
            .cloned()
            .ok_or(PoolError::UnknownNode(node))
    }

    fn handle(&self, node: NodeId, anchor: Anchor) -> Handle {
        self.handle_of(node, anchor)
    }

    fn node_count(&self) -> usize {
        self.nodes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::interface::{CycleGroup, Fingerprint, FixingPolicy, KeyAlgebra};
    use crate::observer::NoOperationObserver;
    use std::sync::Arc;
    use std::sync::Mutex;

    /// Key algebra of the test universe: three keys, default 0.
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

    fn node_form(pairs: &[(u8, u32)]) -> Form<u8, bool> {
        Form::Node {
            level: Level(0),
            arcs: pairs.iter().map(|(k, t)| (*k, NodeId(*t))).collect(),
        }
    }

    fn stored_arcs(form: &Form<u8, bool>) -> BTreeMap<u8, NodeId> {
        match form {
            Form::Node { arcs, .. } => arcs
                .iter()
                .map(|(key, target)| (key.clone(), *target))
                .collect(),
            Form::Terminal(_) => BTreeMap::new(),
        }
    }

    #[test]
    fn new_interns_the_default_terminal_first() {
        let arena = conventional_arena();
        assert_eq!(arena.node_count(), 1);
        assert_eq!(arena.default_terminal(), NodeId(0));
        assert_eq!(arena.resolve(NodeId(0)), Ok(Form::Terminal(false)));
    }

    #[test]
    fn terminals_are_pool_wide_singletons() {
        let mut arena = conventional_arena();
        let first = arena.intern(Anchor(1), Form::Terminal(true));
        let second = arena.intern(Anchor(9), Form::Terminal(true));
        assert_eq!(first, NodeId(1));
        assert_eq!(first, second);
        assert_eq!(arena.node_count(), 2);
    }

    #[test]
    fn the_same_reduced_form_interns_to_one_node() {
        let mut arena = conventional_arena();
        let first = arena.intern(Anchor(1), node_form(&[(1, 1)]));
        let count = arena.node_count();
        let second = arena.intern(Anchor(1), node_form(&[(1, 1)]));
        assert_eq!(first, second);
        assert_eq!(arena.node_count(), count);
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
    fn create_refuses_a_fixing_policy_at_this_grain() {
        let mut controller = TestController::conventional();
        controller.fixing = FixingPolicy::PositionFixing;
        let mut arena = Arena::new(ControllerId(0), controller, Box::new(NoOperationObserver));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            arena.create(&0, Anchor(1), node_form(&[(1, 1)]))
        }));
        assert!(
            result.is_err(),
            "the fixing faces land with the channel terms"
        );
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
    fn the_pool_port_serves_the_arena() {
        let mut arena = conventional_arena();
        arena.intern(Anchor(1), Form::Terminal(true));
        let pool: &mut dyn Pool<Key = u8, Payload = bool> = &mut arena;
        assert_eq!(pool.controller_id(), ControllerId(0));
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
        assert_eq!(seen(), vec!["intern"]);
        arena.intern(Anchor(1), node_form(&[(1, 1)]));
        assert_eq!(seen(), vec!["intern", "share"]);
        mirror.lock().expect("observer lock poisoned").clear();
        arena.intern(Anchor(2), node_form(&[(2, 0)]));
        assert_eq!(seen(), vec!["reduce-absorb", "reduce-transparent"]);
        mirror.lock().expect("observer lock poisoned").clear();
        arena.intern(Anchor(3), node_form(&[(0, 0), (1, 1)]));
        assert_eq!(seen(), vec!["reduce-absorb", "intern"]);
    }
}
