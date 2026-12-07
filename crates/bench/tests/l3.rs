//! Statement L3 (M2-4 suite home, delivered by issue #19): the memo
//! fingerprints are sound - every transduction keys its transient
//! table on exactly what the operation reads, so the interleaved
//! queries agree with the fresh ones and the same node folds the same
//! whatever else the pool stored meanwhile. The shared tables across
//! operations arrive with issue #23; this grain pins the transient
//! discipline: the operation owns its memo, the pool owns the form.

mod common;

use common::{RingKeys, RingReading, map_diagram, ring_axis, ring_diagram};
use lisage_bench::philosophers;
use lisage_core::arena::Arena;
use lisage_core::interface::ControllerId;
use lisage_core::interface::Form;
use lisage_core::interface::NodeId;
use lisage_core::interface::Pool;
use lisage_core::observer::NoOperationObserver;
use lisage_core::transduction::ANCHOR;
use lisage_core::transduction::count;
use lisage_core::transduction::exists;
use lisage_core::transduction::filter;
use lisage_core::transduction::merge;

/// The corpus reading of the ring axis, as one value per call site.
fn ring_reading() -> RingReading {
    RingReading { keys: RingKeys }
}

/// A fresh corpus arena over the ring reading.
fn corpus_arena() -> Arena<RingReading> {
    Arena::new(
        ControllerId(0),
        ring_reading(),
        Box::new(NoOperationObserver),
    )
}

/// L3, transient memo: the interleaved operations agree with the
/// fresh ones - the queries are pure functions of the stored form,
/// whatever the other operations interned in between.
#[test]
fn test_l3_the_transient_memos_are_sound_per_operation() {
    let axis = ring_axis(3);
    let mut arena = corpus_arena();
    let corpus = ring_diagram(&mut arena, &ring_reading(), &axis, 3);
    let first = count(&arena, &ring_reading(), &axis, corpus);
    assert!(exists(&arena, &ring_reading(), &axis, corpus));
    // Other operations intern and merge in between: the corpus node
    // itself never moves, so its reading never moves either.
    let eaters = filter(
        &mut arena,
        &ring_reading(),
        &axis,
        1,
        &[philosophers::Cell::EatMe.as_u64() as u8],
        false,
        corpus,
    );
    let second = count(&arena, &ring_reading(), &axis, corpus);
    assert_eq!(first, second);
    let doubled = merge(&mut arena, &ring_reading(), &axis, corpus, corpus);
    let third = count(&arena, &ring_reading(), &axis, corpus);
    assert_eq!(first, third);
    // The filtered node folds the same before and after the merges.
    let before = count(&arena, &ring_reading(), &axis, eaters);
    merge(&mut arena, &ring_reading(), &axis, doubled, eaters);
    let after = count(&arena, &ring_reading(), &axis, eaters);
    assert_eq!(before, after);
}

/// L3, confluence read through the construction (L2's axis): the
/// corpus built forward and backward - the same maps merged in the
/// opposite order - lands the same node in the same pool, and folds
/// the same.
#[test]
fn test_l3_the_merge_is_order_independent() {
    let axis = ring_axis(3);
    let mut arena = corpus_arena();
    let forward = ring_diagram(&mut arena, &ring_reading(), &axis, 3);
    let mut backward: Option<NodeId> = None;
    for state in philosophers::language(3).into_iter().rev() {
        let cells: Vec<u64> = philosophers::decode(&state)
            .iter()
            .map(|cell| cell.as_u64())
            .collect();
        let diagram = map_diagram(&mut arena, &axis, &cells);
        backward = Some(match backward {
            None => diagram,
            Some(current) => merge(&mut arena, &ring_reading(), &axis, current, diagram),
        });
    }
    let backward = backward.expect("the language of the golden thread is never empty");
    assert_eq!(forward, backward);
    assert_eq!(count(&arena, &ring_reading(), &axis, backward), 20);
    assert_eq!(count(&arena, &ring_reading(), &axis, forward), 20);
}

/// L3, agreement with the set algebra: the existence distributes over
/// the declared merge, and the counting fold is additive exactly over
/// disjoint operands - the multiplicity lives in the denotation, so
/// the self merge adds nothing.
#[test]
fn test_l3_the_merge_and_the_folds_agree_with_the_set_algebra() {
    let axis = ring_axis(3);
    let mut arena = corpus_arena();
    let corpus = ring_diagram(&mut arena, &ring_reading(), &axis, 3);
    // The dead default terminal merges as the identity.
    let bottom = arena.intern(ANCHOR, Form::Terminal(false));
    let with_bottom = merge(&mut arena, &ring_reading(), &axis, corpus, bottom);
    assert_eq!(with_bottom, corpus);
    let left = exists(&arena, &ring_reading(), &axis, corpus);
    let right = exists(&arena, &ring_reading(), &axis, bottom);
    let joined = exists(&arena, &ring_reading(), &axis, with_bottom);
    assert_eq!(left || right, joined);
    // Two disjoint maps: one fold each, two after the merge.
    let first = map_diagram(&mut arena, &axis, &[0, 0, 0]);
    let second = map_diagram(&mut arena, &axis, &[1, 1, 1]);
    let merged = merge(&mut arena, &ring_reading(), &axis, first, second);
    assert_eq!(count(&arena, &ring_reading(), &axis, first), 1);
    assert_eq!(count(&arena, &ring_reading(), &axis, second), 1);
    assert_eq!(count(&arena, &ring_reading(), &axis, merged), 2);
    // The self merge is idempotent: not additive.
    let doubled = merge(&mut arena, &ring_reading(), &axis, corpus, corpus);
    assert_eq!(count(&arena, &ring_reading(), &axis, doubled), 20);
    assert_ne!(count(&arena, &ring_reading(), &axis, doubled), 2 * 20);
}
