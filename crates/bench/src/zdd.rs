//! ZDD instance, generalized absorption (M2-16, issue #28,
//! statement A8): the presence readings of the instance table of the
//! specification (section 2.4.1) - the three (D^def, D-trans)
//! triples over one presence algebra:
//! - the don't-care reading (the classic BDD): D^def is the
//!   jump-continuation, R-default absorbs the designated edge by
//!   value - classical absorption;
//! - the presence reading (the ZDD): D^def is the empty presence
//!   diagram, R-absorb by target removes every edge to it whatever
//!   its label - zero-suppression;
//! - the counting reading (the MTBDD): D^def is the neutral
//!   terminal, R-absorb by target removes every null edge - the
//!   absorption of null edges.
//!
//! One designation D_delta = D^def (A8): restoration by value and
//! restoration by target read the same absorbed object - the default
//! terminal - so the same form interned under the by-value profile
//! and under the by-target profile, each read through its own
//! spelling, restitutes the same explicit form.
//!
//! Re-carried from the original repository: the controller profiles
//! only - the triples are reading configurations of the pool chain
//! (the computed fingerprint covers them), never new mechanisms. The
//! CUDD differential of the original repository is not carried over:
//! the containerized witnesses of M2-15 (issue #27) carry no ZDD
//! container, and the local-only rule of ADR-0107 keeps it that way.

use std::collections::BTreeMap;

use lisage_core::arena::Arena;
use lisage_core::interface::{
    Controller, ControllerId, Fingerprint, Form, KeyAlgebra, Level, NodeId, Pool, PoolError,
};
use lisage_core::observer::NoOperationObserver;

/// Nominal identity of the presence readings: data of the pool
/// instance; the three profiles share it - the computed fingerprint
/// carries the reading configuration.
pub const CONTROLLER_ID_ZDD: ControllerId = ControllerId(0x5A44_4444);

/// Cardinality of a presence level: the two edges 0 (absent) and 1
/// (present).
pub const CARDINALITY_PRESENCE: u64 = 2;

/// Key algebra of the presence levels: 0 = absent, 1 = present, the
/// designated default the absent edge.
#[derive(Clone, Copy)]
pub struct PresenceKeys;

impl KeyAlgebra for PresenceKeys {
    type Key = u8;

    fn normal_form(&self, key: &u8) -> u8 {
        *key
    }

    fn cardinality(&self, _level: Level) -> u64 {
        CARDINALITY_PRESENCE
    }

    fn default(&self, _level: Level) -> u8 {
        0
    }

    fn rank(&self, _level: Level, key: &u8) -> Option<u64> {
        (u64::from(*key) < CARDINALITY_PRESENCE).then_some(u64::from(*key))
    }

    fn unrank(&self, _level: Level, rank: u64) -> Option<u8> {
        (rank < CARDINALITY_PRESENCE).then_some(rank as u8)
    }
}

/// The don't-care profile (the classic BDD of the instance table):
/// R-transparent active, R-default active by value - only the edge
/// labeled by the designated default key and pointing at the default
/// diagram is absorbed (classical absorption).
#[derive(Clone)]
pub struct ProfileDontCare {
    keys: PresenceKeys,
}

impl ProfileDontCare {
    /// Profile over the presence keys.
    pub fn new() -> Self {
        ProfileDontCare { keys: PresenceKeys }
    }
}

impl Default for ProfileDontCare {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller for ProfileDontCare {
    type Key = u8;
    type Payload = bool;
    type Argument = ();
    type Keys = PresenceKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(true, true, false, None, 0, None)
    }

    fn keys(&self) -> &PresenceKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn collapse_active(&self) -> bool {
        true
    }

    fn default_active(&self) -> bool {
        true
    }
}

/// The presence profile (the ZDD of the instance table): R-absorb by
/// target - every edge to the empty presence diagram disappears,
/// whatever its label (zero-suppression).
#[derive(Clone)]
pub struct ProfileZdd {
    keys: PresenceKeys,
}

impl ProfileZdd {
    /// Profile over the presence keys.
    pub fn new() -> Self {
        ProfileZdd { keys: PresenceKeys }
    }
}

impl Default for ProfileZdd {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller for ProfileZdd {
    type Key = u8;
    type Payload = bool;
    type Argument = ();
    type Keys = PresenceKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(true, true, true, None, 0, None)
    }

    fn keys(&self) -> &PresenceKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn collapse_active(&self) -> bool {
        true
    }

    fn default_active(&self) -> bool {
        true
    }

    fn generalized_absorption(&self) -> bool {
        true
    }
}

