//! The shared instance space of the per-statement properties (M2-4,
//! issue #16): the concrete contract instances and the pinned
//! enumerations every property walks. No randomness anywhere: each
//! enumeration is a named constant range walked in a fixed order, so
//! every run visits the same instances as every other run. That is
//! the structural reading of the original repository's lesson 346 (a
//! seed that is not pinned is a failure nobody can reproduce): there
//! is no seed to pin because the walk is already deterministic, and
//! a counterexample lands as a constant, never as a sweep.
//!
//! Each file of this suite maps to one falsifiable statement
//! (`test_c<n>_*`, the naming convention of the original test
//! charter): the properties whose vocabulary exists today (the M2-2
//! contract, the M2-3 reference lane) run green; the properties that
//! wait for their delivering issue are committed red (`#[ignore]`),
//! fail when un-ignored, and name the issue that turns them green.
//!
//! The reading controllers (M2-5, issue #17) instantiate the arena of
//! `lisage-core` over the same pinned universe: the corpus reading
//! over the shift group and its complemented twin, with the
//! designated group and the three reduction flags as data, so the
//! per-statement properties run against a real pool.
//!
//! The transduction instances (M2-7, issue #19) sit on the map axis:
//! the presence-value encoding of the ring schema of M2-6 - one level
//! per useful edge - with the reading controllers of the corpus and
//! option pools, the pinned diagram builders and the functional walk
//! every lookup and filter property reads through.
//! The saturation instance (M2-8, issue #20) is the golden-thread
//! events over the same ring axis: the dining step, the attributed
//! step transduction the two kernels of lisage-core saturate into
//! the reachable space, with the memoized continuation rewrites its
//! non-local segments compile into (specification 7).
//! The window charge (M2-12, issue #24) instantiates the relative
//! reading of the second golden thread: the four forms and their
//! anchored walk over the relative machinery (the composite anchors,
//! the input arc carrying the ISN, the canonical section of the
//! sequence numbers), the flat diagram over the real pool under the
//! generalized default (D-abs) and the horizon merge (D-trans), and
//! the weighted fold feeding the A6 duality lanes.
//! The module is linked into several test targets, each using a
//! different subset, so the dead-code lint would fire on the unused
//! subset per target: the allow is the standard shape for a shared
//! test module, not a weakened check.

// Each test target compiles the items it uses and not the others.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::collections::HashMap;

use lisage_bench::philosophers;
use lisage_bench::philosophers::Cell;
use lisage_bench::window::ACKNOWLEDGED;
use lisage_bench::window::FREE;
use lisage_bench::window::IN_FLIGHT;
use lisage_core::arena::Arena;
use lisage_core::interface::Anchor;
use lisage_core::interface::Controller;
use lisage_core::interface::ControllerId;
use lisage_core::interface::CycleGroup;
use lisage_core::interface::Fingerprint;
use lisage_core::interface::FixingPolicy;
use lisage_core::interface::Form;
use lisage_core::interface::Handle;
use lisage_core::interface::InputArc;
use lisage_core::interface::KeyAlgebra;
use lisage_core::interface::Level;
use lisage_core::interface::NodeId;
use lisage_core::interface::Pool;
use lisage_core::observer::NoOperationObserver;
use lisage_core::reduction::rebase_over;
use lisage_core::relative::AnchorRelative;
use lisage_core::relative::CompositeAnchor;
use lisage_core::relative::Fragment;
use lisage_core::relative::ShiftGroup as RelativeShiftGroup;
use lisage_core::step::EffectMemory;
use lisage_core::step::PhiOutContext;
use lisage_core::step::StepTransduction;
use lisage_core::transduction::ANCHOR;
use lisage_core::transduction::MapAxis;
use lisage_core::transduction::MapKeyAxis;
use lisage_core::transduction::merge;
use lisage_lang::schema::{Compilation, Schema};
use lisage_lang::value::Label;

/// Cardinality of the small swept universe of the test instances:
/// five keys per level, wide enough that the normal form is not the
/// identity and the group is not degenerate.
pub const CARDINALITY: u8 = 5;

/// The keys of the universe, where both group actions are total:
/// the shift adds modulo the cardinality, the complement mirrors
/// around it.
pub const KEYS: [u8; 5] = [0, 1, 2, 3, 4];

/// Spellings walked by the key-algebra laws: the universe, then keys
/// beyond it, so the non-trivial normal form is exercised on real
/// inputs (two spellings, one canonical writing).
pub const SPELLINGS: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

/// Channel-history terms walked by the group properties: a pinned
/// range wider than the modulus, so two spellings of the same
/// transformation (clause vi of specification 2.4.5) really occur.
pub const ARGUMENTS: [i64; 15] = [-7, -6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7];

/// Levels walked by the key-algebra properties.
pub const LEVELS: [Level; 5] = [Level(0), Level(1), Level(2), Level(3), Level(4)];

/// Structural identity of the shift group: a constant of the group,
/// never a creation identifier (it enters the `Fingerprint`).
pub const SHIFT_IDENTITY: u64 = 0x5348_4946_5453;

/// Structural identity of the complement group.
pub const COMPLEMENT_IDENTITY: u64 = 0x434f_4d50_4c45;

/// One reading configuration of the pinned grid: the three reduction
/// flags, the designated cycle group, the default designation, the
/// fixing term - the axes the `Fingerprint` covers.
pub type ReadingConfiguration = (bool, bool, bool, Option<u64>, u64, Option<u64>);

/// The pinned grid of reading configurations walked by the C1
/// fingerprint properties: every combination of the three reduction
/// flags, three group designations, three default designations and
/// three fixing terms. Distinct tuples are observably distinct
/// configurations, so the fingerprint must separate them all.
pub fn fingerprint_grid() -> Vec<ReadingConfiguration> {
    let mut grid = Vec::new();
    for collapse_active in [false, true] {
        for default_active in [false, true] {
            for generalized_absorption in [false, true] {
                for group in [None, Some(SHIFT_IDENTITY), Some(COMPLEMENT_IDENTITY)] {
                    for designation in [0, 1, 7] {
                        for fixing_term in [None, Some(0), Some(1)] {
                            grid.push((
                                collapse_active,
                                default_active,
                                generalized_absorption,
                                group,
                                designation,
                                fixing_term,
                            ));
                        }
                    }
                }
            }
        }
    }
    grid
}

/// Key algebra of the small universe with a non-trivial normal form
/// (R-collapse is the unanimous case of R-transparent): a key spells
/// itself, the normal form takes the residue modulo the cardinality,
/// so two spellings share one canonical writing.
pub struct ModuloKeys;

