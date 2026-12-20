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
//!
//! Amended at M2-11 (issue #23): the arc storage becomes a port
//! ([`ArcStore`], [`ArcRun`], re-carried as ADR-0105, proposed) - the
//! two run families behind one type, the family chosen in
//! normalization - and the key algebra gains the ordinal rank contract
//! of the dense family plus the per-level key width (MEM-16): every
//! added method carries its default, so no implementing algebra
//! breaks, and from this commit on the node form itself carries the
//! run families ([`ArcRun`]): the `BTreeMap` stays the storage of the
//! group seam and of the builders, a form crosses into a run at the
//! chain entry.

use std::collections::BTreeMap;
use std::collections::hash_map::DefaultHasher;
use std::fmt::Debug;
use std::hash::Hash;
use std::hash::Hasher;
use std::sync::Arc;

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
        /// Arcs as a run family (MEM-5, MEM-12), ordered: the sorted
        /// run or the dense ordinal family, chosen in normalization.
        arcs: ArcRun<Key>,
    },
}

/// Arc storage port (MEM-3, ADR-0105, proposed): the minimal contract
/// the reductions and the transductions see - the ordered iteration of
/// the `(key, target)` pairs, plus the size. Insertion lives on the
/// builder side ([`ArcStoreBuilder`]). The `BTreeMap<Key, NodeId>`
/// instance serves the group seam (R-section) and the builders; the
/// node forms carry the run families ([`ArcRun`]) - the sorted run of
/// MEM-5, the dense ordinal family of MEM-12 - behind the same port.
pub trait ArcStore: Send + Sync {
    /// Arc key: decision value of a level.
    type Key: Clone + Ord + Hash + Debug + Send + Sync;

    /// Builder producing this store (insertion side).
    type Builder: ArcStoreBuilder<Store = Self>;

    /// Ordered iteration of the `(key, target)` pairs.
    fn iter(&self) -> impl Iterator<Item = (&Self::Key, &NodeId)>;

    /// Number of arcs.
    fn len(&self) -> usize;

    /// True when the store holds no arc.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Builder side of an [`ArcStore`]: insertion of `(key, target)` pairs,
/// then build. The reductions and the transductions never see this
/// side.
pub trait ArcStoreBuilder {
    /// Arc key: decision value of a level.
    type Key: Clone + Ord + Hash + Debug + Send + Sync;

    /// Store produced by [`ArcStoreBuilder::build`].
    type Store: ArcStore<Key = Self::Key>;

    /// Insert one `(key, target)` pair.
    fn insert(&mut self, key: Self::Key, target: NodeId);

    /// Build the store.
    fn build(self) -> Self::Store;
}

impl<Key> ArcStore for BTreeMap<Key, NodeId>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    type Key = Key;
    type Builder = Self;

    fn iter(&self) -> impl Iterator<Item = (&Self::Key, &NodeId)> {
        BTreeMap::iter(self)
    }

    fn len(&self) -> usize {
        BTreeMap::len(self)
    }
}

impl<Key> ArcStoreBuilder for BTreeMap<Key, NodeId>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    type Key = Key;
    type Store = Self;

    fn insert(&mut self, key: Self::Key, target: NodeId) {
        BTreeMap::insert(self, key, target);
    }

    fn build(self) -> Self::Store {
        self
    }
}

/// Payload of the dense ordinal family (MEM-12): one `Option<NodeId>`
/// slot per rank of the level - 8 bytes, the key elided and re-emitted
/// by rank - plus the shared per-level enumeration that re-emits the
/// keys (rank/unrank, MEM-16). Boxed so the [`ArcRun`] enum keeps its
/// 16-byte layout: the per-slot saving stays out of the inline entry
/// size (ADR-0106, proposed).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DenseRun<Key> {
    /// Shared enumeration of the level's domain in rank order, one
    /// `Arc` per level cloned per node (no per-node allocation).
    keys: Arc<[Key]>,
    /// Targets by rank; `None` = hole = default not stored.
    slots: Box<[Option<NodeId>]>,
}

impl<Key> DenseRun<Key> {
    /// Build a dense run. The domain is total: exactly one slot per
    /// key, enforced here so no externally built value can break the
    /// indexing invariants (D1).
    pub fn new(keys: Arc<[Key]>, slots: Box<[Option<NodeId>]>) -> Self {
        assert_eq!(
            slots.len(),
            keys.len(),
            "a dense run carries exactly one slot per key"
        );
        Self { keys, slots }
    }
}

/// Arc storage of a node (MEM-5 sorted run, MEM-12 dense ordinal,
/// ADR-0105): two families behind the same type, the family being
/// chosen in normalization ([`ArcRun::choose_dense_family`]).
/// - [`ArcRun::Sorted`]: `Box<[(key, target)]>` sorted by key, one
///   entry per key - the default family, built by
///   [`ArcRun::from_pairs`].
/// - [`ArcRun::Dense`]: one slot per rank of the level, holes = the
///   default not stored.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ArcRun<Key> {
    /// Sorted run (MEM-5): the default family.
    Sorted(Box<[(Key, NodeId)]>),
    /// Dense ordinal family (MEM-12).
    Dense(Box<DenseRun<Key>>),
}

impl<Key> Default for ArcRun<Key> {
    fn default() -> Self {
        ArcRun::Sorted(Box::default())
    }
}

