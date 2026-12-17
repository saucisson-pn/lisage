//! Statement C5 (M2-4, issue #16; instantiated green at M2-11, issue
//! #23): the two-plane pool - main and shadow planes, attribute
//! co-location, the locality of the shared storage. The pool of
//! M2-11 implements it: the split NodeId routes each node to the
//! arena of its exact class (the degree-1 nodes inline at the
//! stride), the shadow plane carries the level index, the garbage collection keeps
//! the corpus inside the declared locality budget and the profiled
//! compaction preserves the handles - the ids move, the diagram does
//! not. The physical conversion of the diagram stores across the
//! pools is the next statement (M2-12, issue #24); C6 stays red
//! until its witness harness (M2-15, issue #27).

mod common;

use common::RingKeys;
use common::RingReading;
use common::map_diagram;
use common::ring_axis;
use lisage_core::arena::Arena;
use lisage_core::biplan::Plane;
use lisage_core::biplan::StatsCollection;
use lisage_core::interface::ControllerId;
use lisage_core::interface::Form;
use lisage_core::interface::Level;
use lisage_core::interface::Pool;
use lisage_core::interface::PoolError;
use lisage_core::observer::NoOperationObserver;
use lisage_core::transduction::ANCHOR;

/// C5, green: the planes stay local. The 25 total maps of the
/// two-position ring axis live in one pool: the whole corpus sits
/// inside the locality budget, the shadow plane indexes the levels,
/// and the garbage collection from one root fires the profiled compaction - the
/// remap covers every slot, the live chain keeps its keys and walks
/// to its terminal, the rebuilt unique table lands the re-interned
/// map on the remapped root (C1 across the compaction), and the
/// planes survive it. Below the dead threshold the ids never move.
#[test]
fn test_c5_colocation_keeps_the_planes_local() {
    // The corpus: the 25 total maps over the two-position ring axis,
    // the five legal cells squared, one pool.
    let mut pool = Arena::new(
        ControllerId(0),
        RingReading { keys: RingKeys },
        Box::new(NoOperationObserver),
    );
    let axis = ring_axis(2);
    let mut maps = Vec::new();
    for first in 0..5u64 {
        for second in 0..5u64 {
            maps.push(map_diagram(&mut pool, &axis, &[first, second]));
        }
    }
    // The locality budget of the statement holds on the whole corpus.
    assert_eq!(
        pool.node_count(),
        62,
        "two terminals and sixty degree-1 nodes"
    );
    assert_eq!(
        pool.unique_len(),
        60,
        "one unique entry per non-terminal node"
    );
    assert_eq!(
        pool.metrics().terminals,
        2,
        "the default terminal and the accepted one"
    );
    assert_eq!(
        pool.class_bits(),
        3,
        "the five legal cells derive a width of three"
    );
    assert!(
        pool.bytes_per_node() < 64.0,
        "the co-location keeps the corpus under the budget ({} bytes per node)",
        pool.bytes_per_node()
    );
    // The shadow plane: the level index of the corpus, one entry per
    // live node of each level.
    assert_eq!(pool.index_level(Level(0)).len(), 25);
    assert_eq!(pool.index_level(Level(1)).len(), 25);
    assert_eq!(pool.index_level(Level(2)).len(), 5);
    assert_eq!(pool.index_level(Level(3)).len(), 5);

    // The garbage collection from one root: the rest of the corpus dies, the dead
    // threshold (one quarter of the slots) fires the compaction.
    let root = maps[4 * 5 + 4];
    let root_form = pool.resolve(root).expect("the root resolves");
    let stats = pool.collect_garbage(&[root, pool.default_terminal()]);
    assert_eq!(
        stats,
        StatsCollection {
            live: 6,
            collected: 56,
            compaction: true,
            mark_bytes: 16
        },
        "the garbage collection counts its live set, its dead slots and its bitmap"
    );
    assert_eq!(pool.metrics().compactions, 1, "the profiled compaction ran");
    // The remap covers every slot of the pool; the live ids and only
    // them map to a new node.
    let remap = pool.last_remap().clone();
    assert_eq!(remap.len(), 62, "the remap covers every slot");
    let kept = remap.values().filter(|entry| entry.is_some()).count();
    assert_eq!(kept, 6, "the live ids and only them went through the remap");
    let new_root = remap
        .get(&root)
        .and_then(|entry| *entry)
        .expect("the root was kept");
    // The remapped root keeps its level and its keys; every child id
    // went through the remap.
    let resolved = pool.resolve(new_root).expect("the remapped root resolves");
    let Form::Node { level, arcs } = resolved else {
        panic!("the remapped root stays a node");
    };
    let Form::Node {
        level: old_level,
        arcs: old_arcs,
    } = &root_form
    else {
        panic!("the root was a node before the garbage collection");
    };
    assert_eq!(level, *old_level, "the level survives the compaction");
    for ((old_key, old_target), (key, target)) in old_arcs.iter().zip(arcs.iter()) {
        assert_eq!(key, old_key, "the keys survive the compaction");
        let moved = remap.get(old_target).copied().flatten();
        assert_eq!(
            moved,
            Some(*target),
            "every child id went through the remap"
        );
    }
    assert_eq!(
        pool.unique_len(),
        4,
        "the rebuilt unique table keeps the live records"
    );
    // The live chain still walks: the compaction left a working
    // diagram, first arc at each step of the chain.
    let mut walked = new_root;
    let terminal = loop {
        match pool.resolve(walked).expect("the walk resolves") {
            Form::Terminal(payload) => break payload,
            Form::Node { arcs, .. } => {
                let next = arcs
                    .iter()
                    .next()
                    .expect("the chain node keeps its single arc");
                walked = *next.1;
            }
        }
    };
    assert!(terminal, "the live chain walks to the accepted terminal");
    // C1 across the compaction: the re-interned map lands on the
    // remapped root through the rebuilt unique table.
    let again = map_diagram(&mut pool, &axis, &[4, 4]);
    assert_eq!(
        again, new_root,
        "the re-interned map lands on the remapped root"
    );
    // The planes survive the compaction: the terminals sit in the
    // principal plane, and a hash-consing hit moves a node to the
    // shadow plane without leaving the shared storage.
    assert_eq!(pool.plane_of(pool.default_terminal()), Some(Plane::Main));
    let stored = pool.resolve(new_root).expect("the remapped root resolves");
    let moved = pool.intern_plane(ANCHOR, stored, Plane::Shadow);
    assert_eq!(moved, new_root, "the plane move lands on the same node");
    assert_eq!(pool.plane_of(new_root), Some(Plane::Shadow));
    let again_shadow = map_diagram(&mut pool, &axis, &[4, 4]);
    assert_eq!(
        again_shadow, new_root,
        "the canonicity survives the plane move"
    );

    // The light sweep below the dead threshold: the tombstones stay,
    // the ids never move.
    let mut pool = Arena::new(
        ControllerId(0),
        RingReading { keys: RingKeys },
        Box::new(NoOperationObserver),
    );
    let root = map_diagram(&mut pool, &axis, &[4, 4]);
    let second_live = map_diagram(&mut pool, &axis, &[4, 0]);
    let garbage = map_diagram(&mut pool, &axis, &[0, 4]);
    assert_eq!(
        pool.node_count(),
        12,
        "the three chains and the two terminals"
    );
    let stats = pool.collect_garbage(&[root, second_live, pool.default_terminal()]);
    assert_eq!(
        stats,
        StatsCollection {
            live: 10,
            collected: 2,
            compaction: false,
            mark_bytes: 16
        },
        "the light sweep counts its dead without compacting"
    );
    assert_eq!(
        pool.unique_len(),
        8,
        "the dead records left the unique table"
    );
    assert!(
        pool.resolve(root).is_ok(),
        "the ids never move below the threshold"
    );
    assert_eq!(
        pool.resolve(garbage),
        Err(PoolError::UnknownNode(garbage)),
        "a collected id resolves to the error"
    );
    assert!(pool.last_remap().is_empty(), "no compaction, no remap");
}