impl KeyAlgebra for ModuloKeys {
    type Key = u8;

    fn normal_form(&self, key: &u8) -> u8 {
        key % CARDINALITY
    }

    fn cardinality(&self, _level: Level) -> u64 {
        u64::from(CARDINALITY)
    }

    fn default(&self, _level: Level) -> u8 {
        0
    }

    /// Ordinal rank of a key (M2-11, issue #23): the keys of the small
    /// universe spell their own rank, so the pool narrows them into
    /// the exact classes of the split `NodeId`.
    fn rank(&self, _level: Level, key: &u8) -> Option<u64> {
        Some(u64::from(*key))
    }

    /// Inverse of [`KeyAlgebra::rank`]: the key of an ordinal inside
    /// the universe.
    fn unrank(&self, _level: Level, rank: u64) -> Option<u8> {
        (rank < u64::from(CARDINALITY)).then_some(rank as u8)
    }
}

/// The cyclic group of the universe (Z_CARDINALITY, the relative
/// encoding of the corpus): the argument is an integer shift, the
/// action adds it modulo the cardinality, the composition is the
/// addition. The canonical instance of the relative forms
/// (specification 2.4.5).
pub struct ShiftGroup;

impl CycleGroup for ShiftGroup {
    type Key = u8;
    type Argument = i64;

    fn identity(&self) -> u64 {
        SHIFT_IDENTITY
    }

    fn apply(&self, argument: &i64, key: &u8) -> u8 {
        ((i64::from(*key) + *argument).rem_euclid(i64::from(CARDINALITY))) as u8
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
        Some(-argument)
    }

    fn section_arcs(&self, argument: &i64, arcs: &BTreeMap<u8, NodeId>) -> BTreeMap<u8, NodeId> {
        arcs.iter()
            .map(|(key, target)| (self.apply(argument, key), *target))
            .collect()
    }

    fn rebase(&self, arcs: &BTreeMap<u8, NodeId>) -> (i64, BTreeMap<u8, NodeId>) {
        // The kernel family of the shift group: one representative
        // per kernel class, walked from the neutral (Z_CARDINALITY
        // acting freely on the universe, so the family is the whole
        // group).
        rebase_over(self, &[0, 1, 2, 3, 4], arcs)
    }
}

/// The two-element group of the universe (Z_2, the complemented
/// encoding of the bestiary): the action mirrors the key around the
/// universe when the argument is set, the composition is the
/// exclusive or.
pub struct ComplementGroup;

impl CycleGroup for ComplementGroup {
    type Key = u8;
    type Argument = bool;

    fn identity(&self) -> u64 {
        COMPLEMENT_IDENTITY
    }

    fn apply(&self, argument: &bool, key: &u8) -> u8 {
        if *argument {
            CARDINALITY - 1 - *key
        } else {
            *key
        }
    }

    fn compose(&self, left: &bool, right: &bool) -> bool {
        *left ^ *right
    }

    fn neutral(&self) -> bool {
        false
    }

    fn is_neutral(&self, argument: &bool) -> bool {
        !*argument
    }

    fn invert(&self, argument: &bool) -> Option<bool> {
        Some(*argument)
    }

    fn section_arcs(&self, argument: &bool, arcs: &BTreeMap<u8, NodeId>) -> BTreeMap<u8, NodeId> {
        arcs.iter()
            .map(|(key, target)| (self.apply(argument, key), *target))
            .collect()
    }

    fn rebase(&self, arcs: &BTreeMap<u8, NodeId>) -> (bool, BTreeMap<u8, NodeId>) {
        // The kernel family of the complement group: both elements,
        // the neutral walked first.
        rebase_over(self, &[false, true], arcs)
    }
}

/// Corpus reading controller over the shift group (the relative
/// encoding, M2-5 issue #17): the designated-group axis and the
/// three reduction flags as data over the pinned universe, so the
/// per-statement properties run against the arena.
pub struct ShiftReading {
    /// Whether the shift group is designated: the section applies.
    pub designated: bool,
    /// R-transparent active.
    pub transparent: bool,
    /// R-absorb active.
    pub absorb: bool,
    /// Generalized absorption (restoration by target; restoration
    /// by value, the designated key only, when off).
    pub generalized: bool,
    /// Key algebra of the pinned universe.
    pub keys: ModuloKeys,
}

impl ShiftReading {
    /// The conventional corpus reading: section on, every rule
    /// active, restoration by target.
    pub fn conventional() -> Self {
        ShiftReading {
            designated: true,
            transparent: true,
            absorb: true,
            generalized: true,
            keys: ModuloKeys,
        }
    }

    /// The value-side reading: the same, restoration by value (the
    /// R-default spelling of statement A8).
    pub fn value_side() -> Self {
        ShiftReading {
            designated: true,
            transparent: true,
            absorb: true,
            generalized: false,
            keys: ModuloKeys,
        }
    }
}

impl Controller for ShiftReading {
    type Key = u8;
    type Payload = bool;
    type Argument = i64;
    type Keys = ModuloKeys;

    fn fingerprint(&self) -> Fingerprint {
        let group = if self.designated {
            Some(SHIFT_IDENTITY)
        } else {
            None
        };
        let designation = u64::from(self.keys.default(Level(0)));
        Fingerprint::compose(
            self.transparent,
            self.absorb,
            self.generalized,
            group,
            designation,
            None,
        )
    }

    fn keys(&self) -> &ModuloKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn collapse_active(&self) -> bool {
        self.transparent
    }

    fn default_active(&self) -> bool {
        self.absorb
    }

    fn generalized_absorption(&self) -> bool {
        self.generalized
    }

    fn cycle_group(&self) -> Option<&dyn CycleGroup<Key = u8, Argument = i64>> {
        if self.designated {
            Some(&ShiftGroup)
        } else {
            None
        }
    }

    fn fixing_policy(&self) -> FixingPolicy {
        FixingPolicy::Off
    }
}

/// Complemented twin of the corpus reading over the two-element
/// group (the bestiary encoding): the same axes over the boolean
/// channel histories.
pub struct ComplementReading {
    /// Whether the complement group is designated.
    pub designated: bool,
    /// R-transparent active.
    pub transparent: bool,
    /// R-absorb active.
    pub absorb: bool,
    /// Generalized absorption (restoration by target).
    pub generalized: bool,
    /// Key algebra of the pinned universe.
    pub keys: ModuloKeys,
}

impl ComplementReading {
    /// The conventional complemented reading.
    pub fn conventional() -> Self {
        ComplementReading {
            designated: true,
            transparent: true,
            absorb: true,
            generalized: true,
            keys: ModuloKeys,
        }
    }
}

