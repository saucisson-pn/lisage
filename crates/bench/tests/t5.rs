//! Statement T5 (M2-4 suite home, delivered by issue #18): the
//! schema-transduction correspondence - bounded iff the sweep is
//! complete and canonical, and the sequence constructor hardens it:
//! the enumeration compilation is bounded by length, not by the
//! universe.

mod common;

use common::{cell_schema, enumerative_sequence, positional_sequence, ring_schema, tagged_schema};
use lisage_bench::philosophers;
use lisage_lang::schema::Edge;
use lisage_lang::value::{Atom, Value};
use std::collections::BTreeSet;

/// T5: the bounded schemas sweep completely and canonically - every
/// value of the universe is typed and appears exactly once - and the
/// corpus states live in the sweep of the ring schema (completeness
/// against the golden thread).
#[test]
fn test_t5_the_bounded_sweep_is_complete_and_canonical() {
    let schemas = vec![
        cell_schema(),
        ring_schema(3),
        tagged_schema(),
        positional_sequence(),
        enumerative_sequence(),
    ];
    for schema in schemas {
        let universe = schema.universe();
        let distinct: BTreeSet<&Value> = universe.iter().collect();
        assert_eq!(
            distinct.len(),
            universe.len(),
            "the sweep is canonical: one writing per value"
        );
        for value in &universe {
            assert!(schema.contains(value), "the sweep only holds typed values");
        }
    }
    // Completeness against the corpus: every well-typed ring state of
    // the philosophers lane is a value of the ring schema.
    let schema = ring_schema(3);
    let universe: BTreeSet<Value> = schema.universe().into_iter().collect();
    let corpus = philosophers::language(3);
    assert_eq!(corpus.len(), 20);
    for state in &corpus {
        assert!(
            universe.contains(state),
            "the corpus states live in the bounded sweep"
        );
    }
}

/// T5: the two sequence compilations agree - over the whole sweep of
/// the pinned sequence schema (781 sequences of length at most 4 over
/// the five cells), both compilations decode back to the sequence
/// they encode, each writing exactly one compiled form per sequence,
/// and both reject what the schema rejects.
#[test]
fn test_t5_the_two_seq_compilations_agree() {
    let positional = positional_sequence();
    let enumerative = enumerative_sequence();
    let universe = positional.universe();
    assert_eq!(universe.len(), 781);
    let mut seen_positions: BTreeSet<Value> = BTreeSet::new();
    let mut seen_enumeration: BTreeSet<Value> = BTreeSet::new();
    for sequence in &universe {
        let Value::Seq(items) = sequence else {
            unreachable!("the Seq universe holds sequences");
        };
        let by_positions = positional
            .compile_positions(items)
            .expect("the sequence is typed and bounded");
        let by_enumeration = enumerative
            .compile_enumeration(items)
            .expect("the sequence is typed and bounded");
        assert_eq!(
            positional.decode_positions(&by_positions).unwrap(),
            *items,
            "the positional compilation preserves the sequence"
        );
        assert_eq!(
            enumerative.decode_enumeration(&by_enumeration).unwrap(),
            *items,
            "the enumerative compilation preserves the sequence"
        );
        seen_positions.insert(by_positions);
        seen_enumeration.insert(by_enumeration);
    }
    assert_eq!(
        seen_positions.len(),
        universe.len(),
        "one positional writing per sequence"
    );
    assert_eq!(
        seen_enumeration.len(),
        universe.len(),
        "one enumerative writing per sequence"
    );
    // What the schema rejects, the compilations reject: a sequence
    // over the bound is no value of this schema.
    let too_long: Vec<Value> = (0..5).map(|index| Value::Atom(Atom(index))).collect();
    assert!(positional.compile_positions(&too_long).is_err());
    assert!(enumerative.compile_enumeration(&too_long).is_err());
}

/// T5, the hardening: the enumeration compilation is bounded by
/// length, not by the universe - the element universe (five cells) is
/// wider than the bound (four), yet the enumerative path of every
/// sequence is one level per occurrence plus the end marker, while
/// the positional path sweeps every position of the bound.
#[test]
fn test_t5_the_enumeration_is_bounded_by_length_not_the_universe() {
    let positional = positional_sequence();
    let enumerative = enumerative_sequence();
    for sequence in positional.universe() {
        let Value::Seq(items) = &sequence else {
            unreachable!("the Seq universe holds sequences");
        };
        let enumerative_path = enumerative.path(&sequence).expect("the value is typed");
        assert_eq!(
            enumerative_path.len(),
            items.len() + 1,
            "one level per occurrence plus the end marker: bounded by the length"
        );
        assert_eq!(
            enumerative_path.last(),
            Some(&Edge::End),
            "the marker closes the unfolding"
        );
        let positional_path = positional.path(&sequence).expect("the value is typed");
        assert!(
            positional_path.len() >= 6,
            "the positional sweep reads the universe of positions: the bound plus the marker"
        );
    }
}
