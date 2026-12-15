//! The workshop instantiated on the golden threads (M2-14, issue
//! #26): the didactic bench runs the two scenarios of the rebuild
//! through the real pool and measures the triptych. The ring scenario
//! reads the well-typedness function over the full cube of the five
//! legal cells - the forms kept per replica are bounded, eight per
//! philosopher plus the boundary constant, while the paths grow as
//! the cube 5^n: statement C8, the measured pool-side half. The
//! window scenario reads the language function over the cube of the
//! three cell states - four forms per slot. Every pin was simulated
//! first (the project convention, the independent Python replay of
//! the chain): the counts here are the transcription. The rotation
//! of the circular ring keeps the triptych (its own symmetry), the
//! rotation of the non-circular window moves it (the order parameter
//! executes), the reflection keeps both (the mirror ratio is the
//! scenarios' own symmetry, not the left-handed 1.2887 state ratio
//! of a6), and the switches bite: the collapse toggle grows the
//! corpus, the default toggle is subsumed by the transparent's
//! default-target rule at collapse on (the measured subsumption,
//! disclosed) and executes on the raw corpus at collapse off. The
//! constant charges anchor the reading: always-reject collapses to
//! the default terminal alone, always-accept keeps the presence
//! column - a mis-wired arc would move both.

use lisage_bench::philosophers::{Cell, is_well_typed};
use lisage_bench::window::{ACKNOWLEDGED, FREE, IN_FLIGHT};
use lisage_core::relative::{CompositeAnchor, Fragment};
use lisage_core::workshop::{WorkshopCharge, WorkshopRequest, run};

/// Name of the anchor fragment carrying the horizon.
const HORIZON: &str = "horizon";

/// Name of the anchor fragment carrying the base (the rotation).
const BASE: &str = "base";

/// A natural request over `horizon` positions: the identity order,
/// both switches active, the anchor carrying the horizon alone.
fn natural(horizon: usize) -> WorkshopRequest {
    WorkshopRequest {
        order: (0..horizon as u32).collect(),
        collapse: true,
        default: true,
        anchor: CompositeAnchor::new().with(Fragment::new(HORIZON), horizon as i64),
    }
}

/// The reversed order of the same horizon: the same function under
/// the mirror reading.
fn reflected(horizon: usize) -> Vec<u32> {
    (0..horizon as u32).rev().collect()
}

/// The ring verdict: the well-typedness of the golden thread section 3
/// over the five legal cells (the M2-7 well-typedness, read on the
/// workshop's own universe spellings).
fn ring_verdict(cells: &[u8]) -> bool {
    let word: Vec<Cell> = cells
        .iter()
        .map(|cell| Cell::LEGAL_CELLS[*cell as usize])
        .collect();
    is_well_typed(&word)
}

/// The ring charge: the five legal cells, the thinking-free cell
/// first (the declared order designates the default, the M2-7
/// convention).
fn ring_charge(values: &[u8]) -> WorkshopCharge<'_> {
    WorkshopCharge {
        values,
        verdict: &ring_verdict,
    }
}

/// The window charge: the language of the golden thread section 4 -
/// (in-flight | acknowledged)^j free^(k - j) - over the three cell
/// states, the free cell first (the declared order designates the
/// default, the M2-12 convention).
fn window_charge(values: &[u8]) -> WorkshopCharge<'_> {
    WorkshopCharge {
        values,
        verdict: &in_language,
    }
}

/// The window language membership: no sent cell after a free one.
fn in_language(cells: &[u8]) -> bool {
    let mut free_seen = false;
    for cell in cells {
        if free_seen && *cell != FREE as u8 {
            return false;
        }
        if *cell == FREE as u8 {
            free_seen = true;
        }
    }
    true
}

