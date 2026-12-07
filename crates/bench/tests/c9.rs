//! Statement C9 (M2-4, issue #16): the chain is a function, not a
//! relation - the five rules of the minimal core executed in the
//! total order R-fix, R-section, R-absorb, R-transparent, R-share
//! give one canonical result per form and channel history. The proof
//! method is four adjacency lemmas over the creation order
//! (nomenclature, section 6), and every lemma rests on the group
//! contract of the section tier, so that contract is pinned green
//! here over the pinned enumerations of `common`: the neutral fixes
//! every key, the composition acts as left after right and is
//! associative, the designated groups are invertible (the
//! renormalization of the fixing seam needs the inverse, ADR-0103
//! decision 8), and the section reads through the action. The chain
//! execution is instantiated against the arena since M2-5 (issue
//! #17), over the pinned (form, channel history) space of both
//! group encodings: a counterexample lands as a constant, never as
//! a sweep.

mod common;

use std::collections::BTreeMap;

use common::ARGUMENTS;
use common::CARDINALITY;
use common::ComplementGroup;
use common::ComplementReading;
use common::KEYS;
use common::ShiftGroup;
use common::ShiftReading;
use lisage_core::arena::Arena;
use lisage_core::interface::Anchor;
use lisage_core::interface::ControllerId;
use lisage_core::interface::CycleGroup;
use lisage_core::interface::Form;
use lisage_core::interface::Level;
use lisage_core::interface::NodeId;
use lisage_core::interface::Pool;
use lisage_core::observer::NoOperationObserver;

fn assert_group_contract<Group>(group: &Group, arguments: &[Group::Argument])
where
    Group: CycleGroup<Key = u8>,
    Group::Argument: PartialEq + std::fmt::Debug,
{
    for key in KEYS {
        assert_eq!(
            group.apply(&group.neutral(), &key),
            key,
            "the neutral must leave the key fixed"
        );
    }
    for left in arguments {
        for right in arguments {
            for key in KEYS {
                assert_eq!(
                    group.apply(&group.compose(left, right), &key),
                    group.apply(left, &group.apply(right, &key)),
                    "the composition must act as left after right"
                );
            }
        }
    }
    for left in arguments {
        for right in arguments {
            for third in arguments {
                assert_eq!(
                    group.compose(left, &group.compose(right, third)),
                    group.compose(&group.compose(left, right), third),
                    "the composition must be associative"
                );
            }
        }
    }
    for argument in arguments {
        let inverse = group
            .invert(argument)
            .expect("the designated groups are invertible");
        for key in KEYS {
            assert_eq!(
                group.apply(&inverse, &group.apply(argument, &key)),
                key,
                "the inverse must restore the key"
            );
        }
    }
    let arcs = BTreeMap::from([(0, NodeId(0)), (1, NodeId(1)), (2, NodeId(2))]);
    for argument in arguments {
        let expected: BTreeMap<u8, NodeId> = arcs
            .iter()
            .map(|(key, target)| (group.apply(argument, key), *target))
            .collect();
        assert_eq!(
            group.section_arcs(argument, &arcs),
            expected,
            "the section must read through the action"
        );
    }
}

/// C9, section tier: the shift group (Z_CARDINALITY, the relative
/// encoding of the corpus) satisfies the group contract over the
/// pinned arguments.
#[test]
fn test_c9_the_shift_group_satisfies_the_contract() {
    assert_group_contract(&ShiftGroup, &ARGUMENTS);
}

/// C9, section tier: the complement group (Z_2, the complemented
/// encoding of the bestiary) satisfies the same contract.
#[test]
fn test_c9_the_complement_group_satisfies_the_contract() {
    assert_group_contract(&ComplementGroup, &[false, true]);
}

/// C9, clause vi on the reference instance: two spellings of the same
/// transformation act identically - an argument and its translate by
/// the cardinality differ by a period of the group, so storing the
/// argument modulo the period is the canonical writing (the
/// relative-sequence precedent of specification 2.4.5).
#[test]
fn test_c9_kernel_spellings_act_identically() {
    let group = ShiftGroup;
    for argument in ARGUMENTS {
        let alias = argument + i64::from(CARDINALITY);
        for key in KEYS {
            assert_eq!(
                group.apply(&argument, &key),
                group.apply(&alias, &key),
                "the spellings {argument} and {alias} must act identically on {key}"
            );
        }
    }
}