impl<Key> ArcRun<Key>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    /// Build a sorted run from pairs, keeping the LAST target of each
    /// key: vec, sort, then dedup - one allocation for the common
    /// duplicate-free case, against one tree-node allocation per pair
    /// for the `BTreeMap` build.
    pub fn from_pairs(pairs: impl IntoIterator<Item = (Key, NodeId)>) -> Self {
        let iter = pairs.into_iter();
        let (lower, upper) = iter.size_hint();
        let mut vec: Vec<(Key, NodeId)> = Vec::with_capacity(upper.unwrap_or(lower));
        vec.extend(iter);
        vec.sort_by(|left, right| left.0.cmp(&right.0));
        vec.dedup_by(|later, retained| {
            if later.0 == retained.0 {
                retained.1 = later.1;
                true
            } else {
                false
            }
        });
        ArcRun::Sorted(vec.into_boxed_slice())
    }

    /// MEM-12: choose the dense ordinal family when every key of
    /// `arcs` has a rank in `keys` at `level` and the fill is at least
    /// one third (threshold `4·|Val(l)| ≤ 12·arcs`); otherwise keep the
    /// sorted run. The choice is deterministic in (level, keys,
    /// content), so C1 holds: the same semantic form always lands in
    /// the same family.
    pub fn choose_dense_family<K: KeyAlgebra<Key = Key>>(
        level: Level,
        keys: &K,
        arcs: ArcRun<Key>,
    ) -> ArcRun<Key> {
        let ArcRun::Sorted(pairs) = &arcs else {
            return arcs;
        };
        let cardinality = keys.cardinality(level);
        let arcs_len = pairs.len() as u64;
        // Checked arithmetic: an open domain (cardinality near
        // u64::MAX) can never satisfy the threshold - never dense, no
        // overflow.
        let dense_eligible = match cardinality.checked_mul(DENSE_CARDINALITY_FACTOR) {
            None => false,
            Some(weighted_cardinality) => {
                weighted_cardinality <= DENSE_ARCS_FACTOR.saturating_mul(arcs_len)
            }
        };
        if !dense_eligible {
            return arcs;
        }
        // The key is elided from the slots; the shared per-level
        // enumeration re-emits it by rank.
        let table = keys.enumeration(level);
        let mut slots: Vec<Option<NodeId>> = vec![None; table.len()];
        for (key, target) in pairs.iter() {
            match keys.rank(level, key) {
                Some(rank) if (rank as usize) < slots.len() => {
                    slots[rank as usize] = Some(*target);
                }
                _ => return arcs,
            }
        }
        ArcRun::Dense(Box::new(DenseRun::new(table, slots.into_boxed_slice())))
    }

    /// Is this the dense ordinal family (MEM-12)?
    pub fn is_dense(&self) -> bool {
        matches!(self, ArcRun::Dense(_))
    }

    /// Target of `key`, if present.
    pub fn get(&self, key: &Key) -> Option<&NodeId> {
        match self {
            ArcRun::Sorted(pairs) => pairs
                .binary_search_by(|(candidate, _)| candidate.cmp(key))
                .ok()
                .map(|index| &pairs[index].1),
            ArcRun::Dense(dense) => dense
                .keys
                .iter()
                .position(|candidate| candidate == key)
                .and_then(|rank| dense.slots.get(rank).and_then(|slot| slot.as_ref())),
        }
    }

    /// Is `key` present?
    pub fn contains_key(&self, key: &Key) -> bool {
        self.get(key).is_some()
    }

    /// Ordered iteration of the `(key, target)` pairs (key order for
    /// the sorted run, rank order for the dense family). Concrete
    /// iterator, no boxed `dyn`: the intern path calls `iter()` several
    /// times per interning (unique-table probes, normalization,
    /// reductions).
    pub fn iter(&self) -> ArcRunIter<'_, Key> {
        ArcRunIter::new(self)
    }

    /// Iteration over the targets, in key/rank order.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &NodeId> {
        self.iter().map(|(_, target)| target)
    }

    /// Iteration over the keys, in order.
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &Key> {
        self.iter().map(|(key, _)| key)
    }

    /// Number of arcs.
    pub fn len(&self) -> usize {
        match self {
            ArcRun::Sorted(pairs) => pairs.len(),
            ArcRun::Dense(dense) => dense.slots.iter().filter(|slot| slot.is_some()).count(),
        }
    }

    /// True when the run holds no arc.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Allocation-free double-ended iteration over an [`ArcRun`]: scans the
/// underlying storage between `front` and `back`, skipping the holes of
/// the dense family.
pub struct ArcRunIter<'a, Key> {
    run: &'a ArcRun<Key>,
    front: usize,
    back: usize,
}

impl<'a, Key> ArcRunIter<'a, Key> {
    fn new(run: &'a ArcRun<Key>) -> Self {
        let len = match run {
            ArcRun::Sorted(pairs) => pairs.len(),
            ArcRun::Dense(dense) => dense.slots.len(),
        };
        ArcRunIter {
            run,
            front: 0,
            back: len,
        }
    }

    fn get(&self, index: usize) -> Option<(&'a Key, &'a NodeId)> {
        match self.run {
            ArcRun::Sorted(pairs) => pairs.get(index).map(|(key, target)| (key, target)),
            // The key of slot `index` is re-emitted by rank from the
            // shared enumeration - the iteration order (rank order) and
            // the yielded pairs are exactly those of the stored form.
            ArcRun::Dense(dense) => dense
                .slots
                .get(index)
                .and_then(|slot| slot.as_ref().map(|target| (&dense.keys[index], target))),
        }
    }
}

impl<'a, Key> Iterator for ArcRunIter<'a, Key> {
    type Item = (&'a Key, &'a NodeId);