/// The ring corpus: the forms kept per replica are bounded - eight
/// per philosopher plus the boundary constant - while the paths grow
/// as the cube 5^n (statement C8, the measured pool-side half of the
/// workshop, M2-14, issue #26). The telemetry pins the unique table:
/// the hits grow with the cube, the creations with the pool load of
/// the word-by-word union.
#[test]
fn test_ring_the_forms_kept_per_replica_are_bounded() {
    let values: Vec<u8> = Cell::LEGAL_CELLS.iter().map(|cell| *cell as u8).collect();
    let charge = ring_charge(&values);
    // Simulated first: (shared, paths, unfolded, hits, creations).
    let pins: [(usize, [u64; 5]); 4] = [
        (3, [15, 125, 311, 70, 136]),
        (4, [23, 625, 1561, 374, 416]),
        (5, [31, 3125, 7811, 1566, 1176]),
        (6, [39, 15625, 39061, 5878, 3280]),
    ];
    let mut previous_shared = 0;
    for (size, pin) in pins {
        let report = run(&natural(size), &charge).unwrap();
        assert_eq!(
            (
                report.shared,
                report.paths,
                report.unfolded,
                report.hits,
                report.creations
            ),
            (pin[0], pin[1], pin[2], pin[3], pin[4]),
            "the ring corpus at n = {size}"
        );
        assert_eq!(
            report.shared - previous_shared,
            if size == 3 { 15 } else { 8 },
            "the core of N replicas costs eight forms per replica at n = {size}"
        );
        previous_shared = report.shared;
        assert!(
            report.shared <= report.unfolded,
            "the panel invariant at n = {size}"
        );
    }
}

/// The ring is circular: the rotation of the reading order (the base
/// fragment of the anchor) keeps the triptych at every base - the
/// rotated function is the same function.
#[test]
fn test_ring_the_rotation_keeps_the_triptych() {
    let values: Vec<u8> = Cell::LEGAL_CELLS.iter().map(|cell| *cell as u8).collect();
    let charge = ring_charge(&values);
    for size in [3usize, 4, 5, 6] {
        let natural = run(&natural(size), &charge).unwrap();
        for base in [1i64, 2] {
            let request = WorkshopRequest {
                order: (0..size as u32).collect(),
                collapse: true,
                default: true,
                anchor: CompositeAnchor::new()
                    .with(Fragment::new(HORIZON), size as i64)
                    .with(Fragment::new(BASE), base),
            };
            let rotated = run(&request, &charge).unwrap();
            assert_eq!(
                (rotated.shared, rotated.paths, rotated.unfolded),
                (natural.shared, natural.paths, natural.unfolded),
                "the circular ring at n = {size}, base = {base}"
            );
        }
    }
}

/// The mirror reading of the ring keeps the triptych: the mirror
/// ratio of the workshop is the scenario's own symmetry (one), not
/// the left-handed 1.2887 state ratio of a6 - that one stays the
/// state-side measurement of the recurrence lane.
#[test]
fn test_ring_the_reflection_keeps_the_triptych() {
    let values: Vec<u8> = Cell::LEGAL_CELLS.iter().map(|cell| *cell as u8).collect();
    let charge = ring_charge(&values);
    for size in [3usize, 4, 5, 6] {
        let mut request = natural(size);
        request.order = reflected(size);
        let mirrored = run(&request, &charge).unwrap();
        let natural = run(&natural(size), &charge).unwrap();
        assert_eq!(
            (mirrored.shared, mirrored.paths, mirrored.unfolded),
            (natural.shared, natural.paths, natural.unfolded),
            "the mirror reading at n = {size}"
        );
    }
}

/// The collapse switch executes: the transparent off keeps the
/// unanimous covered forms, the corpus grows by twice the horizon
/// minus three at the pinned range (measured on the real pool:
/// 18, 28, 38, 48).
#[test]
fn test_ring_the_collapse_switch_grows_the_corpus() {
    let values: Vec<u8> = Cell::LEGAL_CELLS.iter().map(|cell| *cell as u8).collect();
    let charge = ring_charge(&values);
    let pins = [(3usize, 18u64), (4, 28), (5, 38), (6, 48)];
    for (size, shared) in pins {
        let mut request = natural(size);
        request.collapse = false;
        let report = run(&request, &charge).unwrap();
        assert_eq!(report.shared, shared, "the raw ring corpus at n = {size}");
        assert!(report.shared > run(&natural(size), &charge).unwrap().shared);
    }
}

