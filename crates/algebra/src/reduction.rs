//! The SOCLE reduction chain (M2-5, issue #17): the five rules executed
//! as a total order at every handle creation,
//! R-fix < R-section < R-absorb < R-transparent < R-share
//! (nomenclature, section 6). The chain replaces arbitrary-order
//! confluence: a form and a channel history give one canonical result
//! (statement C9), the validity resting on the adjacent guards alone.
//!
//! Placement: R-fix runs at the seam, on the incoming edge (its place in
//! the chain is wired here, the fixing faces wait for the channel
//! terms); R-section rebases the form through the designated
//! [`CycleGroup`](crate::interface::CycleGroup), the base argument
//! rising onto the incoming edge; R-absorb and R-transparent are the
//! pure functions of this module; R-share is the unique table of the
//! pool (the arena, `lisage-core`), which dispatches the chain at every
//! node-form intern, children before parents (ADR-0102, draft).
//!
//! The original's identifiers stay the traceability reference (D-abs,
//! D-trans, R-collapse, R-default: specification targets, not renames
//! of this module; nomenclature, section 8).

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::hash::Hash;

use crate::interface::{
    ArcStore, ChannelTerm, CycleGroup, FixingPolicy, FixingRejection, KeyAlgebra, Level, NodeId,
};

/// Result of the chain over a node form: the collapse target
/// (R-transparent fired: the node does not exist) or the reduced arcs
/// to intern (R-share closes the chain at the unique table). The
/// reduced arcs are a run of the storage port (M2-11, issue #23):
/// the family is chosen in normalization, at the pool.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reduced<Store> {
    /// The form reduces to this existing target.
    Collapse(NodeId),
    /// Reduced arcs, canonical, to intern as-is.
    Form(Store),
}

/// R-fix at the seam (nomenclature, section 5, ADR-0114 decision):
/// the seam consumes the channel term carried by the incoming edge.
/// Under `Off` a [`ChannelTerm::Shift`] passes through unchanged - the
/// section base keeps composing onto it - while a [`ChannelTerm::Fixing`]
/// is a typed rejection: a configuration the chain cannot serve is an
/// error value, not a panic (ADR-0103, decision 6). A non-`Off` policy
/// at this grain is likewise unservable yet and rejected the same way.
pub fn fix<Argument: Clone>(
    policy: FixingPolicy,
    term: &ChannelTerm<Argument>,
) -> Result<ChannelTerm<Argument>, FixingRejection> {
    match (policy, term) {
        (FixingPolicy::Off, ChannelTerm::Shift(argument)) => {
            Ok(ChannelTerm::Shift(argument.clone()))
        }
        (FixingPolicy::Off, ChannelTerm::Fixing(_)) => Err(FixingRejection::FixingUnderOff),
        (policy, _) => Err(FixingRejection::PolicyUnservable(policy)),
    }
}

/// Channel-term composition law (ADR-0114): Shift after Shift composes
/// through the designated group; Fixing is absorbing - Fixing after
/// Shift = Fixing, and a Shift cannot unpin a Fixing. The section base
/// therefore composes only onto Shift terms.
pub fn compose_term<Key, Argument: Clone>(
    group: &dyn CycleGroup<Key = Key, Argument = Argument>,
    incoming: &ChannelTerm<Argument>,
    accumulated: &ChannelTerm<Argument>,
) -> ChannelTerm<Argument> {
    match (incoming, accumulated) {
        // The incoming Fixing re-pins the reading: it wins over any
        // accumulated term, Fixing included.
        (ChannelTerm::Fixing(constant), _) => ChannelTerm::Fixing(constant.clone()),
        (_, ChannelTerm::Fixing(constant)) => ChannelTerm::Fixing(constant.clone()),
        (ChannelTerm::Shift(new), ChannelTerm::Shift(old)) => {
            ChannelTerm::Shift(group.compose(new, old))
        }
    }
}