    fn next(&mut self) -> Option<Self::Item> {
        while self.front < self.back {
            let index = self.front;
            self.front += 1;
            if let Some(pair) = self.get(index) {
                return Some(pair);
            }
        }
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.back - self.front))
    }
}

impl<'a, Key> DoubleEndedIterator for ArcRunIter<'a, Key> {
    fn next_back(&mut self) -> Option<Self::Item> {
        while self.front < self.back {
            self.back -= 1;
            if let Some(pair) = self.get(self.back) {
                return Some(pair);
            }
        }
        None
    }
}

impl<Key> std::iter::FromIterator<(Key, NodeId)> for ArcRun<Key>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    /// Collect with "last write wins" semantics, then sort.
    fn from_iter<Pairs: IntoIterator<Item = (Key, NodeId)>>(pairs: Pairs) -> Self {
        ArcRun::from_pairs(pairs)
    }
}

impl<Key> IntoIterator for ArcRun<Key>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    type Item = (Key, NodeId);
    type IntoIter = std::vec::IntoIter<(Key, NodeId)>;

    fn into_iter(self) -> Self::IntoIter {
        match self {
            ArcRun::Sorted(pairs) => pairs.into_vec().into_iter(),
            ArcRun::Dense(dense) => dense
                .slots
                .into_vec()
                .into_iter()
                .enumerate()
                .filter_map(|(rank, slot)| slot.map(|target| (dense.keys[rank].clone(), target)))
                .collect::<Vec<_>>()
                .into_iter(),
        }
    }
}

impl<'a, Key> IntoIterator for &'a ArcRun<Key>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    type Item = (&'a Key, &'a NodeId);
    type IntoIter = Box<dyn Iterator<Item = (&'a Key, &'a NodeId)> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}

impl<Key> From<BTreeMap<Key, NodeId>> for ArcRun<Key>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    fn from(map: BTreeMap<Key, NodeId>) -> Self {
        ArcRun::Sorted(map.into_iter().collect())
    }
}

impl<Key> std::ops::Index<&Key> for ArcRun<Key>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    type Output = NodeId;

    fn index(&self, key: &Key) -> &Self::Output {
        self.get(key).expect("arc key absent from the run")
    }
}

impl<Key> ArcStore for ArcRun<Key>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    type Key = Key;
    type Builder = ArcRunBuilder<Key>;

    fn iter(&self) -> impl Iterator<Item = (&Self::Key, &NodeId)> {
        self.iter()
    }

    fn len(&self) -> usize {
        self.len()
    }
}

/// Builder of an [`ArcRun`]: insertion with "last write wins"
/// semantics, sorted run produced by [`ArcStoreBuilder::build`].
pub struct ArcRunBuilder<Key> {
    map: BTreeMap<Key, NodeId>,
}

impl<Key> ArcRunBuilder<Key>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    /// New empty builder.
    pub fn new() -> Self {
        Self::default()
    }
}

impl<Key> Default for ArcRunBuilder<Key>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    fn default() -> Self {
        ArcRunBuilder {
            map: BTreeMap::new(),
        }
    }
}

impl<Key> ArcStoreBuilder for ArcRunBuilder<Key>
where
    Key: Clone + Ord + Hash + Debug + Send + Sync,
{
    type Key = Key;
    type Store = ArcRun<Key>;

    fn insert(&mut self, key: Self::Key, target: NodeId) {
        self.map.insert(key, target);
    }

    fn build(self) -> Self::Store {
        ArcRun::from(self.map)
    }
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

    /// True when `argument` is the neutral element. The arguments carry
    /// no `PartialEq` bound (the blind pool keeps them opaque), so the
    /// group answers the test itself.
    fn is_neutral(&self, argument: &Self::Argument) -> bool;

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

    /// The section base alone, without rebuilding the candidate
    /// maps (PERF): the default runs the full `rebase` and keeps the
    /// base; groups with a cheap orbit comparison override this to
    /// scan the candidates streaming, never collecting them.
    fn section_base(&self, arcs: &BTreeMap<Self::Key, NodeId>) -> Self::Argument {
        self.rebase(arcs).0
    }
}

/// Algebra of keys: canonical form, weight of a level, default
/// designation (ADR-0103, decision 1).
pub trait KeyAlgebra: Send + Sync {
    /// Key type of the swept universe: the node form carries the run
    /// families ([`ArcRun`]), so the key is hashed, ordered and
    /// thread-safe (issue #23).
    type Key: Clone + Ord + Hash + Debug + Send + Sync;

    /// Canonical representative of `key` (R-collapse is the unanimous
    /// case of R-transparent, specification section 3.3.1).
    fn normal_form(&self, key: &Self::Key) -> Self::Key;

    /// Cardinality of the universe at `level` (weight of D, fold
    /// admissibility condition A4).
    fn cardinality(&self, level: Level) -> u64;

    /// Default designation D^def = D_delta (statement A8): value-side
    /// encoding of R-absorb.
    fn default(&self, level: Level) -> Self::Key;

    /// Coverage of the level's universe by the explicit keys (the
    /// R-transparent guard, the region amendment of M2-13, issue
    /// #25, specification 10, question 9): `true` when nothing is
    /// missing - every point of the level's domain reads an explicit
    /// edge. The default counts the arcs against the cardinality
    /// (every key of a point universe present); a region algebra
    /// overrides with the union of its keys covering the domain, one
    /// interval able to span the whole level alone. The prohibition
    /// of question 9 bears on one key per point of the continuous
    /// domain, not on the isolated point: a region key describes a
    /// set of points, and the guard follows.
    fn covers(&self, level: Level, keys: &[Self::Key]) -> bool {
        keys.len() as u64 >= self.cardinality(level)
    }