impl Controller for ComplementReading {
    type Key = u8;
    type Payload = bool;
    type Argument = bool;
    type Keys = ModuloKeys;

    fn fingerprint(&self) -> Fingerprint {
        let group = if self.designated {
            Some(COMPLEMENT_IDENTITY)
        } else {
            None
        };
        let designation = u64::from(self.keys.default(Level(0)));
        Fingerprint::compose(
            self.transparent,
            self.absorb,
            self.generalized,
            group,
            designation,
            None,
        )
    }

    fn keys(&self) -> &ModuloKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn collapse_active(&self) -> bool {
        self.transparent
    }

    fn default_active(&self) -> bool {
        self.absorb
    }

    fn generalized_absorption(&self) -> bool {
        self.generalized
    }

    fn cycle_group(&self) -> Option<&dyn CycleGroup<Key = u8, Argument = bool>> {
        if self.designated {
            Some(&ComplementGroup)
        } else {
            None
        }
    }

    fn fixing_policy(&self) -> FixingPolicy {
        FixingPolicy::Off
    }
}

/// Enumerates every ring of `size` legal cells (the philosophers
/// universe of five cells), the exhaustive walk of statement C8.
pub fn all_rings(size: usize) -> Vec<Vec<Cell>> {
    let mut rings = Vec::new();
    let mut cells = vec![Cell::LEGAL_CELLS[0]; size];
    enumerate_rings(&mut cells, 0, &mut rings);
    rings
}

fn enumerate_rings(cells: &mut [Cell], position: usize, rings: &mut Vec<Vec<Cell>>) {
    if position == cells.len() {
        rings.push(cells.to_vec());
        return;
    }
    for cell in Cell::LEGAL_CELLS {
        cells[position] = cell;
        enumerate_rings(cells, position + 1, rings);
    }
}

/// Enumerates every word of `length` keys over `alphabet` keys, the
/// exhaustive walk of statement C8 on the window.
pub fn all_words(length: usize, alphabet: usize) -> Vec<Vec<usize>> {
    let mut words = vec![Vec::new()];
    for _ in 0..length {
        let mut extended = Vec::new();
        for word in &words {
            for key in 0..alphabet {
                let mut next = word.clone();
                next.push(key);
                extended.push(next);
            }
        }
        words = extended;
    }
    words
}

/// The schema of the cell domain (M2-6, issue #18): the five legal
/// cells of the philosophers ring, a bounded domain in the declared
/// order (the key order of the promise automaton).
pub fn cell_schema() -> Schema {
    Schema::atom("cells", 5)
}

/// The ring schema of the corpus states (M2-6, issue #18): `size`
/// positions swept over the cells. Every philosophers ring of `size`
/// cells is a value of this schema - the bounded Map(position, cell)
/// the golden thread walks.
pub fn ring_schema(size: u32) -> Schema {
    Schema::map(Schema::atom("positions", size), cell_schema())
}

/// The pinned tag schema of statement C2 (M2-6, issue #18): three
/// variants of distinct shapes over the same small universe - an
/// atom domain, a bounded map, a bounded set - so the union reads
/// through three different payload decompositions.
pub fn tagged_schema() -> Schema {
    Schema::tag(vec![
        (Label("idle"), Schema::atom("phase", 3)),
        (
            Label("pair"),
            Schema::map(Schema::atom("left", 2), Schema::atom("right", 2)),
        ),
        (Label("watched"), Schema::set(Schema::atom("forks", 2))),
    ])
}

/// The pinned positional sequence schema of statement T5 (M2-6,
/// issue #18): bound 4 over the cell domain (an element universe of
/// five, wider than the bound), compiled by positions - one presence
/// level per position, the end marker a required key.
pub fn positional_sequence() -> Schema {
    Schema::seq(4, cell_schema(), Compilation::Positions)
}

/// The pinned enumerative sequence schema of statement T5 (M2-6,
/// issue #18): the same bound and element universe, compiled by
/// element enumeration - one level per occurrence, the unfolding
/// bounded by the length, not by the universe.
pub fn enumerative_sequence() -> Schema {
    Schema::seq(4, cell_schema(), Compilation::Enumeration)
}

// ---------------------------------------------------------------------------
// The transduction instances (M2-7, issue #19)
// ---------------------------------------------------------------------------

/// The absent edge of a presence level of the map axis: the first
/// spelling of the level, also its designated key (the arena
/// absorbs the absent edge onto the default terminal, restoration by
/// value).
pub const RING_ABSENT: u8 = 0;

/// The present edge of a presence level of the map axis.
pub const RING_PRESENT: u8 = 1;

/// Key algebra of the map axis (M2-7, issue #19): the keys spell
/// themselves, the presence levels hold the two edge spellings, the
/// value levels the five legal cells. The parity must match the
/// levels the axis declares - presence at the even positions, value
/// at the odd ones - or the coverage guard of R-transparent would
/// weigh the wrong universe.
#[derive(Clone)]
pub struct RingKeys;

impl KeyAlgebra for RingKeys {
    type Key = u8;

    fn normal_form(&self, key: &u8) -> u8 {
        *key
    }

    fn cardinality(&self, level: Level) -> u64 {
        if level.0.is_multiple_of(2) {
            2
        } else {
            u64::from(CARDINALITY)
        }
    }

    fn default(&self, _level: Level) -> u8 {
        // The designated key of every level: the absent edge of the
        // presence levels, the thinking-free cell of the value ones -
        // both spell 0, one convention read by the arena.
        0
    }

    /// Ordinal rank of a key (M2-11, issue #23): the presence edges
    /// and the legal cells spell their own rank, inside the
    /// cardinality of their level.
    fn rank(&self, _level: Level, key: &u8) -> Option<u64> {
        Some(u64::from(*key))
    }

    /// Inverse of [`KeyAlgebra::rank`]: the key of an ordinal inside
    /// the cardinality of its level.
    fn unrank(&self, level: Level, rank: u64) -> Option<u8> {
        (rank < self.cardinality(level)).then_some(rank as u8)
    }

    /// Number of swept levels for the class-width derivation (M2-11,
    /// issue #23): one presence/value couple suffices - the widest
    /// cardinality of the axis is the five legal cells of a value
    /// level, and the derived window must cover it. Without this
    /// declaration the derivation would weigh a presence level alone
    /// (cardinality two) and the exact classes would stop at degree
    /// one.
    fn sweep_levels(&self) -> u32 {
        4
    }
}

