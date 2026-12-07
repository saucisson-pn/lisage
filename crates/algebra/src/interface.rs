//! Core interface (M2-2, issue #14): the contract seen by `algebra` from the
//! `core` pool - blind canonical storage, forms and handles. The
//! `Send`/`Sync` bounds are frozen from here on (ADR-0103, draft).
//!
//! Amended at M2-5 (issue #17), with the arena that first implements
//! the port: the nominal controller identity of the pool is data of
//! the instance (a per-type constant cannot serve an arena generic
//! over controllers, and the nominal identity is never the computed
//! `Fingerprint`), and the cycle group gains `rebase`, the writing
//! direction of the section the pool consults.
//!
//! Re-carried from the original repository (adr-0100, issue #6), adapted
//! to this workspace: the contract lives in `lisage-algebra`,
//! `lisage-core` implements the `Pool` port (arena at M2-5) and re-exports
//! these types.

use std::collections::BTreeMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;

/// Node identifier in the pool, in creation order, never moved
/// (ADR-0103, decision 2).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct NodeId(pub u32);

/// Anchor: absolute position of the root (absolute encoding at this
/// grain).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Anchor(pub u32);

/// Nominal controller identity (proposal section 1.2): several
/// controllers coexist in the same pool; the computed `Fingerprint`
/// carries their reading configuration (issue #412 hazard).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ControllerId(pub u64);

/// Decomposition level: a key of the swept universe, ordered.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Level(pub u32);

/// Handle = (controller, anchor, node): canonicity migrates from the
/// node to the handle (specification section 2.4.3, statement C1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Handle {
    /// Owning controller (nominal identity).
    pub controller: ControllerId,
    /// Absolute position of the root.
    pub anchor: Anchor,
    /// Interned node.
    pub node: NodeId,
}

/// Form of a node: terminal with payload, or node with explicit arcs.
/// The default edge is stored like the others (R-absorb makes it
/// implicit later); no edge term ever enters the form: the channel term
/// lives on the incoming edge, carried by the caller (ADR-0103, the
/// pool stays blind).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Form<Key, Payload> {
    /// Terminal carrying its payload.
    Terminal(Payload),
    /// Explicit node: one arc per stored key.
    Node {
        /// Level of the node.
        level: Level,
        /// Arcs by key, ordered.
        arcs: BTreeMap<Key, NodeId>,
    },
}

/// Typed error of the pool port: unknown identifiers, cause preserved
/// (ADR-0103, decision 6).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PoolError {
    /// The node identifier is not interned in this pool.
    UnknownNode(NodeId),
    /// The handle is not canonical in this pool.
    UnknownHandle(Handle),
}

impl std::fmt::Display for PoolError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            PoolError::UnknownNode(node) => {
                write!(formatter, "unknown node: {node:?}")
            }
            PoolError::UnknownHandle(handle) => {
                write!(formatter, "unknown handle: {handle:?}")
            }
        }
    }
}

impl std::error::Error for PoolError {}

/// Cycle group acting on keys (specification section 5, R-section): the
/// designated group enters the controller footprint when a section is
/// read (ADR-0103, decision 3). `Send`/`Sync` frozen (decision 5).
pub trait CycleGroup: Send + Sync {
    /// Key type the group acts on.
    type Key;
    /// Channel-history term, the group element.
    type Argument;

    /// Stable identity of the group, structural: it enters the
    /// `Fingerprint` and must never derive from a creation identifier.
    fn identity(&self) -> u64;

    /// Group action of `argument` on `key`.
    fn apply(&self, argument: &Self::Argument, key: &Self::Key) -> Self::Key;

    /// Composition: `compose(left, right)` acts as `left` after
    /// `right`.
    fn compose(&self, left: &Self::Argument, right: &Self::Argument) -> Self::Argument;

    /// Neutral element of the group.
    fn neutral(&self) -> Self::Argument;

    /// Inverse of `argument`, or `None` when not invertible (R-fix
    /// barrier: renormalization between two fixing seams requires the
    /// inverse, ADR-0103, decision 8).
    fn invert(&self, argument: &Self::Argument) -> Option<Self::Argument>;

    /// Arcs of the sectioned form read through the group action of
    /// `argument`.
    fn section_arcs(
        &self,
        argument: &Self::Argument,
        arcs: &BTreeMap<Self::Key, NodeId>,
    ) -> BTreeMap<Self::Key, NodeId>;

