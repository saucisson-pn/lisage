//! The triptych charter and the corpus golden numbers (M2-3, issue
//! #15). Path A = the reference interpreter (the truth, explicit,
//! DD-free); path B = the fixed-order decision diagram; path C =
//! Lisage with the planner. B and C stay pending their delivering
//! issues; the real differential tests are committed red
//! (`#[ignore]`) and one-ignored by the issue that installs the lane.
//!
//! The golden numbers come from the two golden threads of the
//! normative corpus: the philosophers cardinalities (section 0), the
//! window configurations per base (section 3), the moving-anchor
//! trace (section 5) and the two minimal form counts, seven and four
//! (section 4 of each document).

use std::collections::BTreeSet;

use lisage_bench::forms;
use lisage_bench::philosophers;
use lisage_bench::triptych::Charge;
use lisage_bench::triptych::Measurement;
use lisage_bench::triptych::Pending;
use lisage_bench::triptych::lane_a;
use lisage_bench::triptych::lane_b;
use lisage_bench::triptych::lane_c;
use lisage_bench::window;
use lisage_bench::window::ACKNOWLEDGED;
use lisage_bench::window::FREE;
use lisage_bench::window::IN_FLIGHT;
use lisage_lang::interpreter::count;

/// The philosophers golden cardinalities, |R_n| for n = 3..8 (golden
/// thread section 0). The document prints 20, 56, 152, 416 and 3104;
/// 1136 (n = 7) is the three-lane agreement inside the document's
/// verified range (exhaustive simulation up to n = 7, counting fold
/// up to n = 20).
#[test]
fn philosophers_golden_cardinalities() {
    let golden = [
        (3u32, 20u64),
        (4, 56),
        (5, 152),
        (6, 416),
        (7, 1136),
        (8, 3104),
    ];
    for (size, expected) in golden {
        assert_eq!(
            count(&philosophers::reachability(size as usize)),
            expected,
            "|R_{size}|"
        );
    }
}

/// The language lane: the reachable space is exactly the well-typed
/// rings, by exhaustive enumeration (golden thread section 0:
/// exhaustive membership for n <= 7).
#[test]
fn philosophers_reachable_equals_the_well_typed_language() {
    for size in 3..=7 {
        assert_eq!(
            philosophers::reachability(size),
            philosophers::language(size),
            "reachable != language at n = {size}"
        );
    }
}

/// The fold lane: |R_n| = (1 + sqrt(3))^n + (1 - sqrt(3))^n, the
/// counting fold of golden thread sections 0 and 6.2 (2^n times the
/// independence polynomial of the cycle at 1/2). n = 20 sits beyond
/// explicit reach; only the fold reaches it.
#[test]
fn philosophers_fold_lane_pins_the_golden_numbers() {
    let golden = [
        (3u32, 20u64),
        (4, 56),
        (5, 152),
        (6, 416),
        (7, 1136),
        (8, 3104),
        (20, 536_754_176),
    ];
    for (size, expected) in golden {
        assert_eq!(
            philosophers::fold_count(size),
            expected,
            "|R_{size}| by fold"
        );
    }
}

/// The three control readings of golden thread section 4 (n = 5):
/// eat at 2 only and eat at 0 only are reachable, eat at 0 and 4 is
/// rejected - 0 and 4 are adjacent in the ring.
#[test]
fn philosophers_control_readings() {
    let reachable = philosophers::reachability(5);
    for eaters in [[2usize], [0usize]] {
        let reading = philosophers::control_reading(5, &eaters);
        assert!(
            philosophers::is_well_typed(&philosophers::decode(&reading)),
            "eat at {eaters:?} is well typed"
        );
        assert!(
            reachable.contains(&reading),
            "eat at {eaters:?} is reachable"
        );
    }
    let rejected = philosophers::control_reading(5, &[0, 4]);
    assert!(!philosophers::is_well_typed(&philosophers::decode(
        &rejected
    )));
    assert!(!reachable.contains(&rejected));
}

/// The window golden numbers (second golden thread section 3): the
/// reachable words at every base are exactly the well-typed language,
/// 2^(k+1) - 1 window configurations per base for k = 1..5 (3, 7, 15,
/// 31, 63), and the space is closed under the three events.
#[test]
fn window_golden_configurations_per_base() {
    for size in 1..=5usize {
        let reachable = window::reachability(size, 3);
        let language = window::language(size);
        assert_eq!(language.len(), (1 << (size + 1)) - 1, "k = {size}");
        for base in 0..=3u64 {
            let at_base: BTreeSet<Vec<u64>> = reachable
                .iter()
                .filter(|member| window::decode(member).0 == base)
                .map(|member| window::decode(member).1)
                .collect();
            assert_eq!(at_base, language, "window words at base {base}, k = {size}");
        }
    }
}