/// Corpus reading controller of the map axis (M2-7, issue #19): the
/// conventional chain - R-transparent and R-absorb active,
/// restoration by value (the generalized toggle off), no designated
/// group, no fixing seam - over the ring keys.
#[derive(Clone)]
pub struct RingReading {
    /// Key algebra of the map axis.
    pub keys: RingKeys,
}

impl Controller for RingReading {
    type Key = u8;
    type Payload = bool;
    type Argument = ();
    type Keys = RingKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(
            true,
            true,
            false,
            None,
            u64::from(self.keys.default(Level(0))),
            None,
        )
    }

    fn keys(&self) -> &RingKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }
}

/// Option reading controller of the lookup result pool (M2-7, issue
/// #19): the same chain over the reading payloads - `Some(v)` under
/// the value `v`, `None` the default algebra of the missing key (open
/// question 3 of the specification, the absent edge stays
/// collapsable).
pub struct OptionReading {
    /// Key algebra of the map axis.
    pub keys: RingKeys,
}

impl Controller for OptionReading {
    type Key = u8;
    type Payload = Option<u8>;
    type Argument = ();
    type Keys = RingKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(
            true,
            true,
            false,
            None,
            u64::from(self.keys.default(Level(0))),
            None,
        )
    }

    fn keys(&self) -> &RingKeys {
        &self.keys
    }

    fn default_payload(&self) -> Option<u8> {
        None
    }
}

/// The map axis of the ring encoding (M2-7, issue #19): `size`
/// positions, each a presence level at the even position and a value
/// level at the odd one, the value universe the five legal cells -
/// the sweep of the ring schema of M2-6, one level per useful edge:
/// presence, then value.
pub fn ring_axis(size: usize) -> MapAxis<u8> {
    let mut entries = Vec::new();
    for position in 0..size {
        let position = position as u32;
        entries.push(MapKeyAxis {
            presence: Level(2 * position),
            present: RING_PRESENT,
            absent: RING_ABSENT,
            value: Level(2 * position + 1),
            values: Cell::LEGAL_CELLS.map(|cell| cell.as_u64() as u8).to_vec(),
        });
    }
    MapAxis::new(entries)
}

/// The diagram of one total map of the axis (M2-7, issue #19):
/// present at every position, `cells[position]` the value. Built
/// bottom-up, each level one arc, so the pool chain reduces every
/// step; the terminal is the accepted payload.
pub fn map_diagram<P>(pool: &mut P, axis: &MapAxis<u8>, cells: &[u64]) -> NodeId
where
    P: Pool<Key = u8, Payload = bool>,
{
    assert!(cells.len() <= axis.len(), "the map covers at most the axis");
    let mut current = pool.intern(ANCHOR, Form::Terminal(true));
    for index in (0..cells.len()).rev() {
        let entry = axis.entry(index);
        let value = pool.intern(
            ANCHOR,
            Form::Node {
                level: entry.value,
                arcs: [(cells[index] as u8, current)].into_iter().collect(),
            },
        );
        current = pool.intern(
            ANCHOR,
            Form::Node {
                level: entry.presence,
                arcs: [(RING_PRESENT, value)].into_iter().collect(),
            },
        );
    }
    current
}

/// The diagram of one partial map (M2-7, issue #19): the listed
/// positions present with their cells, the listed key explicitly
/// absent, every other position crossed free - the path never
/// mentions its levels, so the reading accepts every spelling there.
/// Built bottom-up like `map_diagram`, the absent key a leaf at its
/// presence level.
pub fn partial_map_diagram<P>(
    pool: &mut P,
    axis: &MapAxis<u8>,
    present: &[(usize, u64)],
    absent_key: usize,
) -> NodeId
where
    P: Pool<Key = u8, Payload = bool>,
{
    assert!(absent_key < axis.len(), "the absent key sits on the axis");
    let cells: BTreeMap<usize, u64> = present.iter().copied().collect();
    let mut current = pool.intern(ANCHOR, Form::Terminal(true));
    for index in (0..axis.len()).rev() {
        let entry = axis.entry(index);
        current = if index == absent_key {
            pool.intern(
                ANCHOR,
                Form::Node {
                    level: entry.presence,
                    arcs: [(RING_ABSENT, current)].into_iter().collect(),
                },
            )
        } else if let Some(cell) = cells.get(&index) {
            let value = pool.intern(
                ANCHOR,
                Form::Node {
                    level: entry.value,
                    arcs: [(*cell as u8, current)].into_iter().collect(),
                },
            );
            pool.intern(
                ANCHOR,
                Form::Node {
                    level: entry.presence,
                    arcs: [(RING_PRESENT, value)].into_iter().collect(),
                },
            )
        } else {
            current
        };
    }
    current
}

/// The corpus diagram (M2-7, issue #19): the merge of the diagram of
/// every ring of the philosophers language of `size` - the states of
/// the golden thread, written once into the pool. The first map lands
/// as itself, every next one merges in; the returned node is the
/// reduced corpus.
pub fn ring_diagram<P, C>(pool: &mut P, controller: &C, axis: &MapAxis<u8>, size: usize) -> NodeId
where
    P: Pool<Key = u8, Payload = bool>,
    C: Controller<Key = u8, Payload = bool>,
{
    let mut corpus: Option<NodeId> = None;
    for state in philosophers::language(size) {
        let cells: Vec<u64> = philosophers::decode(&state)
            .iter()
            .map(|cell| cell.as_u64())
            .collect();
        let diagram = map_diagram(pool, axis, &cells);
        corpus = Some(match corpus {
            None => diagram,
            Some(current) => merge(pool, controller, axis, current, diagram),
        });
    }
    corpus.expect("the language of the golden thread is never empty")
}

/// The functional reading of a diagram (M2-7, issue #19): the payload
/// the assignment reaches, `None` when the path breaks. A level of a
/// key the structure does not hold at that point reads free (the
/// collapsed paths crossed it); the value level of a key the
/// assignment spells absent is present-implied: the path breaks
/// there. The assignment must cover the axis - the walk pins the
/// terminal it reaches.
pub fn walk_reading<P>(
    pool: &P,
    axis: &MapAxis<u8>,
    assignment: &[(usize, Option<u8>)],
    root: NodeId,
) -> Option<P::Payload>
where
    P: Pool<Key = u8>,
{
    let mut node = root;
    for (index, choice) in assignment {
        let entry = axis.entry(*index);
        let form = pool
            .resolve(node)
            .expect("the pool resolves interned nodes");
        let (level, arcs) = match form {
            Form::Terminal(payload) => return Some(payload),
            Form::Node { level, arcs } => (level, arcs),
        };
        if level == entry.presence {
            let edge = if choice.is_some() {
                entry.present
            } else {
                entry.absent
            };
            let target = arcs.get(&edge).copied()?;
            node = match choice {
                None => target,
                Some(choice) => {
                    let child = pool
                        .resolve(target)
                        .expect("the pool resolves interned nodes");
                    match child {
                        Form::Terminal(payload) => return Some(payload),
                        Form::Node { level, arcs } if level == entry.value => {
                            arcs.get(choice).copied()?
                        }
                        Form::Node { .. } => target,
                    }
                }
            };
        } else if level == entry.value {
            let choice = choice.as_ref()?;
            node = arcs.get(choice).copied()?;
        }
        // A level of another key: the structure crossed this key
        // free, every spelling reads.
    }
    match pool
        .resolve(node)
        .expect("the pool resolves interned nodes")
    {
        Form::Terminal(payload) => Some(payload),
        Form::Node { .. } => panic!("the assignment must cover the whole axis"),
    }
}