    /// Measure of a key under the counting semiring (the fold as an
    /// integral, question 9): the weight one arc's region contributes
    /// to the fold. The default weighs one point per key - the atom
    /// semiring every existing fold reads; a region algebra overrides
    /// with the measure of its key's region (the length of the
    /// segment, the integer points of the closed matrix). The
    /// continuous fold stays the discrete counting measure at this
    /// grain: the polyhedral regions with polynomial densities are
    /// the ADD/MTBDD candidate (M5-4).
    fn measure(&self, _level: Level, _key: &Self::Key) -> u64 {
        1
    }

    /// Intersection of two keys (question 9, the region amendment):
    /// the guard of the region well-typedness - the arcs of a node
    /// partition the domain, two keys sharing a point read twice.
    /// The default intersects the point keys iff they are equal; a
    /// region algebra overrides with its regions overlapping (the
    /// convex keys closed under the intersection - the unions lose
    /// the normal form, which is why they stay out).
    fn intersects(&self, left: &Self::Key, right: &Self::Key) -> bool {
        left == right
    }

    /// Ordinal rank of a key in the level's enumeration (MEM-4,
    /// ADR-0105): `Some(rank)` when the level's domain is bounded and
    /// the key belongs to it, `None` otherwise. The default `None`
    /// declares the absence of rank properly (unbounded domain: the
    /// sorted family is unchanged), so the dense ordinal storage
    /// (MEM-12) writes no code per controller. An algebra defining
    /// `rank` without `unrank` stays on the sorted family.
    fn rank(&self, _level: Level, _key: &Self::Key) -> Option<u64> {
        None
    }

    /// Inverse of [`KeyAlgebra::rank`]: the key of ordinal `rank` in
    /// the level's enumeration, `None` when the domain is unbounded
    /// or `rank` is out of range.
    fn unrank(&self, _level: Level, _rank: u64) -> Option<Self::Key> {
        None
    }

    /// Shared enumeration of the level's domain in rank order
    /// (MEM-16): `enumeration(level)[rank] == unrank(level, rank)`.
    /// The dense family stores one `Arc` clone of this table per node
    /// and re-emits the key of a slot by its rank, so algebras with a
    /// bounded domain override this with a cached table - the default
    /// rebuilds it from `unrank` on each call.
    fn enumeration(&self, level: Level) -> Arc<[Self::Key]> {
        let cardinality = self.cardinality(level);
        let mut table = Vec::new();
        for rank in 0..cardinality {
            match self.unrank(level, rank) {
                Some(key) => table.push(key),
                None => break,
            }
        }
        table.into()
    }

    /// Declarative overload of the class field width `b` of `NodeId`
    /// (MEM-8, ADR-0105): when declared, it wins over the runtime
    /// derivation from the cardinalities. `None` by default: the
    /// width is derived.
    fn declared_class_bits(&self) -> Option<u32> {
        None
    }

    /// Number of levels of the universe sweep, used to derive the
    /// class width `b` at pool creation (MEM-8, MEM-9). Default `1`:
    /// algebras whose cardinality is level-independent need no more.
    fn sweep_levels(&self) -> u32 {
        1
    }

    /// Declared key width of a level (MEM-16): `U8` when the
    /// cardinality fits in 8 bits, `U16` up to 16 bits, `U32` up to
    /// 32 bits; `None` on an open domain (cardinality beyond 32
    /// bits), where no narrowing is lossless.
    fn key_width(&self, level: Level) -> Option<KeyWidth> {
        match self.cardinality(level) {
            cardinality if cardinality <= KEY_WIDTH_U8_BOUND => Some(KeyWidth::U8),
            cardinality if cardinality <= KEY_WIDTH_U16_BOUND => Some(KeyWidth::U16),
            cardinality if cardinality <= u32::MAX as u64 => Some(KeyWidth::U32),
            _ => None,
        }
    }

    /// Narrow a key to its 32-bit storage form (MEM-16, ADR-0106,
    /// proposed): the ordinal rank of the key in the level's
    /// enumeration, when the level's domain is bounded and the rank
    /// fits in 32 bits. `None` on an open domain: the node keeps the
    /// full-width key run (the catch-all class).
    fn narrow(&self, level: Level, key: &Self::Key) -> Option<u32> {
        self.key_width(level)?;
        self.rank(level, key)
            .and_then(|rank| u32::try_from(rank).ok())
    }

    /// Inverse of [`KeyAlgebra::narrow`]: the key of a narrowed 32-bit
    /// form, `None` when the domain is open or the form is out of
    /// range.
    fn widen(&self, level: Level, narrowed: u32) -> Option<Self::Key> {
        self.unrank(level, u64::from(narrowed))
    }
}

/// Declared key width of a level (MEM-16), derived from the level's
/// cardinality: the narrowest lossless storage width.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum KeyWidth {
    /// Cardinality that fits in 8 bits.
    U8,
    /// Cardinality that fits in 16 bits.
    U16,
    /// Cardinality that fits in 32 bits.
    U32,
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

/// MEM-12 dense-family fill policy: the dense run is chosen when
/// 4 * |Val(level)| <= 12 * arcs_len (the one-third fill threshold).
const DENSE_CARDINALITY_FACTOR: u64 = 4;
const DENSE_ARCS_FACTOR: u64 = 12;

