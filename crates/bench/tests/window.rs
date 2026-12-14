//! The sliding window anchors (M2-12, issue #24): the second golden
//! thread, `docs/second-golden-thread-example-the-sliding-window-protocol.md`,
//! instantiated over the relative forms - the composite anchors
//! (named offsets), the relative encoding carried by the anchor, the
//! input arc carrying the ISN, the canonical section min = 0 of the
//! sequence numbers, and the generalized default (D-abs) under the
//! horizon merge (D-trans) in the real pool. Statements C8 and A6
//! (M2-4 suite home, delivered by issue #24): the four relative forms
//! read every (window, base) while the flat pool grows 2k and the
//! language 2^(k+1) - 1. The cyclic pool presentation is not
//! constructible in the intern-only arena (the self-referential forms
//! of the free run), so the reading instantiates the folded
//! presentation of the November 10 simulation and the flat lane
//! proves the language in the pool; the measured pool-side half stays
//! red (M2-14, issue #26).

mod common;

use std::collections::BTreeMap;
use std::collections::HashMap;

use common::RelativeWindow;
use common::all_words;
use common::pool_verdict;
use common::window_arena;
use common::window_diagram;
use common::window_weight;
use lisage_bench::window;
use lisage_bench::window::ACKNOWLEDGED;
use lisage_bench::window::FREE;
use lisage_bench::window::IN_FLIGHT;
use lisage_core::interface::CycleGroup;
use lisage_core::interface::Form;
use lisage_core::interface::NodeId;
use lisage_core::interface::Pool;
use lisage_core::relative::Fragment;
use lisage_core::relative::ShiftGroup;

/// The anchored trace (the window document, section 5, k = 4): init
/// LLLL, send PLLL, send PPLL, ack(0) APLL, slide PLLL, ack(0) ALLL,
/// slide LLLL - the anchor {base} moves 0, 1, 2, the forms never
/// move. Every state is well typed and read by the same four forms
/// at its base, the section eliminates the ISN whatever its value,
/// and the slide lands on the incoming arc as one composition.
#[test]
fn test_window_the_anchored_trace_moves_the_base_not_the_forms() {
    let group = ShiftGroup;
    let language = window::language(4);
    let mut base = 0i64;
    let mut cells = [FREE; 4];
    let mut trace: Vec<(i64, Vec<u64>)> = vec![(base, cells.to_vec())];
    for event in ["send", "send", "ack", "slide", "ack", "slide"] {
        match event {
            "send" => {
                let index = cells
                    .iter()
                    .position(|cell| *cell == FREE)
                    .expect("a free cell");
                cells[index] = IN_FLIGHT;
            }
            "ack" => {
                assert_eq!(cells[0], IN_FLIGHT, "the acknowledged cell is in flight");
                cells[0] = ACKNOWLEDGED;
            }
            "slide" => {
                assert_eq!(
                    cells[0], ACKNOWLEDGED,
                    "the slide follows an acknowledgment"
                );
                base += 1;
                cells.rotate_left(1);
                cells[3] = FREE;
            }
            _ => unreachable!("the trace events are pinned"),
        }
        trace.push((base, cells.to_vec()));
    }
    let expected = [
        (0, vec![FREE, FREE, FREE, FREE]),
        (0, vec![IN_FLIGHT, FREE, FREE, FREE]),
        (0, vec![IN_FLIGHT, IN_FLIGHT, FREE, FREE]),
        (0, vec![ACKNOWLEDGED, IN_FLIGHT, FREE, FREE]),
        (1, vec![IN_FLIGHT, FREE, FREE, FREE]),
        (1, vec![ACKNOWLEDGED, FREE, FREE, FREE]),
        (2, vec![FREE, FREE, FREE, FREE]),
    ];
    assert_eq!(trace, expected);
    for (base, cells) in &trace {
        // The four forms read the state at its base, and the state is
        // a word of the reference language.
        let reading = RelativeWindow::new(*base, 4);
        assert!(
            reading.verdict(cells),
            "the reading accepts the trace state at base {base}"
        );
        assert!(
            language.contains(cells),
            "the trace state is well typed at base {base}"
        );
        // The anchor: the base fragment carries the ISN, the horizon
        // fragment bounds the unfolding.
        assert_eq!(reading.anchor().shift(&Fragment::new("base")), *base);
        assert_eq!(reading.anchor().shift(&Fragment::new("horizon")), 4);
        // The section: the absolute sequence numbers rebase to
        // min = 0, the ISN rises onto the input edge. The arc
        // targets are stand-ins here - the pool lane below resolves
        // real identifiers.
        let absolute: BTreeMap<u64, NodeId> = cells
            .iter()
            .enumerate()
            .map(|(index, cell)| (*base as u64 + index as u64, NodeId(*cell as u32)))
            .collect();
        let (risen, relative) = group.rebase(&absolute);
        assert_eq!(
            risen, *base,
            "the ISN rises onto the incoming edge at base {base}"
        );
        let sectioned: BTreeMap<u64, NodeId> = cells
            .iter()
            .enumerate()
            .map(|(index, cell)| (index as u64, NodeId(*cell as u32)))
            .collect();
        assert_eq!(relative, sectioned, "the section is min = 0 at base {base}");
        assert_eq!(
            group.section_arcs(&risen, &relative),
            absolute,
            "the reading restitutes the absolute cells at base {base}"
        );
    }
    // The slide carried by the incoming arc: two compositions reach
    // the bases of the trace, the forms never moved.
    let start = RelativeWindow::new(0, 4);
    assert_eq!(start.slid().base, 1);
    assert_eq!(start.slid().slid().base, 2);
    assert_eq!(start.horizon, 4);
}

