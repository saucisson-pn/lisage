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

use common::DiningStep;
use common::ReadingConfiguration;
use common::RingKeys;
use common::RingReading;
use common::ShiftReading;
use common::fingerprint_grid;
use common::map_diagram;
use common::ring_axis;
use lisage_bench::philosophers;
use lisage_core::arena::Arena;
use lisage_core::inplace::saturate_in_place;
use lisage_core::interface::Anchor;
use lisage_core::interface::ControllerId;
use lisage_core::interface::Fingerprint;
use lisage_core::interface::Form;
use lisage_core::interface::Level;
use lisage_core::interface::NodeId;
use lisage_core::interface::Pool;
use lisage_core::observer::NoOperationObserver;
use lisage_core::saturate::PolicySaturation;
use lisage_core::saturate::SaturationParameters;
use lisage_core::saturate::saturate;
use lisage_core::transduction::count;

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

/// C1, saturation axis (M2-8, issue #20): the fixpoint of one
/// saturation is canonical per handle - the rounds kernel under the
/// static schedule, the rounds kernel under the auto-detected one,
/// and the in-place kernel intern the same fixpoint node in the same
/// pool, whatever the construction path. The statement is falsified
/// by any divergence between the three schedules.
#[test]
fn test_c1_the_saturation_kernels_intern_one_fixpoint() {
    let size = 4usize;
    let axis = ring_axis(size);
    let controller = RingReading { keys: RingKeys };
    let mut pool = Arena::new(
        ControllerId(0),
        RingReading { keys: RingKeys },
        Box::new(NoOperationObserver),
    );
    let initial = map_diagram(
        &mut pool,
        &axis,
        &[philosophers::Cell::ThinkFree.as_u64(); 4],
    );
    let step = DiningStep::new(size);
    let static_policy =
        PolicySaturation::Static((0..size).map(|index| Level(2 * index as u32 + 1)).collect());
    let mut params = SaturationParameters {
        observer: None,
        step: &step,
        policy: &static_policy,
        pool: &mut pool,
        controller: &controller,
        axis: &axis,
        initial,
        number_levels: 2 * size as u32,
    };
    let node_static = saturate(&mut params)
        .expect("the static schedule saturates")
        .node;
    let auto_policy = PolicySaturation::AutoDetected;
    let mut params = SaturationParameters {
        observer: None,
        step: &step,
        policy: &auto_policy,
        pool: &mut pool,
        controller: &controller,
        axis: &axis,
        initial,
        number_levels: 2 * size as u32,
    };
    let node_auto = saturate(&mut params)
        .expect("the detected schedule saturates")
        .node;
    let mut params = SaturationParameters {
        observer: None,
        step: &step,
        policy: &auto_policy,
        pool: &mut pool,
        controller: &controller,
        axis: &axis,
        initial,
        number_levels: 2 * size as u32,
    };
    let node_in_place = saturate_in_place(&mut params)
        .expect("the in-place kernel saturates")
        .node;
    assert_eq!(
        node_static, node_auto,
        "the schedules agree on the fixpoint node"
    );
    assert_eq!(
        node_static, node_in_place,
        "the kernels agree on the fixpoint node"
    );
    assert_eq!(
        count(&pool, &controller, &axis, node_static),
        56,
        "the fixpoint counts the reachability of the ring of four"
    );
    assert_eq!(
        count(&pool, &controller, &axis, node_static),
        u64::try_from(philosophers::reachability(size).len()).expect("the oracle is small"),
        "the fixpoint counts the explicit closure"
    );
}
