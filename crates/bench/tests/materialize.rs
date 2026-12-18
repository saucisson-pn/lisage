//! Iteration 5 tests: materialize/dematerialize round-trip, provenance
//! discipline, membership / count / EX against independent oracles, and
//! the two sharing regimes (symmetric closure vs asymmetric predicate).

use std::collections::HashSet;

use lisage_bench::charges::{load_pnml_network, reachable_count};
use lisage_bench::materialize::{
    complement, count, dematerialize, enumerate_first, ex, ex_membership, image, intersection,
    materialize, membership, union,
};
use lisage_bench::saturation::SaturationVariant;
use lisage_bench::tower_reach::{module_cells_by_saturation, saturate_ring_bottom_up_unchecked};

fn mat(
    n: u64,
) -> (
    lisage_core::arena::Arena<lisage_bench::hsdd::TowerController>,
    lisage_bench::materialize::Materialized,
) {
    let mut pool = lisage_bench::hsdd::pool_tower();
    let m = materialize(&mut pool, n, SaturationVariant::Chained).expect("materialize");
    (pool, m)
}

/// Independent cell-domain oracle: explicit BFS over the ring automaton
/// (events from the module, pair legality from the coupling). Returns
/// the reachable cell-words.
fn ring_oracle(n: u64) -> HashSet<Vec<u32>> {
    let cells = module_cells_by_saturation(SaturationVariant::Chained);
    let adjacent = lisage_bench::tower_reach::ring_adjacency(&cells);
    let events = lisage_bench::tower_reach::module_events_mapped(&cells);
    // Initial word: every position on cell (THINK, FREE) = index of
    // (0, FREE) in the cell list.
    let start_cell = cells
        .iter()
        .position(|&(pc, left)| pc == 0 && left == 0)
        .expect("think/free cell");
    let initial: Vec<u32> = vec![start_cell as u32; n as usize];
    let mut seen = HashSet::new();
    let mut frontier = vec![initial.clone()];
    seen.insert(initial);
    while let Some(word) = frontier.pop() {
        for position in 0..n as usize {
            for &(source, target) in &events {
                if word[position] as usize != source {
                    continue;
                }
                let mut next = word.clone();
                next[position] = target as u32;
                // No legality guard on the transition: legality is a
                // property of the state, not a guard. The reachable set
                // is filtered to all-pairs-legal words at the end.
                if seen.insert(next.clone()) {
                    frontier.push(next);
                }
            }
        }
    }
    // Reachable = all-pairs-legal words (cells are unrestricted: the
    // closure masks stay full, the pair legality carries the constraint).
    seen.into_iter()
        .filter(|w| {
            (0..n as usize)
                .all(|i| adjacent[w[(i + n as usize - 1) % n as usize] as usize][w[i] as usize])
        })
        .collect()
}

#[test]
fn round_trip_node_id_equality_on_the_corpus() {
    for n in [3u64, 4, 6, 8, 12, 16] {
        let (mut pool, m) = mat(n);
        let handle = dematerialize(&m).expect("untouched dematerializes");
        assert_eq!(
            handle, m.provenance.tower_root,
            "round-trip returns the same handle at n={n}"
        );
        // A Boolean operation breaks provenance.
        let u = union(&mut pool, &m, &m).expect("union");
        assert_eq!(dematerialize(&u), None, "union breaks provenance at n={n}");
    }
}

#[test]
fn provenance_broken_by_every_modifying_operation() {
    let (mut pool, m) = mat(6);
    let u = union(&mut pool, &m, &m).expect("union");
    let i = intersection(&mut pool, &m, &u).expect("intersection");
    let c = complement(&mut pool, &m);
    let e = ex(&mut pool, &m);
    let im = image(
        &mut pool,
        &m,
        m.provenance.events[0],
        0..m.provenance.n as usize,
    );
    for (name, form) in [
        ("union", u),
        ("intersection", i),
        ("complement", c),
        ("ex", e),
        ("image", im),
    ] {
        assert!(form.dirty, "{name} marks the form dirty");
        assert_eq!(dematerialize(&form), None, "{name}: dematerialize is None");
    }
}

#[test]
fn membership_against_the_ring_oracle() {
    for n in [6u64, 12] {
        let (_pool, m) = mat(n);
        // Full independent BFS oracle at n=6 only (the unguarded
        // automaton is 5^12 words at n=12); at n=12 the count pins the
        // correspondence with the flat PNML oracle (golden 172928).
        let oracle = if n == 6 {
            ring_oracle(n)
        } else {
            HashSet::new()
        };
        // Positive: every enumerated word is a member, and the full
        // enumeration reaches exactly the oracle size.
        let enumerated = enumerate_first(&m, usize::MAX);
        if n == 6 {
            assert_eq!(
                enumerated.len() as u64,
                oracle.len() as u64,
                "full enumeration == oracle at n={n}"
            );
            for word in &enumerated {
                assert!(oracle.contains(word), "oracle agrees at n={n}");
            }
        }
        for word in &enumerated {
            assert!(membership(&m, word), "enumerated word is a member at n={n}");
        }
        // Negative: words violating pair legality are non-members (the
        // closure sheets are all-full, so the constraint lives in the
        // pair walk, not in the masks).
        let cells = module_cells_by_saturation(SaturationVariant::Chained);
        let adjacent = lisage_bench::tower_reach::ring_adjacency(&cells);
        let mut negatives = 0;
        for word in &enumerated {
            'positions: for position in 0..n as usize {
                let left = word[(position + n as usize - 1) % n as usize] as usize;
                for (cell, &legal) in adjacent[left].iter().enumerate() {
                    if !legal {
                        let mut bad = word.clone();
                        bad[position] = cell as u32;
                        assert!(!membership(&m, &bad), "pair violation rejected at n={n}");
                        negatives += 1;
                        continue 'positions;
                    }
                }
            }
        }
        assert!(negatives > 0, "sampled negative answers at n={n}");
    }
}

