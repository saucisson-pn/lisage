//! Relative forms (M2-12, issue #24, specification 2.4.5): activation
//! of the shift (the relative encoding carried by the anchor),
//! composite anchors (offsets named per fragment) and the canonical
//! section min = 0 of the +n shift over the sequence numbers - the
//! sliding window of the second golden thread instantiates the
//! reading at the bench (statements C8 and A6, M2-4 suite home).
//!
//! One idea: the form is relative, the context carries the absolute.
//! `algebra/` side only - the pool stays blind and unchanged (C1): the
//! anchor (position) lives in the handle, the transformation term
//! (value) is an argument on the incoming arc, carried by the caller.
//! The seam is ADR-0103 (draft); the original's M4-2 module (issue
//! #28) is the traceability reference, re-carried here with the group
//! adapted to the [`CycleGroup`] contract of [`crate::interface`]
//! (M2-5, issue #17) and a test module of its own - the original
//! carried none.
//!
//! Saturation note: the action saturates at the `u64` bounds so the
//! reading stays total; the group law (clause v) holds on the
//! non-saturating interior, which is where a window ever lives - the
//! horizon bounds the positions away from the boundary.

use std::collections::BTreeMap;

use crate::interface::{Anchor, CycleGroup, Handle, InputArc, NodeId};

/// Named fragment of a factorized network: the composite anchor
/// carries one offset per fragment. Canonical order: lexicographic of
/// names.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Fragment(pub String);

impl Fragment {
    /// Fragment of the given name.
    pub fn new(name: &str) -> Self {
        Fragment(String::from(name))
    }

    /// Name of the fragment.
    pub fn name(&self) -> &str {
        &self.0
    }

    /// The depart fragment: the wrap-partner context recorded at the
    /// first cell of a cyclic reading and consumed by the closing check.
    /// It is wrap context, not position: no shift applies to it, and
    /// a position fixing does not erase it (independent channels).
    pub fn depart() -> Self {
        Fragment(String::from(DEPART_FRAGMENT))
    }
}

/// Well-known name of the depart fragment (see [`Fragment::depart`]).
pub const DEPART_FRAGMENT: &str = "depart";

/// Composite anchor (specification 2.4.5): named record of offsets,
/// one per fragment (`{base: +i, horizon: +k}`). Zero = start of the
/// fragment. Stays in the handle (C1 unchanged), the pool stays
/// blind; the slide of the window shifts one fragment, the reading
/// never touches the stored forms.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct CompositeAnchor {
    shifts: BTreeMap<Fragment, i64>,
}

impl CompositeAnchor {
    /// Null anchor: all fragments at start (zero).
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds an anchor with the given offset for a fragment.
    pub fn with(mut self, fragment: Fragment, shift: i64) -> Self {
        self.shifts.insert(fragment, shift);
        self
    }

    /// Offset of a fragment; 0 if absent (zero = start of fragment).
    pub fn shift(&self, fragment: &Fragment) -> i64 {
        self.shifts.get(fragment).copied().unwrap_or(0)
    }

    /// New anchor, one fragment shifted by `delta` (the slide).
    /// Law: the depart is not positional - no shift ever applies to
    /// it, `shifted` leaves the depart fragment unchanged.
    pub fn shifted(&self, fragment: &Fragment, delta: i64) -> Self {
        let mut result = self.clone();
        if fragment == &Fragment::depart() {
            return result;
        }
        let current = result.shift(fragment);
        result.shifts.insert(fragment.clone(), current + delta);
        result
    }

    /// Pointwise composition of offsets (the absolute reading = the
    /// composition of arguments, O(1) per step). Law: the depart is
    /// carried unchanged - the left operand's depart wins when set,
    /// otherwise the right operand's is taken; it never accumulates.
    pub fn compose(&self, other: &CompositeAnchor) -> Self {
        let mut result = self.clone();
        for (fragment, shift) in &other.shifts {
            if fragment == &Fragment::depart() {
                continue;
            }
            let current = result.shift(fragment);
            result.shifts.insert(fragment.clone(), current + *shift);
        }
        if !result.shifts.contains_key(&Fragment::depart()) {
            if let Some(depart) = other.shifts.get(&Fragment::depart()) {
                result.shifts.insert(Fragment::depart(), *depart);
            }
        }
        result
    }

