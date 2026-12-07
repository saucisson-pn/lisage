//! The step machinery (M2-8, issue #20, specification 3.1 and 7): the
//! attributed step transduction contract, the level memory it reads
//! and writes, and the runner that drives it over a pool in place.
//!
//! A step transduction is the smallest attributed unit of the SOCLE
//! grain: at every node of the input diagram it computes a local image
//! through [`StepTransduction::phi_out`], dispersing an inherited
//! channel `h` down the arcs ([`StepTransduction::phi_disp`]),
//! synthesizing one back up ([`StepTransduction::phi_aggr`]), reading
//! and writing a level memory keyed by `(node, level)` - the stateful
//! carrier the specification calls the token (section 7) - and
//! interning the image nodes through the pool port at the corpus
//! anchor, so a saturation can chain them into the running fixpoint.
//!
//! The runner ([`Transducer`]) is the memoizing driver: one pass over
//! the input diagram, the computed table keyed by `(fingerprint,
//! node, h, memory version)`. The version falsifies every memo cell
//! a memory write could have poisoned, which is the soundness
//! condition of a stateful carrier (statement L1 read at the step
//! grain): one version per level memory, the coarsest sound
//! granularity, so a single write retires the whole table.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Debug;
use std::hash::Hash;

use crate::interface::{Form, Level, NodeId, Pool};

/// Storage policy of the level memory carried by a runner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MemoryPolicy {
    /// The step is memoryless: a runner under this policy asserts that
    /// no phi-out returns a memory effect, so the computed table never
    /// goes stale and the pass is a pure function of the input node.
    NoMemory,
    /// The step is stateful: the runner keeps a level memory, applies
    /// the effects as the pass climbs, and versions the computed table
    /// after every write.
    PerLevel,
}

/// The level memory (M2-8, issue #20): the store the steps read and
/// write through their phi-out, keyed by `(node, level)` - the token of
/// the specification, section 7. The version counts the writes: the
/// runner mixes it into its computed-table key, so a write falsifies
/// exactly the memo cells the pass could have poisoned.
pub struct MemoryLevel<V: Clone + Eq + Hash + Debug> {
    entries: HashMap<(NodeId, Level), V>,
    version: u64,
}

impl<V: Clone + Eq + Hash + Debug> MemoryLevel<V> {
    /// The empty memory, version zero.
    pub fn new() -> Self {
        MemoryLevel {
            entries: HashMap::new(),
            version: 0,
        }
    }

    /// The write count, the staleness clock of the computed table.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Reads the token of one `(node, level)` cell, if the step wrote
    /// it on this runner.
    pub fn read(&self, node: NodeId, level: Level) -> Option<&V> {
        self.entries.get(&(node, level))
    }

    /// Writes one cell, returns the previous value, and ticks the
    /// version - the observable effect the runner keys on.
    pub fn write(&mut self, node: NodeId, level: Level, value: V) -> Option<V> {
        let previous = self.entries.insert((node, level), value);
        self.version += 1;
        previous
    }

    /// The number of stored cells.
    pub fn size(&self) -> usize {
        self.entries.len()
    }
}

impl<V: Clone + Eq + Hash + Debug> Default for MemoryLevel<V> {
    fn default() -> Self {
        MemoryLevel::new()
    }
}

/// The level-memory effect of one phi-out: the writes the step asks
/// the runner to apply, in order. Collected instead of applied in
/// place so the runner owns the policy (a NoMemory runner refuses the
/// effect, a PerLevel runner applies it and versions its table).
pub struct EffectMemory<V: Clone + Eq + Hash + Debug> {
    /// The writes to apply, in the order the step declared them.
    pub writes: Vec<(NodeId, Level, V)>,
}

impl<V: Clone + Eq + Hash + Debug> EffectMemory<V> {
    /// The empty effect of a memoryless phi-out.
    pub fn new() -> Self {
        EffectMemory { writes: Vec::new() }
    }

    /// The single-write effect: the token of one cell.
    pub fn one(node: NodeId, level: Level, value: V) -> Self {
        EffectMemory {
            writes: vec![(node, level, value)],
        }
    }

    /// Applies the writes to the runner memory, in order.
    pub fn apply(&self, memory: &mut MemoryLevel<V>) {
        for (node, level, value) in &self.writes {
            memory.write(*node, *level, value.clone());
        }
    }
}

