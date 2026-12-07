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
//! execution itself is committed red: the arena turns it green
//! (M2-5, issue #17), and its invalidation instrument is the pinned
//! (form, channel history) space - a counterexample lands as a
//! constant, never as a sweep.

mod common;

use std::collections::BTreeMap;

use common::ARGUMENTS;
use common::CARDINALITY;
use common::ComplementGroup;
use common::KEYS;
use common::ShiftGroup;
use lisage_core::interface::CycleGroup;
use lisage_core::interface::NodeId;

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

/// C9, red: the chain is a function - `reduce` after `reduce` is
/// `reduce` (idempotence), and the total order of the five rules
/// gives one canonical result per (form, channel history), whatever
/// order the rules could have been applied in (the chain replaces
/// arbitrary-order confluence). The chain lands with the arena (M2-5,
/// issue #17); a counterexample must land as a pinned constant of the
/// (form, history) space, never as a sweep.
#[test]
#[ignore = "red (M2-4): the reduction chain lands with issue #17 (M2-5)"]
fn test_c9_the_chain_is_a_function() {
    panic!(
        "red (M2-4): instantiate this property against the chain of issue #17 \
         (M2-5): reduce must be idempotent (reduce after reduce equals reduce) and \
         the total order R-fix, R-section, R-absorb, R-transparent, R-share must give \
         one canonical result per form and channel history; un-ignored today it \
         fails, which is the committed red of the suite"
    );
}
