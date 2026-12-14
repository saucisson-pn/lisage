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

use lisage_algebra::class_bits::{CLASS_BITS_MAX, class_bits_of};
use lisage_algebra::interface::{KeyAlgebra, NodeId};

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