/// The bounded instance counts (k = 1..5, bases below 3): four bases,
/// each with exactly its 2^(k+1) - 1 window configurations.
#[test]
fn window_bounded_state_counts() {
    let golden = [(1usize, 12u64), (2, 28), (3, 60), (4, 124), (5, 252)];
    for (size, expected) in golden {
        assert_eq!(
            count(&window::reachability(size, 3)),
            expected,
            "bounded states at k = {size}"
        );
    }
}

/// The moving-anchor trace of second golden thread section 5 (k = 4):
/// every intermediate state is reachable on the bounded instance.
#[test]
fn window_slide_trace_is_reachable() {
    let reachable = window::reachability(4, 2);
    let trace = [
        window::state(0, &[FREE; 4]),
        window::state(0, &[IN_FLIGHT, FREE, FREE, FREE]),
        window::state(0, &[IN_FLIGHT, IN_FLIGHT, FREE, FREE]),
        window::state(0, &[ACKNOWLEDGED, IN_FLIGHT, FREE, FREE]),
        window::state(1, &[IN_FLIGHT, FREE, FREE, FREE]),
        window::state(1, &[ACKNOWLEDGED, FREE, FREE, FREE]),
        window::state(2, &[FREE; 4]),
    ];
    for state in trace {
        assert!(
            reachable.contains(&state),
            "the trace state {state:?} is reachable"
        );
    }
}

/// The philosophers language is exactly what the promise automaton
/// accepts (n = 4, exhaustive over the 625 rings).
#[test]
fn philosophers_automaton_accepts_exactly_the_well_typed_rings() {
    let automaton = forms::philosophers();
    for ring in every_ring(4) {
        let word: Vec<usize> = ring.iter().map(|cell| cell.as_u64() as usize).collect();
        assert_eq!(
            forms::verdict(&automaton, 0, &word) == forms::Verdict::Accept,
            philosophers::is_well_typed(&ring),
            "verdict and well-typedness disagree on {ring:?}"
        );
    }
}

/// The window language is exactly what the window automaton accepts
/// (k = 4, exhaustive over the 81 words).
#[test]
fn window_automaton_accepts_exactly_the_language() {
    let automaton = forms::window();
    let language = window::language(4);
    for word in every_word(4, 3) {
        let cells: Vec<u64> = word.iter().map(|key| *key as u64).collect();
        assert_eq!(
            forms::verdict(&automaton, 0, &word) == forms::Verdict::Accept,
            language.contains(&cells),
            "verdict and language disagree on {word:?}"
        );
    }
}

/// The seven forms of the philosophers diagram (golden thread
/// sections 0 and 4): five states of the promise automaton, no two
/// mergeable; with the two terminals they are the seven forms.
#[test]
fn philosophers_forms_are_seven() {
    let classes = forms::refine(&forms::philosophers());
    let mut distinct = classes.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), 5, "no two of the five states merge");
    // 5 forms + 2 terminals = the 7 forms of the document.
}

/// The four nodes of the window diagram (second golden thread section
/// 0): two forms that no quotient merges; with the two terminals they
/// are the four nodes.
#[test]
fn window_forms_are_four() {
    let classes = forms::refine(&forms::window());
    let mut distinct = classes.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), 2, "IN_FLIGHT and FREE stay distinct");
    // 2 forms + 2 terminals = the 4 nodes of the document.
}

/// The five philosophers states are pairwise distinguished by
/// suffixes of length at most 2, and the only pair that needs length
/// exactly 2 is (S, A0), with the witness [(think, prev), (eat, me)]
/// (golden thread section 4, verbatim).
#[test]
fn philosophers_states_are_pairwise_distinguished_by_short_suffixes() {
    let automaton = forms::philosophers();
    let mut needing_two: Vec<(usize, usize)> = Vec::new();
    for left in 0..5 {
        for right in (left + 1)..5 {
            let witness = distinguishing_witness(&automaton, left, right);
            assert!(witness.is_some(), "states {left} and {right} merge");
            if witness == Some(2) {
                needing_two.push((left, right));
            }
        }
    }
    assert_eq!(needing_two, vec![(0, 1)]);
    assert!(separates(&automaton, 0, 1, &[3, 2]));
}