/// R-section, keys face (nomenclature, section 4): the canonical
/// representative of the orbit of `arcs` under the designated group.
/// The pool consults the group through this writing direction: the
/// stored form is the section of its orbit, the base argument rises
/// onto the incoming edge, and the reading
/// [`section_arcs`](crate::interface::CycleGroup::section_arcs) applies
/// it back to the submitted keys. The guards of the rules downstream
/// read canonical keys.
pub fn section<Key, Argument>(
    group: &dyn CycleGroup<Key = Key, Argument = Argument>,
    arcs: &BTreeMap<Key, NodeId>,
) -> (Argument, BTreeMap<Key, NodeId>) {
    group.rebase(arcs)
}

/// Lexicographic order of two arc maps: keys in canonical order first,
/// targets in creation order - the canonical tie-break of the rebased
/// images (two images of one orbit never compare equal unless they are
/// the same image).
pub fn lexicographically_before<Key: Ord>(
    left: &BTreeMap<Key, NodeId>,
    right: &BTreeMap<Key, NodeId>,
) -> bool {
    let mut right_arcs = right.iter();
    for (left_key, left_target) in left {
        match right_arcs.next() {
            None => return false,
            Some((right_key, right_target)) => {
                if left_key != right_key {
                    return left_key < right_key;
                }
                if left_target != right_target {
                    return left_target < right_target;
                }
            }
        }
    }
    right_arcs.next().is_some()
}

/// The canonical section over an enumerated kernel family (clause vi
/// of the relative forms, specification 2.4.5): the lexicographically
/// smallest image of the orbit wins, the first candidate winning ties;
/// the returned base is the inverse of the winning argument, so the
/// reading `section_arcs` applies it back to the submitted form. The
/// family is the group's own - one representative per kernel class,
/// starting at the neutral element, walked in a fixed order.
pub fn rebase_over<Key: Ord + Clone, Argument: Clone>(
    group: &dyn CycleGroup<Key = Key, Argument = Argument>,
    candidates: &[Argument],
    arcs: &BTreeMap<Key, NodeId>,
) -> (Argument, BTreeMap<Key, NodeId>) {
    let mut winner: Option<(usize, BTreeMap<Key, NodeId>)> = None;
    for (position, argument) in candidates.iter().enumerate() {
        let image = group.section_arcs(argument, arcs);
        let better = match &winner {
            None => true,
            Some((_, current)) => lexicographically_before(&image, current),
        };
        if better {
            winner = Some((position, image));
        }
    }
    let (position, image) = winner.expect("the kernel family is never empty");
    let base = group
        .invert(&candidates[position])
        .expect("the designated groups are invertible (statement C9)");
    (base, image)
}

/// R-absorb (nomenclature, section 3): every edge whose target is the
/// default diagram D^def disappears, whatever its label - restoration
/// by target; the value-side spelling (R-default: only the edge labeled
/// by the designated default key, restoration by value) is the
/// conventional toggle (`generalized_absorption` off). Absorbs
/// R-default under the verified convention D_delta = D^def (statement
/// A8). The whole rule is inactive when `default_active` is off (the
/// didactic workshop keeps the default edges).
pub fn absorb<Key, Store>(
    arcs: Store,
    level: Level,
    keys: &dyn KeyAlgebra<Key = Key>,
    default_terminal: NodeId,
    default_active: bool,
    generalized_absorption: bool,
) -> Store
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
    Store: ArcStore<Key = Key>
        + IntoIterator<Item = (Key, NodeId)>
        + std::iter::FromIterator<(Key, NodeId)>,
{
    if !default_active {
        return arcs;
    }
    // PERF: scan first, collect only when something is actually
    // absorbed - the common case removes nothing and keeps the store
    // as-is, without a rebuild.
    if generalized_absorption {
        let removable = arcs.iter().any(|(_, target)| *target == default_terminal);
        if !removable {
            return arcs;
        }
        return arcs
            .into_iter()
            .filter(|(_, target)| *target != default_terminal)
            .collect();
    }
    let designated = keys.default(level);
    let removable = arcs
        .iter()
        .any(|(key, target)| *key == designated && *target == default_terminal);
    if !removable {
        return arcs;
    }
    arcs.into_iter()
        .filter(|(key, target)| !(*key == designated && *target == default_terminal))
        .collect()
}