/// The counting profile (the MTBDD of the instance table): integer
/// payloads, the neutral terminal 0 as default, R-absorb by target -
/// every null edge disappears (the absorption of null edges).
#[derive(Clone)]
pub struct ProfileMtbdd {
    keys: PresenceKeys,
}

impl ProfileMtbdd {
    /// Profile over the presence keys.
    pub fn new() -> Self {
        ProfileMtbdd { keys: PresenceKeys }
    }
}

impl Default for ProfileMtbdd {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller for ProfileMtbdd {
    type Key = u8;
    type Payload = i64;
    type Argument = ();
    type Keys = PresenceKeys;

    fn fingerprint(&self) -> Fingerprint {
        // The toggle configuration of the ZDD profile: the payload
        // type keeps the two apart - the memoization the fingerprint
        // keys never crosses payload types, and no pool mixes them.
        Fingerprint::compose(true, true, true, None, 0, None)
    }

    fn keys(&self) -> &PresenceKeys {
        &self.keys
    }

    fn default_payload(&self) -> i64 {
        0
    }

    fn collapse_active(&self) -> bool {
        true
    }

    fn default_active(&self) -> bool {
        true
    }

    fn generalized_absorption(&self) -> bool {
        true
    }
}

/// Pool under the don't-care profile.
pub fn pool_dont_care() -> Arena<ProfileDontCare> {
    Arena::new(
        CONTROLLER_ID_ZDD,
        ProfileDontCare::new(),
        Box::new(NoOperationObserver),
    )
}

/// Pool under the presence profile.
pub fn pool_zdd() -> Arena<ProfileZdd> {
    Arena::new(
        CONTROLLER_ID_ZDD,
        ProfileZdd::new(),
        Box::new(NoOperationObserver),
    )
}

/// Pool under the counting profile.
pub fn pool_mtbdd() -> Arena<ProfileMtbdd> {
    Arena::new(
        CONTROLLER_ID_ZDD,
        ProfileMtbdd::new(),
        Box::new(NoOperationObserver),
    )
}

/// Reads a stored presence node back to its explicit spelling over
/// the presence universe: an explicit edge reads the terminal payload
/// of its target, a missing edge reads `default` - the payload of
/// the default terminal, D^def. Restoration by value and restoration
/// by target agree (A8): whether the chain absorbed the designated
/// edge (by value) or every default edge (by target), the missing
/// spellings all read the same absorbed object. A non-terminal
/// target is not a spelling this reader serves.
pub fn restore<P>(
    pool: &P,
    root: NodeId,
    default: P::Payload,
) -> Result<BTreeMap<u8, P::Payload>, PoolError>
where
    P: Pool<Key = u8>,
    P::Payload: Clone,
{
    let mut explicit = BTreeMap::new();
    match pool.resolve(root)? {
        Form::Terminal(payload) => {
            explicit.insert(0, payload.clone());
            explicit.insert(1, payload);
        }
        Form::Node { arcs, .. } => {
            for key in [0u8, 1] {
                match arcs.get(&key) {
                    Some(target) => match pool.resolve(*target)? {
                        Form::Terminal(payload) => {
                            explicit.insert(key, payload);
                        }
                        Form::Node { .. } => {
                            unreachable!(
                                "a presence arc target is a terminal, not a node: {target:?}"
                            )
                        }
                    },
                    None => {
                        explicit.insert(key, default.clone());
                    }
                }
            }
        }
    }
    Ok(explicit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lisage_core::interface::ArcRun;
    use lisage_core::transduction::ANCHOR;

    /// The rank of a key is its own value below the presence
    /// cardinality and absent at or above it (pins the
    /// `< CARDINALITY_PRESENCE` guard of `rank` against the `==`
    /// mutant, which would read key 0 as absent).
    #[test]
    fn the_rank_of_a_key_is_its_value_below_the_cardinality() {
        let keys = PresenceKeys;
        assert_eq!(keys.rank(Level(0), &0), Some(0));
        assert_eq!(keys.rank(Level(0), &1), Some(1));
        assert_eq!(keys.rank(Level(0), &2), None);
    }

    #[test]
    fn the_dont_care_profile_absorbs_the_designated_edge_by_value() {
        let mut pool = pool_dont_care();
        let default = pool.default_terminal();
        let value_true = pool.intern(ANCHOR, Form::Terminal(true));
        // The form {0 -> T, 1 -> F}: the designated key 0 points away
        // from the default, the non-designated edge points at it.
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: ArcRun::from_pairs([(0u8, value_true), (1u8, default)]),
            },
        );
        let Form::Node { arcs, .. } = pool.resolve(root).expect("the pool resolves its own nodes")
        else {
            panic!("the mixed form survives");
        };
        assert_eq!(
            arcs.len(),
            2,
            "by value only the designated edge to the default is absorbed"
        );
        assert!(arcs.get(&0u8).is_some());
        assert!(arcs.get(&1u8).is_some());
    }

