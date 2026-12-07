//! Statement C7 (M2-4 suite home, delivered by issue #19): the
//! semirings - the construction merge (hash-consing is the Bool
//! choice) and the query semiring are two declarations, and the fold
//! is exact exactly when its reading factors through what the
//! construction preserved (A5's condition). The transductions landed
//! at M2-7 (issue #19); the property is instantiated against them:
//! the worked example of the specification in a local arena, the
//! corpus fold against the golden thread, and the filter and
//! existence readings over the same reduced diagram.

mod common;

use common::{RingKeys, RingReading, map_diagram, ring_axis, ring_diagram, walk_reading};
use lisage_bench::philosophers;
use lisage_core::arena::Arena;
use lisage_core::interface::Controller;
use lisage_core::interface::ControllerId;
use lisage_core::interface::Fingerprint;
use lisage_core::interface::Form;
use lisage_core::interface::KeyAlgebra;
use lisage_core::interface::Level;
use lisage_core::interface::Pool;
use lisage_core::observer::NoOperationObserver;
use lisage_core::transduction::ANCHOR;
use lisage_core::transduction::MapAxis;
use lisage_core::transduction::MapKeyAxis;
use lisage_core::transduction::count;
use lisage_core::transduction::exists;
use lisage_core::transduction::filter;
use lisage_core::transduction::merge;

/// The present edge of the worked example's axis, spelled like the
/// ring axis.
const PRESENT: u8 = 1;

/// The key algebra of the specification's worked example (section
/// 6.4): two keys of two values each, cardinality two at every level.
struct SpecKeys;

impl KeyAlgebra for SpecKeys {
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

/// The conventional reading over the example keys: the chain active,
/// restoration by value, no designated group.
struct SpecReading {
    keys: SpecKeys,
}

impl Controller for SpecReading {
    type Key = u8;
    type Payload = bool;
    type Argument = ();
    type Keys = SpecKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(true, true, false, None, 0, None)
    }

    fn keys(&self) -> &SpecKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }
}

/// The axis of the worked example: two keys, presence at the even
/// levels, value at the odd ones, two values per key.
fn spec_axis() -> MapAxis<u8> {
    MapAxis::new(vec![
        MapKeyAxis {
            presence: Level(0),
            present: PRESENT,
            absent: 0,
            value: Level(1),
            values: vec![0, 1],
        },
        MapKeyAxis {
            presence: Level(2),
            present: PRESENT,
            absent: 0,
            value: Level(3),
            values: vec![0, 1],
        },
    ])
}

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

