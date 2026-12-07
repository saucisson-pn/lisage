//! Statement T3 (M2-8, issue #20): expressiveness of the attributed
//! transductions. The golden-thread events saturate, through the two
//! kernels of lisage-core, to the reachable space of the explicit
//! oracle (specification 7): a step transduction local to the ring
//! axis closes under the dining events, and every oracle state walks
//! the saturated corpus as a member. The non-local segments of the
//! specification example (read one key, write another) compile as
//! continuation rewrites materialized in the pool - one local fire
//! plus one memoized rewrite per touched level, poly(w) - and the
//! level memory carries its token observably: the same runner
//! suppresses a repeat fire, the falsified computed table recomputes
//! it. The statement is falsified by any divergence between the
//! saturated corpus and the explicit oracle.

mod common;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use common::DiningStep;
use common::RING_PRESENT;
use common::RingKeys;
use common::RingReading;
use common::map_diagram;
use common::ring_axis;
use common::walk_reading;
use lisage_bench::philosophers;
use lisage_bench::philosophers::Cell;
use lisage_core::arena::Arena;
use lisage_core::inplace::saturate_in_place;
use lisage_core::interface::Controller;
use lisage_core::interface::ControllerId;
use lisage_core::interface::Fingerprint;
use lisage_core::interface::Form;
use lisage_core::interface::KeyAlgebra;
use lisage_core::interface::Level;
use lisage_core::interface::NodeId;
use lisage_core::interface::Pool;
use lisage_core::observer::NoOperationObserver;
use lisage_core::observer::Observer;
use lisage_core::saturate::PolicySaturation;
use lisage_core::saturate::RestrictedToLevels;
use lisage_core::saturate::ResultSaturation;
use lisage_core::saturate::SaturationParameters;
use lisage_core::saturate::saturate;
use lisage_core::step::{EffectMemory, MemoryPolicy, PhiOutContext, StepTransduction, Transducer};
use lisage_core::trace::TraceEvent;
use lisage_core::transduction::{ANCHOR, MapAxis, MapKeyAxis, count, merge};

/// The dining pool: the corpus arena over the ring reading.
fn dining_pool() -> Arena<RingReading> {
    Arena::new(
        ControllerId(0),
        RingReading { keys: RingKeys },
        Box::new(NoOperationObserver),
    )
}

/// The static value-level schedule of the ring axis.
fn dining_static_policy(size: usize) -> PolicySaturation {
    PolicySaturation::Static((0..size).map(|index| Level(2 * index as u32 + 1)).collect())
}

/// Runs the round kernel of the dining step over one pool.
fn saturate_dining(
    step: &DiningStep,
    policy: &PolicySaturation,
    pool: &mut Arena<RingReading>,
    axis: &MapAxis<u8>,
    initial: NodeId,
    size: usize,
) -> ResultSaturation {
    let controller = RingReading { keys: RingKeys };
    let mut params = SaturationParameters {
        observer: None,
        step,
        policy,
        pool,
        controller: &controller,
        axis,
        initial,
        number_levels: 2 * size as u32,
    };
    saturate(&mut params).expect("the dining saturation terminates")
}

/// The assignment of one ring state, at the walk spelling.
fn assignment(cells: &[u64]) -> Vec<(usize, Option<u8>)> {
    cells
        .iter()
        .enumerate()
        .map(|(index, &cell)| (index, Some(cell as u8)))
        .collect()
}

#[test]
fn test_t3_the_runner_memoizes_per_node() {
    let size = 3usize;
    let axis = ring_axis(size);
    let mut pool = dining_pool();
    let initial = map_diagram(&mut pool, &axis, &[Cell::ThinkFree.as_u64(); 3]);
    let mut runner = Transducer::with_policy(DiningStep::new(size), MemoryPolicy::PerLevel);
    let (first, _) = runner.run_same_pool(&mut pool, initial);
    let size_memo = runner.size_memo();
    let (second, _) = runner.run_same_pool(&mut pool, initial);
    assert_eq!(
        first, second,
        "the dining step is memoryless, the image is pure"
    );
    assert_eq!(
        runner.size_memo(),
        size_memo,
        "the second pass hits the table"
    );
}

// ---------------------------------------------------------------------------
// The transfer instance (specification 7): read key a, write key b.
// ---------------------------------------------------------------------------

/// The fingerprint salt of the transfer step.
const SEL_TRANSFER: u64 = 0x7A5F_0000_0000_0000;

