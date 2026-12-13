//! Unique table without form clone (MEM-14, ADR-0105, proposed,
//! re-carried at M2-11, issue #23): open addressing of
//! `(hash, anchor, NodeId)` records at load factor 0.5 - 12-byte slots
//! thanks to the `NonZero<u32>` hash niche (ALIGN-1), against the
//! cloned-form `HashMap` key of M2-5. The hash-consing key is still
//! the semantic form: equality is decided through the stored node's
//! entry (the `same_form` callback of the pool), never by cloning the
//! form into the key. `ControllerId` is dropped from the key - it is
//! constant per pool (`Arena<C>` is per-controller).
//!
//! Adaptation note of the re-carrier: the compaction of the pool
//! rebuilds this table from its records - a remap that only rewrote
//! the stored `NodeId`s would leave the hash tags stale, and a
//! re-intern after compaction would miss the bucket, duplicate the
//! node and break C1.

use std::hash::{Hash, Hasher};
use std::mem::size_of;
use std::num::NonZero;

use lisage_algebra::interface::{Anchor, Form, NodeId};

/// Load factor ceiling: the table grows when `len / capacity > 1/2`.
/// Minimum table capacity (power of two).
const MIN_CAPACITY: usize = 8;
/// Hash rotation amount of the fast hasher (FxHash-style rotate-xor).
const HASH_ROTATION: u32 = 5;
/// Tombstone bitmap word width: bits per u64.
const MARK_WORD_BITS: usize = 64;
const LOAD_NUMERATOR: usize = 1;
const LOAD_DENOMINATOR: usize = 2;

/// One occupied slot: truncated hash of the key (32 bits - equality is
/// always confirmed through the stored form, so a collision only costs
/// a probe), anchor, and the interned node. 12 bytes per slot.
///
/// The hash tag is `NonZero<u32>` (ALIGN-1): the zero niche makes
/// `Option<Slot>` 12 bytes instead of 16 (tag + padding before). A
/// truncated hash of 0 is remapped to 1 by [`slot_tag`] - safe because
/// the tag only steers bucket placement, never equality.
#[derive(Clone, Copy, Debug)]
struct Slot {
    hash: NonZero<u32>,
    anchor: Anchor,
    node: NodeId,
}

/// Truncate the 64-bit key hash to the 32-bit slot tag, remapping 0
/// to 1 so the tag stays not-zero (ALIGN-1 niche). Documented
/// invariant: the tag is used for bucket placement and cheap
/// pre-filtering only; equality is always confirmed semantically
/// through the stored node's form.
#[inline]
fn slot_tag(hash: u64) -> NonZero<u32> {
    NonZero::new(hash as u32).unwrap_or(NonZero::<u32>::MIN)
}

/// Open-addressing unique table (linear probing, power-of-two
/// capacity).
pub(crate) struct TableUnique {
    slots: Vec<Option<Slot>>,
    /// Tombstone bitmap (one bit per slot, allocated on the first
    /// sweep): clearing a swept slot to empty would truncate the
    /// probe cluster of later keys, so sweeps mark bits instead.
    swept: Vec<u64>,
    len: usize,
}

impl TableUnique {
    /// New empty table.
    pub(crate) fn new() -> Self {
        TableUnique {
            slots: Vec::new(),
            swept: Vec::new(),
            len: 0,
        }
    }

    /// Number of interned keys.
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// Memory footprint of the table in bytes (MEM-14 counter).
    pub(crate) fn bytes(&self) -> usize {
        self.slots.capacity() * size_of::<Option<Slot>>() + self.swept.len() * size_of::<u64>()
    }

    /// Grow to a power-of-two capacity keeping the load factor at 1/2.
    fn grow(&mut self) {
        let new_capacity = if self.slots.is_empty() {
            MIN_CAPACITY
        } else {
            // Load factor 1/2: capacity >= 2 x (len + 1), power of two.
            ((self.len + 1) * LOAD_DENOMINATOR / LOAD_NUMERATOR)
                .max(MIN_CAPACITY)
                .next_power_of_two()
        };
        let mut new_slots: Vec<Option<Slot>> = Vec::with_capacity(new_capacity);
        new_slots.resize_with(new_capacity, || None);
        for slot in self.slots.iter().flatten() {
            let mut index = (slot.hash.get() as usize) & (new_capacity - 1);
            while new_slots[index].is_some() {
                index = (index + 1) & (new_capacity - 1);
            }
            new_slots[index] = Some(*slot);
        }
        self.slots = new_slots;
        self.swept.clear();
    }

