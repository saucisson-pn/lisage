//! Tower representation tests (iteration 3, issue #167): the
//! bijection against the flat oracle and the constancy of the DD node
//! count in n over the range 4..=16.

use lisage_bench::charges::{load_pnml_network, reachable_count};
use lisage_bench::hsdd::RingCount;
use lisage_bench::reach_symbolic::reachable_symbolic;
use lisage_bench::tower_reach::{reach_tower, tower_ring_size};

/// Bijection: the tower count equals the flat explicit oracle on every
/// philosophers model of the corpus.
#[test]
fn test_tower_counts_match_the_flat_oracle() {
    for n in [4u32, 6, 8, 10, 12] {
        let path = format!("models/philosophers-n{n}.pnml");
        let network = load_pnml_network(&path).expect("parsed");
        let oracle = reachable_count(&network).expect("explicit oracle");
        let tower = reach_tower(u64::from(n)).expect("tower");
        assert_eq!(
            tower.states,
            RingCount::Exact(u128::from(oracle)),
            "bijection broken at n={n}"
        );
    }
}

/// Constancy: the tower DD node count is independent of n on 4..=16,
/// and the residual diversity (module cells) is constant too.
#[test]
fn test_tower_dd_nodes_constant_in_n() {
    let mut counts = Vec::new();
    for n in 4..=16u64 {
        let tower = reach_tower(n).expect("tower");
        counts.push((n, tower.dd_nodes, tower.residual_diversity, tower.states));
    }
    let first = counts[0];
    for (n, nodes, diversity, _) in &counts {
        assert_eq!(*nodes, first.1, "dd nodes must be constant in n (n={n})");
        assert_eq!(*diversity, first.2, "residual diversity constant (n={n})");
        assert!(
            (5..=7).contains(nodes),
            "the tower pile is 5..=7 nodes, got {nodes}"
        );
    }
    // The counts still grow with n (no symmetry reduction: the
    // markings stay distinguished, only the representation is shared).
    let states: Vec<f64> = counts.iter().map(|(_, _, _, s)| s.value_f64()).collect();
    assert!(states.windows(2).all(|w| w[1] > w[0]), "states grow with n");
}

/// The flat representation is unchanged: the flat symbolic lane still
/// returns the growing node counts and the oracle satisfactions.
#[test]
fn test_flat_representation_unchanged() {
    let network = load_pnml_network("models/philosophers-n6.pnml").expect("parsed");
    let (nodes, states) = reachable_symbolic(&network).expect("flat lane");
    assert_eq!(states, 416);
    assert_eq!(nodes, 89, "the flat DD at n6 keeps its 89 nodes");
    let network = load_pnml_network("models/philosophers-n10.pnml").expect("parsed");
    let (nodes, states) = reachable_symbolic(&network).expect("flat lane");
    assert_eq!(states, 23168);
    assert_eq!(nodes, 161, "the flat DD at n10 keeps its 161 nodes");
}

/// The structural module detection: rings of 4-place modules, n in
/// 3..=63; non-decomposable nets (erk, 11 places) are refused.
#[test]
fn test_tower_module_detection() {
    assert_eq!(tower_ring_size(24, 4), Some(6));
    assert_eq!(tower_ring_size(64, 4), Some(16));
    assert_eq!(tower_ring_size(11, 4), None);
    assert_eq!(tower_ring_size(8, 4), None, "n=2 below the ring bound");
    let erk = load_pnml_network("models/erk-000001.pnml").expect("parsed");
    assert_eq!(tower_ring_size(erk.place_count(), 4), None);
}

/// Structural ring detection on the net itself: philosophers-n6 is a
/// ring of 6 modules of 4 places; erk (non-indexed ids, 11 places) and
/// a 4-divisible non-ring net are refused.
#[test]
fn test_detect_ring_modules_on_the_net() {
    use lisage_bench::tower_reach::detect_ring_modules;
    let phil = load_pnml_network("models/philosophers-n6.pnml").expect("parsed");
    assert_eq!(detect_ring_modules(&phil), Some((4, 6)));
    let phil12 = load_pnml_network("models/philosophers-n12.pnml").expect("parsed");
    assert_eq!(detect_ring_modules(&phil12), Some((4, 12)));
    let erk = load_pnml_network("models/erk-000001.pnml").expect("parsed");
    assert_eq!(detect_ring_modules(&erk), None);
}

/// The saturation engines compute the module on the tower
/// representation: 5 legal cells, constant in n, and the saturated tower
/// keeps the flat-oracle cardinal.
#[test]
fn test_tower_saturation_engines_compute_the_module() {
    use lisage_bench::saturation::SaturationVariant;
    use lisage_bench::tower_reach::{module_by_saturation, reach_tower_saturated};
    for variant in [SaturationVariant::Jacobi, SaturationVariant::Chained] {
        let cells = module_by_saturation(variant);
        assert_eq!(
            cells, 5,
            "the saturated module has its 5 cells ({variant:?})"
        );
        for n in [6u64, 10, 12] {
            let tower = reach_tower_saturated(n, variant).expect("tower");
            assert_eq!(tower.dd_nodes, 6, "constant DD nodes ({variant:?}, n={n})");
            let path = format!("models/philosophers-n{n}.pnml");
            let network = load_pnml_network(&path).expect("parsed");
            let oracle = reachable_count(&network).expect("explicit oracle");
            assert_eq!(
                tower.states,
                RingCount::Exact(u128::from(oracle)),
                "saturated tower bijection ({variant:?}, n={n})"
            );
        }
    }
}

/// Bottom-up saturation on the cyclic controller: the module is
/// derived by the generalist saturation engine from the initial cell,
/// the ring is saturated by position sweeps with the cycle cut at
/// position 0 and closed by the wrap-around pair. The result must equal
/// the closed-form fold and the flat PNML oracle exactly, with the
/// constant 6-node tower DD.
#[test]
fn test_tower_bottom_up_saturation_matches_fold_and_oracle() {
    use lisage_bench::saturation::SaturationVariant;
    use lisage_bench::tower_reach::{module_cells_by_saturation, saturate_ring_bottom_up};
    for variant in [SaturationVariant::Jacobi, SaturationVariant::Chained] {
        // The generalist engine derives the module: the same 5 cells as
        // the hand-built controller module.
        let cells = module_cells_by_saturation(variant);
        assert_eq!(cells.len(), 5, "engine-derived module cells ({variant:?})");
        for n in [6u64, 10, 12] {
            let saturated = saturate_ring_bottom_up(n, variant).expect("bottom-up saturation");
            let fold = lisage_bench::tower_reach::reach_tower(n).expect("tower");
            assert_eq!(
                saturated.states, fold.states,
                "bottom-up sweep == closed-form fold ({variant:?}, n={n})"
            );
            assert_eq!(
                saturated.dd_nodes, 6,
                "constant tower DD ({variant:?}, n={n})"
            );
            assert!(
                saturated.sweeps_to_fixpoint <= 4,
                "the regular ring saturates in a handful of sweeps, got {} ({variant:?}, n={n})",
                saturated.sweeps_to_fixpoint
            );
            let path = format!("models/philosophers-n{n}.pnml");
            let network = load_pnml_network(&path).expect("parsed");
            let oracle = reachable_count(&network).expect("explicit oracle");
            assert_eq!(
                saturated.states,
                RingCount::Exact(u128::from(oracle)),
                "bottom-up saturation == flat oracle ({variant:?}, n={n})"
            );
        }
    }
}