/// Keys of the transfer example: two presence edges, three values.
#[derive(Clone)]
struct TransferKeys;

impl KeyAlgebra for TransferKeys {
    type Key = u8;

    fn normal_form(&self, key: &u8) -> u8 {
        *key
    }

    fn cardinality(&self, level: Level) -> u64 {
        if level.0.is_multiple_of(2) { 2 } else { 3 }
    }

    fn default(&self, _level: Level) -> u8 {
        0
    }
}

/// The reading controller of the transfer example.
#[derive(Clone)]
struct TransferReading {
    keys: TransferKeys,
}

impl Controller for TransferReading {
    type Key = u8;
    type Payload = bool;
    type Argument = ();
    type Keys = TransferKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(true, true, false, None, 0, None)
    }

    fn keys(&self) -> &TransferKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }
}

/// The axis of the transfer example: two keys over `{0, 1, 2}`.
fn transfer_axis() -> MapAxis<u8> {
    MapAxis::new(vec![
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
            values: vec![0, 1, 2],
        },
    ])
}

/// The transfer step (specification 7): at the value level of key a,
/// a stored cell of one or more decrements itself and increments the
/// continuation (the continuation rewrite); the level memory holds
/// the token "this node already produced its decrement", so a runner
/// revisiting the node suppresses the fire - the observable of the
/// stateful carrier.
#[derive(Clone)]
struct TransferStep {
    axis: MapAxis<u8>,
    controller: TransferReading,
    increment_memo: HashMap<NodeId, NodeId>,
}

impl TransferStep {
    fn new() -> Self {
        TransferStep {
            axis: transfer_axis(),
            controller: TransferReading { keys: TransferKeys },
            increment_memo: HashMap::new(),
        }
    }

    fn dead<P: Pool<Key = u8, Payload = bool>>(&self, pool: &mut P) -> NodeId {
        pool.intern(ANCHOR, Form::Terminal(self.controller.default_payload()))
    }

    fn raw_arcs<P: Pool<Key = u8, Payload = bool>>(
        &self,
        pool: &P,
        node: NodeId,
    ) -> BTreeMap<u8, NodeId> {
        match pool
            .resolve(node)
            .expect("the pool resolves interned nodes")
        {
            Form::Node { arcs, .. } => arcs.iter().map(|(key, target)| (*key, *target)).collect(),
            Form::Terminal(_) => BTreeMap::new(),
        }
    }

    /// The continuation of a fired arc: the identity through the
    /// descent of the source key, the increment at the value level of
    /// the target key. The fired arcs keep no identity image - the
    /// original word remains through the additive merge - so a
    /// half-event (the word kept but not incremented) cannot appear.
    fn increment<P: Pool<Key = u8, Payload = bool>>(
        &mut self,
        pool: &mut P,
        node: NodeId,
    ) -> NodeId {
        if let Some(result) = self.increment_memo.get(&node) {
            return *result;
        }
        let form = pool
            .resolve(node)
            .expect("the pool resolves interned nodes");
        let result = match form {
            Form::Terminal(payload) => {
                if payload {
                    node
                } else {
                    self.dead(pool)
                }
            }
            Form::Node { level, arcs } if level == self.axis.entry(1).value => {
                let mut outputs = BTreeMap::new();
                for (value, child) in arcs {
                    // The declared universe of the example is {0, 1,
                    // 2}: the increment past its top drops the arc.
                    if value < 2 {
                        outputs.insert(value + 1, child);
                    }
                }
                pool.intern(
                    ANCHOR,
                    Form::Node {
                        level,
                        arcs: outputs.into(),
                    },
                )
            }
            Form::Node { level, arcs } => {
                let mut rebuilt = BTreeMap::new();
                for (key, child) in arcs {
                    let image = self.increment(pool, child);
                    rebuilt.insert(key, image);
                }
                pool.intern(
                    ANCHOR,
                    Form::Node {
                        level,
                        arcs: rebuilt.into(),
                    },
                )
            }
        };
        self.increment_memo.insert(node, result);
        result
    }
}

impl StepTransduction for TransferStep {
    type Key = u8;
    type Payload = bool;
    type H = ();
    type S = ();
    type M = bool;