/// R-transparent (nomenclature, section 2): the empty form, or the
/// unanimous form under the coverage guard - every explicit edge and
/// the implicit ones (the missing edges read D^def, restoration by
/// target) lead to the same diagram. Absorbs R-collapse: the unanimous
/// special case needs no rule of its own (on Val = {a, b, c}, the form
/// {a -> N, b -> N} survives: the value c means something else).
/// Inactive when `collapse_active` is off (the didactic workshop keeps
/// empty and unanimous forms). Generic over the [`ArcStore`] port
/// (M2-11, issue #23): the guards read the ordered iteration, never
/// the concrete storage.
pub fn transparent<Key, Store>(
    arcs: &Store,
    level: Level,
    keys: &dyn KeyAlgebra<Key = Key>,
    default_terminal: NodeId,
    collapse_active: bool,
) -> Reduced<Store>
where
    Store: ArcStore<Key = Key> + std::iter::FromIterator<(Key, NodeId)>,
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    if !collapse_active {
        return Reduced::Form(Store::from_iter(
            arcs.iter().map(|(key, target)| (key.clone(), *target)),
        ));
    }
    if arcs.is_empty() {
        // The empty form is the input of transparency: nu(l, {}) -> D^def.
        return Reduced::Collapse(default_terminal);
    }
    let target = arcs
        .iter()
        .next()
        .map(|(_, target)| *target)
        .expect("non-empty arcs have a target");
    let unanimous = arcs.iter().all(|(_, candidate)| *candidate == target);
    if !unanimous {
        return Reduced::Form(Store::from_iter(
            arcs.iter().map(|(key, target)| (key.clone(), *target)),
        ));
    }
    // Coverage guard: the missing edges read D^def, so the unanimous
    // collapse holds when the target is D^def (everything, missing
    // included, leads there) or when the explicit edges cover the
    // universe (nothing is missing). The guard is the contract's own
    // (M2-13, issue #25): the point universes count their arcs, the
    // region algebras weigh the union of their keys.
    let covered = target == default_terminal || {
        let explicit: Vec<Key> = arcs.iter().map(|(key, _)| key.clone()).collect();
        keys.covers(level, &explicit)
    };
    if covered {
        Reduced::Collapse(target)
    } else {
        Reduced::Form(Store::from_iter(
            arcs.iter().map(|(key, target)| (key.clone(), *target)),
        ))
    }
}

#[cfg(test)]
mod lexicographic_order_tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn lexicographic_equality_is_not_before() {
        let left: BTreeMap<u8, NodeId> = [(0, NodeId(1)), (1, NodeId(2))].into_iter().collect();
        let right: BTreeMap<u8, NodeId> = [(0, NodeId(1)), (1, NodeId(2))].into_iter().collect();
        assert!(
            !lexicographically_before(&left, &right),
            "equal runs are not before"
        );
        let smaller: BTreeMap<u8, NodeId> = [(0, NodeId(1)), (1, NodeId(1))].into_iter().collect();
        assert!(
            lexicographically_before(&smaller, &left),
            "a smaller target sorts first"
        );
        assert!(!lexicographically_before(&left, &smaller));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::ArcRun;

    /// Key algebra of the test universe: three keys, default 0.
    struct TestKeys;

    impl KeyAlgebra for TestKeys {
        type Key = u8;

        fn normal_form(&self, key: &u8) -> u8 {
            *key % 3
        }

        fn cardinality(&self, _level: Level) -> u64 {
            3
        }