/// Presence tags of the optional axes in the fingerprint encoding:
/// without the tag, `None` and `Some(0)` would hash identically.
const OPTION_PRESENT: u8 = 1;
const OPTION_ABSENT: u8 = 0;
/// Key-width boundaries (MEM-16): a level narrows to `U8` up to
/// 8 bits of cardinality, to `U16` up to 16 bits.
const KEY_WIDTH_U8_BOUND: u64 = 1 << 8;
const KEY_WIDTH_U16_BOUND: u64 = 1 << 16;

/// Class width of an algebra that does not split the identifier
/// (the `Pool::class_bits` default): the plain layout.
const CLASS_BITS_UNSPLIT: u32 = 0;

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

/// Channel term living on the incoming edge (ADR-0114): the stored form
/// never carries it - the blind pool is unchanged.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ChannelTerm<Argument> {
    /// Accumulate through the designated group: the section base
    /// composes onto it.
    Shift(Argument),
    /// Pin the reading to a constant: erases the accumulation (Fixing
    /// after Shift = Fixing).
    Fixing(Argument),
}

/// Typed rejection of a Fixing term at the seam under
/// `FixingPolicy::Off` (ADR-0114): replaces the former policy assertion -
/// a configuration the chain cannot serve is an error value, not a
/// panic (ADR-0103, decision 6).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FixingRejection {
    /// A Fixing term reached the seam while the policy is Off.
    FixingUnderOff,
    /// A non-Off policy at a grain that can only serve Off yet.
    PolicyUnservable(FixingPolicy),
}

impl std::fmt::Display for FixingRejection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            FixingRejection::FixingUnderOff => {
                write!(
                    formatter,
                    "R-fix: a Fixing term reached the seam under FixingPolicy::Off"
                )
            }
            FixingRejection::PolicyUnservable(policy) => {
                write!(
                    formatter,
                    "R-fix: policy {policy:?} unservable at this grain"
                )
            }
        }
    }
}

impl std::error::Error for FixingRejection {}

/// Reading controller (proposal section 1.2): nominal identity plus a
/// reading configuration carried by the computed `Fingerprint`
/// (ADR-0103, decisions 3 and 4).
pub trait Controller: Send + Sync {
    /// Key type of the swept universe.
    type Key: Clone + Ord + Hash + Debug + Send + Sync;
    /// Payload type of terminals.
    type Payload;
    /// Channel-history term type.
    type Argument: Send + Sync;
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
    /// Key type of the stored forms: the node form carries the run
    /// families ([`ArcRun`]), whose dense family is hashed (issue #23).
    type Key: Clone + Ord + Hash + Debug + Send + Sync;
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

    /// Effective class width `b` of the `NodeId` layout (MEM-15,
    /// ADR-0105, proposed): the tripartite split of the identifier -
    /// tag bits, class bits, index bits - as the pool derives it from
    /// its key algebra at construction. Default `0`: an implementer
    /// that does not split the identifier keeps the plain layout, and
    /// no existing implementer breaks.
    fn class_bits(&self) -> u32 {
        CLASS_BITS_UNSPLIT
    }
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

    #[test]
    fn run_types_are_send_and_sync() {
        assert_send_sync::<ArcRun<u8>>();
        assert_send_sync::<DenseRun<u8>>();
        assert_send_sync::<ArcRunBuilder<u8>>();
    }

    /// ALIGN-0 witness (superseded at ALIGN-2, kept as the layout
    /// premise): a dense-family slot storing the narrowed key is
    /// `Option<(u32, NodeId)>` = 12 bytes, no niche; the index-free
    /// `Option<NodeId>` is 8 bytes.
    #[test]
    fn test_align0_option_dense_slot_is_12_bytes() {
        assert_eq!(std::mem::size_of::<(u32, NodeId)>(), 8);
        assert_eq!(std::mem::size_of::<Option<(u32, NodeId)>>(), 12);
        assert_eq!(std::mem::size_of::<Option<NodeId>>(), 8);
    }

    /// ALIGN-2 witness (MEM-12): the dense-family slot is
    /// `Option<NodeId>` = 8 bytes, the key elided and re-emitted by
    /// rank; the ALIGN-0 layout for u64 keys was 24 bytes per slot.
    #[test]
    fn test_align2_dense_slot_is_8_bytes() {
        assert_eq!(std::mem::size_of::<Option<NodeId>>(), 8);
        assert_eq!(std::mem::size_of::<(u64, NodeId)>(), 16);
        assert_eq!(std::mem::size_of::<Option<(u64, NodeId)>>(), 24);
    }

    #[derive(Clone, Copy)]
    struct RankedKeys {
        cardinality: u64,
        ranked: bool,
    }

    impl KeyAlgebra for RankedKeys {
        type Key = u32;

        fn normal_form(&self, key: &u32) -> u32 {
            *key
        }

        fn cardinality(&self, _level: Level) -> u64 {
            self.cardinality
        }

        fn default(&self, _level: Level) -> u32 {
            0
        }

        fn rank(&self, _level: Level, key: &u32) -> Option<u64> {
            self.ranked.then_some(u64::from(*key))
        }

        fn unrank(&self, _level: Level, rank: u64) -> Option<u32> {
            if self.ranked {
                u32::try_from(rank).ok()
            } else {
                None
            }
        }
    }

    /// An algebra whose enumeration truncates before its cardinality:
    /// `rank` answers, `unrank` stops at 2, so the shared table is
    /// shorter than the ranks it is asked to store.
    #[derive(Clone, Copy)]
    struct PartialKeys;

    impl KeyAlgebra for PartialKeys {
        type Key = u32;

        fn normal_form(&self, key: &u32) -> u32 {
            *key
        }

        fn cardinality(&self, _level: Level) -> u64 {
            4
        }

        fn default(&self, _level: Level) -> u32 {
            0
        }