    fn fingerprint(&self) -> u64 {
        SEL_TRANSFER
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
        if let Some((0, true)) = self.axis.position(&ctx.level) {
            let value_level = self.axis.entry(0).value;
            if ctx.memory.read(ctx.input, value_level).is_some() {
                return (ctx.input, EffectMemory::new());
            }
            let mut outputs: BTreeMap<u8, NodeId> = BTreeMap::new();
            let mut fired = false;
            for (value, child) in self.raw_arcs(pool, ctx.input) {
                if value >= 1 {
                    fired = true;
                    let image = self.increment(pool, child);
                    match outputs.get(&(value - 1)).copied() {
                        Some(previous) => {
                            let joined = merge(pool, &self.controller, &self.axis, previous, image);
                            outputs.insert(value - 1, joined);
                        }
                        None => {
                            outputs.insert(value - 1, image);
                        }
                    }
                } else {
                    let Some((transduced, _)) = ctx.arcs.get(&value) else {
                        panic!("the transduced child of a stored arc exists");
                    };
                    outputs.insert(value, *transduced);
                }
            }
            let node = pool.intern(
                ANCHOR,
                Form::Node {
                    level: ctx.level,
                    arcs: outputs.into(),
                },
            );
            let effect = if fired {
                EffectMemory::one(ctx.input, value_level, true)
            } else {
                EffectMemory::new()
            };
            (node, effect)
        } else {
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
            (node, EffectMemory::new())
        }
    }
}

/// The transfer pool: the corpus arena over the transfer reading.
fn transfer_pool() -> Arena<TransferReading> {
    Arena::new(
        ControllerId(0),
        TransferReading { keys: TransferKeys },
        Box::new(NoOperationObserver),
    )
}

/// The explicit oracle of the transfer example: the closure of the
/// two seed words under "decrement a, increment b, clamped to the
/// declared universe".
fn transfer_oracle() -> BTreeSet<(u8, u8)> {
    let mut current: BTreeSet<(u8, u8)> = [(2u8, 0u8), (2, 1)].into_iter().collect();
    loop {
        let mut after = current.clone();
        for &(a, b) in &current {
            if a >= 1 && b < 2 {
                after.insert((a - 1, b + 1));
            }
        }
        if after == current {
            return current;
        }
        current = after;
    }
}

/// The arcs of the value level of key a under one image root.
fn transfer_value_arcs(pool: &Arena<TransferReading>, root: NodeId) -> BTreeSet<u8> {
    let form = pool
        .resolve(root)
        .expect("the pool resolves interned nodes");
    let Form::Node { arcs, .. } = form else {
        panic!("the image root sits at the presence level of key a");
    };
    let value_node = arcs[&RING_PRESENT];
    let form = pool
        .resolve(value_node)
        .expect("the pool resolves interned nodes");
    let Form::Node { arcs, .. } = form else {
        panic!("the present continuation sits at the value level of key a");
    };
    arcs.keys().copied().collect()
}

#[test]
fn test_t3_the_level_memory_tokens_the_transfer_fire() {
    let axis = transfer_axis();
    let mut pool = transfer_pool();
    let initial = map_diagram(&mut pool, &axis, &[2, 0]);
    let mut runner = Transducer::with_policy(TransferStep::new(), MemoryPolicy::PerLevel);
    let (first, _) = runner.run_same_pool(&mut pool, initial);
    assert_ne!(first, initial, "the first pass fires the decrement");
    assert_eq!(runner.memory().size(), 1, "the fired node wrote its token");
    assert!(runner.memory().version() >= 1, "the version ticked");
    assert_eq!(
        transfer_value_arcs(&pool, first),
        BTreeSet::from([1u8]),
        "the stored cell 2 decremented to 1"
    );
    let memo_before = runner.size_memo();
    let (second, _) = runner.run_same_pool(&mut pool, initial);
    assert_eq!(second, initial, "the token suppressed the repeat fire");
    assert_eq!(
        transfer_value_arcs(&pool, second),
        BTreeSet::from([2u8]),
        "the suppressed pass keeps the original arcs"
    );
    assert!(
        runner.size_memo() > memo_before,
        "the version falsified the computed table"
    );
    let mut fresh = Transducer::with_policy(TransferStep::new(), MemoryPolicy::PerLevel);
    let (third, _) = fresh.run_same_pool(&mut pool, initial);
    assert_eq!(third, first, "a fresh runner refires the decrement");
}