/// C9: the group identity is structural - a constant of the group,
/// stable across calls and instances, distinct between groups, never
/// a creation identifier (it enters the fingerprint).
#[test]
fn test_c9_identity_is_structural() {
    assert_eq!(ShiftGroup.identity(), ShiftGroup.identity());
    assert_eq!(ComplementGroup.identity(), ComplementGroup.identity());
    assert_ne!(ShiftGroup.identity(), ComplementGroup.identity());
}

fn node_form(pairs: &[(u8, u32)]) -> Form<u8, bool> {
    Form::Node {
        level: Level(0),
        arcs: pairs
            .iter()
            .map(|(key, target)| (*key, NodeId(*target)))
            .collect(),
    }
}

/// C9, chain tier: the chain is a function - `reduce` after `reduce`
/// is `reduce` (idempotence), and the total order of the five rules
/// gives one canonical result per (form, channel history), whatever
/// order the rules could have been applied in (the chain replaces
/// arbitrary-order confluence). Instantiated against the arena over
/// the pinned (form, channel history) space: every single-arc and
/// two-arc form over the universe with each terminal target, the
/// pinned three-arc and coverage forms, and four channel histories
/// wider than the period of the shift group.
#[test]
fn test_c9_the_chain_is_a_function() {
    let mut arena = Arena::new(
        ControllerId(0),
        ShiftReading::conventional(),
        Box::new(NoOperationObserver),
    );
    let eating = arena.intern(Anchor(0), Form::Terminal(true));
    let mut forms = Vec::new();
    for key in KEYS {
        forms.push(node_form(&[(key, eating.0)]));
        forms.push(node_form(&[(key, 0)]));
    }
    for left in KEYS {
        for right in KEYS {
            if right <= left {
                continue;
            }
            forms.push(node_form(&[(left, eating.0), (right, eating.0)]));
            forms.push(node_form(&[(left, 0), (right, eating.0)]));
            forms.push(node_form(&[(left, eating.0), (right, 0)]));
            forms.push(node_form(&[(left, 0), (right, 0)]));
        }
    }
    forms.push(node_form(&[(0, eating.0), (1, eating.0), (2, eating.0)]));
    forms.push(node_form(&[(0, eating.0), (2, 0), (4, eating.0)]));
    forms.push(node_form(&KEYS.map(|key| (key, eating.0))));
    forms.push(node_form(&KEYS.map(|key| (key, 0))));
    for form in &forms {
        for history in [0i64, 2, -3, 7] {
            let first = arena.create(&history, Anchor(1), form.clone());
            let second = arena.create(&history, Anchor(1), form.clone());
            assert_eq!(
                first, second,
                "one canonical result per form and history: {form:?} at {history}"
            );
            let stored = arena
                .resolve(first.0.node)
                .expect("the chain interns its result");
            let again = arena.create(&first.1, Anchor(1), stored);
            assert_eq!(
                again, first,
                "reduce after reduce is reduce: {form:?} at {history}"
            );
        }
    }
}

/// C9, chain tier over the complement group: the same idempotence and
/// determinism, over the complemented encoding of the bestiary and
/// its boolean channel histories.
#[test]
fn test_c9_the_chain_is_a_function_over_the_complement_group() {
    let mut arena = Arena::new(
        ControllerId(0),
        ComplementReading::conventional(),
        Box::new(NoOperationObserver),
    );
    let eating = arena.intern(Anchor(0), Form::Terminal(true));
    let forms = [
        node_form(&[(0, eating.0), (4, 0)]),
        node_form(&[(4, eating.0), (0, 0)]),
        node_form(&[(1, eating.0), (3, 0)]),
        node_form(&[(2, eating.0)]),
        node_form(&[(1, 0), (2, 0), (3, eating.0)]),
    ];
    for form in &forms {
        for history in [false, true] {
            let first = arena.create(&history, Anchor(1), form.clone());
            let second = arena.create(&history, Anchor(1), form.clone());
            assert_eq!(
                first, second,
                "one canonical result per form and history: {form:?} at {history}"
            );
            let stored = arena
                .resolve(first.0.node)
                .expect("the chain interns its result");
            let again = arena.create(&first.1, Anchor(1), stored);
            assert_eq!(
                again, first,
                "reduce after reduce is reduce: {form:?} at {history}"
            );
        }
    }
}
