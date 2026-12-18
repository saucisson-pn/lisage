//! Acceptance tests of the faithful HSDD lane (task C): the
//! philosophers ring n = 3..=8 is computed by homomorphism fixpoint,
//! the counts equal the enumeration oracle (20/56/152/416/1136/3104),
//! and the wrap hom spans the top and the bottom of the order.

use lisage_bench::charges::{load_pnml_network, reachable_count};
use lisage_bench::hsdd_lane::{
    Hom, count_combinations, module_transitions, philosophers_reach_by_hom_fixpoint,
};

/// Acceptance: the hom fixpoint counts equal the enumeration oracle on
/// philosophers n = 3..=8 (20/56/152/416/1136/3104); the storage profile
/// is measured and reported.
#[test]
fn hsdd_lane_philosophers_matches_the_oracle() {
    let pinned = [
        (3u64, 20u128),
        (4, 56),
        (5, 152),
        (6, 416),
        (7, 1136),
        (8, 3104),
    ];
    for (n, expected) in pinned {
        let (table, reach) = philosophers_reach_by_hom_fixpoint(n);
        let counted = count_combinations(&table, reach);
        assert_eq!(counted, expected, "hom fixpoint count at n={n}");
        // Cross-check against the flat enumeration oracle on the PNML
        // when the model file exists in the corpus.
        let path = format!("models/philosophers-n{n}.pnml");
        if std::path::Path::new(&path).exists() {
            let net = load_pnml_network(&path).expect("parsed");
            let oracle = reachable_count(&net).expect("oracle") as u128;
            assert_eq!(counted, oracle, "lane == oracle at n={n}");
        }
        // Storage profile measured and reported (see worklog): the
        // counts are exact; the ~4n Theta(n) of the reference libsdd is
        // a documented known limit (no prime normalization here).
        eprintln!("storage n={n} nodes={} count={counted}", table.len());
    }
}

/// The wrap hom spans levels: take_forks_0 touches fork_0 (the first
/// module) and fork_{n-1} (the bottom variable of the order) at once -
/// the ring closure lives in the reading, not in the nodes.
#[test]
fn wrap_hom_spans_top_and_bottom_of_the_order() {
    for n in [3u64, 6, 8] {
        let bottom = 4 * n - 1; // fork_{n-1}, last variable of the order
        let take_forks_0 = module_transitions(0, n).swap_remove(1);
        let Hom::Local { pre, .. } = &take_forks_0 else {
            panic!("take_forks_0 is the local wrap hom")
        };
        let variables: Vec<u64> = pre.iter().map(|(variable, _)| *variable).collect();
        assert!(
            variables.contains(&bottom),
            "the wrap touches the bottom variable {bottom} (n={n})"
        );
        assert!(
            variables.iter().any(|&variable| variable / 4 == 0),
            "the wrap touches the first module (top of the order, n={n})"
        );
    }
}