// ---------------------------------------------------------------------------
// The saturation instance (M2-8, issue #20)
// ---------------------------------------------------------------------------

/// The fingerprint salt of the dining step.
const SEL_DINING: u64 = 0xD171_0000_0000_0000;

/// The thinking-free cell, at the u8 spelling of the arc universe.
const THINK_FREE: u8 = philosophers::Cell::ThinkFree as u8;
/// The hungry-free cell.
const HUNGRY_FREE: u8 = philosophers::Cell::HungryFree as u8;
/// The eating cell.
const EAT_ME: u8 = philosophers::Cell::EatMe as u8;
/// The thinking cell of the previous position (its left fork held).
const THINK_PREV: u8 = philosophers::Cell::ThinkPrevious as u8;
/// The hungry cell of the previous position (its left fork held).
const HUNGRY_PREV: u8 = philosophers::Cell::HungryPrevious as u8;

/// The continuation kinds of the non-local dining events: the fired
/// arc is rewritten at the guarded cell of the neighbouring position
/// (take, release) or of the closing seam (seam-take, seam-release).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ContinuationKind {
    /// The take event: the neighbour must think or be hungry-free.
    Take,
    /// The release event: the fired philosopher stops eating.
    Release,
    /// The closing take of the last philosopher onto the first.
    SeamTake,
    /// The closing release of the last philosopher.
    SeamRelease,
}

/// The dining step (M2-8, issue #20): the golden-thread events as one
/// attributed step transduction over the ring axis. The inherited,
/// synthesized and memory channels are trivial - the five-cell
/// encoding keeps every guard local or one position forward - and the
/// non-local segments compile as continuation rewrites materialized
/// in the pool (specification 7, the poly(w) reading: one local fire
/// at the event level plus one memoized rewrite per touched level),
/// the inherited channel staying read-only. The write-mode inherited
/// channel the specification sketches would make the in-place kernel
/// re-fire the pending nodes of its post-order walk into half-event
/// images; the compiled rewrite keeps the kernel sound.
#[derive(Clone)]
pub struct DiningStep {
    size: usize,
    axis: MapAxis<u8>,
    controller: RingReading,
    forward_memo: HashMap<(ContinuationKind, NodeId, usize), NodeId>,
    seam_memo: HashMap<(ContinuationKind, NodeId), NodeId>,
}

impl DiningStep {
    /// The dining step over the ring of `size` philosophers.
    pub fn new(size: usize) -> Self {
        DiningStep {
            size,
            axis: ring_axis(size),
            controller: RingReading { keys: RingKeys },
            forward_memo: HashMap::new(),
            seam_memo: HashMap::new(),
        }
    }

    /// The dead continuation: the terminal of the default payload,
    /// found by interning - the arena already holds it, and the
    /// interning is idempotent.
    fn dead<P: Pool<Key = u8, Payload = bool>>(&self, pool: &mut P) -> NodeId {
        pool.intern(ANCHOR, Form::Terminal(self.controller.default_payload()))
    }

    /// The raw arcs of an input node, empty on a terminal: the events
    /// read the original spelling of the corpus, not the image the
    /// pass built below.
    fn raw_arcs<P: Pool<Key = u8, Payload = bool>>(
        &self,
        pool: &P,
        node: NodeId,
    ) -> BTreeMap<u8, NodeId> {
        match pool
            .resolve(node)
            .expect("the pool resolves interned nodes")
        {
            Form::Node { arcs, .. } => arcs.iter().map(|(key, target)| (*key, *target)).collect(),
            Form::Terminal(_) => BTreeMap::new(),
        }
    }

    /// Chains one image arc into the outputs, merging on collision.
    fn merge_in<P: Pool<Key = u8, Payload = bool>>(
        &mut self,
        pool: &mut P,
        outputs: &mut BTreeMap<u8, NodeId>,
        key: u8,
        node: NodeId,
    ) {
        match outputs.get(&key).copied() {
            Some(previous) => {
                let joined = merge(pool, &self.controller, &self.axis, previous, node);
                outputs.insert(key, joined);
            }
            None => {
                outputs.insert(key, node);
            }
        }
    }

    /// The continuation of a fired arc, rewritten at the value level
    /// of the target position: the guarded cells renamed, the deeper
    /// continuation kept as it stands.
    fn forward<P: Pool<Key = u8, Payload = bool>>(
        &mut self,
        pool: &mut P,
        node: NodeId,
        target: usize,
        kind: ContinuationKind,
    ) -> NodeId {
        let memo_key = (kind, node, target);
        if let Some(result) = self.forward_memo.get(&memo_key) {
            return *result;
        }
        let result = self.forward_uncached(pool, node, target, kind);
        self.forward_memo.insert(memo_key, result);
        result
    }

    /// The uncached forward rewrite over the expected shapes: a
    /// presence node of the target position descends through the
    /// present edge (the corpus is total, the absent words die), a
    /// value node renames its guarded cells, a free tail expands to
    /// the guarded cells (T-EXPAND), a dead continuation stays dead.
    fn forward_uncached<P: Pool<Key = u8, Payload = bool>>(
        &mut self,
        pool: &mut P,
        node: NodeId,
        target: usize,
        kind: ContinuationKind,
    ) -> NodeId {
        let (presence, present, value) = {
            let entry = self.axis.entry(target);
            (entry.presence, entry.present, entry.value)
        };
        let form = pool
            .resolve(node)
            .expect("the pool resolves interned nodes");
        match form {
            Form::Terminal(payload) => {
                if !payload {
                    return self.dead(pool);
                }
                self.expand_presence(pool, node, target, kind)
            }
            Form::Node { level, arcs } if level == presence => {
                let Some(&child) = arcs.get(&present) else {
                    return self.dead(pool);
                };
                let processed = match pool
                    .resolve(child)
                    .expect("the pool resolves interned nodes")
                {
                    Form::Node { level, .. } if level == value => {
                        self.forward_value_node(pool, child, value, kind)
                    }
                    _ => self.expand_value(pool, child, value, kind),
                };
                let rewritten = [(present, processed)].into_iter().collect();
                pool.intern(
                    ANCHOR,
                    Form::Node {
                        level: presence,
                        arcs: rewritten,
                    },
                )
            }
            Form::Node { level, .. } if level == value => {
                self.forward_value_node(pool, node, value, kind)
            }
            Form::Node { level, .. } if level > value => {
                self.expand_presence(pool, node, target, kind)
            }
            Form::Node { level, .. } => {
                panic!("the corpus is total: levels increase along the paths, {level:?}")
            }
        }
    }