#[test]
#[should_panic(expected = "the NoMemory policy forbids level-memory writes")]
fn test_t3_no_memory_rejects_the_token() {
    let axis = transfer_axis();
    let mut pool = transfer_pool();
    let initial = map_diagram(&mut pool, &axis, &[2, 0]);
    let mut runner = Transducer::new(TransferStep::new());
    let _ = runner.run_same_pool(&mut pool, initial);
}

#[test]
fn test_t3_the_transfer_saturates_the_explicit_oracle() {
    let axis = transfer_axis();
    let mut pool = transfer_pool();
    let left = map_diagram(&mut pool, &axis, &[2, 0]);
    let right = map_diagram(&mut pool, &axis, &[2, 1]);
    let initial = merge(
        &mut pool,
        &TransferReading { keys: TransferKeys },
        &axis,
        left,
        right,
    );
    let oracle = transfer_oracle();
    assert_eq!(
        oracle,
        BTreeSet::from([(2u8, 0u8), (2, 1), (1, 1), (1, 2), (0, 2)]),
        "the pinned closure of the specification example"
    );
    let step = TransferStep::new();
    let controller = TransferReading { keys: TransferKeys };
    let static_policy = PolicySaturation::Static(vec![Level(1), Level(3)]);
    let mut params = SaturationParameters {
        observer: None,
        step: &step,
        policy: &static_policy,
        pool: &mut pool,
        controller: &controller,
        axis: &axis,
        initial,
        number_levels: 4,
    };
    let result = saturate(&mut params).expect("the transfer saturates");
    assert_eq!(
        count(&pool, &controller, &axis, result.node),
        u64::try_from(oracle.len()).expect("the oracle is small"),
        "the saturated corpus counts the closure"
    );
    for &(a, b) in &oracle {
        let walked = walk_reading(
            &pool,
            &axis,
            &[(0usize, Some(a)), (1, Some(b))],
            result.node,
        );
        assert_eq!(walked, Some(true), "the oracle word ({a}, {b}) is a member");
    }
    let non_member = walk_reading(
        &pool,
        &axis,
        &[(0usize, Some(0u8)), (1, Some(1u8))],
        result.node,
    );
    assert_ne!(
        non_member,
        Some(true),
        "the word (0, 1) never enters the closure"
    );
    let auto_policy = PolicySaturation::AutoDetected;
    let mut params = SaturationParameters {
        observer: None,
        step: &step,
        policy: &auto_policy,
        pool: &mut pool,
        controller: &controller,
        axis: &axis,
        initial,
        number_levels: 4,
    };
    let node_auto = saturate(&mut params)
        .expect("the detected schedule saturates")
        .node;
    assert_eq!(
        node_auto, result.node,
        "the detected schedule matches the static one"
    );
    let mut params = SaturationParameters {
        observer: None,
        step: &step,
        policy: &auto_policy,
        pool: &mut pool,
        controller: &controller,
        axis: &axis,
        initial,
        number_levels: 4,
    };
    let result_in_place =
        saturate_in_place(&mut params).expect("the in-place kernel saturates the transfer");
    assert_eq!(
        result_in_place.node, result.node,
        "the in-place kernel interns the same fixpoint"
    );
    assert!(
        result_in_place.iterations >= 1,
        "the in-place kernel fired locally"
    );
}

#[test]
fn test_t3_the_golden_thread_saturates_to_the_reachable_space() {
    let pins = [(3usize, 20u64), (4, 56), (5, 152)];
    for (size, pin) in pins {
        let axis = ring_axis(size);
        let mut pool = dining_pool();
        let initial = map_diagram(&mut pool, &axis, &vec![Cell::ThinkFree.as_u64(); size]);
        let step = DiningStep::new(size);
        let policy = dining_static_policy(size);
        let result = saturate_dining(&step, &policy, &mut pool, &axis, initial, size);
        let oracle = philosophers::reachability(size);
        let controller = RingReading { keys: RingKeys };
        assert_eq!(
            count(&pool, &controller, &axis, result.node),
            pin,
            "the pinned reachability count at size {size}"
        );
        assert_eq!(
            count(&pool, &controller, &axis, result.node),
            u64::try_from(oracle.len()).expect("the oracle is small"),
            "the saturated corpus counts the explicit closure at size {size}"
        );
        for member in &oracle {
            let cells: Vec<u64> = philosophers::decode(member)
                .iter()
                .map(|cell| cell.as_u64())
                .collect();
            let walked = walk_reading(&pool, &axis, &assignment(&cells), result.node);
            assert_eq!(
                walked,
                Some(true),
                "the reachable state {cells:?} walks as a member at size {size}"
            );
        }
        assert!(result.iterations >= 1, "the kernel ran at least one round");
    }
}