/// IN_FLIGHT and FREE are distinguished by the length-1 suffix
/// [in-flight] (second golden thread section 4, verbatim).
#[test]
fn window_forms_are_distinguished_by_one_key() {
    let automaton = forms::window();
    assert_eq!(
        distinguishing_witness(&automaton, 0, 1),
        Some(1),
        "the suffix [in-flight] separates IN_FLIGHT and FREE"
    );
    assert!(separates(&automaton, 0, 1, &[0]));
}

/// Path A measures the reference charges: the golden cardinality 152
/// at n = 5 (document), the bounded window at k = 3 (four bases x 15
/// configurations), and zero diagram nodes - the explicit path keeps
/// none.
#[test]
fn lane_a_measures_the_reference_charges() {
    assert_eq!(
        lane_a(&Charge::Philosophers { size: 5 }),
        Measurement {
            cardinality: 152,
            nodes_live: 0
        }
    );
    assert_eq!(
        lane_a(&Charge::Window {
            window: 3,
            base_bound: 3
        }),
        Measurement {
            cardinality: 60,
            nodes_live: 0
        }
    );
}

/// Paths B and C stay honestly pending until their issues install
/// them; the markers carry which lane is missing.
#[test]
fn lanes_b_and_c_stay_honestly_pending() {
    let charge = Charge::Philosophers { size: 5 };
    assert_eq!(lane_b(&charge), Err(Pending::FixedOrderDiagram));
    assert_eq!(lane_c(&charge), Err(Pending::PlannedLisage));
}

/// Red (M2-3): the cardinality of every charge agrees across lanes A
/// and B. Ignored until path B is installed - the kernel chain
/// (issues #17, #19, #20) delivers the fixed-order diagram.
#[test]
#[ignore = "red (M2-3): path B lands with the kernel chain (#17, #19, #20)"]
fn cardinality_agrees_between_lane_a_and_lane_b() {
    for charge in [
        Charge::Philosophers { size: 5 },
        Charge::Window {
            window: 3,
            base_bound: 3,
        },
    ] {
        assert_eq!(
            lane_a(&charge).cardinality,
            lane_b(&charge).unwrap().cardinality,
            "path A != path B on {charge:?}"
        );
    }
}

/// Red (M2-3): the same differential, against the planner path.
#[test]
#[ignore = "red (M2-3): path C lands with the planner (#22)"]
fn cardinality_agrees_between_lane_a_and_lane_c() {
    for charge in [
        Charge::Philosophers { size: 5 },
        Charge::Window {
            window: 3,
            base_bound: 3,
        },
    ] {
        assert_eq!(
            lane_a(&charge).cardinality,
            lane_c(&charge).unwrap().cardinality,
            "path A != path C on {charge:?}"
        );
    }
}

/// Enumerates every ring of `size` legal cells.
fn every_ring(size: usize) -> Vec<Vec<philosophers::Cell>> {
    let mut rings = Vec::new();
    let mut cells = vec![philosophers::Cell::ThinkFree; size];
    enumerate_rings(&mut cells, 0, &mut rings);
    rings
}

fn enumerate_rings(
    cells: &mut [philosophers::Cell],
    position: usize,
    rings: &mut Vec<Vec<philosophers::Cell>>,
) {
    if position == cells.len() {
        rings.push(cells.to_vec());
        return;
    }
    for cell in philosophers::Cell::LEGAL_CELLS {
        cells[position] = cell;
        enumerate_rings(cells, position + 1, rings);
    }
}

/// Enumerates every word of `length` keys over `alphabet` keys.
fn every_word(length: usize, alphabet: usize) -> Vec<Vec<usize>> {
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

/// The length of the shortest suffix of at most two keys whose
/// verdicts separate `left` from `right` (both defined), None when
/// nothing separates them.
fn distinguishing_witness(
    automaton: &forms::Automaton,
    left: usize,
    right: usize,
) -> Option<usize> {
    for length in 0..=2usize {
        for word in every_word(length, 5) {
            if separates(automaton, left, right, &word) {
                return Some(length);
            }
        }
    }
    None
}

/// Whether `word` separates `left` from `right`: both verdicts are
/// defined and differ (the start never anchors, n >= 3).
fn separates(automaton: &forms::Automaton, left: usize, right: usize, word: &[usize]) -> bool {
    let left_verdict = forms::verdict(automaton, left, word);
    let right_verdict = forms::verdict(automaton, right, word);
    left_verdict != right_verdict
        && left_verdict != forms::Verdict::Undefined
        && right_verdict != forms::Verdict::Undefined
}
