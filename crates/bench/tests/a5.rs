//! Statement A5 (M2-4 suite home, delivered by issue #19): two
//! algebras - the construction merge is a declared idempotent union
//! (the Bool choice of hash-consing), the query semiring a parameter
//! of the fold - and the fold is exact exactly when its reading
//! factors through what the construction preserved. The multiplicity
//! is invisible to both declarations here; the weighted frontier
//! where the merge would have to carry the semiring addition (ADD,
//! MTBDD) is M5-4 on the roadmap, out of this grain.

mod common;

use common::{RingKeys, RingReading, map_diagram, ring_axis, ring_diagram};
use lisage_bench::philosophers;
use lisage_core::arena::Arena;
use lisage_core::interface::ControllerId;
use lisage_core::interface::Form;
use lisage_core::interface::Pool;
use lisage_core::observer::NoOperationObserver;
use lisage_core::transduction::ANCHOR;
use lisage_core::transduction::count;
use lisage_core::transduction::exists;
use lisage_core::transduction::merge;
use lisage_lang::interpreter;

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

/// A5, the two declarations: the construction merge is idempotent as
/// a node identity (hash-consing, the Bool choice), and the query
/// semiring reads the same stored form either way - the construction
/// never fixes the query. The counting addition shows up through the
/// denotation (two disjoint maps fold to two), never through the
/// writing (the self merge changes nothing).
#[test]
fn test_a5_the_construction_and_the_query_are_two_declarations() {
    let axis = ring_axis(3);
    let mut arena = corpus_arena();
    let corpus = ring_diagram(&mut arena, &ring_reading(), &axis, 3);
    let doubled = merge(&mut arena, &ring_reading(), &axis, corpus, corpus);
    assert_eq!(doubled, corpus);
    assert_eq!(count(&arena, &ring_reading(), &axis, doubled), 20);
    assert!(exists(&arena, &ring_reading(), &axis, doubled));
    // The addition through the denotation: two disjoint maps.
    let first = map_diagram(&mut arena, &axis, &[0, 0, 0]);
    let second = map_diagram(&mut arena, &axis, &[1, 1, 1]);
    let merged = merge(&mut arena, &ring_reading(), &axis, first, second);
    assert_eq!(count(&arena, &ring_reading(), &axis, merged), 2);
}

/// A5, exactness: the counting fold factors through what the
/// construction preserved - the corpus fold agrees with the
/// reference interpreter over the golden thread at every pinned
/// size.
#[test]
fn test_a5_the_exact_fold_factors_through_the_golden_thread() {
    for size in [3usize, 4, 5] {
        let axis = ring_axis(size);
        let mut arena = corpus_arena();
        let corpus = ring_diagram(&mut arena, &ring_reading(), &axis, size);
        let counted = count(&arena, &ring_reading(), &axis, corpus);
        let reference = interpreter::count(&philosophers::language(size));
        assert_eq!(counted, reference, "the corpus of size {size}");
    }
}

/// A5, the multiplicity is invisible to both semirings: the self
/// merge folds the same under the counting and the existence
/// readings alike - one and one make two in (N, +, x), yet the
/// stored form of the merged corpus is the stored form of the
/// corpus. The weighted frontier (ADD, MTBDD) where the merge would
/// carry the addition is M5-4, not this grain.
#[test]
fn test_a5_the_multiplicity_is_invisible_to_both_semirings() {
    let axis = ring_axis(3);
    let mut arena = corpus_arena();
    let corpus = ring_diagram(&mut arena, &ring_reading(), &axis, 3);
    let doubled = merge(&mut arena, &ring_reading(), &axis, corpus, corpus);
    assert_eq!(
        count(&arena, &ring_reading(), &axis, doubled),
        count(&arena, &ring_reading(), &axis, corpus)
    );
    assert_eq!(
        exists(&arena, &ring_reading(), &axis, doubled),
        exists(&arena, &ring_reading(), &axis, corpus)
    );
}

/// A5, the universe pin (A4): the fold admissibility reads the level
/// cardinalities - the accepting terminal root folds the whole
/// universe of the ring schema of M2-6, (1 + 5)^3 maps.
#[test]
fn test_a5_the_fold_reads_the_universe_of_the_schema() {
    let axis = ring_axis(3);
    let mut arena = corpus_arena();
    let top = arena.intern(ANCHOR, Form::Terminal(true));
    assert_eq!(count(&arena, &ring_reading(), &axis, top), 216);
    assert_eq!(216u64, 6 * 6 * 6);
}