/// The default switch is subsumed at collapse on: a fully doomed
/// chain collapses to the reject terminal through the transparent's
/// default-target rule before any absorbed spelling could differ, so
/// the whole report stays identical on the golden corpora - the
/// measured subsumption, disclosed in the issue report. The switch
/// still gates the chain (it executes on the raw corpus, next test).
#[test]
fn test_ring_the_default_toggle_is_subsumed_at_collapse_on() {
    let values: Vec<u8> = Cell::LEGAL_CELLS.iter().map(|cell| *cell as u8).collect();
    let charge = ring_charge(&values);
    let active = run(&natural(3), &charge).unwrap();
    let mut request = natural(3);
    request.default = false;
    let inactive = run(&request, &charge).unwrap();
    assert_eq!(inactive, active, "the subsumption at n = 3");
}

/// The default switch executes at collapse off: the raw corpus keeps
/// the absorbed spellings, the pool telemetry moves (the shared
/// count stays - the spelling differs, the size does not).
#[test]
fn test_ring_the_default_toggle_executes_at_collapse_off() {
    let values: Vec<u8> = Cell::LEGAL_CELLS.iter().map(|cell| *cell as u8).collect();
    let charge = ring_charge(&values);
    let mut request = natural(3);
    request.collapse = false;
    let default_on = run(&request, &charge).unwrap();
    request.default = false;
    let default_off = run(&request, &charge).unwrap();
    assert_eq!(default_on.shared, 18);
    assert_eq!(
        default_off.shared, 18,
        "the raw corpus size is the toggle's own"
    );
    assert_eq!(default_on.creations, 758);
    assert_eq!(default_on.hits, 682);
    assert_eq!(
        default_off.creations, 762,
        "the absorbed spellings land differently"
    );
    assert_eq!(default_off.hits, 678);
}

/// The window corpus: the language function over the cube of the
/// three cell states keeps four forms per slot plus the boundary -
/// the pin of the simulation (2, 6, 10, 14, 18) - while the paths
/// grow as the cube 3^k and the unfolded tree as its trie.
#[test]
fn test_window_the_language_function_pins_the_triptych() {
    let values: Vec<u8> = [FREE, IN_FLIGHT, ACKNOWLEDGED]
        .map(|cell| cell as u8)
        .to_vec();
    let charge = window_charge(&values);
    // Simulated first: (shared, paths, unfolded, hits, creations).
    let pins: [(usize, [u64; 5]); 5] = [
        (1, [2, 3, 7, 0, 11]),
        (2, [6, 9, 25, 11, 37]),
        (3, [10, 27, 79, 61, 95]),
        (4, [14, 81, 241, 221, 217]),
        (5, [18, 243, 727, 665, 467]),
    ];
    let mut previous_shared = 0;
    for (size, pin) in pins {
        let report = run(&natural(size), &charge).unwrap();
        assert_eq!(
            (
                report.shared,
                report.paths,
                report.unfolded,
                report.hits,
                report.creations
            ),
            (pin[0], pin[1], pin[2], pin[3], pin[4]),
            "the window corpus at k = {size}"
        );
        assert_eq!(
            report.shared - previous_shared,
            if size == 1 { 2 } else { 4 },
            "the window keeps four forms per slot at k = {size}"
        );
        previous_shared = report.shared;
        assert!(
            report.shared <= report.unfolded,
            "the panel invariant at k = {size}"
        );
    }
}

