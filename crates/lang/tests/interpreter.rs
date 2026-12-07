//! Tests of the reference interpreter (M2-3, issue #15) on the
//! specification section 1 example:
//! K = {a, b}, V = {0, 1}, S = { {a -> 1, b -> 0}, {a -> 0, b -> 0} }.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use lisage_lang::interpreter::count;
use lisage_lang::interpreter::difference;
use lisage_lang::interpreter::exists;
use lisage_lang::interpreter::filter;
use lisage_lang::interpreter::intersection;
use lisage_lang::interpreter::lookup;
use lisage_lang::interpreter::map;
use lisage_lang::interpreter::member;
use lisage_lang::interpreter::saturate;
use lisage_lang::interpreter::union;
use lisage_lang::value::Atom;
use lisage_lang::value::Value;

fn atom(value: u64) -> Value {
    Value::Atom(Atom(value))
}

fn map_of(pairs: &[(u64, u64)]) -> Value {
    Value::Map(
        pairs
            .iter()
            .map(|(key, value)| (atom(*key), atom(*value)))
            .collect::<BTreeMap<Value, Value>>(),
    )
}

/// The specification example: S = { {a -> 1, b -> 0}, {a -> 0, b -> 0} }
/// with a = 0, b = 1.
fn example_spec() -> BTreeSet<Value> {
    [map_of(&[(0, 1), (1, 0)]), map_of(&[(0, 0), (1, 0)])]
        .into_iter()
        .collect()
}

#[test]
fn counts_the_example_spec() {
    assert_eq!(count(&example_spec()), 2);
}

#[test]
fn lookup_reads_each_member_map() {
    let result = lookup(&example_spec(), &atom(0));
    assert_eq!(result.len(), 2);
    assert_eq!(result[&map_of(&[(0, 1), (1, 0)])], Some(atom(1)));
    assert_eq!(result[&map_of(&[(0, 0), (1, 0)])], Some(atom(0)));
}

#[test]
fn lookup_of_an_absent_key_is_none_everywhere() {
    let result = lookup(&example_spec(), &atom(9));
    assert!(result.values().all(Option::is_none));
}

#[test]
fn filter_keeps_the_preimage() {
    // Predicate: m(a) != 0 (the section 4 example).
    let keeps = filter(&example_spec(), |member| match member {
        Value::Map(map) => map.get(&atom(0)) != Some(&atom(0)),
        _ => false,
    });
    assert_eq!(count(&keeps), 1);
    assert!(member(&keeps, &map_of(&[(0, 1), (1, 0)])));
}

#[test]
fn exists_and_map_agree_with_membership() {
    let example = example_spec();
    assert!(exists(&example, |member| member == &map_of(&[(0, 0), (1, 0)])));
    assert!(!exists(&example, |member| member == &map_of(&[(0, 1), (1, 1)])));
    let image = map(&example, |member| member.clone());
    assert_eq!(count(&image), 2);
}

#[test]
fn saturate_reaches_an_idempotent_fixpoint() {
    // Step: adds the map {a -> 1, b -> 1} when missing.
    let step = |current: &BTreeSet<Value>| {
        let mut next = current.clone();
        next.insert(map_of(&[(0, 1), (1, 1)]));
        next
    };
    let start: BTreeSet<Value> = BTreeSet::new();
    let fixpoint = saturate(step, start);
    assert_eq!(count(&fixpoint), 1);
    assert_eq!(saturate(step, fixpoint.clone()), fixpoint);
}

#[test]
fn union_intersection_difference_partition_the_example() {
    let example = example_spec();
    let complementary: BTreeSet<Value> = [map_of(&[(0, 1), (1, 1)])].into_iter().collect();
    let united = union(&example, &complementary);
    assert_eq!(count(&united), 3);
    assert!(member(&united, &map_of(&[(0, 1), (1, 1)])));
    assert_eq!(count(&intersection(&example, &complementary)), 0);
    assert_eq!(difference(&example, &complementary), example);
    assert_eq!(count(&difference(&complementary, &example)), 1);
}
