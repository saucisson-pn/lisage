//! The lookup correspondence (M2-7, issue #19): the Spec-tau of the
//! operation - each map of the corpus receives its reading of the
//! looked-up key, the synthesized channel aggregated into the
//! fragment. The operation carries no statement label of the M2-4
//! suite; this file is its home. The result pool is the Option
//! reading: `Some(v)` under the value `v`, `None` on the missing key,
//! the default algebra of the result (open question 3 of the
//! specification, the absent edge stays collapsable there), and the
//! reference interpreter arbitrates the correspondence.

mod common;

use std::collections::BTreeSet;

use common::{
    OptionReading, RingKeys, RingReading, partial_map_diagram, ring_axis, ring_diagram,
    walk_reading,
};
use lisage_bench::philosophers;
use lisage_core::arena::Arena;
use lisage_core::interface::ControllerId;
use lisage_core::interface::Form;
use lisage_core::interface::Pool;
use lisage_core::observer::NoOperationObserver;
use lisage_core::transduction::ANCHOR;
use lisage_core::transduction::lookup;
use lisage_lang::interpreter;
use lisage_lang::value::{Atom, Value};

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

/// A fresh option arena over the option reading.
fn option_arena() -> Arena<OptionReading> {
    Arena::new(
        ControllerId(1),
        OptionReading { keys: RingKeys },
        Box::new(NoOperationObserver),
    )
}

/// The ring universe of the readings, the five legal cells.
fn every_cell() -> BTreeSet<u8> {
    philosophers::Cell::LEGAL_CELLS
        .iter()
        .map(|cell| *cell as u8)
        .collect()
}

/// The lookup of the corpus: every ring of the golden thread receives
/// its reading of the second position, the fragment aggregates the
/// synthesized channel, and the reference interpreter arbitrates the
/// correspondence map by map.
#[test]
fn test_lookup_matches_the_interpreter_on_the_corpus() {
    let axis = ring_axis(3);
    let mut corpus_arena = corpus_arena();
    let corpus = ring_diagram(&mut corpus_arena, &ring_reading(), &axis, 3);
    let mut option_arena = option_arena();
    let (result, fragment) = lookup(
        &corpus_arena,
        &ring_reading(),
        &mut option_arena,
        &axis,
        1,
        corpus,
    );
    // The synthesized channel: every cell occurs, no absent case.
    assert!(!fragment.absent);
    assert_eq!(fragment.values, every_cell());
    // The inherited channel: every map reads its own second cell.
    let explicit = interpreter::lookup(&philosophers::language(3), &Value::Atom(Atom(1)));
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
        let read = walk_reading(&option_arena, &axis, &assignment, result);
        assert_eq!(read, Some(Some(cells[1] as u8)), "the ring {cells:?}");
        assert_eq!(
            explicit.get(&state),
            Some(&Some(Value::Atom(Atom(cells[1])))),
            "the interpreter agrees on {cells:?}"
        );
    }
}

/// The lookup of a partial map: the missing key annotates `None`, and
/// the whole result collapses onto the default terminal of the
/// output pool (open question 3: the absent edge stays collapsable).
/// The functional reading of the input map survives the collapse -
/// the walk reads `None` through the collapsed result - but the
/// result over-denotes: every map of the axis reads `None` on it, not
/// only the input's one. That is the known limitation of this grain,
/// pinned as such.
#[test]
fn test_lookup_annotates_none_on_the_missing_key() {
    let axis = ring_axis(3);
    let mut corpus_arena = corpus_arena();
    let partial = partial_map_diagram(
        &mut corpus_arena,
        &axis,
        &[(0, philosophers::Cell::EatMe.as_u64())],
        1,
    );
    let mut option_arena = option_arena();
    let (result, fragment) = lookup(
        &corpus_arena,
        &ring_reading(),
        &mut option_arena,
        &axis,
        1,
        partial,
    );
    // The synthesized channel: the absent case occurs, no value does.
    assert!(fragment.absent);
    assert!(fragment.values.is_empty());
    // The result collapsed onto the default terminal of the output
    // pool: the None-annotated continuation is the pool's own
    // default, so the chain absorbs it everywhere.
    let none_terminal = option_arena.intern(ANCHOR, Form::Terminal(None));
    assert_eq!(result, none_terminal);
    // The input map - first cell eating, second key absent, third
    // free - reads None through the collapsed result.
    let assignment = [
        (0, Some(philosophers::Cell::EatMe.as_u64() as u8)),
        (1, None),
        (2, None),
    ];
    let read = walk_reading(&option_arena, &axis, &assignment, result);
    assert_eq!(read, Some(None));
}

/// The lookup of the crossed accepting root: every map of the axis is
/// a member, so the result expands over every reading - `Some(v)`
/// under each value, `None` on the absent edge, which the pool
/// absorbs (the break and the default reading coincide on `None`).
#[test]
fn test_lookup_expands_the_crossed_root_over_every_reading() {
    let axis = ring_axis(3);
    let mut corpus_arena = corpus_arena();
    let top = corpus_arena.intern(ANCHOR, Form::Terminal(true));
    let mut option_arena = option_arena();
    let (result, fragment) = lookup(
        &corpus_arena,
        &ring_reading(),
        &mut option_arena,
        &axis,
        1,
        top,
    );
    // The synthesized channel: every cell occurs, the absent case
    // too.
    assert!(fragment.absent);
    assert_eq!(fragment.values, every_cell());
    // Sampled readings through the crossed result: the value cases
    // read their own value, whatever the free positions spell.
    for value in philosophers::Cell::LEGAL_CELLS {
        let assignment = [
            (0, Some(philosophers::Cell::ThinkFree.as_u64() as u8)),
            (1, Some(value.as_u64() as u8)),
            (2, Some(philosophers::Cell::ThinkPrevious.as_u64() as u8)),
        ];
        let read = walk_reading(&option_arena, &axis, &assignment, result);
        assert_eq!(read, Some(Some(value.as_u64() as u8)));
    }
    // The absent case: the absent edge was absorbed onto the default
    // terminal of the output pool, so the path breaks - and the
    // break reads `None`, the same as the default reading.
    let assignment = [(0, None), (1, None), (2, None)];
    let read = walk_reading(&option_arena, &axis, &assignment, result);
    assert_eq!(read, None);
}