        fn rank(&self, _level: Level, key: &u32) -> Option<u64> {
            Some(u64::from(*key))
        }

        fn unrank(&self, _level: Level, rank: u64) -> Option<u32> {
            (rank < 2).then_some(rank as u32)
        }
    }

    /// The threshold (MEM-12): one third of the table filled chooses
    /// the dense family - here 3 arcs over a table of 4, `16 ≤ 36`.
    #[test]
    fn test_dense_family_at_one_third_fill() {
        let keys = RankedKeys {
            cardinality: 4,
            ranked: true,
        };
        let run = ArcRun::from_pairs([(0u32, NodeId(1)), (1, NodeId(2)), (3, NodeId(3))]);
        let dense = ArcRun::choose_dense_family(Level(0), &keys, run);
        assert!(dense.is_dense(), "3 arcs over a 4-table fill the third");
        assert_eq!(dense.len(), 3);
        let ArcRun::Dense(payload) = &dense else {
            panic!("the family was chosen");
        };
        assert_eq!(payload.slots.len(), 4, "one slot per rank of the table");
        assert_eq!(payload.slots[2], None, "the missing rank is a hole");
        assert_eq!(payload.slots[3], Some(NodeId(3)));
        assert_eq!(
            payload.keys.to_vec(),
            vec![0u32, 1, 2, 3],
            "the shared enumeration is the level table"
        );
    }

    /// Below the threshold the sorted run survives: 1 arc over a
    /// 4-table, `16 > 12`.
    #[test]
    fn test_dense_family_below_the_threshold_stays_sorted() {
        let keys = RankedKeys {
            cardinality: 4,
            ranked: true,
        };
        let run = ArcRun::from_pairs([(0u32, NodeId(1))]);
        let chosen = ArcRun::choose_dense_family(Level(0), &keys, run);
        assert!(!chosen.is_dense(), "one arc is a sorted run");
    }

    /// An open domain (cardinality near `u64::MAX`) never multiplies
    /// into the threshold: checked arithmetic, no overflow, sorted.
    #[test]
    fn test_dense_family_rejects_open_domains() {
        let keys = RankedKeys {
            cardinality: u64::MAX,
            ranked: true,
        };
        let run = ArcRun::from_pairs([(0u32, NodeId(1)), (1, NodeId(2)), (2, NodeId(3))]);
        let chosen = ArcRun::choose_dense_family(Level(0), &keys, run);
        assert!(!chosen.is_dense(), "an open domain is never dense");
    }

    /// An algebra without rank declares the absence properly: the
    /// default `None` keeps the sorted family, no code per controller.
    #[test]
    fn test_dense_family_requires_ranked_keys() {
        let keys = RankedKeys {
            cardinality: 4,
            ranked: false,
        };
        let run = ArcRun::from_pairs([(0u32, NodeId(1)), (1, NodeId(2)), (2, NodeId(3))]);
        let chosen = ArcRun::choose_dense_family(Level(0), &keys, run);
        assert!(!chosen.is_dense(), "no rank, no dense family");
    }

    /// A rank outside the shared table (the enumeration truncated
    /// before the cardinality) keeps the sorted run: the family never
    /// invents a slot.
    #[test]
    fn test_dense_family_requires_every_rank_in_the_table() {
        let run = ArcRun::from_pairs([(0u32, NodeId(1)), (2, NodeId(2))]);
        let chosen = ArcRun::choose_dense_family(Level(0), &PartialKeys, run);
        assert!(!chosen.is_dense(), "rank 2 sits outside the table of 2");
        let inside = ArcRun::from_pairs([(0u32, NodeId(1)), (1, NodeId(2))]);
        let chosen = ArcRun::choose_dense_family(Level(0), &PartialKeys, inside);
        assert!(chosen.is_dense(), "ranks 0 and 1 sit inside the table");
    }

    /// The sorted run keeps the LAST target of each key.
    #[test]
    fn test_from_pairs_last_write_wins() {
        let run = ArcRun::from_pairs([(5u32, NodeId(1)), (2, NodeId(2)), (5, NodeId(3))]);
        let ArcRun::Sorted(pairs) = &run else {
            panic!("the sorted family is the default");
        };
        assert_eq!(pairs.to_vec(), vec![(2u32, NodeId(2)), (5, NodeId(3))]);
    }

    /// The dense iteration re-emits the keys by rank and skips the
    /// holes, forward and backward.
    #[test]
    fn test_dense_iteration_rank_order_and_holes() {
        let keys = RankedKeys {
            cardinality: 4,
            ranked: true,
        };
        let run = ArcRun::from_pairs([(0u32, NodeId(1)), (1, NodeId(2)), (3, NodeId(3))]);
        let dense = ArcRun::choose_dense_family(Level(0), &keys, run);
        let forward: Vec<(u32, NodeId)> =
            dense.iter().map(|(key, target)| (*key, *target)).collect();
        assert_eq!(
            forward,
            vec![(0, NodeId(1)), (1, NodeId(2)), (3, NodeId(3))]
        );
        let mut iter = dense.iter();
        assert_eq!(
            iter.next_back().map(|(key, target)| (*key, *target)),
            Some((3, NodeId(3)))
        );
        assert_eq!(
            iter.next().map(|(key, target)| (*key, *target)),
            Some((0, NodeId(1)))
        );
        let owned: Vec<(u32, NodeId)> = dense.into_iter().collect();
        assert_eq!(owned, vec![(0, NodeId(1)), (1, NodeId(2)), (3, NodeId(3))]);
    }

