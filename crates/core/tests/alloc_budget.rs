#[global_allocator]
static GLOBAL_ALLOCATOR: CountingAllocator = CountingAllocator;

// The allocation budgets of the core gates (M2-17, issue #29,
// ADR-0113): the counting allocator installed as the global
// allocator of this test binary turns the allocation traffic of
// the deterministic constructions into pinned CI thresholds - the
// budgets are first pins, generous by construction, to be tightened
// by the first measured local run, never in CI.

use std::sync::Mutex;

use lisage_core::arena::Arena;
use lisage_core::counting::CountingAllocator;
use lisage_core::interface::{
    Anchor, ArcRun, Controller, ControllerId, Fingerprint, Form, KeyAlgebra, Level, NodeId, Pool,
};
use lisage_core::merge::merge_reachable;
use lisage_core::observer::NoOperationObserver;

/// Per-node allocation budget of the corpus build: a first pin,
/// generous by construction.
const BUILD_BUDGET_PER_NODE: u64 = 48;

/// Per-node allocation budget of the merge: a first pin, generous by
/// construction.
const MERGE_BUDGET_PER_NODE: u64 = 48;

/// Constant headroom of the budgets.
const BUDGET_CONSTANT: u64 = 256;

/// One test at a time: the counting allocator is the global allocator
/// of this binary, so every test shares the counters - a concurrent
/// test resetting them mid-measurement would corrupt the budgets.
/// nextest already runs each test in its own process; this lock keeps
/// a plain `cargo test` honest too.
static COUNTER_LOCK: Mutex<()> = Mutex::new(());

/// Key algebra of the budget universe: three keys, default 0.
struct BudgetKeys;

impl KeyAlgebra for BudgetKeys {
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

/// Conventional reading controller over the budget universe.
struct BudgetController;

impl Controller for BudgetController {
    type Key = u8;
    type Payload = bool;
    type Argument = i64;
    type Keys = BudgetKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(false, false, false, None, 0, None)
    }

    fn keys(&self) -> &BudgetKeys {
        &BudgetKeys
    }

    fn default_payload(&self) -> bool {
        false
    }
}

/// A fresh pool over the budget universe.
fn fresh() -> Arena<BudgetController> {
    Arena::new(
        ControllerId(0),
        BudgetController,
        Box::new(NoOperationObserver),
    )
}

/// A chain of `depth` nodes, the corpus of the budgets.
fn chain(pool: &mut Arena<BudgetController>, depth: u32) -> NodeId {
    let accept = pool.intern(Anchor(0), Form::Terminal(true));
    node_at(pool, depth, accept)
}

/// The node of the chain at `height`.
fn node_at(pool: &mut Arena<BudgetController>, height: u32, accept: NodeId) -> NodeId {
    if height == 0 {
        return accept;
    }
    if height == 1 {
        // A unanimous node would collapse into its target: the bottom
        // reads a second terminal to keep its shape.
        let reject = pool.intern(Anchor(0), Form::Terminal(false));
        return pool.intern(
            Anchor(0),
            Form::Node {
                level: Level(1),
                arcs: ArcRun::from_pairs([(0u8, accept), (1u8, reject), (2u8, reject)]),
            },
        );
    }
    let child = node_at(pool, height - 1, accept);
    pool.intern(
        Anchor(0),
        Form::Node {
            level: Level(height),
            arcs: ArcRun::from_pairs([(0u8, accept), (1u8, child), (2u8, child)]),
        },
    )
}

/// The allocator counts the traffic that crosses it.
#[test]
fn test_the_allocator_counts_the_traffic() {
    let _guard = COUNTER_LOCK
        .lock()
        .expect("the counter lock is not poisoned");
    CountingAllocator::reset();
    let before = CountingAllocator::allocations();
    let mut reserved: Vec<u64> = vec![0; 1024];
    reserved[0] = 1;
    let after = CountingAllocator::allocations();
    assert!(after > before, "the reservation crossed the allocator");
    assert!(
        CountingAllocator::bytes_allocated() >= 8192,
        "the bytes are counted at the requested size"
    );
    assert_eq!(reserved[0], 1);
}

/// The corpus build stays within its per-node allocation budget.
#[test]
fn test_the_build_stays_within_its_budget() {
    let _guard = COUNTER_LOCK
        .lock()
        .expect("the counter lock is not poisoned");
    let mut pool = fresh();
    CountingAllocator::reset();
    let _root = chain(&mut pool, 6);
    let nodes = u64::try_from(Pool::node_count(&pool)).expect("the count fits");
    let allocations = CountingAllocator::allocations();
    assert!(
        allocations <= BUILD_BUDGET_PER_NODE * nodes + BUDGET_CONSTANT,
        "the build of {nodes} nodes spent {allocations} allocations, over the budget of {BUILD_BUDGET_PER_NODE} per node"
    );
}

/// The merge stays within its per-node allocation budget, visited
/// forms counted.
#[test]
fn test_the_merge_stays_within_its_budget() {
    let _guard = COUNTER_LOCK
        .lock()
        .expect("the counter lock is not poisoned");
    let mut source = fresh();
    let root = chain(&mut source, 9);
    let mut target = fresh();
    CountingAllocator::reset();
    let outcome =
        merge_reachable(&mut target, &source, &[root], Anchor(0)).expect("the chain merges");
    let visited = u64::try_from(outcome.visited).expect("the count fits");
    let allocations = CountingAllocator::allocations();
    assert!(
        allocations <= MERGE_BUDGET_PER_NODE * visited + BUDGET_CONSTANT,
        "the merge of {visited} forms spent {allocations} allocations, over the budget of {MERGE_BUDGET_PER_NODE} per visited form"
    );
}

/// The per-node traffic amortizes across corpus sizes: the budget
/// is a regression gate, not a per-run lottery.
#[test]
fn test_the_per_node_traffic_amortizes_across_sizes() {
    let _guard = COUNTER_LOCK
        .lock()
        .expect("the counter lock is not poisoned");
    let measure = |depth: u32| {
        let mut pool = fresh();
        CountingAllocator::reset();
        let _root = chain(&mut pool, depth);
        let nodes = u64::try_from(Pool::node_count(&pool)).expect("the count fits");
        (CountingAllocator::allocations(), nodes)
    };
    let (small_allocations, small_nodes) = measure(6);
    let (large_allocations, large_nodes) = measure(12);
    let small = small_allocations as f64 / small_nodes as f64;
    let large = large_allocations as f64 / large_nodes as f64;
    assert!(
        (large / small) < 4.0 && (small / large) < 4.0,
        "the amortized traffic moved outside its band: {small} then {large} per node"
    );
}
