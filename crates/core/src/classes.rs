//! Per-class arenas (M2-11, issue #23, ADR-0105 and ADR-0106,
//! proposed): `NodeId(u32)` = tag bits + class bits + index bits,
//! routed to a per-class arena. Exact classes for the degrees
//! `d = 1..=C` (a const-evaluated table built by a while loop over the window, one exact-stride slot per
//! entry); the catch-all class `2^b - 1` holds the degrees beyond the
//! window and the open-domain levels - their form carries the run
//! families ([`ArcRun`]).
//!
//! The exact classes store the arcs inline in a monomorphic entry
//! `InlineEntry<D>` at the exact stride `HEADER + 8·D` (one
//! `(u32, NodeId)` per arc: the key narrowed to its 32-bit storage
//! form, MEM-16). The catch-all class and the terminal class keep the
//! [`NodeEntry`] with the full form - the key run path is unchanged
//! on open domains. Arenas are created lazily, grown by doubling, in
//! slabs chunked at 64 KiB. The class map is frozen at pool
//! construction (assertion).
//!
//! Adaptation notes of the re-carrier: the owned resolve of the
//! rebuild rebuilds the sorted family of an exact entry (no dense
//! reapplication - the inline storage is a memory layout, and the
//! chain of M2-5 hashes the submitted form, which for an exact class
//! is the sorted run); and the entries learn to remap their stored

//! left them dangling).

#[cfg(test)]
use std::mem::size_of;

use lisage_algebra::class_bits::{CLASS_BITS_MAX, class_bits_of};
use lisage_algebra::interface::{ArcRun, Form, KeyAlgebra, Level, NodeId};

use crate::biplan::{NodeEntry, Plan};

/// Slab size: 64 KiB chunks.
pub const SLAB_SIZE: usize = 64 * 1024;
/// Mark-word width: bits per u64 of the marking bitmap.
pub(crate) const MARK_WORD_BITS: u32 = 64;

/// Maximum exact degree at the widest window: `C = 2^b_max - 2`.
pub const EXACT_MAX_DEGREE: u32 = (1 << CLASS_BITS_MAX) - 2;

/// Table of the exact classes: `EXACT_CLASSES[d - 1] = d` for
/// `d = 1..=EXACT_MAX_DEGREE` - the class of an exact degree `d` is
/// `d` itself.
pub const EXACT_CLASSES: [u32; EXACT_MAX_DEGREE as usize] = {
    let mut table = [0u32; EXACT_MAX_DEGREE as usize];
    let mut degree = 1;
    while degree <= EXACT_MAX_DEGREE {
        table[(degree - 1) as usize] = degree;
        degree += 1;
    }
    table
};

/// Frozen class map, built once at pool creation and
/// assertion-checked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClassMap {
    /// Effective class width `b`.
    pub class_bits: u32,
    /// Catch-all class: `2^b - 1`.
    pub catch_all: u32,
    /// Max exact degree `C = 2^b - 2`.
    pub exact_max: u32,
}

impl ClassMap {
    /// Build the class map from the key algebra: the width `b` is
    /// derived at runtime from the cardinalities over the sweep
    /// (MEM-8), honoring the declarative overload. Frozen: the window
    /// is asserted.
    pub fn new<Keys>(keys: &Keys, number_levels: u32) -> Self
    where
        Keys: KeyAlgebra,
    {
        let class_bits = class_bits_of(keys, number_levels);
        assert!(
            (1..=CLASS_BITS_MAX).contains(&class_bits),
            "class width {class_bits} out of the compiled window"
        );
        let catch_all = NodeId::catch_all_class(class_bits);
        ClassMap {
            class_bits,
            catch_all,
            exact_max: catch_all - 1,
        }
    }

    /// Number of classes: `2^b`.
    pub fn number_classes(&self) -> u32 {
        1 << self.class_bits
    }