#[test]
fn count_equals_sweep_and_golden_series() {
    // Golden |R_n| of the philosophers ring, pinned in the confrontation
    // tests (n=6: 416, n=12: 172928).
    for (n, golden) in [(6u64, 416u128), (12, 172928)] {
        let (_pool, m) = mat(n);
        let sweep = saturate_ring_bottom_up_unchecked(n, SaturationVariant::Chained).expect("sweep");
        let counted = count(&m);
        assert_eq!(
            counted, sweep.states,
            "materialized count == sweep count at n={n}"
        );
        match counted {
            lisage_bench::hsdd::RingCount::Exact(value) => {
                assert_eq!(value, golden, "golden |R_{n}|")
            }
            other => panic!("expected exact count at n={n}, got {other:?}"),
        }
        // And the flat PNML oracle agrees on the real net.
        let net = load_pnml_network(&format!("models/philosophers-n{}.pnml", n)).expect("net");
        assert_eq!(reachable_count(&net).expect("flat oracle") as u128, golden);
    }
}

#[test]
fn ex_soundness_against_the_cell_domain_oracle() {
    let cells = module_cells_by_saturation(SaturationVariant::Chained);
    let adjacent = lisage_bench::tower_reach::ring_adjacency(&cells);
    let events = lisage_bench::tower_reach::module_events_mapped(&cells);

    // n=6: full independent oracle. EX is computed by reverse firing over
    // the reachable oracle words (legality-checked predecessors).
    let n = 6u64;
    let (mut pool, m) = mat(n);
    let oracle = ring_oracle(n);
    let mut ex_oracle: HashSet<Vec<u32>> = HashSet::new();
    for target_word in &oracle {
        for position in 0..n as usize {
            for &(source, target) in &events {
                if target_word[position] as usize != target {
                    continue;
                }
                let mut pre = target_word.clone();
                pre[position] = source as u32;
                let prev = pre[(position + n as usize - 1) % n as usize] as usize;
                let nxt = pre[(position + 1) % n as usize] as usize;
                if adjacent[prev][source] && adjacent[source][nxt] {
                    ex_oracle.insert(pre);
                }
            }
        }
    }
    let ex_set = ex(&mut pool, &m);
    for word in &oracle {
        assert_eq!(
            ex_membership(&m, &ex_set, word),
            ex_oracle.contains(word),
            "EX membership at n={n} for {word:?}"
        );
    }

    // n=12: no full oracle (the unguarded automaton is 5^12 words). Check
    // soundness and completeness of EX(image) by forward firing: a word is
    // in EX(image(e, all positions)) iff firing e at some position lands
    // in the image set.
    let n = 12u64;
    let (mut pool, m) = mat(n);
    let event = m.provenance.events[0];
    let image_set = image(&mut pool, &m, event, 0..n as usize);
    let ex_set = ex(&mut pool, &image_set);
    let sample: Vec<Vec<u32>> = enumerate_first(&m, 200);
    for word in &sample {
        let mut expected = false;
        for position in 0..n as usize {
            for &(source, target) in &events {
                if word[position] as usize == source {
                    let mut next = word.clone();
                    next[position] = target as u32;
                    if membership(&image_set, &next) {
                        expected = true;
                    }
                }
            }
        }
        assert_eq!(
            ex_membership(&image_set, &ex_set, word),
            expected,
            "EX(image) membership at n={n} for {word:?}"
        );
    }
}

#[test]
fn sharing_regimes_distinct_sheets() {
    // Symmetric closure: near-constant distinct sheets.
    let mut closure_counts = Vec::new();
    for n in [6u64, 12, 32] {
        let (_pool, m) = mat(n);
        closure_counts.push(m.distinct_sheets);
    }
    assert!(
        closure_counts.iter().max().unwrap() - closure_counts.iter().min().unwrap() <= 1,
        "closure distinct sheets near-constant: {closure_counts:?}"
    );
    // Asymmetric predicate (content varies per position): the sheet
    // masks encode the position, so distinct sheets grow linearly in n.
    let mut asym_counts = Vec::new();
    for n in [6u64, 12, 32] {
        let mut pool = lisage_bench::hsdd::pool_tower();
        let mut distinct = std::collections::HashSet::new();
        for i in 0..n {
            let (node, _hit) = lisage_bench::materialize::intern_sheet(&mut pool, i as u32);
            distinct.insert(node);
        }
        asym_counts.push(distinct.len() as u64);
    }
    assert_eq!(
        asym_counts,
        vec![6, 12, 32],
        "asymmetric predicate: one distinct sheet per position"
    );
}