impl<V: Clone + Eq + Hash + Debug> Default for EffectMemory<V> {
    fn default() -> Self {
        EffectMemory::new()
    }
}

/// The attributed step transduction contract (M2-8, issue #20): one
/// pass over a diagram reads every node through the pool port and
/// writes its image back through the same port. The inherited channel
/// `H` flows down the arcs, the synthesized channel `S` flows back
/// up, the payload `M` is the level memory the step reads and writes.
///
/// The phi-out takes the pool mutably and the context by value: the
/// step rebuilds what it needs from the resolved input (the raw arcs)
/// and the transduced children (the context arcs), interning the
/// image at the corpus anchor. It also takes the step mutably: a step
/// may hold its own helper state (a continuation memo, a fire
/// counter), which is why the runner never shares a step between two
/// visits of the same node - the computed table keys on the
/// fingerprint, the node, the channel and the memory version, not on
/// the step state.
pub trait StepTransduction: Send + Sync {
    /// The key type of the pool.
    type Key: Ord + Clone;
    /// The payload type of the pool.
    type Payload: Clone + PartialEq + Debug;
    /// The inherited channel: dispersed down the arcs by phi-disp.
    type H: Clone + Eq + Hash + Debug;
    /// The synthesized channel: aggregated back up by phi-aggr.
    type S: Clone + PartialEq + Debug;
    /// The level-memory payload: the token the step writes.
    type M: Clone + Eq + Hash + Debug;

    /// The fingerprint of the step: mixed into the runner computed
    /// table so two different steps never share a memo cell.
    fn fingerprint(&self) -> u64;

    /// The inherited channel at the root.
    fn h0(&self) -> Self::H;

    /// Disperses the inherited channel down one arc.
    fn phi_disp(&self, level: Level, h: &Self::H, key: &Self::Key) -> Self::H;

    /// Aggregates the synthesized channels of the children arcs into
    /// the one of this node.
    fn phi_aggr(
        &self,
        level: Level,
        h: &Self::H,
        arcs: &BTreeMap<Self::Key, (Option<Level>, Self::S)>,
    ) -> Self::S;

    /// Reads one terminal: the image of a leaf and its synthesized
    /// channel.
    fn psi<P: Pool<Key = Self::Key, Payload = Self::Payload>>(
        &self,
        pool: &mut P,
        payload: &Self::Payload,
        h: &Self::H,
    ) -> (NodeId, Self::S);

    /// Writes one node: the local image of this input node and the
    /// level-memory effect it asks the runner to apply. The context
    /// carries the resolved level, the inherited channel, the
    /// transduced children with their synthesized channels, the
    /// runner memory and the input node for a raw re-read.
    fn phi_out<P: Pool<Key = Self::Key, Payload = Self::Payload>>(
        &mut self,
        pool: &mut P,
        ctx: PhiOutContext<'_, Self>,
    ) -> (NodeId, EffectMemory<Self::M>)
    where
        Self: Sized;
}

/// The phi-out context: everything one local firing sees. The arcs are
/// the transduced children (node and synthesized channel); the input
/// node lets the step re-resolve the raw arcs when the event reads
/// the original spelling rather than the image.
pub struct PhiOutContext<'a, T: StepTransduction> {
    /// The level of the input node.
    pub level: Level,
    /// The inherited channel at this node.
    pub h: &'a T::H,
    /// The transduced children, by arc key.
    pub arcs: BTreeMap<T::Key, (NodeId, T::S)>,
    /// The runner memory, as read by the step.
    pub memory: &'a MemoryLevel<T::M>,
    /// The input node, for a raw re-read.
    pub input: NodeId,
}

/// The step runner (M2-8, issue #20): one memoizing pass of a step
/// transduction over a diagram held in the pool. The computed table
/// keys on `(fingerprint, node, h, memory version)`; terminals are
/// never memoized (they read through psi), the node key is computed
/// at the entry with the version the pass entered with, and the cell
/// is inserted after the effect applied - so a write by this node
/// poisons neither its own result nor the subtree above it that
/// already computed with the stale version, because those cells carry
/// the older version and the next pass recomputes them.
/// One computed-table cell: the image node and its synthesized channel.
type MemoCell<T> = (NodeId, <T as StepTransduction>::S);