    /// Look up the node of `(hash, anchor)` whose semantic form
    /// satisfies `same_form` - the form itself is never cloned into
    /// the table.
    pub(crate) fn get(
        &self,
        hash: u64,
        anchor: Anchor,
        same_form: impl Fn(NodeId) -> bool,
    ) -> Option<NodeId> {
        if self.slots.is_empty() {
            return None;
        }
        let tag = slot_tag(hash);
        let mask = self.slots.len() - 1;
        let mut index = (tag.get() as usize) & mask;
        loop {
            match &self.slots[index] {
                Some(slot) => {
                    if slot.hash == tag && slot.anchor == anchor && same_form(slot.node) {
                        return Some(slot.node);
                    }
                }
                None if self.swept_bit(index) => {}
                // An empty, never-swept slot ends the probe cluster.
                None => return None,
            }
            index = (index + 1) & mask;
        }
    }

    /// Insert a `(hash, anchor, node)` record, growing at load factor
    /// 1/2.
    pub(crate) fn insert(&mut self, hash: u64, anchor: Anchor, node: NodeId) {
        if (self.len + 1) * LOAD_DENOMINATOR > self.slots.len() * LOAD_NUMERATOR {
            self.grow();
        }
        let tag = slot_tag(hash);
        let mask = self.slots.len() - 1;
        let mut index = (tag.get() as usize) & mask;
        let mut reuse: Option<usize> = None;
        let slot = Slot {
            hash: tag,
            anchor,
            node,
        };
        loop {
            match &self.slots[index] {
                Some(existing)
                    if existing.hash == tag
                        && existing.anchor == anchor
                        && existing.node == node =>
                {
                    return;
                }
                Some(_) => {}
                None if self.swept_bit(index) && reuse.is_none() => {
                    reuse = Some(index);
                }
                None => {
                    let target = reuse.unwrap_or(index);
                    self.slots[target] = Some(slot);
                    self.len += 1;
                    return;
                }
            }
            index = (index + 1) & mask;
        }
    }

    /// Drop the records whose node fails `keep` (GC sweep of the
    /// table).
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(NodeId) -> bool) {
        if self.swept.len() * MARK_WORD_BITS < self.slots.len() {
            self.swept.resize(self.slots.len() / MARK_WORD_BITS + 1, 0);
        }
        for index in 0..self.slots.len() {
            if let Some(record) = &self.slots[index] {
                if !keep(record.node) {
                    // Tombstone, never empty: the probe cluster of the
                    // keys behind this slot must survive the sweep.
                    self.swept[index / MARK_WORD_BITS] |= 1u64 << (index % MARK_WORD_BITS);
                    self.slots[index] = None;
                    self.len -= 1;
                }
            }
        }
    }

    /// Is this slot a tombstone (swept but kept for probe chains)?
    fn swept_bit(&self, index: usize) -> bool {
        self.swept
            .get(index / MARK_WORD_BITS)
            .is_some_and(|word| word & (1u64 << (index % MARK_WORD_BITS)) != 0)
    }

    /// The stored records, `(anchor, node)` in slot order: the
    /// compaction rebuilds the table from them (the stored node ids
    /// and, through the entries, the stored forms are remapped, so
    /// the hash tags are recomputed - a stale tag would break C1).
    pub(crate) fn records(&self) -> impl Iterator<Item = (Anchor, NodeId)> + '_ {
        self.slots
            .iter()
            .flatten()
            .map(|slot| (slot.anchor, slot.node))
    }
}

/// Fast deterministic hasher (PERF-3): FxHash-style
/// rotate-xor-multiply over 64-bit words with a fixed seed. The
/// unique table uses the hash only for bucket placement (equality
/// stays semantic through `same_form`), so any deterministic hasher is
/// correct; the fixed seed and little-endian word reads keep the
/// placement reproducible across runs and machines.
struct FastHasher {
    hash: u64,
}

/// Fixed seed: the golden-ratio constant.
const FAST_SEED: u64 = 0x9E37_79B9_7F4A_7C15;
/// FxHash multiplier constant.
const FAST_K: u64 = 0x517C_C1B7_2722_0A95;

impl FastHasher {
    fn new() -> Self {
        FastHasher { hash: FAST_SEED }
    }