    /// Class of a node of the given degree: the exact class in
    /// `1..=C`, the terminal class 0, the catch-all class beyond the
    /// window.
    pub fn class_of_degree(&self, degree: u32) -> u32 {
        NodeId::class_of_degree(degree, self.class_bits)
    }
}

/// Per-class metrics: live, peak and slack, traced by the pool.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ClassMetrics {
    /// Class identifier.
    pub class: u32,
    /// Live nodes in the class after the last GC.
    pub live: u64,
    /// Peak of live nodes in the class.
    pub peak: u64,
    /// Slack: tombstone slots kept in the class arena.
    pub slack: u64,
}

/// Inline entry of an exact class (MEM-16): the arcs of a degree-`D`
/// node stored inline, one `(u32, NodeId)` per arc - the key in its
/// narrowed 32-bit storage form plus the target. Slot stride:
/// `HEADER + 8·D`.
pub(crate) struct InlineEntry<const D: usize> {
    /// Plane of the node.
    pub plan: Plan,
    /// Live flag: `false` marks a tombstone.
    pub live: bool,
    /// Level of the node.
    pub level: Level,
    /// Inline arcs: narrowed key + target, 8 bytes each.
    pub arcs: [(u32, NodeId); D],
}

/// Header size of an inline entry: `plan` + `live` + `level`, padded.
#[cfg(test)]
pub(crate) const INLINE_HEADER: usize = size_of::<InlineEntry<0>>();

/// Liveness of a class-arena entry: the tombstone protocol is
/// entry-kind agnostic.
pub(crate) trait EntryLive {
    /// The entry holds a live node.
    fn is_live(&self) -> bool;

    /// Tombstone the entry.
    fn tombstone(&mut self);
}

/// Contract of a class-arena entry: the two entry kinds - `NodeEntry`
/// (terminal class 0 and catch-all: the full form stored, key run
/// unchanged) and `InlineEntry<D>` (exact class `D`: arcs inline,
/// keys narrowed) - behind the same object-safe arena trait.
pub(crate) trait EntrySpec<A: KeyAlgebra, Payload>: EntryLive + Sized + Send + Sync
where
    Payload: Clone + Eq + std::hash::Hash + std::fmt::Debug + Send + Sync,
{
    /// Build an entry from a form; `None` when the form is not
    /// representable in this entry kind (an exact entry whose keys do
    /// not narrow, or a degree mismatch).
    fn from_form(plan: Plan, form: Form<A::Key, Payload>, keys: &A) -> Option<Self>;

    /// Plane of the node.
    fn plan(&self) -> Plan;

    /// Move the node to another plane.
    fn set_plan(&mut self, plan: Plan);

    /// Targets of the arcs, for GC marking.
    fn targets(&self) -> Vec<NodeId>;

    /// Semantic comparison against a form (unique table): the stored
    /// narrowed keys are widened back, the form is never cloned.
    fn same_form(&self, form: &Form<A::Key, Payload>, keys: &A) -> bool;

    /// Owned form reconstruction (`Pool::resolve`).
    fn to_form(&self, keys: &A) -> Option<Form<A::Key, Payload>>;

    /// Rewrite the stored arc targets through `remap` (the compaction
    /// of the pool moves the targets: an entry that kept the stale
    /// ids would point at recycled slots).
    fn remap_targets(&mut self, remap: &dyn Fn(NodeId) -> NodeId);
}

impl<Key, Payload> EntryLive for NodeEntry<Key, Payload> {
    fn is_live(&self) -> bool {
        self.form.is_some()
    }

    fn tombstone(&mut self) {
        self.form = None;
    }
}

