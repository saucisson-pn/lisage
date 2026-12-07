//! Statement C1 (M2-4, issue #16): confluence of the reductions, then
//! minimality per handle - canonicity is relative to the contract
//! (controller, anchor, form), never a property of the bare structure
//! (specification 2.4.3). The half the current vocabulary can
//! execute is the memo-key axis of that canonicity: the
//! reading-configuration fingerprint of the M2-2 contract keys
//! memoization next to the argument, and two observable reading
//! configurations must never share one (the original repository's
//! issue 412 hazard). The minimality half needs the pool: it is
//! committed red, and the arena turns it green (M2-5, issue #17).

mod common;

use common::ReadingConfiguration;
use common::fingerprint_grid;
use lisage_core::interface::Fingerprint;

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

/// C1, red: minimality per handle - the same (controller, anchor,
/// reduced form) interns to one node whatever the construction order,
/// and two distinct reduced forms hold distinct handles. The pool
/// that satisfies it lands with the arena (M2-5, issue #17); the
/// invalidation instrument is the pinned form space of this suite, so
/// a counterexample lands as a constant, never as a sweep.
#[test]
#[ignore = "red (M2-4): the arena lands with issue #17 (M2-5)"]
fn test_c1_minimality_per_handle() {
    panic!(
        "red (M2-4): instantiate this property against the arena of issue #17 \
         (M2-5): interning the same reduced form at the same anchor and controller \
         twice must return one node, and the handle table must key on the reduced \
         form; un-ignored today it fails, which is the committed red of the suite"
    );
}