    /// The rename of a value node: the guarded cells of the event's
    /// guard keep their continuations under the post-event spellings,
    /// everything else drops (the guard failed there).
    fn forward_value_node<P: Pool<Key = u8, Payload = bool>>(
        &mut self,
        pool: &mut P,
        node: NodeId,
        level: Level,
        kind: ContinuationKind,
    ) -> NodeId {
        let Form::Node { arcs, .. } = pool
            .resolve(node)
            .expect("the pool resolves interned nodes")
        else {
            panic!("the caller resolved the node to a value node");
        };
        let mut keep = BTreeMap::new();
        match kind {
            ContinuationKind::Take => {
                if let Some(&child) = arcs.get(&THINK_FREE) {
                    keep.insert(THINK_PREV, child);
                }
                if let Some(&child) = arcs.get(&HUNGRY_FREE) {
                    keep.insert(HUNGRY_PREV, child);
                }
            }
            _ => {
                if let Some(&child) = arcs.get(&THINK_PREV) {
                    keep.insert(THINK_FREE, child);
                }
                if let Some(&child) = arcs.get(&HUNGRY_PREV) {
                    keep.insert(HUNGRY_FREE, child);
                }
            }
        }
        if keep.is_empty() {
            return self.dead(pool);
        }
        pool.intern(
            ANCHOR,
            Form::Node {
                level,
                arcs: keep.into(),
            },
        )
    }

    /// The free-tail expansion (T-EXPAND): the continuation that
    /// crossed the target position free reads every guarded cell.
    fn expand_value<P: Pool<Key = u8, Payload = bool>>(
        &mut self,
        pool: &mut P,
        tail: NodeId,
        level: Level,
        kind: ContinuationKind,
    ) -> NodeId {
        let cells: [u8; 2] = match kind {
            ContinuationKind::Take => [THINK_PREV, HUNGRY_PREV],
            _ => [THINK_FREE, HUNGRY_FREE],
        };
        let arcs = [(cells[0], tail), (cells[1], tail)].into_iter().collect();
        pool.intern(ANCHOR, Form::Node { level, arcs })
    }

    /// The expansion of a free tail over a whole position: the
    /// present edge under the expanded value node, the absent words
    /// of the corpus die with the guard.
    fn expand_presence<P: Pool<Key = u8, Payload = bool>>(
        &mut self,
        pool: &mut P,
        tail: NodeId,
        target: usize,
        kind: ContinuationKind,
    ) -> NodeId {
        let (presence, present, value) = {
            let entry = self.axis.entry(target);
            (entry.presence, entry.present, entry.value)
        };
        let processed = self.expand_value(pool, tail, value, kind);
        let arcs = [(present, processed)].into_iter().collect();
        pool.intern(
            ANCHOR,
            Form::Node {
                level: presence,
                arcs,
            },
        )
    }

    /// The continuation below position zero: the identity through the
    /// middle positions, the closing rewrite at the value level of the
    /// last position - the ring seam, one memoized walk per fired
    /// node.
    fn seam<P: Pool<Key = u8, Payload = bool>>(
        &mut self,
        pool: &mut P,
        node: NodeId,
        kind: ContinuationKind,
    ) -> NodeId {
        let memo_key = (kind, node);
        if let Some(result) = self.seam_memo.get(&memo_key) {
            return *result;
        }
        let result = self.seam_uncached(pool, node, kind);
        self.seam_memo.insert(memo_key, result);
        result
    }

    /// The uncached seam walk over the expected shapes.
    fn seam_uncached<P: Pool<Key = u8, Payload = bool>>(
        &mut self,
        pool: &mut P,
        node: NodeId,
        kind: ContinuationKind,
    ) -> NodeId {
        let last = Level(2 * (self.size as u32 - 1) + 1);
        let form = pool
            .resolve(node)
            .expect("the pool resolves interned nodes");
        match form {
            Form::Terminal(payload) => {
                if !payload {
                    // The dead continuation stays dead: the node is
                    // the terminal of the default payload already.
                    node
                } else {
                    panic!("the corpus is total: the seam continuation is never free")
                }
            }
            Form::Node { level, arcs } if level == last => {
                let mut keep = BTreeMap::new();
                match kind {
                    ContinuationKind::SeamTake => {
                        if let Some(&child) = arcs.get(&HUNGRY_FREE) {
                            keep.insert(EAT_ME, child);
                        }
                    }
                    _ => {
                        if let Some(&child) = arcs.get(&EAT_ME) {
                            keep.insert(THINK_FREE, child);
                        }
                    }
                }
                pool.intern(
                    ANCHOR,
                    Form::Node {
                        level: last,
                        arcs: keep.into(),
                    },
                )
            }
            Form::Node { level, arcs } => {
                let mut rebuilt = BTreeMap::new();
                for (key, child) in arcs {
                    let rewritten = self.seam(pool, child, kind);
                    rebuilt.insert(key, rewritten);
                }
                pool.intern(
                    ANCHOR,
                    Form::Node {
                        level,
                        arcs: rebuilt.into(),
                    },
                )
            }
        }
    }
}

impl StepTransduction for DiningStep {
    type Key = u8;
    type Payload = bool;
    type H = ();
    type S = ();
    type M = ();

    fn fingerprint(&self) -> u64 {
        SEL_DINING ^ u64::try_from(self.size).expect("the ring size fits a u64")
    }

    fn h0(&self) {}

    fn phi_disp(&self, _level: Level, _h: &(), _key: &u8) {}

    fn phi_aggr(&self, _level: Level, _h: &(), _arcs: &BTreeMap<u8, (Option<Level>, ())>) {}

    fn psi<P: Pool<Key = u8, Payload = bool>>(
        &self,
        pool: &mut P,
        payload: &bool,
        _h: &(),
    ) -> (NodeId, ()) {
        (pool.intern(ANCHOR, Form::Terminal(*payload)), ())
    }