impl<A: KeyAlgebra, Payload> EntrySpec<A, Payload> for NodeEntry<A::Key, Payload>
where
    Payload: Clone + Eq + std::hash::Hash + std::fmt::Debug + Send + Sync,
{
    fn from_form(plan: Plan, form: Form<A::Key, Payload>, _keys: &A) -> Option<Self> {
        Some(NodeEntry {
            plan,
            form: Some(form),
        })
    }

    fn plan(&self) -> Plan {
        self.plan
    }

    fn set_plan(&mut self, plan: Plan) {
        self.plan = plan;
    }

    fn targets(&self) -> Vec<NodeId> {
        match &self.form {
            Some(Form::Node { arcs, .. }) => arcs.values().copied().collect(),
            _ => Vec::new(),
        }
    }

    fn same_form(&self, form: &Form<A::Key, Payload>, _keys: &A) -> bool {
        self.form.as_ref().is_some_and(|stored| stored == form)
    }

    fn to_form(&self, _keys: &A) -> Option<Form<A::Key, Payload>> {
        self.form.clone()
    }

    fn remap_targets(&mut self, remap: &dyn Fn(NodeId) -> NodeId) {
        if let Some(form) = self.form.take() {
            self.form = Some(match form {
                Form::Node { level, arcs } => Form::Node {
                    level,
                    arcs: ArcRun::from_pairs(
                        arcs.into_iter().map(|(key, target)| (key, remap(target))),
                    ),
                },
                // A terminal payload has no targets to remap; dropping it
                // would corrupt the entry on compaction.
                Form::Terminal(payload) => Form::Terminal(payload),
            });
        }
    }
}

impl<const D: usize> EntryLive for InlineEntry<D> {
    fn is_live(&self) -> bool {
        self.live
    }

    fn tombstone(&mut self) {
        self.live = false;
    }
}

impl<A: KeyAlgebra, Payload, const D: usize> EntrySpec<A, Payload> for InlineEntry<D>
where
    Payload: Clone + Eq + std::hash::Hash + std::fmt::Debug + Send + Sync,
{
    fn from_form(plan: Plan, form: Form<A::Key, Payload>, keys: &A) -> Option<Self> {
        let Form::Node { level, arcs } = form else {
            return None;
        };
        if arcs.len() != D {
            return None;
        }
        let mut narrowed = [(0u32, NodeId(0)); D];
        for (slot, (key, target)) in narrowed.iter_mut().zip(arcs.iter()) {
            *slot = (keys.narrow(level, key)?, *target);
        }
        Some(InlineEntry {
            plan,
            live: true,
            level,
            arcs: narrowed,
        })
    }

    fn plan(&self) -> Plan {
        self.plan
    }

    fn set_plan(&mut self, plan: Plan) {
        self.plan = plan;
    }

    fn targets(&self) -> Vec<NodeId> {
        self.arcs.iter().map(|(_, target)| *target).collect()
    }

    fn same_form(&self, form: &Form<A::Key, Payload>, keys: &A) -> bool {
        let Form::Node { level, arcs } = form else {
            return false;
        };
        if *level != self.level || arcs.len() != D {
            return false;
        }
        arcs.iter()
            .zip(self.arcs.iter())
            .all(|((key, target), (narrowed, stored_target))| {
                *target == *stored_target && keys.widen(self.level, *narrowed).as_ref() == Some(key)
            })
    }

    fn to_form(&self, keys: &A) -> Option<Form<A::Key, Payload>> {
        if !self.live {
            return None;
        }
        let mut arcs: Vec<(A::Key, NodeId)> = Vec::with_capacity(D);
        for (narrowed, target) in &self.arcs {
            arcs.push((keys.widen(self.level, *narrowed)?, *target));
        }
        // The resolved form is the sorted family of the stored arcs -
        // the inline storage is a memory layout, not a semantic
        // change, and the chain hashes the submitted form, which for
        // an exact class never went through the dense choice.
        Some(Form::Node {
            level: self.level,
            arcs: ArcRun::from_pairs(arcs),
        })
    }

    fn remap_targets(&mut self, remap: &dyn Fn(NodeId) -> NodeId) {
        for (_, target) in self.arcs.iter_mut() {
            *target = remap(*target);
        }
    }
}