    /// The depart of the anchor (0 when unset): the wrap-partner
    /// context of a cyclic reading.
    pub fn depart(&self) -> i64 {
        self.shift(&Fragment::depart())
    }

    /// Sets the depart (set once at the first cell of the reading).
    pub fn with_depart(mut self, depart: i64) -> Self {
        self.shifts.insert(Fragment::depart(), depart);
        self
    }

    /// Position fixing (the positions face of R-fix): the channel
    /// constant `value` erases the accumulated positional offsets, the
    /// channel restarts at `value`. Law: the fixing of position does
    /// NOT erase the depart - independent channels, the depart is
    /// carried unchanged through the seam.
    pub fn position_fixing(&self, value: i64) -> Self {
        let mut result = Self::new();
        for fragment in self.shifts.keys() {
            if fragment == &Fragment::depart() {
                continue;
            }
            result.shifts.insert(fragment.clone(), value);
        }
        if let Some(depart) = self.shifts.get(&Fragment::depart()) {
            result.shifts.insert(Fragment::depart(), *depart);
        }
        result
    }

    /// True if all offsets are zero (start of each fragment).
    pub fn is_zero(&self) -> bool {
        self.shifts.values().all(|&offset| offset == 0)
    }

    /// Iterator over `(fragment, offset)`, lexicographic order of
    /// names.
    pub fn fragments(&self) -> impl Iterator<Item = (&Fragment, i64)> {
        self.shifts
            .iter()
            .map(|(fragment, &offset)| (fragment, offset))
    }
}

/// Relative anchor: activation of the shift (the relative encoding).
/// The absolute position of the root reads `position + shift`; the
/// offset is the accumulated argument (shift +1 per cell, the anchor
/// bounds the unfolding).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AnchorRelative {
    /// Base position (the original absolute anchor).
    pub position: u32,
    /// Accumulated offset (the shift), may be negative.
    pub shift: i64,
}

impl AnchorRelative {
    /// Relative anchor at `position`, with null offset.
    pub fn new(position: u32) -> Self {
        AnchorRelative { position, shift: 0 }
    }

    /// From an absolute anchor (M1): null offset.
    pub fn from_anchor(anchor: Anchor) -> Self {
        Self::new(anchor.0)
    }

    /// New relative anchor, shifted by `delta` (the sliding window's
    /// slide advances the base by f(delta)).
    pub fn shifted(&self, delta: i64) -> Self {
        AnchorRelative {
            position: self.position,
            shift: self.shift + delta,
        }
    }

    /// Absolute position = base position + accumulated offset.
    pub fn absolute(&self) -> i64 {
        i64::from(self.position) + self.shift
    }

    /// Conversion to the absolute anchor (saturated into `u32`).
    pub fn to_anchor(&self) -> Anchor {
        Anchor(self.absolute().clamp(0, u32::MAX as i64) as u32)
    }
}

/// Structural identity of the canonical shift on the sequence
/// numbers (ASCII "SHIFTU64"): a constant of the group, never a
/// creation identifier - it enters the `Fingerprint` when the group
/// is designated, and it is distinct from the cyclic shift of the
/// bench universe (a different group on a different domain).
pub const SHIFT_IDENTITY: u64 = 0x5348_4946_5455_3634;

/// Canonical instance: the +n shift, G = (Z, +) acting on the `u64`
/// sequence numbers, section "min = 0" - the smallest arc is labeled
/// 0 and the argument `n` is the minimum of the keys, so the ISN
/// rises onto the incoming edge and the stored form is the relative
/// one (the relative sequence numbers of the window document;
/// clause vi of specification 2.4.5).
#[derive(Clone, Copy, Debug, Default)]
pub struct ShiftGroup;

