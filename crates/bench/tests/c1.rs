//! Statement C1 (M2-4, issue #16): confluence of the reductions, then
//! minimality per handle - canonicity is relative to the contract
//! (controller, anchor, form), never a property of the bare structure
//! (specification 2.4.3). The memo-key axis of that canonicity is
//! pinned over the fingerprint grid: the reading-configuration
//! fingerprint of the M2-2 contract keys memoization next to the
//! argument, and two observable reading configurations must never
//! share one (the original repository's issue 412 hazard). The
//! minimality half is instantiated against the arena since M2-5
//! (issue #17): the same reduced form at the same (controller,
//! anchor) interns to one node whatever the spelling of the
//! submitted form, and two distinct reduced forms hold distinct
//! handles.

mod common;

use common::ReadingConfiguration;
use common::ShiftReading;
use common::fingerprint_grid;
use lisage_core::arena::Arena;
use lisage_core::interface::Anchor;
use lisage_core::interface::ControllerId;
use lisage_core::interface::Fingerprint;
use lisage_core::interface::Form;
use lisage_core::interface::Level;
use lisage_core::interface::NodeId;
use lisage_core::interface::Pool;
use lisage_core::observer::NoOperationObserver;

fn composed(configuration: ReadingConfiguration) -> Fingerprint {
    Fingerprint::compose(
        configuration.0,
        configuration.1,
        configuration.2,
        configuration.3,
        configuration.4,
        configuration.5,
    )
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

/// C1, fingerprint axis: composition is deterministic - the same
/// covered axes give the same fingerprint on every call, so the memo
/// keys are stable within a build.
#[test]
fn test_c1_fingerprint_is_deterministic() {
    for configuration in fingerprint_grid() {
        let first = composed(configuration);
        let second = composed(configuration);
        assert_eq!(
            first, second,
            "the same axes must compose identically: {configuration:?}"
        );
    }
}

/// C1, fingerprint axis: distinct reading configurations carry
/// distinct fingerprints, over the pinned grid of 216 observably
/// distinct configurations. Bounded evidence, honestly stated: the
/// grid pins that none of these configurations collide, it is not an
/// injectivity theorem about the 64-bit hash.
#[test]
fn test_c1_fingerprint_separates_reading_configurations() {
    let grid = fingerprint_grid();
    for (position, left) in grid.iter().enumerate() {
        for right in &grid[position + 1..] {
            assert_ne!(
                composed(*left),
                composed(*right),
                "two distinct configurations share a fingerprint: {left:?} and {right:?}"
            );
        }
    }
}

/// C1, minimality per handle: the same (controller, anchor, reduced
/// form) interns to one node whatever the construction order and the
/// spelling of the submitted form, and two distinct reduced forms
/// hold distinct handles - canonicity is relative to the handle
/// (specification 2.4.3). Instantiated against the arena over the
/// pinned universe of `common`: the section merges the orbit
/// spellings, the skeleton section carries the default edges before
/// the table keys on the reduced form, and the anchor axis keeps two
/// identical forms distinct. A counterexample lands as a constant of
/// the pinned form space, never as a sweep.
#[test]
fn test_c1_minimality_per_handle() {
    let mut arena = Arena::new(
        ControllerId(0),
        ShiftReading::conventional(),
        Box::new(NoOperationObserver),
    );
    let thinking = arena.intern(Anchor(0), Form::Terminal(true));
    // The same reduced form at the same anchor, twice: one node.
    let first = arena.intern(Anchor(1), node_form(&[(1, thinking.0)]));
    let second = arena.intern(Anchor(1), node_form(&[(1, thinking.0)]));
    assert_eq!(
        first, second,
        "the same form at the same anchor is one node"
    );
    // An orbit spelling lands on the same node: the table keys on the
    // reduced form, never on the submitted spelling.
    let orbit = arena.intern(Anchor(1), node_form(&[(3, thinking.0)]));
    assert_eq!(first, orbit, "the section merges the orbit spellings");
    // A default edge in the spelling disappears before the table:
    // the skeleton section is chosen before the absorption (R-section
    // before R-absorb, nomenclature section 6).
    let with_default_edge = arena.intern(Anchor(1), node_form(&[(4, 0), (1, thinking.0)]));
    assert_eq!(
        first, with_default_edge,
        "the reduced form is the table key"
    );
    // Two distinct reduced forms hold distinct nodes and handles.
    let pair = arena.intern(Anchor(1), node_form(&[(0, thinking.0), (1, thinking.0)]));
    assert_ne!(first, pair, "distinct reduced forms are distinct nodes");
    assert_ne!(
        arena.handle(first, Anchor(1)),
        arena.handle(pair, Anchor(1)),
        "distinct reduced forms are distinct handles"
    );
    // The anchor is part of the contract: the same reduced form at
    // another anchor is another node.
    let anchored_elsewhere = arena.intern(Anchor(2), node_form(&[(1, thinking.0)]));
    assert_ne!(
        first, anchored_elsewhere,
        "canonicity is relative to the handle"
    );
    // Two construction orders of the same forms converge on the same
    // stored roots: the identifiers follow the creation order, the
    // forms do not.
    let mut left = Arena::new(
        ControllerId(0),
        ShiftReading::conventional(),
        Box::new(NoOperationObserver),
    );
    let mut right = Arena::new(
        ControllerId(0),
        ShiftReading::conventional(),
        Box::new(NoOperationObserver),
    );
    let left_eating = left.intern(Anchor(0), Form::Terminal(true));
    let right_eating = right.intern(Anchor(0), Form::Terminal(true));
    let left_single = left.intern(Anchor(1), node_form(&[(1, left_eating.0)]));
    let left_pair = left.intern(
        Anchor(1),
        node_form(&[(0, left_eating.0), (1, left_eating.0)]),
    );
    let right_pair = right.intern(
        Anchor(1),
        node_form(&[(0, right_eating.0), (1, right_eating.0)]),
    );
    let right_single = right.intern(Anchor(1), node_form(&[(1, right_eating.0)]));
    assert_eq!(left.node_count(), right.node_count());
    assert_eq!(
        left.resolve(left_single),
        right.resolve(right_single),
        "the construction order does not move the stored roots"
    );
    assert_eq!(
        left.resolve(left_pair),
        right.resolve(right_pair),
        "the construction order does not move the stored roots"
    );
}
