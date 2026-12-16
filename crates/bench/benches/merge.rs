//! The criterion merge lane of the core gates (M2-17, issue #29,
//! ADR-0113): the measured budgets of the merge - the fresh landing
//! of a long chain, and the shared walk of the same source into the
//! pool that already holds it. The chain is built iteratively, the
//! merge walks it iteratively: no recursion on either side, the
//! depth is the honest bench axis.

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};

use lisage_core::arena::Arena;
use lisage_core::interface::{
    Anchor, ArcRun, Controller, ControllerId, Fingerprint, Form, KeyAlgebra, Level, NodeId, Pool,
};
use lisage_core::merge::merge_reachable;
use lisage_core::observer::NoOperationObserver;

/// Depth of the bench chain: ten thousand nodes, one node per
/// height, on top of the two terminals.
const CHAIN_DEPTH: u32 = 10_000;

/// First level of the bench chain's nodes.
const FIRST_LEVEL: u32 = 1;

/// Size of the bench universe: three keys, 0/1/2 - the normal form
/// folds every key into them, and every chain node's arcs use exactly
/// those keys.
const KEY_COUNT: u8 = 3;

/// The three keys of the bench universe: every chain node's arc keys,
/// in order.
const KEY_ZERO: u8 = 0;
const KEY_ONE: u8 = 1;
const KEY_TWO: u8 = 2;

/// The default key of the bench universe: key 0.
const DEFAULT_KEY: u8 = KEY_ZERO;

/// Nominal anchor of the bench roots: absolute position 0.
const BENCH_ANCHOR: Anchor = Anchor(0);

/// Nominal identity of the bench controller.
const BENCH_CONTROLLER_ID: ControllerId = ControllerId(0);

/// Payload of the accept terminal of the bench chain.
const ACCEPT_PAYLOAD: bool = true;

/// Payload of the reject terminal: also the default payload of the
/// bench controller, so interning it lands on the pool's D^def.
const DEFAULT_PAYLOAD: bool = false;

/// Reading configuration of the bench controller (ADR-0103): the
/// collapse and default reduction lanes active, generalized
/// absorption off.
const COLLAPSE_ACTIVE: bool = true;
const DEFAULT_ACTIVE: bool = true;
const GENERALIZED_ABSORPTION: bool = false;
/// No designated cycle group in the bench universe.
const GROUP_IDENTITY: Option<u64> = None;
/// The default designation of the bench universe: key 0.
const DEFAULT_DESIGNATION: u64 = 0;
/// No key-fixing policy in the bench lane (ADR-0103 decision 8).
const FIXING_TERM: Option<u64> = None;

/// Key algebra of the bench universe: `KEY_COUNT` keys, the default
/// `DEFAULT_KEY`.
struct BenchKeys;

impl KeyAlgebra for BenchKeys {
    type Key = u8;

    fn normal_form(&self, key: &u8) -> u8 {
        *key % KEY_COUNT
    }

    fn cardinality(&self, _level: Level) -> u64 {
        u64::from(KEY_COUNT)
    }

    fn default(&self, _level: Level) -> u8 {
        DEFAULT_KEY
    }
}

/// Conventional reading controller over the bench universe.
struct BenchController;

impl Controller for BenchController {
    type Key = u8;
    type Payload = bool;
    type Argument = i64;
    type Keys = BenchKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(
            COLLAPSE_ACTIVE,
            DEFAULT_ACTIVE,
            GENERALIZED_ABSORPTION,
            GROUP_IDENTITY,
            DEFAULT_DESIGNATION,
            FIXING_TERM,
        )
    }

    fn keys(&self) -> &BenchKeys {
        &BenchKeys
    }

    fn default_payload(&self) -> bool {
        DEFAULT_PAYLOAD
    }
}

/// A fresh pool over the bench universe.
fn fresh() -> Arena<BenchController> {
    Arena::new(
        BENCH_CONTROLLER_ID,
        BenchController,
        Box::new(NoOperationObserver),
    )
}

/// The bench chain of `depth` nodes, built iteratively: one node per
/// height, three arcs at every node - to the accept terminal, to the
/// reject terminal, and to the previous height's node - so no node is
/// unanimous and R-transparent never collapses the chain (ADR-0102).
fn chain(pool: &mut Arena<BenchController>, depth: u32) -> NodeId {
    let accept = pool.intern(BENCH_ANCHOR, Form::Terminal(ACCEPT_PAYLOAD));
    let reject = pool.intern(BENCH_ANCHOR, Form::Terminal(DEFAULT_PAYLOAD));
    let mut current = accept;
    for height in FIRST_LEVEL..=depth {
        current = pool.intern(
            BENCH_ANCHOR,
            Form::Node {
                level: Level(height),
                arcs: ArcRun::from_pairs([
                    (KEY_ZERO, accept),
                    (KEY_ONE, reject),
                    (KEY_TWO, current),
                ]),
            },
        );
    }
    current
}

/// The bench corpus: a pool holding the chain and its root.
fn corpus() -> (Arena<BenchController>, NodeId) {
    let mut pool = fresh();
    let root = chain(&mut pool, CHAIN_DEPTH);
    (pool, root)
}

/// The fresh landing: a new pool per measurement, the whole
/// 10 000-node chain (10 002 forms with the two terminals) interned
/// into it.
fn merge_fresh(c: &mut Criterion) {
    let (source, root) = corpus();
    c.bench_function("merge_chain_fresh_10000", |b| {
        b.iter_batched(
            fresh,
            |mut target| {
                merge_reachable(&mut target, &source, &[root], BENCH_ANCHOR)
                    .expect("the merge lands");
            },
            BatchSize::SmallInput,
        )
    });
}

/// The shared walk: the same source merged into the pool that
/// already holds it - the idempotent lane, pure remap work.
fn merge_shared(c: &mut Criterion) {
    let (source, root) = corpus();
    let mut target = fresh();
    merge_reachable(&mut target, &source, &[root], BENCH_ANCHOR).expect("the prebuild lands");
    c.bench_function("merge_chain_shared_10000", |b| {
        b.iter(|| {
            merge_reachable(&mut target, &source, &[root], BENCH_ANCHOR).expect("the merge lands");
        })
    });
}

criterion_group!(benches, merge_fresh, merge_shared);
criterion_main!(benches);