    #[inline]
    fn add_word(&mut self, word: u64) {
        self.hash = (self.hash.rotate_left(HASH_ROTATION) ^ word).wrapping_mul(FAST_K);
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (words, tail) = bytes.as_chunks::<8>();
        for word in words {
            self.add_word(u64::from_le_bytes(*word));
        }
        if !tail.is_empty() {
            let mut word = [0u8; 8];
            word[..tail.len()].copy_from_slice(tail);
            self.add_word(u64::from_le_bytes(word));
        }
    }

    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.add_word(u64::from(value));
    }

    #[inline]
    fn write_u16(&mut self, value: u16) {
        self.add_word(u64::from(value));
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.add_word(u64::from(value));
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.add_word(value);
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.add_word(value as u64);
    }
}

/// Hash of the hash-consing key `(anchor, form)` - the semantic form,
/// hashed in place, never cloned.
pub(crate) fn hash_key<Key, Payload>(anchor: Anchor, form: &Form<Key, Payload>) -> u64
where
    Key: Hash,
    Payload: Hash,
{
    let mut hasher = FastHasher::new();
    anchor.hash(&mut hasher);
    form.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lisage_algebra::interface::{ArcRun, Level};

    /// ALIGN-1 witness: the `NonZero<u32>` hash tag gives `Option<Slot>`
    /// a niche, so the occupied/empty discriminant costs nothing and
    /// `Option<Slot>` is 12 bytes (16 at the naive layout - tag plus
    /// padding).
    #[test]
    fn test_align1_option_slot_is_12_bytes() {
        assert_eq!(
            size_of::<Slot>(),
            12,
            "Slot: hash NonZero<u32> + anchor + NodeId"
        );
        assert_eq!(
            size_of::<Option<Slot>>(),
            12,
            "ALIGN-1: NonZero<u32> niche, Option<Slot> = 12 bytes"
        );
    }

    /// ALIGN-1 invariant: a truncated hash of 0 is remapped to 1 so the
    /// tag stays not-zero; placement/equality semantics are unchanged
    /// because the tag only steers probing.
    #[test]
    fn test_align1_slot_tag_remaps_zero() {
        assert_eq!(slot_tag(0).get(), 1);
        assert_eq!(slot_tag(0x1_0000_0000).get(), 1, "low 32 bits are 0");
        assert_eq!(slot_tag(42).get(), 42);
        assert_eq!(
            slot_tag(0x1_0000_002A).get(),
            42,
            "only the low 32 bits are kept"
        );
    }

    /// PERF-3: the hash stays deterministic - the same key hashes to
    /// the same value on every call (the compaction rebuild and the
    /// intern probes depend on it), a different anchor or a different
    /// form hashes differently (the anchor and the form are both parts
    /// of the key). No golden value is pinned here: the exact figure
    /// follows the derived `Hash` of the form, which the workspace has
    /// not frozen; the determinism and the key separation are the
    /// contract.
    #[test]
    fn test_hash_key_is_deterministic_and_keyed() {
        let form: Form<u64, bool> = Form::Node {
            level: Level(3),
            arcs: ArcRun::from_pairs([(0, NodeId(11)), (1, NodeId(12))]),
        };
        let first = hash_key(Anchor(0), &form);
        let second = hash_key(Anchor(0), &form);
        assert_eq!(first, second, "the same key hashes to the same value");
        // The anchor is part of the key.
        assert_ne!(hash_key(Anchor(1), &form), first);
        // The form is the other part of the key.
        let other: Form<u64, bool> = Form::Node {
            level: Level(3),
            arcs: ArcRun::from_pairs([(0, NodeId(11)), (1, NodeId(13))]),
        };
        assert_ne!(hash_key(Anchor(0), &other), first);
    }

    /// The records of the table survive the slot order: insertion,
    /// then the record walk finds every `(anchor, node)` pair back -
    /// the compaction rebuild iterates them.
    #[test]
    fn test_records_walk_every_stored_key() {
        let mut table = TableUnique::new();
        table.insert(11, Anchor(0), NodeId(1));
        table.insert(22, Anchor(0), NodeId(2));
        table.insert(33, Anchor(1), NodeId(3));
        let mut records: Vec<(Anchor, NodeId)> = table.records().collect();
        records.sort();
        assert_eq!(
            records,
            vec![
                (Anchor(0), NodeId(1)),
                (Anchor(0), NodeId(2)),
                (Anchor(1), NodeId(3))
            ]
        );
        // The sweep drops the dead records from the walk.
        table.retain(|node| node != NodeId(2));
        let mut kept: Vec<(Anchor, NodeId)> = table.records().collect();
        kept.sort();
        assert_eq!(kept, vec![(Anchor(0), NodeId(1)), (Anchor(1), NodeId(3))]);
        assert_eq!(table.len(), 2);
    }

    /// Tier-1 mutation pin (ADR-0112): re-inserting the exact
    /// `(hash, anchor, node)` triple is a no-op, and a second node
    /// under the same `(hash, anchor)` is stored alongside - the
    /// dedup check compares all three fields.
    #[test]
    fn test_pins_insert_dedup_on_the_full_triple() {
        let mut table = TableUnique::new();
        table.insert(11, Anchor(0), NodeId(1));
        table.insert(11, Anchor(0), NodeId(1));
        assert_eq!(table.len(), 1, "the identical triple is deduplicated");
        table.insert(11, Anchor(0), NodeId(2));
        assert_eq!(
            table.len(),
            2,
            "a different node under the same key is stored"
        );
        assert_eq!(
            table.get(11, Anchor(0), |node| node == NodeId(1)),
            Some(NodeId(1))
        );
        assert_eq!(
            table.get(11, Anchor(0), |node| node == NodeId(2)),
            Some(NodeId(2))
        );
        table.insert(11, Anchor(1), NodeId(1));
        assert_eq!(table.len(), 3, "a different anchor is a different key");
    }

    /// Tier-1 mutation pin (ADR-0112): `get` requires the anchor AND
    /// the semantic form to match, not just the truncated hash tag -
    /// a probe under a colliding tag with a different anchor finds
    /// nothing even when `same_form` accepts everything.
    #[test]
    fn test_pins_get_distinguishes_tag_anchor_and_form() {
        let mut table = TableUnique::new();
        // Same low-32-bit tag (1), different high bits: same bucket.
        table.insert(0x1_0000_0001, Anchor(0), NodeId(1));
        assert_eq!(
            table.get(0x2_0000_0001, Anchor(1), |_| true),
            None,
            "same tag, different anchor: no match"
        );
        assert_eq!(
            table.get(0x2_0000_0001, Anchor(0), |_| false),
            None,
            "same tag, same anchor, rejected form: no match"
        );
        assert_eq!(
            table.get(0x1_0000_0001, Anchor(0), |node| node == NodeId(1)),
            Some(NodeId(1)),
            "the exact key matches"
        );
    }

    /// Tier-1 mutation pin (ADR-0112): colliding tags (identical low
    /// 32 bits) all land in the probe cluster and every one of them is
    /// found again - the probe steps FORWARD, through the rehash of a
    /// grow as well (9 entries force two grows: 8 -> 16 -> 32).
    #[test]
    fn test_pins_linear_probe_finds_every_colliding_tag() {
        let mut table = TableUnique::new();
        for index in 0..9u64 {
            let hash = (index + 1) << 32 | 1; // all tags are 1
            table.insert(hash, Anchor(0), NodeId(index as u32 + 1));
        }
        assert_eq!(table.len(), 9);
        for index in 0..9u64 {
            let hash = (index + 1) << 32 | 1;
            assert_eq!(
                table.get(hash, Anchor(0), |node| node == NodeId(index as u32 + 1)),
                Some(NodeId(index as u32 + 1)),
                "the colliding entry is found by probing"
            );
        }
    }

    /// Tier-1 mutation pin (ADR-0112): the load-factor growth schedule
    /// (capacity 8 up to 4 entries, then 16, 32, 64), pinned through
    /// the `bytes` counter (capacity x 12-byte slot).
    #[test]
    fn test_pins_bytes_and_capacity_growth_schedule() {
        let mut table = TableUnique::new();
        assert_eq!(table.bytes(), 0);
        let mut expected = Vec::new();
        for len in 1..=17usize {
            let capacity = if len <= 4 {
                8
            } else if len <= 8 {
                16
            } else if len <= 16 {
                32
            } else {
                64
            };
            expected.push(capacity * size_of::<Option<Slot>>());
        }
        for len in 1..=17usize {
            table.insert(len as u64, Anchor(0), NodeId(len as u32));
            assert_eq!(table.len(), len);
            assert_eq!(
                table.bytes(),
                expected[len - 1],
                "capacity schedule at len {len}"
            );
        }
    }
}