/// C7: the fold is exact through the query semiring - the exact
/// reading factors through the construction merge (the counting fold
/// on the corpus and the worked example), and the non-idempotent
/// counting semiring stays sound because the multiplicity lives in
/// the denotation, never in the writing.
#[test]
fn test_c7_fold_is_exact_through_the_semiring() {
    // The worked example of the specification (section 6.4): two maps
    // over two keys, merged in a local arena.
    let axis = spec_axis();
    let mut arena = Arena::new(
        ControllerId(0),
        SpecReading { keys: SpecKeys },
        Box::new(NoOperationObserver),
    );
    let first = map_diagram(&mut arena, &axis, &[1, 0]);
    let second = map_diagram(&mut arena, &axis, &[0, 0]);
    let merged = merge(
        &mut arena,
        &SpecReading { keys: SpecKeys },
        &axis,
        first,
        second,
    );
    // Both maps are denoted: the counting fold reads two.
    assert_eq!(
        count(&arena, &SpecReading { keys: SpecKeys }, &axis, merged),
        2
    );
    // The value level of the first key collapsed (both of its edges
    // lead to the same continuation): the merged root reads at the
    // presence level of the first key, its present edge lands on the
    // presence level of the second key.
    let Form::Node { level, arcs } = arena
        .resolve(merged)
        .expect("the pool resolves interned nodes")
    else {
        panic!("the merged root sits at the presence level of the first key")
    };
    assert_eq!(level, Level(0), "the merged root's level");
    let child = arcs.get(&PRESENT).copied().expect("the present edge");
    let Form::Node { level, .. } = arena
        .resolve(child)
        .expect("the pool resolves interned nodes")
    else {
        panic!("the value level of the first key collapsed away")
    };
    assert_eq!(level, Level(2), "the collapsed value level");
    // The collapsed continuation, read as a root, folds the free
    // first key too: three maps, not one (the root factor).
    assert_eq!(
        count(&arena, &SpecReading { keys: SpecKeys }, &axis, child),
        3
    );

    // The corpus: the counting fold over the golden thread, exact at
    // every pinned size.
    let axis = ring_axis(3);
    let mut arena = corpus_arena();
    let corpus = ring_diagram(&mut arena, &ring_reading(), &axis, 3);
    assert_eq!(count(&arena, &ring_reading(), &axis, corpus), 20);
    for size in [4usize, 5] {
        let axis = ring_axis(size);
        let mut arena = corpus_arena();
        let corpus = ring_diagram(&mut arena, &ring_reading(), &axis, size);
        let counted = count(&arena, &ring_reading(), &axis, corpus);
        let golden = philosophers::language(size).len() as u64;
        assert_eq!(counted, golden, "the corpus of size {size}");
    }

    // The universe pin (A4): the accepting terminal root folds the
    // whole universe of the ring schema of M2-6 - every key absent or
    // present with one of five cells, (1 + 5)^3 maps.
    let top = arena.intern(ANCHOR, Form::Terminal(true));
    assert_eq!(count(&arena, &ring_reading(), &axis, top), 216);

    // The declared merge is idempotent: the same node, the same fold
    // - the writing multiplicity is not a reading (the Bool choice).
    let doubled = merge(&mut arena, &ring_reading(), &axis, corpus, corpus);
    assert_eq!(doubled, corpus);
    assert_eq!(count(&arena, &ring_reading(), &axis, doubled), 20);

    // The filter: the rings whose second cell eats fold to exactly
    // them, and the walk of every ring of the corpus agrees.
    let eaters = filter(
        &mut arena,
        &ring_reading(),
        &axis,
        1,
        &[philosophers::Cell::EatMe.as_u64() as u8],
        false,
        corpus,
    );
    let mut eater_count = 0u64;
    for state in philosophers::language(3) {
        let cells: Vec<u64> = philosophers::decode(&state)
            .iter()
            .map(|cell| cell.as_u64())
            .collect();
        let assignment: Vec<(usize, Option<u8>)> = cells
            .iter()
            .enumerate()
            .map(|(index, cell)| (index, Some(*cell as u8)))
            .collect();
        let read = walk_reading(&arena, &axis, &assignment, eaters);
        let expected = cells[1] == philosophers::Cell::EatMe.as_u64();
        assert_eq!(
            read == Some(true),
            expected,
            "the ring {cells:?} reads through the filter"
        );
        if expected {
            eater_count += 1;
        }
    }
    assert_eq!(count(&arena, &ring_reading(), &axis, eaters), eater_count);

    // T-EXPAND: the accepting terminal root crossed the axis free, so
    // the filter expands it first - the second key fixed to eating,
    // the two others free: (1 + 5)^2 maps.
    let expanded = filter(
        &mut arena,
        &ring_reading(),
        &axis,
        1,
        &[philosophers::Cell::EatMe.as_u64() as u8],
        false,
        top,
    );
    assert_eq!(count(&arena, &ring_reading(), &axis, expanded), 36);

    // The existence semiring over the same diagrams.
    assert!(exists(&arena, &ring_reading(), &axis, corpus));
    let bottom = arena.intern(ANCHOR, Form::Terminal(false));
    assert!(!exists(&arena, &ring_reading(), &axis, bottom));
}