#[test]
fn test_t3_the_full_differential_at_size_three() {
    let size = 3usize;
    let axis = ring_axis(size);
    let mut pool = dining_pool();
    let initial = map_diagram(&mut pool, &axis, &[Cell::ThinkFree.as_u64(); 3]);
    let step = DiningStep::new(size);
    let policy = dining_static_policy(size);
    let result = saturate_dining(&step, &policy, &mut pool, &axis, initial, size);
    let oracle: BTreeSet<Vec<u64>> = philosophers::reachability(size)
        .iter()
        .map(|member| {
            philosophers::decode(member)
                .iter()
                .map(|cell| cell.as_u64())
                .collect()
        })
        .collect();
    for first in Cell::LEGAL_CELLS {
        for second in Cell::LEGAL_CELLS {
            for third in Cell::LEGAL_CELLS {
                let cells = vec![first.as_u64(), second.as_u64(), third.as_u64()];
                let walked = walk_reading(&pool, &axis, &assignment(&cells), result.node);
                let expected = oracle.contains(&cells);
                assert_eq!(
                    matches!(walked, Some(true)),
                    expected,
                    "the word {cells:?} reads exactly its oracle membership"
                );
            }
        }
    }
}

#[test]
fn test_t3_the_degenerate_initials_stay_terminally_read() {
    let size = 3usize;
    let axis = ring_axis(size);
    let mut pool = dining_pool();
    let top = pool.intern(ANCHOR, Form::Terminal(true));
    let bottom = pool.intern(ANCHOR, Form::Terminal(false));
    let step = DiningStep::new(size);
    let policy = dining_static_policy(size);
    let result = saturate_dining(&step, &policy, &mut pool, &axis, top, size);
    assert_eq!(result.node, top, "the free universe is its own fixpoint");
    assert_eq!(result.iterations, 1, "the first round is sterile");
    let policy = PolicySaturation::AutoDetected;
    let result = saturate_dining(&step, &policy, &mut pool, &axis, top, size);
    assert_eq!(
        result.node, top,
        "the detected schedule agrees on the terminal"
    );
    assert_eq!(result.iterations, 1, "the first round is sterile");
    let policy = dining_static_policy(size);
    let result = saturate_dining(&step, &policy, &mut pool, &axis, bottom, size);
    assert_eq!(result.node, bottom, "the empty corpus is its own fixpoint");
    assert_eq!(result.iterations, 1, "the first round is sterile");
    let controller = RingReading { keys: RingKeys };
    let policy = dining_static_policy(size);
    let mut params = SaturationParameters {
        observer: None,
        step: &step,
        policy: &policy,
        pool: &mut pool,
        controller: &controller,
        axis: &axis,
        initial: bottom,
        number_levels: 2 * size as u32,
    };
    let result = saturate_in_place(&mut params).expect("the in-place kernel reads the terminal");
    assert_eq!(result.node, bottom, "the empty corpus is its own fixpoint");
    assert_eq!(result.iterations, 0, "a terminal root fires no local round");
}

#[test]
fn test_t3_the_restriction_wrapper_reads_the_schedule() {
    let size = 3usize;
    let axis = ring_axis(size);
    let mut pool = dining_pool();
    let initial = map_diagram(&mut pool, &axis, &[Cell::ThinkFree.as_u64(); 3]);
    let step = DiningStep::new(size);
    let policy = dining_static_policy(size);
    let result = saturate_dining(&step, &policy, &mut pool, &axis, initial, size);
    let wrapper = RestrictedToLevels::new(step.clone(), (0..2 * size as u32).map(Level).collect());
    let mut runner = Transducer::with_policy(wrapper, MemoryPolicy::PerLevel);
    let _ = runner.run_same_pool(&mut pool, result.node);
    assert!(
        runner.step().modified_levels().is_empty(),
        "the saturated corpus is sterile under every level"
    );
    let wrapper = RestrictedToLevels::new(step, (0..2 * size as u32).map(Level).collect());
    let mut runner = Transducer::with_policy(wrapper, MemoryPolicy::PerLevel);
    let _ = runner.run_same_pool(&mut pool, initial);
    assert!(
        !runner.step().modified_levels().is_empty(),
        "the initial corpus is fertile under some level"
    );
}