/// The computed-table key: `(fingerprint, node, inherited channel,
/// memory version)`.
type MemoKey<T> = (u64, NodeId, <T as StepTransduction>::H, u64);

pub struct Transducer<T: StepTransduction> {
    step: T,
    memo: HashMap<MemoKey<T>, MemoCell<T>>,
    memory: MemoryLevel<T::M>,
    policy: MemoryPolicy,
}

impl<T: StepTransduction> Transducer<T> {
    /// A memoryless runner over the step.
    pub fn new(step: T) -> Self {
        Transducer::with_policy(step, MemoryPolicy::NoMemory)
    }

    /// A runner under an explicit memory policy.
    pub fn with_policy(step: T, policy: MemoryPolicy) -> Self {
        Transducer {
            step,
            memo: HashMap::new(),
            memory: MemoryLevel::new(),
            policy,
        }
    }

    /// The driven step.
    pub fn step(&self) -> &T {
        &self.step
    }

    /// The size of the computed table.
    pub fn size_memo(&self) -> usize {
        self.memo.len()
    }

    /// The level memory of the runner.
    pub fn memory(&self) -> &MemoryLevel<T::M> {
        &self.memory
    }

    /// Runs the step over one node from the root channel.
    pub fn run_same_pool<P: Pool<Key = T::Key, Payload = T::Payload>>(
        &mut self,
        pool: &mut P,
        node: NodeId,
    ) -> (NodeId, T::S) {
        let h0 = self.step.h0();
        self.visit(pool, node, h0)
    }

    /// Runs the step over one node from an explicit channel - the
    /// entry the saturation kernels use for the in-place rounds.
    pub fn run_same_pool_from<P: Pool<Key = T::Key, Payload = T::Payload>>(
        &mut self,
        pool: &mut P,
        node: NodeId,
        h: T::H,
    ) -> (NodeId, T::S) {
        self.visit(pool, node, h)
    }

    /// The memoizing visit of one node.
    fn visit<P: Pool<Key = T::Key, Payload = T::Payload>>(
        &mut self,
        pool: &mut P,
        node: NodeId,
        h: T::H,
    ) -> (NodeId, T::S) {
        let key = (
            self.step.fingerprint(),
            node,
            h.clone(),
            self.memory.version(),
        );
        if let Some(hit) = self.memo.get(&key) {
            return hit.clone();
        }
        let form = pool
            .resolve(node)
            .expect("the pool resolves interned nodes");
        let (result, synthesized) = match form {
            Form::Terminal(payload) => self.step.psi(pool, &payload, &h),
            Form::Node { level, arcs } => {
                let mut children = BTreeMap::new();
                let mut rising = BTreeMap::new();
                for (arc, target) in arcs {
                    let h_arc = self.step.phi_disp(level, &h, &arc);
                    let (child_result, child_s) = self.visit(pool, target, h_arc);
                    let child_level = match pool
                        .resolve(target)
                        .expect("the pool resolves interned nodes")
                    {
                        Form::Node { level, .. } => Some(level),
                        Form::Terminal(_) => None,
                    };
                    rising.insert(arc.clone(), (child_level, child_s.clone()));
                    children.insert(arc, (child_result, child_s));
                }
                let synthesized = self.step.phi_aggr(level, &h, &rising);
                let ctx = PhiOutContext {
                    level,
                    h: &h,
                    arcs: children,
                    memory: &self.memory,
                    input: node,
                };
                let (node_result, effect) = self.step.phi_out(pool, ctx);
                assert!(
                    self.policy == MemoryPolicy::PerLevel || effect.writes.is_empty(),
                    "the NoMemory policy forbids level-memory writes"
                );
                effect.apply(&mut self.memory);
                (node_result, synthesized)
            }
        };
        self.memo.insert(key, (result, synthesized.clone()));
        (result, synthesized)
    }
}

/// The shared test universe of the core modules (M2-8, issue #20): the
/// increment instance over a one-key axis. The step is memoryless -
/// the closure of `{0}` under the increment is `{0, 1}`, which
/// saturates in two rounds and lets the kernel tests observe the
/// interned fixpoint without a large corpus. The token step writes one
/// memory cell per phi-out, the observable of the versioning tests.
#[cfg(test)]
pub(crate) mod test_universe {
    use super::*;