impl CycleGroup for ShiftGroup {
    type Key = u64;
    type Argument = i64;

    fn identity(&self) -> u64 {
        SHIFT_IDENTITY
    }

    fn apply(&self, argument: &i64, key: &u64) -> u64 {
        // Saturated effective reading: the absolute key stays in the
        // naturals, the reading stays total.
        key.saturating_add_signed(*argument)
    }

    fn compose(&self, left: &i64, right: &i64) -> i64 {
        // `left` after `right`: one slide then the next accumulates.
        left.saturating_add(*right)
    }

    fn neutral(&self) -> i64 {
        0
    }

    fn invert(&self, argument: &i64) -> Option<i64> {
        Some(argument.saturating_neg())
    }

    fn section_arcs(&self, argument: &i64, arcs: &BTreeMap<u64, NodeId>) -> BTreeMap<u64, NodeId> {
        arcs.iter()
            .map(|(key, target)| (self.apply(argument, key), *target))
            .collect()
    }

    fn rebase(&self, arcs: &BTreeMap<u64, NodeId>) -> (i64, BTreeMap<u64, NodeId>) {
        match arcs.keys().next() {
            // The empty form is its own section, base neutral.
            None => (self.neutral(), arcs.clone()),
            // Section min = 0: the minimum rises onto the incoming
            // edge, the stored keys are the relative positions.
            Some(&minimum) => (
                minimum as i64,
                arcs.iter()
                    .map(|(key, target)| (key - minimum, *target))
                    .collect(),
            ),
        }
    }
}

impl<Argument: Clone> InputArc<Argument> {
    /// New entry arc (argument, handle).
    pub fn new(argument: Argument, handle: Handle) -> Self {
        InputArc { argument, handle }
    }

    /// Absolute reading of a stored key: the effective key =
    /// f(n)(key), the term carried by the arc.
    pub fn read_key<Key>(
        &self,
        group: &dyn CycleGroup<Key = Key, Argument = Argument>,
        key: &Key,
    ) -> Key {
        group.apply(&self.argument, key)
    }