        fn default(&self, _level: Level) -> u8 {
            0
        }
    }

    /// Shift group of the test universe: Z_3 acting on the keys.
    struct TestGroup;

    impl CycleGroup for TestGroup {
        type Key = u8;
        type Argument = i64;

        fn identity(&self) -> u64 {
            0x5445_5354
        }

        fn apply(&self, argument: &i64, key: &u8) -> u8 {
            ((i64::from(*key) + *argument).rem_euclid(3)) as u8
        }

        fn compose(&self, left: &i64, right: &i64) -> i64 {
            left + right
        }

        fn neutral(&self) -> i64 {
            0
        }

        fn is_neutral(&self, argument: &i64) -> bool {
            *argument == 0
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
                .map(|(key, target)| (self.apply(argument, key), *target))
                .collect()
        }

        fn rebase(&self, arcs: &BTreeMap<u8, NodeId>) -> (i64, BTreeMap<u8, NodeId>) {
            rebase_over(self, &[0, 1, 2], arcs)
        }
    }

    fn arcs(pairs: &[(u8, u32)]) -> BTreeMap<u8, NodeId> {
        pairs.iter().map(|(k, t)| (*k, NodeId(*t))).collect()
    }

    /// The same pairs as a sorted run of the storage port.
    fn runs(pairs: &[(u8, u32)]) -> ArcRun<u8> {
        pairs.iter().map(|(k, t)| (*k, NodeId(*t))).collect()
    }

    #[test]
    fn fix_passes_a_shift_through_under_off() {
        assert_eq!(
            fix(FixingPolicy::Off, &ChannelTerm::Shift(7i64)),
            Ok(ChannelTerm::Shift(7))
        );
        assert_eq!(
            fix(FixingPolicy::Off, &ChannelTerm::Shift(0i64)),
            Ok(ChannelTerm::Shift(0))
        );
    }

    #[test]
    fn fix_rejects_a_fixing_term_under_off_as_a_typed_error() {
        assert_eq!(
            fix(FixingPolicy::Off, &ChannelTerm::Fixing(3i64)),
            Err(FixingRejection::FixingUnderOff)
        );
    }

    #[test]
    fn fix_rejects_a_non_off_policy_as_unservable() {
        assert_eq!(
            fix(FixingPolicy::PositionFixing, &ChannelTerm::Shift(1i64)),
            Err(FixingRejection::PolicyUnservable(
                FixingPolicy::PositionFixing
            ))
        );
        assert_eq!(
            fix(FixingPolicy::KeyFixing, &ChannelTerm::Fixing(1i64)),
            Err(FixingRejection::PolicyUnservable(FixingPolicy::KeyFixing))
        );
    }

    #[test]
    fn compose_term_shifts_compose_through_the_group() {
        let group = TestGroup;
        assert_eq!(
            compose_term(&group, &ChannelTerm::Shift(5), &ChannelTerm::Shift(2)),
            ChannelTerm::Shift(7)
        );
    }

    #[test]
    fn compose_term_fixing_is_absorbing() {
        let group = TestGroup;
        assert_eq!(
            compose_term(&group, &ChannelTerm::Fixing(9), &ChannelTerm::Shift(2)),
            ChannelTerm::Fixing(9)
        );
        assert_eq!(
            compose_term(&group, &ChannelTerm::Shift(5), &ChannelTerm::Fixing(9)),
            ChannelTerm::Fixing(9)
        );
        assert_eq!(
            compose_term(&group, &ChannelTerm::Fixing(9), &ChannelTerm::Fixing(4)),
            ChannelTerm::Fixing(9)
        );
    }

