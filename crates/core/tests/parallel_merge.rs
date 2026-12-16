//! The multi-thread equivalence harness (M2-17, issue #29, ADR-0113,
//! draft): the same corpus built concurrently on separate threads,
//! one pool per thread, then merged, lands exactly the forms of the
//! single-threaded reference - the merge is the only combination
//! point, the pools never share storage, the equivalence is pinned,
//! not assumed.

use std::collections::BTreeMap;

use lisage_core::arena::Arena;
use lisage_core::interface::{
    Anchor, ArcRun, Controller, ControllerId, Fingerprint, Form, KeyAlgebra, Level, NodeId, Pool,
};
use lisage_core::merge::merge_reachable;
use lisage_core::observer::NoOperationObserver;

/// Key algebra of the harness universe: three keys, default 0.
struct HarnessKeys;

impl KeyAlgebra for HarnessKeys {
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

/// Conventional reading controller over the harness universe: the
/// chain active, no designated group, no fixing seam.
struct HarnessController;

impl Controller for HarnessController {
    type Key = u8;
    type Payload = bool;
    type Argument = i64;
    type Keys = HarnessKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(false, false, false, None, 0, None)
    }

    fn keys(&self) -> &HarnessKeys {
        &HarnessKeys
    }

    fn default_payload(&self) -> bool {
        false
    }
}

/// A fresh pool over the harness universe.
fn fresh() -> Arena<HarnessController> {
    Arena::new(
        ControllerId(0),
        HarnessController,
        Box::new(NoOperationObserver),
    )
}

/// A tower of `depth` nodes: one node per height, three arcs at
/// the bottom node, the accept terminal at the leaf.
fn tower(pool: &mut Arena<HarnessController>, depth: u32) -> NodeId {
    let accept = pool.intern(Anchor(0), Form::Terminal(true));
    node_at(pool, depth, accept)
}

/// The node of the tower at `height`.
fn node_at(pool: &mut Arena<HarnessController>, height: u32, accept: NodeId) -> NodeId {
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

/// A corridor of `depth` nodes: one arc per node, the accept
/// terminal at the leaf - distinct forms from the tower, the same
/// leaf.
fn corridor(pool: &mut Arena<HarnessController>, depth: u32) -> NodeId {
    let mut current = pool.intern(Anchor(0), Form::Terminal(true));
    for height in 1..=depth {
        current = pool.intern(
            Anchor(0),
            Form::Node {
                level: Level(height),
                arcs: ArcRun::from_pairs([(1u8, current)]),
            },
        );
    }
    current
}

/// True when the two pools hold the same forms from their roots:
/// terminals equal in payload, nodes equal in level and in arcs,
/// walked pairwise.
fn same_forms(
    left: &Arena<HarnessController>,
    left_node: NodeId,
    right: &Arena<HarnessController>,
    right_node: NodeId,
    seen: &mut BTreeMap<(NodeId, NodeId), ()>,
) -> bool {
    if seen.insert((left_node, right_node), ()).is_some() {
        return true;
    }
    let left_form = left.resolve(left_node).expect("the left node resolves");
    let right_form = right.resolve(right_node).expect("the right node resolves");
    match (left_form, right_form) {
        (Form::Terminal(left_payload), Form::Terminal(right_payload)) => {
            left_payload == right_payload
        }
        (
            Form::Node {
                level: left_level,
                arcs: left_arcs,
            },
            Form::Node {
                level: right_level,
                arcs: right_arcs,
            },
        ) => {
            if left_level != right_level {
                return false;
            }
            let left_pairs: Vec<(u8, NodeId)> = left_arcs
                .iter()
                .map(|(key, target)| (*key, *target))
                .collect();
            let right_pairs: Vec<(u8, NodeId)> = right_arcs
                .iter()
                .map(|(key, target)| (*key, *target))
                .collect();
            left_pairs.len() == right_pairs.len()
                && left_pairs.iter().zip(right_pairs.iter()).all(
                    |((left_key, left_target), (right_key, right_target))| {
                        left_key == right_key
                            && same_forms(left, *left_target, right, *right_target, seen)
                    },
                )
        }
        _ => false,
    }
}

/// The corpus: the tower, its subtower (a strict subdiagram), and
/// the corridor - built concurrently on three pools, merged in
/// order, equal to the single-threaded reference form by form,
/// count by count.
#[test]
fn test_parallel_pools_merge_to_the_single_thread_reference() {
    // The reference: the three diagrams built sequentially in one
    // pool, the honest single-thread truth.
    let mut reference = fresh();
    let tower_root = tower(&mut reference, 6);
    let subtower_root = tower(&mut reference, 4);
    let corridor_root = corridor(&mut reference, 5);
    let reference_count = Pool::node_count(&reference);
    assert_eq!(reference_count, 13, "the corpus holds thirteen forms");

    // The parallel build: one pool per thread, no shared storage.
    let (left, middle, right) = std::thread::scope(|scope| {
        let left = scope.spawn(|| {
            let mut pool = fresh();
            let root = tower(&mut pool, 6);
            (pool, root)
        });
        let middle = scope.spawn(|| {
            let mut pool = fresh();
            let root = tower(&mut pool, 4);
            (pool, root)
        });
        let right = scope.spawn(|| {
            let mut pool = fresh();
            let root = corridor(&mut pool, 5);
            (pool, root)
        });
        (
            left.join().expect("the tower thread lands"),
            middle.join().expect("the subtower thread lands"),
            right.join().expect("the corridor thread lands"),
        )
    });
    let (left_pool, left_root) = left;
    let (middle_pool, middle_root) = middle;
    let (right_pool, right_root) = right;

    // The merges, in order: the tower lands, the subtower is
    // shared whole, the corridor lands its five nodes over the
    // shared accept terminal.
    let mut merged = fresh();
    let tower_out = merge_reachable(&mut merged, &left_pool, &[left_root], Anchor(0))
        .expect("the tower merges");
    assert_eq!(tower_out.visited, 8);
    // The fresh merged pool pre-interns the default terminal (reject).
    assert_eq!(tower_out.interned, 7);
    assert_eq!(tower_out.shared, 1);
    let subtower_out = merge_reachable(&mut merged, &middle_pool, &[middle_root], Anchor(0))
        .expect("the subtower merges");
    assert_eq!(subtower_out.visited, 6);
    assert_eq!(subtower_out.interned, 0, "the subtower is shared whole");
    assert_eq!(subtower_out.shared, 6);
    let corridor_out = merge_reachable(&mut merged, &right_pool, &[right_root], Anchor(0))
        .expect("the corridor merges");
    assert_eq!(corridor_out.visited, 6);
    assert_eq!(corridor_out.interned, 5);
    assert_eq!(corridor_out.shared, 1, "the accept terminal is shared");

    // The merged pool holds exactly the reference forms.
    assert_eq!(Pool::node_count(&merged), reference_count);
    let mut seen = BTreeMap::new();
    assert!(same_forms(
        &reference,
        tower_root,
        &merged,
        tower_out.roots[0],
        &mut seen
    ));
    assert!(same_forms(
        &reference,
        subtower_root,
        &merged,
        subtower_out.roots[0],
        &mut seen
    ));
    assert!(same_forms(
        &reference,
        corridor_root,
        &merged,
        corridor_out.roots[0],
        &mut seen
    ));

    // The merge is idempotent under repetition.
    let again = merge_reachable(&mut merged, &left_pool, &[left_root], Anchor(0))
        .expect("the repeated merge lands");
    assert_eq!(again.interned, 0);
    assert_eq!(again.remap, tower_out.remap);
}