    /// Composition of two readings: the argument accumulates
    /// (n1 + n2, O(1) per step), the final handle is that of the
    /// second - the slide carried by the incoming arc lands as one
    /// composition, never a rewrite of the forms.
    pub fn compose<Key>(
        &self,
        group: &dyn CycleGroup<Key = Key, Argument = Argument>,
        other: &InputArc<Argument>,
    ) -> InputArc<Argument> {
        InputArc {
            argument: group.compose(&self.argument, &other.argument),
            handle: other.handle,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::ControllerId;

    fn fragment(name: &str) -> Fragment {
        Fragment::new(name)
    }

    fn handle(node: u32) -> Handle {
        Handle {
            controller: ControllerId(0),
            anchor: Anchor(0),
            node: NodeId(node),
        }
    }

    /// The fragment order is lexicographic by name, and the named
    /// record keeps it whatever the insertion order.
    #[test]
    fn fragment_order_is_lexicographic() {
        let machine = fragment("machine");
        let conveyor = fragment("conveyor");
        assert!(conveyor < machine);
        let anchor = CompositeAnchor::new()
            .with(machine, 3)
            .with(conveyor.clone(), 1);
        let names: Vec<&str> = anchor.fragments().map(|(name, _)| name.name()).collect();
        assert_eq!(names, ["conveyor", "machine"]);
        assert_eq!(anchor.shift(&conveyor), 1);
    }

    /// The composite anchor: offsets accumulate per fragment under
    /// composition, the slide shifts one fragment, the null anchor
    /// is zero and only it.
    #[test]
    fn composite_anchor_composes_and_slides() {
        let base = fragment("base");
        let horizon = fragment("horizon");
        let anchor = CompositeAnchor::new()
            .with(base.clone(), 5)
            .with(horizon.clone(), 4);
        assert_eq!(anchor.shift(&base), 5);
        assert_eq!(anchor.shift(&fragment("absent")), 0);
        let slid = anchor.shifted(&base, 1);
        assert_eq!(slid.shift(&base), 6);
        assert_eq!(slid.shift(&horizon), 4);
        let composed = anchor.compose(&CompositeAnchor::new().with(base, 2));
        assert_eq!(composed.shift(&fragment("base")), 7);
        assert_eq!(composed.shift(&horizon), 4);
        assert!(CompositeAnchor::new().is_zero());
        assert!(!CompositeAnchor::new().with(fragment("base"), 1).is_zero());
        assert_eq!(CompositeAnchor::new().fragments().count(), 0);
    }

    /// The depart channel of a cyclic reading, as a named fragment of
    /// the composite anchor. Interaction table: composition carries it
    /// unchanged (left wins when set), shift never applies to it (it is
    /// not positional), position fixing does not erase it (independent
    /// channels). The closing coordinate n stays the argument of the
    /// (form, argument) pair - never a node, never an anchor field.
    #[test]
    fn composite_anchor_carries_the_depart() {
        let base = fragment("base");
        let anchor = CompositeAnchor::new().with(base.clone(), 5).with_depart(42);
        assert_eq!(anchor.depart(), 42);
        // Set once at the first cell, carried unchanged by the slide.
        let slid = anchor.shifted(&base, 3);
        assert_eq!(slid.shift(&base), 8);
        assert_eq!(slid.depart(), 42, "no shift applies to the depart");
        // ... including a shift addressed at the depart itself.
        assert_eq!(anchor.shifted(&Fragment::depart(), 7).depart(), 42);
        // Composition: the left depart wins when set, never accumulates.
        let other = CompositeAnchor::new().with(base.clone(), 2).with_depart(9);
        let composed = anchor.compose(&other);
        assert_eq!(composed.shift(&base), 7);
        assert_eq!(
            composed.depart(),
            42,
            "the depart is carried, not accumulated"
        );
        let composed_empty = CompositeAnchor::new().with(base.clone(), 1).compose(&other);
        assert_eq!(
            composed_empty.depart(),
            9,
            "right depart taken when left unset"
        );
        // Position fixing erases the positional accumulation, keeps
        // the depart (independent channels).
        let fixed = anchor.position_fixing(20);
        assert_eq!(fixed.shift(&base), 20);
        assert_eq!(
            fixed.depart(),
            42,
            "the fixing of position does not erase the depart"
        );
        // An anchor without depart fixes to an anchor without depart.
        let no_depart = CompositeAnchor::new().with(base.clone(), 3);
        assert_eq!(no_depart.position_fixing(1).depart(), 0);
        // The sliding-window instance is unchanged: {base, horizon}
        // never carries a depart unless asked.
        let window = CompositeAnchor::new()
            .with(base.clone(), 1)
            .with(fragment("horizon"), 4);
        assert_eq!(window.depart(), 0);
        assert_eq!(window.shifted(&base, 1).depart(), 0);
    }

    /// The relative anchor: the absolute position is the base plus
    /// the accumulated offset, the conversion saturates into `u32`.
    #[test]
    fn anchor_relative_saturates_into_u32() {
        let start = AnchorRelative::new(10);
        assert_eq!(start.shift, 0);
        assert_eq!(start.absolute(), 10);
        assert_eq!(AnchorRelative::from_anchor(Anchor(7)).absolute(), 7);
        let slid = start.shifted(-3);
        assert_eq!(slid.absolute(), 7);
        assert_eq!(AnchorRelative::new(0).shifted(-5).to_anchor(), Anchor(0));
        assert_eq!(
            AnchorRelative::new(0)
                .shifted(i64::from(u32::MAX) + 10)
                .to_anchor(),
            Anchor(u32::MAX)
        );
        assert_eq!(AnchorRelative::new(0).shifted(4).to_anchor(), Anchor(4));
    }

    /// The canonical shift: the saturated action on the sequence
    /// numbers, the composition of arguments, the neutral, the
    /// inverse always invertible.
    #[test]
    fn shift_group_acts_and_inverts() {
        let group = ShiftGroup;
        assert_eq!(group.identity(), SHIFT_IDENTITY);
        assert_eq!(group.apply(&3, &4), 7);
        assert_eq!(group.apply(&-2, &1), 0);
        assert_eq!(group.apply(&5, &(u64::MAX - 3)), u64::MAX);
        assert_eq!(group.neutral(), 0);
        assert_eq!(group.compose(&3, &4), 7);
        assert_eq!(group.compose(&group.neutral(), &5), 5);
        assert_eq!(group.invert(&3), Some(-3));
        assert_eq!(group.invert(&0), Some(0));
    }

    /// The group law on the interior (clause v):
    /// f(n1) after f(n2) is f(n1 + n2) - pinned on a range the
    /// saturation never reaches, where the law is exact.
    #[test]
    fn shift_group_composes_on_the_interior() {
        let group = ShiftGroup;
        for left in -3..=3i64 {
            for right in -3..=3i64 {
                let key: u64 = 17;
                let sequential = group.apply(&left, &group.apply(&right, &key));
                let composed = group.apply(&group.compose(&left, &right), &key);
                assert_eq!(sequential, composed, "left = {left}, right = {right}");
            }
        }
    }

    /// The canonical section min = 0: the minimum of the keys rises
    /// onto the incoming edge, the stored form is relative, the
    /// reading applies the base back - the ISN is eliminated whatever
    /// its value, the empty form is its own section.
    #[test]
    fn shift_group_section_is_min_zero() {
        let group = ShiftGroup;
        for base in [0u64, 3, 7, 100_000, 1 << 40] {
            let absolute: BTreeMap<u64, NodeId> = [
                (base, NodeId(10)),
                (base + 1, NodeId(11)),
                (base + 5, NodeId(12)),
            ]
            .into_iter()
            .collect();
            let (risen, relative) = group.rebase(&absolute);
            assert_eq!(risen, base as i64);
            let expected: BTreeMap<u64, NodeId> =
                [(0, NodeId(10)), (1, NodeId(11)), (5, NodeId(12))]
                    .into_iter()
                    .collect();
            assert_eq!(relative, expected);
            assert_eq!(group.section_arcs(&risen, &relative), absolute);
        }
        let empty: BTreeMap<u64, NodeId> = BTreeMap::new();
        let (risen, section) = group.rebase(&empty);
        assert_eq!(risen, group.neutral());
        assert!(section.is_empty());
    }

    /// The section and the action agree: the stored relative form
    /// read back through its risen base restitutes the submitted
    /// absolute key - the base is the minimum of the stored absolute
    /// keys, whatever its value.
    #[test]
    fn shift_group_section_round_trips() {
        let group = ShiftGroup;
        for absolute in [0u64, 2, 9, 13, 1 << 40] {
            let submitted: BTreeMap<u64, NodeId> = [(absolute, NodeId(1))].into_iter().collect();
            let (risen, relative) = group.rebase(&submitted);
            assert_eq!(risen, absolute as i64);
            let stored: BTreeMap<u64, NodeId> = [(0, NodeId(1))].into_iter().collect();
            assert_eq!(relative, stored);
            assert_eq!(group.section_arcs(&risen, &relative), submitted);
        }
    }

    /// The input arc: the absolute reading runs through the group,
    /// the composition accumulates the terms and keeps the second
    /// handle - two readings differing in their entry are two
    /// readings even over the same forms.
    #[test]
    fn input_arc_reads_through_the_group() {
        let group = ShiftGroup;
        let edge = InputArc::new(5, handle(4));
        assert_eq!(edge.argument, 5);
        assert_eq!(edge.handle.node, NodeId(4));
        assert_eq!(edge.read_key(&group, &2), 7);
        let slid = edge.compose(&group, &InputArc::new(1, handle(5)));
        assert_eq!(slid.argument, 6);
        assert_eq!(slid.handle.node, NodeId(5));
        let twice = edge.compose(&group, &InputArc::new(0, handle(5)));
        assert_eq!(twice.argument, 5, "the neutral composition keeps the term");
    }
}