    /// Canonical section of the orbit of `arcs` (R-section, the
    /// writing direction - M2-5, issue #17): returns the base argument
    /// and the rebased arcs, the stored form being the canonical
    /// representative of its orbit and the base argument rising onto
    /// the incoming edge, where the reading `section_arcs` applies it
    /// back to the submitted keys. The group designates its own
    /// canonical representative (min = 0 for the order (Z, +), the
    /// lexicographic order of the arcs breaking the ties of a
    /// wrapping section); the empty form is its own section, base
    /// neutral.
    fn rebase(
        &self,
        arcs: &BTreeMap<Self::Key, NodeId>,
    ) -> (Self::Argument, BTreeMap<Self::Key, NodeId>);
}

/// Algebra of keys: canonical form, weight of a level, default
/// designation (ADR-0103, decision 1).
pub trait KeyAlgebra: Send + Sync {
    /// Key type of the swept universe.
    type Key;

    /// Canonical representative of `key` (R-collapse is the unanimous
    /// case of R-transparent, specification section 3.3.1).
    fn normal_form(&self, key: &Self::Key) -> Self::Key;

    /// Cardinality of the universe at `level` (weight of D, fold
    /// admissibility condition A4).
    fn cardinality(&self, level: Level) -> u64;

    /// Default designation D^def = D_delta (statement A8): value-side
    /// encoding of R-absorb.
    fn default(&self, level: Level) -> Self::Key;
}

/// Reading-configuration fingerprint of a controller (issue #412):
/// computed, never a constant - the configuration is data, not
/// identity. It covers the three reduction flags, the identity of the
/// designated cycle group, the default designation, and the fixing
/// term encoding the pinned position and key when a fixing policy is
/// set (issue #416). It is structural: it never embeds creation
/// identifiers. It keys memoization alongside the argument; it is
/// deterministic within a build and is not a serialized format.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Fingerprint(pub u64);

/// Presence tags of the optional axes in the fingerprint encoding:
/// without the tag, `None` and `Some(0)` would hash identically.
const OPTION_PRESENT: u8 = 1;
const OPTION_ABSENT: u8 = 0;

impl Fingerprint {
    /// Deterministic composition of the covered axes (issue #412
    /// hazard: two observable reading configurations must never share
    /// a fingerprint).
    pub fn compose(
        collapse_active: bool,
        default_active: bool,
        generalized_absorption: bool,
        group_identity: Option<u64>,
        default_designation: u64,
        fixing_term: Option<u64>,
    ) -> Fingerprint {
        let mut hasher = DefaultHasher::new();
        hasher.write(&[
            u8::from(collapse_active),
            u8::from(default_active),
            u8::from(generalized_absorption),
        ]);
        match group_identity {
            Some(identity) => {
                hasher.write_u8(OPTION_PRESENT);
                hasher.write_u64(identity);
            }
            None => hasher.write_u8(OPTION_ABSENT),
        }
        hasher.write_u64(default_designation);
        match fixing_term {
            Some(term) => {
                hasher.write_u8(OPTION_PRESENT);
                hasher.write_u64(term);
            }
            None => hasher.write_u8(OPTION_ABSENT),
        }
        Fingerprint(hasher.finish())
    }
}

/// Key-fixing seam of the controller (issue #416, ADR-0103 decision 8):
/// the conditions under which a read is pinned. `Off` by default at
/// this grain; the pinned position and key are carried by the fixing
/// term of the `Fingerprint` when a policy is set.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FixingPolicy {
    /// No fixing: reads follow the canonical chain.
    #[default]
    Off,
    /// Reads are pinned to a position (absolute base of a sectioned
    /// child).
    PositionFixing,
    /// Reads are pinned to a key value.
    KeyFixing,
    /// Reads are pinned to both position and key.
    PositionAndKeyFixing,
}

/// Reading controller (proposal section 1.2): nominal identity plus a
/// reading configuration carried by the computed `Fingerprint`
/// (ADR-0103, decisions 3 and 4).
pub trait Controller: Send + Sync {
    /// Key type of the swept universe.
    type Key;
    /// Payload type of terminals.
    type Payload;
    /// Channel-history term type.
    type Argument;
    /// Key algebra of the swept universe.
    type Keys: KeyAlgebra<Key = Self::Key>;

    /// Reading-configuration fingerprint. Implementations must cover
    /// the axes of `Fingerprint::compose`; the pool keys memoization
    /// on it alongside the argument.
    fn fingerprint(&self) -> Fingerprint;