    /// The local firing at a value level of the ring axis: the hungry
    /// event renames its own cell, the take and release events fire
    /// one position forward through the continuation rewrite, the
    /// seam events fire around the ring through the seam rewrite -
    /// every image arc chains through the declared merge, so the
    /// saturation accumulates the reachable space round by round.
    fn phi_out<P: Pool<Key = u8, Payload = bool>>(
        &mut self,
        pool: &mut P,
        ctx: PhiOutContext<'_, Self>,
    ) -> (NodeId, EffectMemory<()>) {
        let level = ctx.level;
        let mut outputs: BTreeMap<u8, NodeId> = ctx
            .arcs
            .iter()
            .map(|(key, (node, _))| (*key, *node))
            .collect();
        if let Some((index, true)) = self.axis.position(&level) {
            for (value, child) in self.raw_arcs(pool, ctx.input) {
                if value == THINK_FREE || value == THINK_PREV {
                    let hungry = value + 1;
                    self.merge_in(pool, &mut outputs, hungry, child);
                }
                if index < self.size - 1 {
                    if value == HUNGRY_FREE {
                        let image = self.forward(pool, child, index + 1, ContinuationKind::Take);
                        self.merge_in(pool, &mut outputs, EAT_ME, image);
                    }
                    if value == EAT_ME {
                        let image = self.forward(pool, child, index + 1, ContinuationKind::Release);
                        self.merge_in(pool, &mut outputs, THINK_FREE, image);
                    }
                }
                if index == 0 {
                    if value == THINK_FREE || value == HUNGRY_FREE {
                        let image = self.seam(pool, child, ContinuationKind::SeamTake);
                        self.merge_in(pool, &mut outputs, value + 3, image);
                    }
                    if value == THINK_PREV || value == HUNGRY_PREV {
                        let image = self.seam(pool, child, ContinuationKind::SeamRelease);
                        self.merge_in(pool, &mut outputs, value - 3, image);
                    }
                }
            }
        }
        let node = pool.intern(
            ANCHOR,
            Form::Node {
                level,
                arcs: outputs.into(),
            },
        );
        (node, EffectMemory::new())
    }
}

/// Key algebra of the window cells (M2-12, issue #24): the three cell
/// states of the second golden thread - in-flight, acknowledged,
/// free - a positional universe of cardinality three per level, the
/// free cell the designated default (ahead of the send frontier,
/// free). The keys spell their own rank inside the cardinality
/// (M2-11, issue #23).
pub struct WindowKeys;

impl KeyAlgebra for WindowKeys {
    type Key = u64;

    fn normal_form(&self, key: &u64) -> u64 {
        *key
    }

    fn cardinality(&self, _level: Level) -> u64 {
        3
    }

    fn default(&self, _level: Level) -> u64 {
        FREE
    }

    /// Ordinal rank of a cell (M2-11, issue #23): the three states
    /// spell their own rank.
    fn rank(&self, _level: Level, key: &u64) -> Option<u64> {
        Some(*key)
    }

    /// Inverse of [`KeyAlgebra::rank`]: the cell of an ordinal inside
    /// the cardinality.
    fn unrank(&self, _level: Level, rank: u64) -> Option<u64> {
        (rank < 3).then_some(rank)
    }
}

/// The window reading controller (M2-12, issue #24): the generalized
/// default active - R-absorb by target, every edge to the reject
/// terminal disappears whatever its label (D-abs, the designation
/// is the free cell) - under R-transparent (the horizon merge,
/// D-trans), no designated group, no fixing seam. The flat window
/// diagram over the real pool reads the language through both.
pub struct WindowReading {
    /// Key algebra of the window cells.
    pub keys: WindowKeys,
}

impl Controller for WindowReading {
    type Key = u64;
    type Payload = bool;
    type Argument = ();
    type Keys = WindowKeys;

    fn fingerprint(&self) -> Fingerprint {
        Fingerprint::compose(true, true, true, None, self.keys.default(Level(0)), None)
    }

    fn keys(&self) -> &WindowKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }
}

/// A fresh window arena over the window reading.
pub fn window_arena() -> Arena<WindowReading> {
    Arena::new(
        ControllerId(0),
        WindowReading { keys: WindowKeys },
        Box::new(NoOperationObserver),
    )
}

/// The non-terminal forms of the window reading (the second golden
/// thread, section 4): the sent prefix and the free run - plus the
/// two terminals, the four forms read every (window, base).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowForm {
    /// The (in-flight|acknowledged) prefix: both sent spellings keep
    /// the form.
    Sent,
    /// The free run: only the free cell stays, the sent spellings
    /// read the reject terminal (the D-absorbed edges).
    FreeRun,
}

/// The relative reading of one window (M2-12, issue #24): the four
/// forms read every base - the ISN lives on the input arc as the
/// argument, the horizon bounds the unfolding, the forms never move
/// (the anchored verdict table of the November 10 simulation: the
/// folded presentation, the pool stays on its flat seam).
pub struct RelativeWindow {
    /// The base sequence number (the ISN), carried by the input arc.
    pub base: i64,
    /// The window width (the horizon fragment of the composite
    /// anchor).
    pub horizon: i64,
}

impl RelativeWindow {
    /// The reading of a window of `horizon` cells at base `base`.
    pub fn new(base: i64, horizon: i64) -> Self {
        RelativeWindow { base, horizon }
    }

    /// The input arc of the reading: the ISN next to the root
    /// handle. The walk never resolves the handle - the reading is
    /// pool-less (the flat pool lane resolves real handles), it pins
    /// the arc shape the pool stores: two readings differing in
    /// their entry are two readings even over the same forms.
    pub fn input(&self) -> InputArc<i64> {
        let handle = Handle {
            controller: ControllerId(0),
            anchor: Anchor(0),
            node: NodeId(0),
        };
        InputArc::new(self.base, handle)
    }

    /// The composite anchor of the reading: the base fragment carries
    /// the ISN, the horizon fragment bounds the unfolding.
    pub fn anchor(&self) -> CompositeAnchor {
        CompositeAnchor::new()
            .with(Fragment::new("base"), self.base)
            .with(Fragment::new("horizon"), self.horizon)
    }

    /// The slide carried by the incoming arc: the reading of the same
    /// forms at the next base - the argument composes, the forms
    /// never move.
    pub fn slid(&self) -> RelativeWindow {
        let group = RelativeShiftGroup;
        let edge = self
            .input()
            .compose(&group, &InputArc::new(1, self.input().handle));
        RelativeWindow::new(edge.argument, self.horizon)
    }