    #[test]
    fn lexicographic_order_compares_keys_then_targets() {
        let empty = BTreeMap::new();
        let single = arcs(&[(0, 1)]);
        assert!(lexicographically_before(&empty, &single));
        assert!(!lexicographically_before(&single, &empty));
        let low = arcs(&[(0, 1)]);
        let high = arcs(&[(0, 2)]);
        assert!(lexicographically_before(&low, &high));
        assert!(!lexicographically_before(&high, &low));
        let same = arcs(&[(0, 1)]);
        assert!(!lexicographically_before(&same, &same));
    }

    #[test]
    fn section_rebases_to_the_canonical_representative() {
        let group = TestGroup;
        // The orbit of {1 -> A}: the canonical image is {0 -> A}, the
        // base is the argument reading it back.
        let (base, rebased) = group.rebase(&arcs(&[(1, 5)]));
        assert_eq!(rebased, arcs(&[(0, 5)]));
        assert_eq!(base, -2);
        assert_eq!(group.section_arcs(&base, &rebased), arcs(&[(1, 5)]));
        // An already canonical form is its own section, base neutral.
        let (base, rebased) = group.rebase(&arcs(&[(0, 4), (1, 5)]));
        assert_eq!(rebased, arcs(&[(0, 4), (1, 5)]));
        assert_eq!(base, 0);
        // The empty skeleton stays put, base neutral.
        let (base, rebased) = group.rebase(&BTreeMap::new());
        assert_eq!(rebased, BTreeMap::new());
        assert_eq!(base, 0);
    }

    #[test]
    fn section_resolves_the_wrapping_tie_lexicographically() {
        let group = TestGroup;
        // The orbit of {1 -> 7, 2 -> 8} under Z_3: two images land a key
        // at 0 (wrapping), the lexicographic order picks the smaller
        // target at the canonical position - {0 -> 7, 1 -> 8}.
        let (base, rebased) = group.rebase(&arcs(&[(1, 7), (2, 8)]));
        assert_eq!(rebased, arcs(&[(0, 7), (1, 8)]));
        assert_eq!(base, -2);
        assert_eq!(group.section_arcs(&base, &rebased), arcs(&[(1, 7), (2, 8)]));
    }

    #[test]
    fn absorb_is_inactive_when_default_is_off() {
        let keys = TestKeys;
        let kept = absorb(
            runs(&[(0, 0), (1, 2)]),
            Level(0),
            &keys,
            NodeId(0),
            false,
            true,
        );
        assert_eq!(kept, runs(&[(0, 0), (1, 2)]));
    }

    #[test]
    fn absorb_by_target_removes_every_default_edge() {
        let keys = TestKeys;
        let absorbed = absorb(
            runs(&[(0, 0), (1, 2), (2, 0)]),
            Level(0),
            &keys,
            NodeId(0),
            true,
            true,
        );
        assert_eq!(absorbed, runs(&[(1, 2)]));
    }

    #[test]
    fn absorb_by_value_removes_only_the_designated_edge() {
        let keys = TestKeys;
        let absorbed = absorb(
            runs(&[(0, 0), (1, 2), (2, 0)]),
            Level(0),
            &keys,
            NodeId(0),
            true,
            false,
        );
        assert_eq!(absorbed, runs(&[(1, 2), (2, 0)]));
    }

    #[test]
    fn transparent_is_inactive_when_collapse_is_off() {
        let keys = TestKeys;
        let kept = transparent(&arcs(&[(0, 3), (1, 3)]), Level(0), &keys, NodeId(0), false);
        assert_eq!(kept, Reduced::Form(arcs(&[(0, 3), (1, 3)])));
    }

    #[test]
    fn transparent_collapses_the_empty_form_to_the_default() {
        let keys = TestKeys;
        let empty = BTreeMap::new();
        assert_eq!(
            transparent(&empty, Level(0), &keys, NodeId(0), true),
            Reduced::Collapse(NodeId(0))
        );
    }

    #[test]
    fn transparent_collapses_the_covered_unanimous_form() {
        let keys = TestKeys;
        let full = arcs(&[(0, 4), (1, 4), (2, 4)]);
        assert_eq!(
            transparent(&full, Level(0), &keys, NodeId(0), true),
            Reduced::Collapse(NodeId(4))
        );
    }