/// The window is not circular: the rotation of the reading order moves
/// the triptych - the order parameter executes, measurably. The
/// pins: k = 3 reads 9 at base 1 and 12 at base 2 (10 natural); k = 4
/// and k = 5 read 15 and 21 at both bases (14 and 18 natural).
#[test]
fn test_window_the_rotation_moves_the_triptych() {
    let values: Vec<u8> = [FREE, IN_FLIGHT, ACKNOWLEDGED]
        .map(|cell| cell as u8)
        .to_vec();
    let charge = window_charge(&values);
    let pins: [(usize, [u64; 3]); 3] = [(3, [10, 9, 12]), (4, [14, 15, 15]), (5, [18, 21, 21])];
    for (size, [natural_shared, base_one, base_two]) in pins {
        let natural = run(&natural(size), &charge).unwrap();
        assert_eq!(
            natural.shared, natural_shared,
            "the natural window at k = {size}"
        );
        for (base, expected) in [(1i64, base_one), (2, base_two)] {
            let request = WorkshopRequest {
                order: (0..size as u32).collect(),
                collapse: true,
                default: true,
                anchor: CompositeAnchor::new()
                    .with(Fragment::new(HORIZON), size as i64)
                    .with(Fragment::new(BASE), base),
            };
            let rotated = run(&request, &charge).unwrap();
            assert_eq!(
                rotated.shared, expected,
                "the rotated window at k = {size}, base = {base}"
            );
            assert_eq!(
                rotated.paths, natural.paths,
                "the paths are the cube, whatever the order"
            );
        }
    }
}

/// The mirror reading of the window keeps the triptych: the language
/// read backwards is the mirror state machine, the same two states.
#[test]
fn test_window_the_reflection_keeps_the_triptych() {
    let values: Vec<u8> = [FREE, IN_FLIGHT, ACKNOWLEDGED]
        .map(|cell| cell as u8)
        .to_vec();
    let charge = window_charge(&values);
    for size in [2usize, 3, 4, 5] {
        let mut request = natural(size);
        request.order = reflected(size);
        let mirrored = run(&request, &charge).unwrap();
        let natural = run(&natural(size), &charge).unwrap();
        assert_eq!(
            (mirrored.shared, mirrored.paths, mirrored.unfolded),
            (natural.shared, natural.paths, natural.unfolded),
            "the mirror reading at k = {size}"
        );
    }
}

/// The collapse switch executes on the window too: the raw corpus
/// grows by twice the horizon minus two (the pin of the simulation:
/// 3, 8, 14, 20, 26).
#[test]
fn test_window_the_collapse_switch_grows_the_corpus() {
    let values: Vec<u8> = [FREE, IN_FLIGHT, ACKNOWLEDGED]
        .map(|cell| cell as u8)
        .to_vec();
    let charge = window_charge(&values);
    let pins = [(1usize, 3u64), (2, 8), (3, 14), (4, 20), (5, 26)];
    for (size, shared) in pins {
        let mut request = natural(size);
        request.collapse = false;
        let report = run(&request, &charge).unwrap();
        assert_eq!(report.shared, shared, "the raw window corpus at k = {size}");
        assert!(report.shared > run(&natural(size), &charge).unwrap().shared);
    }
}

/// The constant charges anchor the reading: always-reject collapses
/// to the default terminal alone (one shared node, the doomed chain
/// is the terminal itself), always-accept keeps the presence column
/// (the horizon plus the accept terminal). A mis-wired arc would move
/// both - the functional differential of the panel.
#[test]
fn test_the_constant_charges_anchor_the_reading() {
    fn always_false(_: &[u8]) -> bool {
        false
    }

    fn always_true(_: &[u8]) -> bool {
        true
    }

    let values: Vec<u8> = [FREE, IN_FLIGHT, ACKNOWLEDGED]
        .map(|cell| cell as u8)
        .to_vec();
    let reject = WorkshopCharge {
        values: &values,
        verdict: &always_false,
    };
    let accept = WorkshopCharge {
        values: &values,
        verdict: &always_true,
    };
    let rejected = run(&natural(3), &reject).unwrap();
    assert_eq!(
        (
            rejected.shared,
            rejected.paths,
            rejected.unfolded,
            rejected.creations
        ),
        (1, 27, 79, 1),
        "the always-reject corpus is the default terminal alone"
    );
    let accepted = run(&natural(3), &accept).unwrap();
    assert_eq!(
        (
            accepted.shared,
            accepted.paths,
            accepted.unfolded,
            accepted.hits,
            accepted.creations
        ),
        (4, 27, 79, 138, 149),
        "the always-accept corpus is the presence column"
    );
}