    use crate::arena::Arena;
    use crate::interface::{Controller, ControllerId, Fingerprint, KeyAlgebra};
    use crate::observer::NoOperationObserver;
    use crate::transduction::ANCHOR;
    use crate::transduction::{MapAxis, MapKeyAxis, merge};

    /// Keys of the increment universe: cardinality two at every level.
    #[derive(Clone)]
    pub struct IncKeys;

    impl KeyAlgebra for IncKeys {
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

    /// Reading controller of the increment universe: the conventional
    /// chain over the increment keys.
    #[derive(Clone)]
    pub struct IncReading {
        pub keys: IncKeys,
    }

    impl Controller for IncReading {
        type Key = u8;
        type Payload = bool;
        type Argument = ();
        type Keys = IncKeys;

        fn fingerprint(&self) -> Fingerprint {
            Fingerprint::compose(true, true, false, None, 0, None)
        }

        fn keys(&self) -> &IncKeys {
            &self.keys
        }

        fn default_payload(&self) -> bool {
            false
        }
    }

    /// The one-key axis of the increment universe.
    pub fn inc_axis() -> MapAxis<u8> {
        MapAxis::new(vec![MapKeyAxis {
            presence: Level(0),
            present: 1,
            absent: 0,
            value: Level(1),
            values: vec![0, 1],
        }])
    }

    /// The increment pool: an arena over the increment reading.
    pub fn inc_pool() -> Arena<IncReading> {
        Arena::new(
            ControllerId(0),
            IncReading { keys: IncKeys },
            Box::new(NoOperationObserver),
        )
    }