    #[test]
    fn transparent_collapses_the_unanimous_default_target() {
        let keys = TestKeys;
        let unanimous_default = arcs(&[(1, 0), (2, 0)]);
        assert_eq!(
            transparent(&unanimous_default, Level(0), &keys, NodeId(0), true),
            Reduced::Collapse(NodeId(0))
        );
    }

    #[test]
    fn transparent_keeps_the_unanimous_form_that_covers_nothing() {
        let keys = TestKeys;
        // On Val = {0, 1, 2}, the form {0 -> N, 1 -> N} survives: the
        // value 2 means something else (nomenclature, section 2).
        let partial = arcs(&[(0, 4), (1, 4)]);
        assert_eq!(
            transparent(&partial, Level(0), &keys, NodeId(0), true),
            Reduced::Form(arcs(&[(0, 4), (1, 4)]))
        );
    }

    #[test]
    fn transparent_keeps_the_non_unanimous_form() {
        let keys = TestKeys;
        let mixed = arcs(&[(0, 4), (2, 5)]);
        assert_eq!(
            transparent(&mixed, Level(0), &keys, NodeId(0), true),
            Reduced::Form(arcs(&[(0, 4), (2, 5)]))
        );
    }

    /// Region key algebra of the coverage tests (M2-13, issue #25):
    /// the inclusive segments of the domain [0, 4), the empty region
    /// the designated default, the coverage the union sweep.
    #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
    enum Segment {
        Empty,
        Range(u8, u8),
    }

    struct SegmentKeys;

    impl KeyAlgebra for SegmentKeys {
        type Key = Segment;

        fn normal_form(&self, key: &Segment) -> Segment {
            key.clone()
        }

        fn cardinality(&self, _level: Level) -> u64 {
            4
        }

        fn default(&self, _level: Level) -> Segment {
            Segment::Empty
        }

        fn covers(&self, _level: Level, keys: &[Segment]) -> bool {
            let mut spans: Vec<(u8, u8)> = keys
                .iter()
                .filter_map(|key| match key {
                    Segment::Range(start, end) => Some((*start, *end)),
                    Segment::Empty => None,
                })
                .collect();
            spans.sort_unstable();
            let mut reached = 0u8;
            for (start, end) in spans {
                if start > reached {
                    return false;
                }
                reached = reached.max(end + 1);
            }
            reached >= 4
        }
    }

    #[test]
    fn transparent_collapses_the_covering_regions() {
        let keys = SegmentKeys;
        // Two unanimous segments covering the domain collapse: the count
        // guard alone (2 < 4) would keep the form, the region sweep
        // closes it (M2-13, issue #25).
        let covered: BTreeMap<Segment, NodeId> = [
            (Segment::Range(0, 1), NodeId(7)),
            (Segment::Range(2, 3), NodeId(7)),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            transparent(&covered, Level(0), &keys, NodeId(1), true),
            Reduced::Collapse(NodeId(7))
        );
    }

    #[test]
    fn transparent_keeps_the_unanimous_regions_with_a_hole() {
        let keys = SegmentKeys;
        // The hole keeps the form: the missing edge reads D^def, the
        // union sweep stops at 3.
        let hole: BTreeMap<Segment, NodeId> = [
            (Segment::Range(0, 1), NodeId(7)),
            (Segment::Range(3, 3), NodeId(7)),
        ]
        .into_iter()
        .collect();
        let kept = transparent(&hole, Level(0), &keys, NodeId(1), true);
        let same: BTreeMap<Segment, NodeId> = [
            (Segment::Range(0, 1), NodeId(7)),
            (Segment::Range(3, 3), NodeId(7)),
        ]
        .into_iter()
        .collect();
        assert_eq!(kept, Reduced::Form(same));
    }
}