    /// `get`, `contains_key` and the index read both families; a hole
    /// reads `None`.
    #[test]
    fn test_get_and_index_across_families() {
        let keys = RankedKeys {
            cardinality: 4,
            ranked: true,
        };
        let sorted = ArcRun::from_pairs([(0u32, NodeId(1)), (3, NodeId(2))]);
        assert_eq!(sorted.get(&3), Some(&NodeId(2)));
        assert!(!sorted.contains_key(&1));
        assert_eq!(sorted[&0], NodeId(1));
        let dense = ArcRun::choose_dense_family(
            Level(0),
            &keys,
            ArcRun::from_pairs([(0u32, NodeId(1)), (1, NodeId(2)), (3, NodeId(3))]),
        );
        assert_eq!(dense.get(&3), Some(&NodeId(3)));
        assert_eq!(dense.get(&2), None, "the hole reads no arc");
        assert_eq!(dense[&1], NodeId(2));
        let from_map = ArcRun::from(BTreeMap::from([(0u32, NodeId(7))]));
        assert_eq!(from_map.get(&0), Some(&NodeId(7)));
    }

    /// The port on the `BTreeMap`: ordered iteration, the size, the
    /// builder side; the run builder keeps the same last-write-wins
    /// semantics.
    #[test]
    fn test_arc_store_port_on_btree_map_and_builders() {
        let mut map = BTreeMap::new();
        map.insert(1u32, NodeId(1));
        map.insert(0, NodeId(2));
        let iterated: Vec<(u32, NodeId)> = ArcStore::iter(&map)
            .map(|(key, target)| (*key, *target))
            .collect();
        assert_eq!(iterated, vec![(0, NodeId(2)), (1, NodeId(1))]);
        assert_eq!(ArcStore::len(&map), 2);
        assert!(!ArcStore::is_empty(&map));
        let mut builder = BTreeMap::new();
        ArcStoreBuilder::insert(&mut builder, 5u32, NodeId(1));
        let built = ArcStoreBuilder::build(builder);
        assert_eq!(built.get(&5), Some(&NodeId(1)));
        let mut run_builder = ArcRunBuilder::new();
        run_builder.insert(5u32, NodeId(1));
        run_builder.insert(5, NodeId(2));
        let run = ArcStoreBuilder::build(run_builder);
        assert_eq!(run.get(&5), Some(&NodeId(2)), "last write wins");
    }

    /// The key width follows the cardinality; the open domain reads
    /// `None`, where no narrowing is lossless.
    #[test]
    fn test_key_width_defaults_by_cardinality() {
        let keys = RankedKeys {
            cardinality: 256,
            ranked: true,
        };
        assert_eq!(keys.key_width(Level(0)), Some(KeyWidth::U8));
        let keys = RankedKeys {
            cardinality: 257,
            ranked: true,
        };
        assert_eq!(keys.key_width(Level(0)), Some(KeyWidth::U16));
        let keys = RankedKeys {
            cardinality: 1 << 16,
            ranked: true,
        };
        assert_eq!(keys.key_width(Level(0)), Some(KeyWidth::U16));
        let keys = RankedKeys {
            cardinality: (1 << 16) + 1,
            ranked: true,
        };
        assert_eq!(keys.key_width(Level(0)), Some(KeyWidth::U32));
        let keys = RankedKeys {
            cardinality: u64::from(u32::MAX) + 1,
            ranked: true,
        };
        assert_eq!(
            keys.key_width(Level(0)),
            None,
            "beyond 32 bits, no narrowing"
        );
    }

    /// `narrow`/`widen` are the rank round-trip on a ranked algebra,
    /// and the open or unranked domains keep the full-width keys.
    #[test]
    fn test_narrow_and_widen_defaults() {
        let keys = RankedKeys {
            cardinality: 4,
            ranked: true,
        };
        assert_eq!(keys.narrow(Level(0), &3), Some(3));
        assert_eq!(keys.widen(Level(0), 3), Some(3));
        let keys = RankedKeys {
            cardinality: 4,
            ranked: false,
        };
        assert_eq!(keys.narrow(Level(0), &3), None, "no rank, no narrowing");
        let keys = RankedKeys {
            cardinality: u64::MAX,
            ranked: true,
        };
        assert_eq!(keys.narrow(Level(0), &3), None, "open domain, no narrowing");
    }

    /// The declarative overloads start neutral: `None` class bits
    /// (derived), one sweep level.
    #[test]
    fn test_declared_class_bits_and_sweep_levels_default() {
        let keys = RankedKeys {
            cardinality: 4,
            ranked: true,
        };
        assert_eq!(keys.declared_class_bits(), None);
        assert_eq!(keys.sweep_levels(), 1);
    }

    /// The shared enumeration is built from `unrank`, truncating at
    /// the first hole of a broken algebra.
    #[test]
    fn test_enumeration_default_builds_from_unrank() {
        let keys = RankedKeys {
            cardinality: 4,
            ranked: true,
        };
        assert_eq!(keys.enumeration(Level(0)).to_vec(), vec![0u32, 1, 2, 3]);
        assert_eq!(PartialKeys.enumeration(Level(0)).to_vec(), vec![0u32, 1]);
    }

    /// Minimal pool stub: exercises the trait defaults an implementer
    /// inherits without overriding them.
    struct StubPool;

    impl Pool for StubPool {
        type Key = u8;
        type Payload = bool;

        fn controller_id(&self) -> ControllerId {
            ControllerId(0)
        }

        fn intern(&mut self, _anchor: Anchor, _form: Form<u8, bool>) -> NodeId {
            NodeId(0)
        }