/// C8, the relative half: the four forms read every window at every
/// base - the verdict of the (form, argument) walk agrees with the
/// reference language on every word, for each window of the pinned
/// range at each base of the pinned range, the forms never moving.
#[test]
fn test_window_the_four_forms_read_every_base() {
    for size in 1..=5usize {
        let language = window::language(size);
        assert_eq!(language.len(), (1 << (size + 1)) - 1, "k = {size}");
        for base in [0i64, 3, 7, 1 << 30] {
            let reading = RelativeWindow::new(base, size as i64);
            for word in all_words(size, 3) {
                let cells: Vec<u64> = word.iter().map(|key| *key as u64).collect();
                assert_eq!(
                    reading.verdict(&cells),
                    language.contains(&cells),
                    "k = {size}, base = {base}, cells = {cells:?}"
                );
            }
        }
    }
}

/// The flat pool lane: the language predicate interned bottom-up in
/// the real pool - D-abs removes the reject edges of the free run,
/// D-trans merges the horizon into the accept terminal - reads every
/// word correctly while the pool grows 2k (2 at k = 1, where every
/// one-cell word is legal and the root collapses into the accept
/// terminal).
#[test]
fn test_window_the_flat_pool_diagram_grows_linearly() {
    let pins = [2usize, 4, 6, 8, 10];
    for (index, size) in (1..=5usize).enumerate() {
        let mut pool = window_arena();
        let root = window_diagram(&mut pool, size);
        assert_eq!(
            pool.node_count(),
            pins[index],
            "the pool grows 2k, k = {size}"
        );
        assert_eq!(pool.metrics().terminals, 2, "k = {size}");
        let language = window::language(size);
        for word in all_words(size, 3) {
            let cells: Vec<u64> = word.iter().map(|key| *key as u64).collect();
            assert_eq!(
                pool_verdict(&pool, root, &cells),
                language.contains(&cells),
                "k = {size}, cells = {cells:?}"
            );
        }
    }
}

/// The absorption is visible in the resolved forms: the free-run
/// node carries only its free edge (D-abs removed the reject edges by
/// target), and the sent node at the horizon minus one reads the
/// accept terminal on both its sent edges (D-trans merged the
/// horizon, the free edge still leaves the pool).
#[test]
fn test_window_the_absorption_is_visible() {
    for size in 2..=5usize {
        let mut pool = window_arena();
        let root = window_diagram(&mut pool, size);
        // D-abs: the free-run child of the root carries the free edge
        // only, the in-flight and acknowledged edges are gone.
        let free_child = match pool.resolve(root) {
            Ok(Form::Node { arcs, .. }) => arcs
                .get(&FREE)
                .copied()
                .expect("the root keeps its free edge"),
            _ => panic!("the root is a node, k = {size}"),
        };
        let free_arcs = match pool.resolve(free_child) {
            Ok(Form::Node { arcs, .. }) => arcs,
            _ => panic!("the free run is a node, k = {size}"),
        };
        let keys: Vec<u64> = free_arcs.iter().map(|(key, _)| *key).collect();
        assert_eq!(
            keys,
            vec![FREE],
            "D-abs removed the reject edges, k = {size}"
        );
        // D-trans: the sent node at the horizon minus one.
        let mut sent = root;
        for _ in 0..size - 2 {
            sent = match pool.resolve(sent) {
                Ok(Form::Node { arcs, .. }) => arcs
                    .get(&IN_FLIGHT)
                    .copied()
                    .expect("the sent chain stays in flight"),
                _ => panic!("the sent chain stays a node, k = {size}"),
            };
        }
        let sent_arcs = match pool.resolve(sent) {
            Ok(Form::Node { arcs, .. }) => arcs,
            _ => panic!("the sent node at the horizon minus one is a node, k = {size}"),
        };
        assert_eq!(
            sent_arcs.len(),
            3,
            "the sent node covers the three cells, k = {size}"
        );
        for key in [IN_FLIGHT, ACKNOWLEDGED] {
            let target = sent_arcs.get(&key).copied().expect("the sent edges stay");
            assert!(
                matches!(pool.resolve(target), Ok(Form::Terminal(true))),
                "D-trans merged the horizon into the accept terminal, k = {size}"
            );
        }
        let free_target = sent_arcs.get(&FREE).copied().expect("the free edge stays");
        assert!(
            matches!(pool.resolve(free_target), Ok(Form::Node { .. })),
            "the free edge still leaves the pool, k = {size}"
        );
    }
}

/// A6, the pool lane of the counting fold: the weighted fold over
/// the flat diagram re-explicates what the absorption hid - the
/// accept terminal reached early covers its free suffix
/// (3^remaining words, only unanimous prefixes land there), the
/// missing edges weigh zero - and counts the language exactly,
/// 2^(k+1) - 1 on the pinned range.
#[test]
fn test_window_the_weighted_fold_counts_the_language() {
    for size in 1..=8usize {
        let mut pool = window_arena();
        let root = window_diagram(&mut pool, size);
        let mut memo = HashMap::new();
        assert_eq!(
            window_weight(&pool, root, size as u32, &mut memo),
            (1 << (size + 1)) - 1,
            "k = {size}"
        );
    }
}
