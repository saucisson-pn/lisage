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
//! The module is linked into several test targets, each using a
//! different subset, so the dead-code lint would fire on the unused
//! subset per target: the allow is the standard shape for a shared
//! test module, not a weakened check.

// Each test target compiles the items it uses and not the others.
#![allow(dead_code)]

use std::collections::BTreeMap;

use lisage_bench::philosophers::Cell;
use lisage_core::interface::CycleGroup;
use lisage_core::interface::KeyAlgebra;
use lisage_core::interface::Level;
use lisage_core::interface::NodeId;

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

    fn invert(&self, argument: &i64) -> Option<i64> {
        Some(-argument)
    }

    fn section_arcs(&self, argument: &i64, arcs: &BTreeMap<u8, NodeId>) -> BTreeMap<u8, NodeId> {
        arcs.iter()
            .map(|(key, target)| (self.apply(argument, key), *target))
            .collect()
    }
}

/// The two-element group of the universe (Z_2, the complemented
/// encoding of the bestiary): the action mirrors the key around the
/// universe, the composition is the exclusive or.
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

    fn invert(&self, argument: &bool) -> Option<bool> {
        Some(*argument)
    }

    fn section_arcs(&self, argument: &bool, arcs: &BTreeMap<u8, NodeId>) -> BTreeMap<u8, NodeId> {
        arcs.iter()
            .map(|(key, target)| (self.apply(argument, key), *target))
            .collect()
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
