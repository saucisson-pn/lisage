//! Reference interpreter (M2-3, issue #15): the semantic truth, in
//! pure `lisage-lang` without any decision diagram. It is path A of
//! the differential triptych: every DD path (B, C) that lands later is
//! differential against this explicit semantics (specification
//! sections 4 to 7).

use std::collections::{BTreeMap, BTreeSet};

use crate::value::Value;

/// Counts the members of a set - fold over the semiring of natural
/// numbers, exact here because the explicit construction preserved
/// multiplicities (specification section 5).
pub fn count(set: &BTreeSet<Value>) -> u64 {
    set.len() as u64
}

/// Tests the existence of a member satisfying the predicate - fold
/// over (Bool, or, and), specification section 5.
pub fn exists(set: &BTreeSet<Value>, predicate: impl Fn(&Value) -> bool) -> bool {
    set.iter().any(predicate)
}

/// Keeps the members satisfying the predicate (preimage,
/// specification section 4).
pub fn filter(set: &BTreeSet<Value>, predicate: impl Fn(&Value) -> bool) -> BTreeSet<Value> {
    set.iter()
        .filter(|value| predicate(value))
        .cloned()
        .collect()
}

/// Image of a set under a function (transduction with the inherited
/// channel only).
pub fn map(set: &BTreeSet<Value>, function: impl Fn(&Value) -> Value) -> BTreeSet<Value> {
    set.iter().map(function).collect()
}

/// Membership of an explicit value in a set.
pub fn member(set: &BTreeSet<Value>, value: &Value) -> bool {
    set.contains(value)
}

/// `lookup(key)` (specification section 6): each member map `m`
/// receives payload `m(key)`. The result is functional; `None` when
/// the key is absent (the `Option` is the default algebra of the
/// result, open question 3 of the specification).
pub fn lookup(set: &BTreeSet<Value>, key: &Value) -> BTreeMap<Value, Option<Value>> {
    set.iter()
        .map(|member| {
            let value = match member {
                Value::Map(map) => map.get(key).cloned(),
                Value::Atom(_) | Value::Set(_) | Value::Seq(_) | Value::Tag(_, _) | Value::End => {
                    None
                }
            };
            (member.clone(), value)
        })
        .collect()
}

/// Increasing fixpoint `saturate(step, initial)` (specification
/// section 7): terminates on a bounded schema (statement T2) because
/// the set of functions is finite there. The construction merge is
/// the idempotent union.
pub fn saturate(
    step: impl Fn(&BTreeSet<Value>) -> BTreeSet<Value>,
    initial: BTreeSet<Value>,
) -> BTreeSet<Value> {
    let mut current = initial;
    loop {
        let next: BTreeSet<Value> = current.union(&step(&current)).cloned().collect();
        if next == current {
            return current;
        }
        current = next;
    }
}

/// Union of two explicit sets (set algebra, level 1).
pub fn union(a: &BTreeSet<Value>, b: &BTreeSet<Value>) -> BTreeSet<Value> {
    a.union(b).cloned().collect()
}

/// Intersection of two explicit sets.
pub fn intersection(a: &BTreeSet<Value>, b: &BTreeSet<Value>) -> BTreeSet<Value> {
    a.intersection(b).cloned().collect()
}

/// Set difference `a \ b`.
pub fn difference(a: &BTreeSet<Value>, b: &BTreeSet<Value>) -> BTreeSet<Value> {
    a.difference(b).cloned().collect()
}
