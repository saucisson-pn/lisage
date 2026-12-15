//! Statement A8 (M2-4, issue #16): one designation of the default,
//! D_delta = D_def - R-default is the value-side encoding of
//! R-absorb, restoration by value and restoration by target read the
//! same absorbed object. The value-side laws of the key algebra are
//! executable today: the designated default is a canonical key of the
//! swept universe, and the normal form is idempotent (the canonical
//! section is confluent, specification 2.4.5 clause iii - no
//! hash-consing without it). The restoration property itself is
//! instantiated against the arena since M2-5 (issue #17): every
//! one-, two- and three-arc form over the pinned universe is interned
//! by value and by target and read back through the whole universe;
//! the ZDD instance of M2-16 (issue #28) exercises the generalized
//! form with the installations (crates/bench/src/zdd.rs).

mod common;

use std::collections::BTreeMap;

use common::KEYS;
use common::LEVELS;
use common::ModuloKeys;
use common::SPELLINGS;
use common::ShiftGroup;
use common::ShiftReading;
use lisage_core::arena::Arena;
use lisage_core::interface::Anchor;
use lisage_core::interface::ControllerId;
use lisage_core::interface::CycleGroup;
use lisage_core::interface::Form;
use lisage_core::interface::KeyAlgebra;
use lisage_core::interface::Level;
use lisage_core::interface::NodeId;
use lisage_core::interface::Pool;
use lisage_core::observer::NoOperationObserver;

/// A8, value side: the designated default is in normal form - the
/// restoration by value reads a canonical key (a default outside the
/// normal form would spell two writings of one absorbed object).
#[test]
fn test_a8_default_is_canonical() {
    let keys = ModuloKeys;
    for level in LEVELS {
        let designated = keys.default(level);
        assert_eq!(
            keys.normal_form(&designated),
            designated,
            "the designated default must be its own normal form"
        );
    }
}

/// A8, value side: the designated default is a key of the swept
/// universe - the restoration by value points inside the universe it
/// defaults.
#[test]
fn test_a8_default_designates_a_key_of_the_universe() {
    let keys = ModuloKeys;
    for level in LEVELS {
        assert!(
            u64::from(keys.default(level)) < keys.cardinality(level),
            "the designated default must be a key of the universe"
        );
    }
}

/// A8, canonical section: the normal form is idempotent - two passes
/// agree with one, so two spellings of a key share one canonical
/// writing and the hash-consing of the chain stays sound
/// (specification 2.4.5 clause iii).
#[test]
fn test_a8_normal_form_is_idempotent() {
    let keys = ModuloKeys;
    for spelling in SPELLINGS {
        let canonical = keys.normal_form(&spelling);
        assert_eq!(
            keys.normal_form(&canonical),
            canonical,
            "the spellings {spelling} and {canonical} must share one canonical writing"
        );
    }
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

/// The reading of a form over the whole universe: an explicit edge
/// reads its target, a missing key reads the default terminal
/// (D^def, the payload of `NodeId(0)` in these instances).
fn direct_reading(form: &Form<u8, bool>) -> BTreeMap<u8, bool> {
    let mut reading = BTreeMap::new();
    for key in KEYS {
        reading.insert(key, false);
    }
    if let Form::Node { arcs, .. } = form {
        for (key, target) in arcs {
            reading.insert(*key, *target != NodeId(0));
        }
    }
    reading
}

/// The reading of the form the arena stored for `form`, through the
/// channel-history term the creation returned: the submitted keys
/// restituted, every other key reading the default terminal. A form
/// that collapsed onto a terminal reads that payload at every key.
fn stored_reading(arena: &mut Arena<ShiftReading>, form: &Form<u8, bool>) -> BTreeMap<u8, bool> {
    let (handle, argument) = arena.create(&0, Anchor(1), form.clone());
    let stored = arena
        .resolve(handle.node)
        .expect("the chain interns its result");
    match &stored {
        Form::Terminal(payload) => KEYS.iter().map(|key| (*key, *payload)).collect(),
        Form::Node { arcs, .. } => {
            let stored: BTreeMap<u8, NodeId> =
                arcs.iter().map(|(key, target)| (*key, *target)).collect();
            let restituted = ShiftGroup.section_arcs(&argument, &stored);
            KEYS.iter()
                .map(|key| match restituted.get(key) {
                    None => (*key, false),
                    Some(node) => (*key, *node != NodeId(0)),
                })
                .collect()
        }
    }
}

/// A8: restoration by value and restoration by target read the same
/// absorbed object under the one designation D_delta = D_def
/// (R-default is the value-side encoding of R-absorb). Instantiated
/// against the arena over the pinned universe: every one-, two- and
/// three-arc form with every target assignment, plus the two coverage
/// forms, interned once by value (the designated key only) and once
/// by target (every default edge), each read back through the whole
/// universe - both readings must agree, and both must read the
/// submitted form itself. A counterexample lands as a constant of
/// the pinned form space, never as a sweep.
#[test]
fn test_a8_restorations_agree() {
    let mut by_value = Arena::new(
        ControllerId(0),
        ShiftReading::value_side(),
        Box::new(NoOperationObserver),
    );
    let mut by_target = Arena::new(
        ControllerId(0),
        ShiftReading::conventional(),
        Box::new(NoOperationObserver),
    );
    // The terminals are interned first: NodeId(0) is the default
    // terminal by construction, NodeId(1) the true terminal.
    by_value.intern(Anchor(0), Form::Terminal(true));
    by_target.intern(Anchor(0), Form::Terminal(true));
    let mut spellings: Vec<Vec<(u8, u32)>> = Vec::new();
    for first in KEYS {
        spellings.push(vec![(first, 0)]);
        spellings.push(vec![(first, 1)]);
        for second in KEYS {
            if second <= first {
                continue;
            }
            for left in [0u32, 1] {
                for right in [0u32, 1] {
                    spellings.push(vec![(first, left), (second, right)]);
                }
            }
            for third in KEYS {
                if third <= second {
                    continue;
                }
                for a in [0u32, 1] {
                    for b in [0u32, 1] {
                        for c in [0u32, 1] {
                            spellings.push(vec![(first, a), (second, b), (third, c)]);
                        }
                    }
                }
            }
        }
    }
    spellings.push(KEYS.map(|key| (key, 1)).to_vec());
    spellings.push(KEYS.map(|key| (key, 0)).to_vec());
    for spelling in &spellings {
        let form = node_form(spelling);
        let expected = direct_reading(&form);
        assert_eq!(
            stored_reading(&mut by_value, &form),
            expected,
            "restoration by value must read the submitted form: {form:?}"
        );
        assert_eq!(
            stored_reading(&mut by_target, &form),
            expected,
            "restoration by target must read the submitted form: {form:?}"
        );
    }
}