        fn resolve(&self, node: NodeId) -> Result<Form<u8, bool>, PoolError> {
            Err(PoolError::UnknownNode(node))
        }

        fn handle(&self, _node: NodeId, _anchor: Anchor) -> Handle {
            unimplemented!("stub: no handle is ever built")
        }

        fn node_count(&self) -> usize {
            0
        }
    }

    /// Tier-1 mutation pin (ADR-0112): the inherited trait defaults -
    /// `rank`/`unrank` read `None`, the pool's `class_bits` reads `0`.
    #[test]
    fn test_pins_default_rank_unrank_and_class_bits() {
        assert_eq!(TestKeys.rank(Level(0), &0), None);
        assert_eq!(TestKeys.unrank(Level(0), 0), None);
        assert_eq!(StubPool.class_bits(), 0);
    }

    /// Tier-1 mutation pin (ADR-0112): the `ArcRun` accessors and the
    /// `ArcStore` trait view - `contains_key`, `len`, `is_empty`,
    /// `iter` - on both the sorted and the dense family.
    #[test]
    fn test_pins_arc_run_accessors_and_store_view() {
        let run = ArcRun::from_pairs([(0u32, NodeId(1)), (1, NodeId(2)), (2, NodeId(3))]);
        assert!(run.contains_key(&0), "a present key is contained");
        assert!(!run.contains_key(&9), "an absent key is not");
        assert_eq!(run.len(), 3);
        assert!(!run.is_empty());
        let empty = ArcRun::<u32>::default();
        assert!(empty.is_empty());
        assert_eq!(empty.len(), 0);
        assert_eq!(<ArcRun<u32> as ArcStore>::len(&run), 3);
        let pairs: Vec<(u32, NodeId)> = <ArcRun<u32> as ArcStore>::iter(&run)
            .map(|(key, target)| (*key, *target))
            .collect();
        assert_eq!(pairs, vec![(0, NodeId(1)), (1, NodeId(2)), (2, NodeId(3))]);
        let keys = RankedKeys {
            cardinality: 4,
            ranked: true,
        };
        let dense = ArcRun::choose_dense_family(
            Level(0),
            &keys,
            ArcRun::from_pairs([(0u32, NodeId(1)), (2, NodeId(2))]),
        );
        assert_eq!(<ArcRun<u32> as ArcStore>::len(&dense), 2);
        assert!(dense.contains_key(&2));
        assert!(!dense.contains_key(&1), "the hole holds no arc");
        let dense_pairs: Vec<(u32, NodeId)> = <ArcRun<u32> as ArcStore>::iter(&dense)
            .map(|(key, target)| (*key, *target))
            .collect();
        assert_eq!(dense_pairs, vec![(0, NodeId(1)), (2, NodeId(2))]);
    }

    /// Tier-1 mutation pin (ADR-0112): `size_hint` reports the exact
    /// remaining scan window as the upper bound, forward and backward,
    /// on the sorted family and on the dense family with holes.
    /// Tier-1 mutation pin (ADR-0112): `front < back` -> `<=` in
    /// next/next_back would yield an already-consumed slot once
    /// `front == back < len`; the iteration must end exactly there.
    #[test]
    fn test_pins_arc_run_iter_ends_at_the_consumed_window() {
        let run = ArcRun::from_pairs([(0u32, NodeId(1)), (1, NodeId(2)), (2, NodeId(3))]);
        let mut iter = run.iter();
        assert_eq!(iter.next_back().map(|(_, target)| target), Some(&NodeId(3)));
        assert_eq!(iter.next().map(|(_, target)| target), Some(&NodeId(1)));
        assert_eq!(iter.next().map(|(_, target)| target), Some(&NodeId(2)));
        assert_eq!(iter.next(), None, "front == back ends the forward scan");
        assert_eq!(
            iter.next_back(),
            None,
            "back == front ends the backward scan"
        );
    }

    #[test]
    fn test_pins_arc_run_iter_size_hint() {
        let run = ArcRun::from_pairs([(0u32, NodeId(1)), (1, NodeId(2)), (2, NodeId(3))]);
        let mut iter = run.iter();
        assert_eq!(iter.size_hint(), (0, Some(3)));
        iter.next();
        assert_eq!(iter.size_hint(), (0, Some(2)));
        iter.next_back();
        assert_eq!(iter.size_hint(), (0, Some(1)));
        let keys = RankedKeys {
            cardinality: 4,
            ranked: true,
        };
        let dense = ArcRun::choose_dense_family(
            Level(0),
            &keys,
            ArcRun::from_pairs([(0u32, NodeId(1)), (1, NodeId(2)), (3, NodeId(3))]),
        );
        let mut iter = dense.iter();
        assert_eq!(
            iter.size_hint(),
            (0, Some(4)),
            "the window spans the slots, holes included"
        );
        iter.next();
        assert_eq!(iter.size_hint(), (0, Some(3)));
    }

    /// The region axes of the key contract default to the point
    /// reading (M2-13, issue #25): the coverage counts the arcs
    /// against the cardinality, the measure weighs one point per
    /// key, the intersection is the equality of point keys.
    #[test]
    fn test_region_axes_default_to_the_point_reading() {
        let keys = TestKeys;
        assert!(keys.covers(Level(0), &[0u8, 1u8]));
        assert!(!keys.covers(Level(0), &[0u8]));
        assert_eq!(keys.measure(Level(0), &0u8), 1);
        assert_eq!(keys.measure(Level(0), &1u8), 1);
        assert!(keys.intersects(&0u8, &0u8));
        assert!(!keys.intersects(&0u8, &1u8));
    }
}