    /// The diagram of the singleton `{0}` over the increment axis.
    pub fn inc_initial<P: Pool<Key = u8, Payload = bool>>(pool: &mut P) -> NodeId {
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        let value = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(1),
                arcs: [(0u8, top)].into_iter().collect(),
            },
        );
        pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: [(1u8, value)].into_iter().collect(),
            },
        )
    }

    /// The increment step: at the value level, every stored cell also
    /// stores its successor (clamped to the declared universe), the
    /// smallest firing that reaches a fixpoint in two rounds.
    #[derive(Clone)]
    pub struct IncStep {
        axis: MapAxis<u8>,
        controller: IncReading,
    }

    impl IncStep {
        pub fn new() -> Self {
            IncStep {
                axis: inc_axis(),
                controller: IncReading { keys: IncKeys },
            }
        }
    }

    impl StepTransduction for IncStep {
        type Key = u8;
        type Payload = bool;
        type H = ();
        type S = ();
        type M = ();

        fn fingerprint(&self) -> u64 {
            0x11C0_0000_0000_0001
        }

        fn h0(&self) {}

        fn phi_disp(&self, _level: Level, _h: &(), _key: &u8) {}

        fn phi_aggr(&self, _level: Level, _h: &(), _arcs: &BTreeMap<u8, (Option<Level>, ())>) {}

        fn psi<P: Pool<Key = u8, Payload = bool>>(
            &self,
            pool: &mut P,
            payload: &bool,
            _h: &(),
        ) -> (NodeId, ()) {
            (pool.intern(ANCHOR, Form::Terminal(*payload)), ())
        }

        fn phi_out<P: Pool<Key = u8, Payload = bool>>(
            &mut self,
            pool: &mut P,
            ctx: PhiOutContext<'_, Self>,
        ) -> (NodeId, EffectMemory<()>) {
            let mut outputs: BTreeMap<u8, NodeId> = ctx
                .arcs
                .iter()
                .map(|(key, (node, _))| (*key, *node))
                .collect();
            if ctx.level == self.axis.entry(0).value {
                let form = pool
                    .resolve(ctx.input)
                    .expect("the pool resolves interned nodes");
                if let Form::Node { arcs, .. } = form {
                    for (value, child) in arcs {
                        if value < 1 {
                            match outputs.get(&(value + 1)).copied() {
                                Some(previous) => {
                                    let joined =
                                        merge(pool, &self.controller, &self.axis, previous, child);
                                    outputs.insert(value + 1, joined);
                                }
                                None => {
                                    outputs.insert(value + 1, child);
                                }
                            }
                        }
                    }
                }
            }
            let node = pool.intern(
                ANCHOR,
                Form::Node {
                    level: ctx.level,
                    arcs: outputs,
                },
            );
            (node, EffectMemory::new())
        }
    }

    /// The token step: the identity image with one memory write per
    /// phi-out, the observable of the versioning tests (the fire
    /// counter reads through the mutable step receiver).
    pub struct TokenStep {
        fires: u32,
    }

    impl TokenStep {
        pub fn new() -> Self {
            TokenStep { fires: 0 }
        }

        pub fn fires(&self) -> u32 {
            self.fires
        }
    }

    impl StepTransduction for TokenStep {
        type Key = u8;
        type Payload = bool;
        type H = ();
        type S = ();
        type M = bool;

        fn fingerprint(&self) -> u64 {
            0x70C0_0000_0000_0001
        }

        fn h0(&self) {}

        fn phi_disp(&self, _level: Level, _h: &(), _key: &u8) {}

        fn phi_aggr(&self, _level: Level, _h: &(), _arcs: &BTreeMap<u8, (Option<Level>, ())>) {}

        fn psi<P: Pool<Key = u8, Payload = bool>>(
            &self,
            pool: &mut P,
            payload: &bool,
            _h: &(),
        ) -> (NodeId, ()) {
            (pool.intern(ANCHOR, Form::Terminal(*payload)), ())
        }

        fn phi_out<P: Pool<Key = u8, Payload = bool>>(
            &mut self,
            pool: &mut P,
            ctx: PhiOutContext<'_, Self>,
        ) -> (NodeId, EffectMemory<bool>) {
            self.fires += 1;
            let arcs = ctx
                .arcs
                .into_iter()
                .map(|(key, (node, _))| (key, node))
                .collect();
            let node = pool.intern(
                ANCHOR,
                Form::Node {
                    level: ctx.level,
                    arcs,
                },
            );
            (node, EffectMemory::one(ctx.input, ctx.level, true))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_universe::{IncStep, TokenStep, inc_initial, inc_pool};
    use super::*;

    #[test]
    fn the_runner_memoizes_a_memoryless_pass() {
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let mut runner = Transducer::new(IncStep::new());
        let (first, _) = runner.run_same_pool(&mut pool, initial);
        let size = runner.size_memo();
        let (second, _) = runner.run_same_pool(&mut pool, initial);
        assert_eq!(
            first, second,
            "a memoryless pass is a pure function of the node"
        );
        assert_eq!(
            runner.size_memo(),
            size,
            "the second pass hits the computed table"
        );
    }

    #[test]
    fn the_memory_versions_the_computed_table() {
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let mut runner = Transducer::with_policy(TokenStep::new(), MemoryPolicy::PerLevel);
        let (first, _) = runner.run_same_pool(&mut pool, initial);
        assert_eq!(runner.step().fires(), 2, "the pass visits both nodes");
        assert_eq!(runner.memory().size(), 2, "both nodes wrote their token");
        assert_eq!(runner.memory().version(), 2, "one version tick per write");
        let (second, _) = runner.run_same_pool(&mut pool, initial);
        assert_eq!(first, second, "the identity image is stable");
        assert_eq!(
            runner.step().fires(),
            4,
            "the writes falsified the memo cells"
        );
        assert_eq!(runner.memory().size(), 2, "the same cells are rewritten");
        assert_eq!(runner.memory().version(), 4, "the version keeps ticking");
    }

    #[test]
    fn the_computed_table_size_is_absolute() {
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let mut runner = Transducer::new(IncStep::new());
        let _ = runner.run_same_pool(&mut pool, initial);
        assert_eq!(
            runner.size_memo(),
            3,
            "the computed table holds the three nodes the pass visited"
        );
    }

    #[test]
    fn the_memory_read_returns_the_written_token() {
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let mut runner = Transducer::with_policy(TokenStep::new(), MemoryPolicy::PerLevel);
        let _ = runner.run_same_pool(&mut pool, initial);
        assert!(
            runner.memory().read(initial, Level(0)).is_some(),
            "the root cell was written during the pass"
        );
    }

    #[test]
    #[should_panic(expected = "the NoMemory policy forbids level-memory writes")]
    fn no_memory_rejects_the_token() {
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let mut runner = Transducer::new(TokenStep::new());
        let _ = runner.run_same_pool(&mut pool, initial);
    }
}