    /// Key algebra of the swept universe.
    fn keys(&self) -> &Self::Keys;

    /// Default payload of terminals (D_delta = D^def, statement A8).
    fn default_payload(&self) -> Self::Payload;

    /// R-transparent active, the rule absorbing R-collapse (default:
    /// yes).
    fn collapse_active(&self) -> bool {
        true
    }

    /// R-absorb active, the rule absorbing R-default under the
    /// verified convention D_delta = D^def (default: yes).
    fn default_active(&self) -> bool {
        true
    }

    /// Generalized absorption active: R-absorb by target - every edge
    /// to D^def disappears, whatever its label - instead of by value,
    /// the R-default spelling (the designated key only). Default: no.
    fn generalized_absorption(&self) -> bool {
        false
    }

    /// Designated cycle group of the section footprint (default:
    /// none).
    fn cycle_group(&self) -> Option<&dyn CycleGroup<Key = Self::Key, Argument = Self::Argument>> {
        None
    }

    /// Key-fixing seam (default: off).
    fn fixing_policy(&self) -> FixingPolicy {
        FixingPolicy::Off
    }
}

/// Incoming arc of a read: it carries the channel-history term next to
/// the handle (ADR-0103, decision 3). The pool stays blind: the term
/// never enters it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InputArc<Argument> {
    /// Channel-history term living on the arc.
    pub argument: Argument,
    /// Handle of the arc target.
    pub handle: Handle,
}

/// Blind canonical storage port (ADR-0103, decision 3): the pool
/// routes on (controller, anchor, form) with full-probe equality, and
/// stores forms keyed by handles. No channel-history term ever enters
/// it. `lisage-core` implements it at M2-5 (arena).
pub trait Pool: Send + Sync {
    /// Key type of the stored forms.
    type Key;
    /// Payload type of the stored terminals.
    type Payload;

    /// Nominal identity of the owning controller: data of the pool
    /// instance (M2-5, issue #17) - a per-type constant cannot serve
    /// an arena generic over controllers, and the nominal identity is
    /// never the computed `Fingerprint` (ADR-0103, decision 4: the
    /// reading configuration is data, not identity).
    fn controller_id(&self) -> ControllerId;

    /// Intern `form` at `anchor`, returning its node identifier
    /// (creation order).
    fn intern(&mut self, anchor: Anchor, form: Form<Self::Key, Self::Payload>) -> NodeId;

    /// Resolve a node back to its form, or `PoolError` when unknown.
    fn resolve(&self, node: NodeId) -> Result<Form<Self::Key, Self::Payload>, PoolError>;

    /// Handle of `node` at `anchor`, owned by this pool's controller.
    fn handle(&self, node: NodeId, anchor: Anchor) -> Handle;

    /// Number of interned nodes.
    fn node_count(&self) -> usize;
}

#[cfg(test)]
mod error_impl_tests {
    use super::*;

    #[test]
    fn pool_error_display_names_the_cause() {
        assert_eq!(
            PoolError::UnknownNode(NodeId(3)).to_string(),
            "unknown node: NodeId(3)"
        );
        let handle = Handle {
            controller: ControllerId(0),
            anchor: Anchor(0),
            node: NodeId(3),
        };
        assert_eq!(
            PoolError::UnknownHandle(handle).to_string(),
            concat!(
                "unknown handle: Handle { controller: ControllerId(0), ",
                "anchor: Anchor(0), node: NodeId(3) }"
            )
        );
    }