    /// The verdict of the reading on `word` (the cells of one window,
    /// relative - the min = 0 section): the (form, argument) walk.
    /// The forms never see the base; the absolute sequence number of
    /// each position reads through the group; the sent spellings keep
    /// the prefix form, the free cell opens the free run, a sent
    /// spelling inside the run reads the reject terminal (the
    /// D-absorbed edge); at the horizon both legal ends accept (the
    /// D-trans merge).
    pub fn verdict(&self, word: &[u64]) -> bool {
        let group = RelativeShiftGroup;
        let input = self.input();
        let anchor = self.anchor();
        // The horizon fragment bounds the unfolding: the word covers
        // exactly the window.
        let horizon = anchor.shift(&Fragment::new("horizon"));
        assert_eq!(word.len() as i64, horizon, "the word covers the window");
        let mut form = WindowForm::Sent;
        for (index, cell) in word.iter().enumerate() {
            // The reading through the group: the absolute sequence
            // number of the relative position, the ISN on the arc;
            // the relative anchor agrees inside the u32 window bound.
            let absolute = input.read_key(&group, &(index as u64));
            let position = AnchorRelative::new(0)
                .shifted(input.argument)
                .shifted(index as i64);
            assert_eq!(position.to_anchor().0 as u64, absolute);
            form = match (form, *cell) {
                (WindowForm::Sent, cell) if cell == IN_FLIGHT => WindowForm::Sent,
                (WindowForm::Sent, cell) if cell == ACKNOWLEDGED => WindowForm::Sent,
                (WindowForm::Sent, cell) if cell == FREE => WindowForm::FreeRun,
                (WindowForm::FreeRun, cell) if cell == FREE => WindowForm::FreeRun,
                _ => return false,
            };
        }
        // The horizon: the walk consumed the whole word, both legal
        // ends accept.
        true
    }
}

/// The flat window diagram (M2-12, issue #24): the language predicate
/// of the window document built bottom-up over the real pool - the
/// sent prefix and the free run at every level, the horizon
/// unanimous and covered collapsing into the accept terminal
/// (D-trans, the merge of the two legal ends), the reject edges of
/// the free run absorbed by the generalized default (D-abs). The pool
/// grows 2k while the four relative forms read every (window, base):
/// the tension is the statement C8.
pub fn window_diagram(pool: &mut Arena<WindowReading>, window: usize) -> NodeId {
    assert!(window >= 1, "the window covers at least one cell");
    let accept = pool.create(&(), ANCHOR, Form::Terminal(true)).0.node;
    window_node_at(pool, window, 0, WindowForm::Sent, accept)
}

/// One level of the flat diagram: the form `state` at `level` of a
/// window of `window` cells, the horizon at `window - 1`.
fn window_node_at(
    pool: &mut Arena<WindowReading>,
    window: usize,
    level: usize,
    state: WindowForm,
    accept: NodeId,
) -> NodeId {
    let arcs: BTreeMap<u64, NodeId> = if level + 1 == window {
        // The horizon: the sent form is unanimous and covered, it
        // collapses into the accept terminal (D-trans); the free run
        // keeps its free edge only - the reject edges read as the
        // default terminal on the walk, and the two-plane pool stores
        // arcs verbatim, so the absorption (D-abs) is explicit here.
        match state {
            WindowForm::Sent => vec![(IN_FLIGHT, accept), (ACKNOWLEDGED, accept), (FREE, accept)],
            WindowForm::FreeRun => vec![(FREE, accept)],
        }
        .into_iter()
        .collect()
    } else {
        match state {
            WindowForm::Sent => [
                (
                    IN_FLIGHT,
                    window_node_at(pool, window, level + 1, WindowForm::Sent, accept),
                ),
                (
                    ACKNOWLEDGED,
                    window_node_at(pool, window, level + 1, WindowForm::Sent, accept),
                ),
                (
                    FREE,
                    window_node_at(pool, window, level + 1, WindowForm::FreeRun, accept),
                ),
            ]
            .into_iter()
            .collect(),
            // The free run keeps its free edge only: the reject
            // edges read as the default terminal on the walk (D-abs).
            WindowForm::FreeRun => [(
                FREE,
                window_node_at(pool, window, level + 1, WindowForm::FreeRun, accept),
            )]
            .into_iter()
            .collect(),
        }
    };
    let form = Form::Node {
        level: Level(level as u32),
        arcs: arcs.into_iter().collect(),
    };
    pool.create(&(), ANCHOR, form).0.node
}

/// The verdict of the flat pool diagram on `word`: the walk from the
/// root, one arc per cell, the missing edge reading the reject
/// terminal (the default), the accept terminal reached early
/// covering its free suffix (only the unanimous prefixes of the
/// horizon ever land there, every suffix legal).
pub fn pool_verdict(pool: &Arena<WindowReading>, root: NodeId, word: &[u64]) -> bool {
    let mut current = root;
    for cell in word {
        match pool.resolve(current) {
            Ok(Form::Terminal(payload)) => return payload,
            Ok(Form::Node { arcs, .. }) => {
                current = arcs
                    .get(cell)
                    .copied()
                    .unwrap_or_else(|| pool.default_terminal());
            }
            Err(error) => panic!("the walk stays inside the pool: {error}"),
        }
    }
    match pool.resolve(current) {
        Ok(Form::Terminal(payload)) => payload,
        Ok(Form::Node { .. }) => panic!("the walk must land on a terminal"),
        Err(error) => panic!("the walk stays inside the pool: {error}"),
    }
}

/// The weighted count fold over the flat diagram (statement A6, the
/// pool lane): the accept terminal reached with `remaining` cells
/// unread covers 3^remaining words (only unanimous prefixes land
/// there, every suffix legal), the reject terminal none, a node sums
/// its explicit arcs - the missing edges read the reject terminal and
/// weigh zero.
pub fn window_weight(
    pool: &Arena<WindowReading>,
    node: NodeId,
    remaining: u32,
    memo: &mut HashMap<(NodeId, u32), u64>,
) -> u64 {
    if let Some(cached) = memo.get(&(node, remaining)) {
        return *cached;
    }
    let weight = match pool.resolve(node) {
        Ok(Form::Terminal(payload)) => {
            if payload {
                3u64.pow(remaining)
            } else {
                0
            }
        }
        Ok(Form::Node { arcs, .. }) => arcs
            .iter()
            .map(|(_, target)| window_weight(pool, *target, remaining.saturating_sub(1), memo))
            .sum(),
        Err(error) => panic!("the fold stays inside the pool: {error}"),
    };
    memo.insert((node, remaining), weight);
    weight
}