struct TraceRecorder {
    events: Mutex<Vec<TraceEvent>>,
}

impl Observer for TraceRecorder {
    fn on_event(&self, _event: &lisage_core::observer::CoreEvent) {}

    fn on_trace(&self, event: &TraceEvent) {
        self.events
            .lock()
            .expect("recorder lock poisoned")
            .push(event.clone());
    }
}

#[test]
fn test_t3_the_observed_saturation_keeps_the_s_channel() {
    let axis = transfer_axis();
    let mut pool = transfer_pool();
    let left = map_diagram(&mut pool, &axis, &[2, 0]);
    let right = map_diagram(&mut pool, &axis, &[2, 1]);
    let initial = merge(
        &mut pool,
        &TransferReading { keys: TransferKeys },
        &axis,
        left,
        right,
    );
    let step = TransferStep::new();
    let controller = TransferReading { keys: TransferKeys };
    let static_policy = PolicySaturation::Static(vec![Level(1), Level(3)]);
    let mut plain = SaturationParameters {
        observer: None,
        step: &step,
        policy: &static_policy,
        pool: &mut pool,
        controller: &controller,
        axis: &axis,
        initial,
        number_levels: 4,
    };
    let node_plain = saturate(&mut plain)
        .expect("the unobserved transfer saturates")
        .node;
    let recorder = Arc::new(TraceRecorder {
        events: Mutex::new(Vec::new()),
    });
    let observer: Arc<dyn Observer> = Arc::clone(&recorder) as Arc<dyn Observer>;
    let mut params = SaturationParameters {
        observer: Some(observer),
        step: &step,
        policy: &static_policy,
        pool: &mut pool,
        controller: &controller,
        axis: &axis,
        initial,
        number_levels: 4,
    };
    let result = saturate(&mut params).expect("the observed transfer saturates");
    assert_eq!(
        result.node, node_plain,
        "the observer never changes the fixpoint"
    );
    let events = recorder.events.lock().expect("recorder lock poisoned");
    let synthesized = events
        .iter()
        .filter(|event| matches!(event, TraceEvent::Synthesized { .. }))
        .count();
    let visit_exits = events
        .iter()
        .filter(|event| matches!(event, TraceEvent::VisitExit { .. }))
        .count();
    assert_eq!(
        synthesized, visit_exits,
        "the S channel matches the completed visits"
    );
    assert!(synthesized > 0, "the observed run synthesized on the way");
    let memory_reads = events
        .iter()
        .filter(|event| matches!(event, TraceEvent::MemoryRead { .. }))
        .count();
    assert!(
        memory_reads > 0,
        "the level-memory reads flow through the probe"
    );
    let memory_states = events
        .iter()
        .filter(|event| matches!(event, TraceEvent::MemoryState { .. }))
        .count();
    assert_eq!(
        memory_states, result.iterations as usize,
        "one memory state per round"
    );
    drop(events);
    let recorder = Arc::new(TraceRecorder {
        events: Mutex::new(Vec::new()),
    });
    let observer: Arc<dyn Observer> = Arc::clone(&recorder) as Arc<dyn Observer>;
    let mut params = SaturationParameters {
        observer: Some(observer),
        step: &step,
        policy: &static_policy,
        pool: &mut pool,
        controller: &controller,
        axis: &axis,
        initial,
        number_levels: 4,
    };
    let result = saturate_in_place(&mut params).expect("the observed in-place kernel saturates");
    assert_eq!(
        result.node, node_plain,
        "the in-place trace never changes the fixpoint"
    );
    let events = recorder.events.lock().expect("recorder lock poisoned");
    let fires = events
        .iter()
        .filter(|event| matches!(event, TraceEvent::LocalFire { .. }))
        .count();
    assert_eq!(
        fires, result.iterations as usize,
        "one local fire per iteration"
    );
    assert!(
        events.iter().any(|event| matches!(
            event,
            TraceEvent::LocalFire { merged, before, .. } if merged == before
        )),
        "the closing fire is sterile"
    );
    let synthesized = events
        .iter()
        .filter(|event| matches!(event, TraceEvent::Synthesized { .. }))
        .count();
    let visit_exits = events
        .iter()
        .filter(|event| matches!(event, TraceEvent::VisitExit { .. }))
        .count();
    assert_eq!(
        synthesized, visit_exits,
        "the in-place trace keeps the S channel"
    );
}