    #[test]
    fn pool_error_source_is_none() {
        let error = PoolError::UnknownNode(NodeId(3));
        assert!(std::error::Error::source(&error).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send_sync<Bound: ?Sized + Send + Sync>() {}

    #[derive(Clone, Copy)]
    struct TestKeys;

    impl KeyAlgebra for TestKeys {
        type Key = u8;

        fn normal_form(&self, key: &u8) -> u8 {
            *key
        }

        fn cardinality(&self, _level: Level) -> u64 {
            2
        }

        fn default(&self, _level: Level) -> u8 {
            0
        }
    }

    /// Well-known golden-ratio hash constant: a fixed, structural group
    /// identity for the test group (never a creation identifier).
    const GOLDEN_RATIO_HASH: u64 = 0x9e37_79b9_7f4a_7c15;

    #[derive(Clone, Copy)]
    struct ShiftGroup;

    impl CycleGroup for ShiftGroup {
        type Key = u8;
        type Argument = i64;

        fn identity(&self) -> u64 {
            GOLDEN_RATIO_HASH
        }

        fn apply(&self, argument: &i64, key: &u8) -> u8 {
            (*key as i64).wrapping_add(*argument).rem_euclid(2) as u8
        }

        fn compose(&self, left: &i64, right: &i64) -> i64 {
            left.wrapping_add(*right)
        }

        fn neutral(&self) -> i64 {
            0
        }

        fn invert(&self, argument: &i64) -> Option<i64> {
            Some(-*argument)
        }

        fn section_arcs(
            &self,
            argument: &i64,
            arcs: &BTreeMap<u8, NodeId>,
        ) -> BTreeMap<u8, NodeId> {
            arcs.iter()
                .map(|(key, node)| (self.apply(argument, key), *node))
                .collect()
        }

        fn rebase(&self, arcs: &BTreeMap<u8, NodeId>) -> (i64, BTreeMap<u8, NodeId>) {
            // The kernel family of the two-element universe: both
            // representatives, the lexicographically smallest image
            // winning (the first candidate winning ties).
            crate::reduction::rebase_over(self, &[0, 1], arcs)
        }
    }

    #[derive(Clone)]
    struct TestController {
        collapse: bool,
        transparent: bool,
        generalized: bool,
        group: Option<ShiftGroup>,
        keys: TestKeys,
        fixing: FixingPolicy,
        fixing_term: u64,
    }

    impl TestController {
        fn baseline() -> Self {
            TestController {
                collapse: true,
                transparent: true,
                generalized: false,
                group: None,
                keys: TestKeys,
                fixing: FixingPolicy::Off,
                fixing_term: 0,
            }
        }
    }

    impl Controller for TestController {
        type Key = u8;
        type Payload = bool;
        type Argument = i64;
        type Keys = TestKeys;

        fn fingerprint(&self) -> Fingerprint {
            Fingerprint::compose(
                self.collapse,
                self.transparent,
                self.generalized,
                self.group.as_ref().map(|group| group.identity()),
                u64::from(self.keys.default(Level(0))),
                match self.fixing {
                    FixingPolicy::Off => None,
                    _ => Some(self.fixing_term),
                },
            )
        }

        fn keys(&self) -> &TestKeys {
            &self.keys
        }

        fn default_payload(&self) -> bool {
            false
        }

        fn collapse_active(&self) -> bool {
            self.collapse
        }

        fn default_active(&self) -> bool {
            self.transparent
        }

        fn generalized_absorption(&self) -> bool {
            self.generalized
        }

        fn cycle_group(&self) -> Option<&dyn CycleGroup<Key = u8, Argument = i64>> {
            self.group.as_ref().map(|group| group as _)
        }

        fn fixing_policy(&self) -> FixingPolicy {
            self.fixing
        }
    }

    #[derive(Clone)]
    struct DefaultsController {
        keys: TestKeys,
    }

    impl Controller for DefaultsController {
        type Key = u8;
        type Payload = bool;
        type Argument = i64;
        type Keys = TestKeys;

        fn fingerprint(&self) -> Fingerprint {
            Fingerprint::compose(
                self.collapse_active(),
                self.default_active(),
                self.generalized_absorption(),
                self.cycle_group().map(|group| group.identity()),
                0,
                match self.fixing_policy() {
                    FixingPolicy::Off => None,
                    _ => Some(0),
                },
            )
        }

        fn keys(&self) -> &TestKeys {
            &self.keys
        }

        fn default_payload(&self) -> bool {
            false
        }
    }

    #[test]
    fn controller_defaults_are_the_conventional_reading() {
        let controller = DefaultsController { keys: TestKeys };
        assert!(controller.collapse_active());
        assert!(controller.default_active());
        assert!(!controller.generalized_absorption());
        assert!(controller.cycle_group().is_none());
        assert_eq!(controller.fixing_policy(), FixingPolicy::Off);
    }

    #[test]
    fn fixing_policy_defaults_to_off() {
        assert_eq!(FixingPolicy::default(), FixingPolicy::Off);
    }

    #[test]
    fn fingerprint_distinguishes_every_flag() {
        let baseline = TestController::baseline().fingerprint();
        for axis in 0..3 {
            let mut controller = TestController::baseline();
            match axis {
                0 => controller.collapse = !controller.collapse,
                1 => controller.transparent = !controller.transparent,
                _ => controller.generalized = !controller.generalized,
            }
            assert_ne!(
                controller.fingerprint(),
                baseline,
                "axis {axis} must flip the fingerprint"
            );
        }
    }

    #[test]
    fn fingerprint_distinguishes_the_group_and_the_fixing_term() {
        let baseline = TestController::baseline().fingerprint();
        let mut with_group = TestController::baseline();
        with_group.group = Some(ShiftGroup);
        assert_ne!(with_group.fingerprint(), baseline);

        let mut pinned = TestController::baseline();
        pinned.fixing = FixingPolicy::PositionAndKeyFixing;
        pinned.fixing_term = 7;
        assert_ne!(pinned.fingerprint(), baseline);
    }

    #[test]
    fn fingerprint_distinguishes_the_default_designation() {
        let baseline = Fingerprint::compose(true, true, true, None, 0, None);
        let other = Fingerprint::compose(true, true, true, None, 1, None);
        assert_ne!(
            baseline, other,
            "the default-designation axis must flip the fingerprint"
        );
    }

    #[test]
    fn fingerprint_is_stable_for_a_fixed_configuration() {
        let controller = TestController::baseline();
        assert_eq!(controller.fingerprint(), controller.fingerprint());
        let twin = TestController::baseline();
        assert_eq!(controller.fingerprint(), twin.fingerprint());
    }

    #[test]
    fn cycle_group_action_composes() {
        let group = ShiftGroup;
        let left = 3;
        let right = 5;
        let key = 1;
        let composed = group.compose(&left, &right);
        assert_eq!(
            group.apply(&composed, &key),
            group.apply(&left, &group.apply(&right, &key))
        );
    }

    #[test]
    fn cycle_group_neutral_and_inverse() {
        let group = ShiftGroup;
        let argument = 3;
        assert_eq!(group.apply(&group.neutral(), &1), 1);
        let inverse = group.invert(&argument).expect("shifts are invertible");
        assert_eq!(
            group.apply(&group.compose(&argument, &inverse), &1),
            group.apply(&group.neutral(), &1)
        );
    }

    #[test]
    fn section_arcs_rekeys_through_the_group_action() {
        let group = ShiftGroup;
        let mut arcs = BTreeMap::new();
        arcs.insert(0u8, NodeId(1));
        arcs.insert(1u8, NodeId(2));
        let shifted = group.section_arcs(&1, &arcs);
        assert_eq!(shifted.get(&1), Some(&NodeId(1)));
        assert_eq!(shifted.get(&0), Some(&NodeId(2)));
    }

    #[test]
    fn rebase_is_the_canonical_section_of_the_reading() {
        let group = ShiftGroup;
        let mut arcs = BTreeMap::new();
        arcs.insert(1u8, NodeId(2));
        let (base, rebased) = group.rebase(&arcs);
        assert_eq!(rebased.get(&0), Some(&NodeId(2)));
        // The reading through the base restitutes the submitted keys.
        assert_eq!(group.section_arcs(&base, &rebased), arcs);
    }

    #[test]
    fn rebase_keeps_the_canonical_form_fixed() {
        let group = ShiftGroup;
        let mut arcs = BTreeMap::new();
        arcs.insert(0u8, NodeId(1));
        let (base, rebased) = group.rebase(&arcs);
        assert_eq!(base, group.neutral());
        assert_eq!(rebased, arcs);
    }

    #[test]
    fn pool_error_display_names_the_cause() {
        assert_eq!(
            PoolError::UnknownNode(NodeId(3)).to_string(),
            "unknown node: NodeId(3)"
        );
        let handle = Handle {
            controller: ControllerId(0),
            anchor: Anchor(0),
            node: NodeId(3),
        };
        assert_eq!(
            PoolError::UnknownHandle(handle).to_string(),
            concat!(
                "unknown handle: Handle { controller: ControllerId(0), ",
                "anchor: Anchor(0), node: NodeId(3) }"
            )
        );
    }

    #[test]
    fn contract_types_are_send_and_sync() {
        assert_send_sync::<TestController>();
        assert_send_sync::<DefaultsController>();
        assert_send_sync::<dyn CycleGroup<Key = u8, Argument = i64>>();
        assert_send_sync::<Handle>();
        assert_send_sync::<Form<u8, bool>>();
    }
}