    #[test]
    fn the_zdd_profile_suppresses_every_edge_to_the_empty_diagram() {
        let mut pool = pool_zdd();
        let default = pool.default_terminal();
        let value_true = pool.intern(ANCHOR, Form::Terminal(true));
        // The same form {0 -> T, 1 -> F}: by target the non-designated
        // default edge disappears too.
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: ArcRun::from_pairs([(0u8, value_true), (1u8, default)]),
            },
        );
        let Form::Node { arcs, .. } = pool.resolve(root).expect("the pool resolves its own nodes")
        else {
            panic!("the mixed form survives");
        };
        assert_eq!(
            arcs.len(),
            1,
            "by target every edge to the default is absorbed, whatever its label"
        );
        assert!(arcs.get(&0u8).is_some());
        assert!(arcs.get(&1u8).is_none());
    }

    #[test]
    fn the_restorations_restitute_the_same_explicit_form() {
        // A8: one designation D_delta = D^def - the same form interned
        // by value and by target, each read through its own spelling,
        // restitutes the same explicit map: the absorbed edge reads
        // the default terminal either way.
        let expected = BTreeMap::from([(0u8, true), (1u8, false)]);
        let mut by_value = pool_dont_care();
        let value_true = by_value.intern(ANCHOR, Form::Terminal(true));
        let root_by_value = by_value.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: ArcRun::from_pairs([(0u8, value_true), (1u8, by_value.default_terminal())]),
            },
        );
        assert_eq!(
            restore(&by_value, root_by_value, false).expect("the pinned forms read back"),
            expected
        );
        let mut by_target = pool_zdd();
        let value_true = by_target.intern(ANCHOR, Form::Terminal(true));
        let root_by_target = by_target.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: ArcRun::from_pairs([(0u8, value_true), (1u8, by_target.default_terminal())]),
            },
        );
        assert_eq!(
            restore(&by_target, root_by_target, false).expect("the pinned forms read back"),
            expected,
            "restoration by target restitutes the same explicit form"
        );
    }

    #[test]
    fn the_mtbdd_profile_absorbs_the_null_edges_by_target() {
        let mut pool = pool_mtbdd();
        let zero = pool.default_terminal();
        let five = pool.intern(ANCHOR, Form::Terminal(5));
        // {0 -> 0, 1 -> 5}: the designated null edge disappears.
        let root = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: ArcRun::from_pairs([(0u8, zero), (1u8, five)]),
            },
        );
        let Form::Node { arcs, .. } = pool.resolve(root).expect("the pool resolves its own nodes")
        else {
            panic!("the mixed form survives");
        };
        assert_eq!(arcs.len(), 1, "the null edge disappears");
        assert_eq!(
            restore(&pool, root, 0).expect("the pinned forms read back"),
            BTreeMap::from([(0u8, 0), (1u8, 5)]),
            "the missing edge restitutes the neutral terminal"
        );
        // {0 -> 5, 1 -> 0}: the non-designated null edge disappears
        // too - by target the label is irrelevant.
        let swapped = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: ArcRun::from_pairs([(0u8, five), (1u8, zero)]),
            },
        );
        let Form::Node { arcs, .. } = pool
            .resolve(swapped)
            .expect("the pool resolves its own nodes")
        else {
            panic!("the mixed form survives");
        };
        assert_eq!(arcs.len(), 1);
        assert!(arcs.get(&0u8).is_some());
        assert_eq!(
            restore(&pool, swapped, 0).expect("the pinned forms read back"),
            BTreeMap::from([(0u8, 5), (1u8, 0)])
        );
        // A form whose every edge is null collapses to the neutral
        // terminal through the transparent.
        let all_null = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: ArcRun::from_pairs([(0u8, zero), (1u8, zero)]),
            },
        );
        assert!(matches!(
            pool.resolve(all_null),
            Ok(Form::Terminal(payload)) if payload == 0
        ));
    }

    #[test]
    fn the_by_value_and_by_target_profiles_carry_distinct_fingerprints() {
        // The reading configuration is data (the issue #412 hazard):
        // the by-value and by-target spellings never share a
        // fingerprint. The counting profile shares the toggles of the
        // presence profile - the payload type keeps them apart, and
        // the memoization the fingerprint keys never crosses it.
        let dont_care = ProfileDontCare::new();
        let zdd = ProfileZdd::new();
        assert_ne!(dont_care.fingerprint(), zdd.fingerprint());
    }
}
