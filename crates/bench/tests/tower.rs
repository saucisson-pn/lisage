//! Tower representation tests (iteration 3, issue #167): the
//! bijection against the flat oracle and the constancy of the DD node
//! count in n over the range 4..=16.

use lisage_bench::charges::{load_pnml_network, reachable_count};
use lisage_bench::hsdd::RingCount;
use lisage_bench::reach_symbolic::reachable_symbolic;
use lisage_bench::tower_reach::{reach_tower_unchecked, tower_ring_size};

/// Bijection: the tower count equals the flat explicit oracle on every
/// philosophers model of the corpus.
#[test]
fn test_tower_counts_match_the_flat_oracle() {
    for n in [4u32, 6, 8, 10, 12] {
        let path = format!("models/philosophers-n{n}.pnml");
        let network = load_pnml_network(&path).expect("parsed");
        let oracle = reachable_count(&network).expect("explicit oracle");
        let tower = reach_tower_unchecked(u64::from(n)).expect("tower");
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
        let tower = reach_tower_unchecked(n).expect("tower");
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

/// The checked tower entry point refuses nets that are not structurally
/// rings of 4-place modules - even when the place count is divisible
/// by 4. egfr-020 (40 places, non-ring) is the regression case: its
/// raw-n tower count was wrong (23168 vs the true 4200). Only
/// structural detection qualifies a net.
#[test]
fn test_tower_ring_positions_is_detection_only() {
    use lisage_bench::tower_reach::tower_ring_positions;
    let phil = load_pnml_network("models/philosophers-n6.pnml").expect("parsed");
    assert_eq!(tower_ring_positions(&phil), Some(6));
    let erk = load_pnml_network("models/erk-000001.pnml").expect("parsed");
    assert_eq!(tower_ring_positions(&erk), None);
    // 4-divisible non-ring: the place count must NOT qualify the net.
    let egfr = load_pnml_network("../../bench/models/mcc/mcc-egfr-020.pnml").expect("parsed");
    assert_eq!(egfr.place_count() % 4, 0, "egfr-020 is the 4-divisible case");
    assert_eq!(tower_ring_positions(&egfr), None);
}

/// Step-1 gate: on the philosophers ring every transition is classified
/// in O(|T|); only the transitions crossing the 0/n-1 seam (take_forks_0,
/// release_0) are Closure, the rest Local, and the ring is not a chain.
#[test]
fn test_classify_transitions_on_the_ring() {
    use lisage_bench::tower_reach::{DecompositionError, classify_transitions};
    let phil = load_pnml_network("models/philosophers-n6.pnml").expect("parsed");
    let classification = classify_transitions(&phil).expect("classified");
    assert_eq!(classification.module_size, 4);
    assert_eq!(classification.positions, 6);
    assert!(!classification.chain);
    let closure_ids: Vec<&str> = classification
        .closure
        .iter()
        .map(|(id, _)| id.as_str())
        .collect();
    assert_eq!(closure_ids, ["take_forks_0", "release_0"]);
    assert_eq!(classification.local.len(), 3 * 6 - 2);
    // egfr-020 is refused by structure (non-local footprint), never by
    // a name list.
    let egfr = load_pnml_network("../../bench/models/mcc/mcc-egfr-020.pnml").expect("parsed");
    assert!(matches!(
        classify_transitions(&egfr),
        Err(DecompositionError::NonLocalFootprint { .. }) | Err(DecompositionError::NotIndexed)
    ));
}

/// Step-1 gate: a 3-module chain (no arc across the 2/0 seam) classifies
/// with an empty closure and is reported as a chain.
#[test]
fn test_classify_transitions_reports_a_chain() {
    use lisage_bench::pnml::{NetworkPetri, PnmlDocument};
    use lisage_bench::tower_reach::classify_transitions;
    let mut pnml = String::from("<?xml version=\"1.0\"?><pnml><net id=\"chain\"><page id=\"pg\">");
    for module in 0..3 {
        for place in 0..4 {
            pnml.push_str(&format!(
                "<place id=\"p{place}_{module}\"><initialMarking><text>0</text></initialMarking></place>"
            ));
        }
    }
    // One transition per module, arcs within the module or to the next
    // module only - never across the 2/0 seam.
    for module in 0..3 {
        pnml.push_str(&format!("<transition id=\"t_{module}\"></transition>"));
        pnml.push_str(&format!(
            "<arc id=\"a{module}x\" source=\"p0_{module}\" target=\"t_{module}\"></arc>"
        ));
        pnml.push_str(&format!(
            "<arc id=\"a{module}y\" source=\"t_{module}\" target=\"p1_{module}\"></arc>"
        ));
        if module + 1 < 3 {
            pnml.push_str(&format!(
                "<arc id=\"a{module}z\" source=\"t_{module}\" target=\"p2_{}\"></arc>",
                module + 1
            ));
        }
    }
    pnml.push_str("</page></net></pnml>");
    let net = NetworkPetri::from_pnml(&PnmlDocument(pnml)).expect("parsed");
    let classification = classify_transitions(&net).expect("classified");
    assert_eq!(classification.positions, 3);
    assert!(classification.chain, "no seam arc: the net is a chain");
    assert!(classification.closure.is_empty());
    assert_eq!(classification.local.len(), 3);
}

/// The saturation engines compute the module on the tower
/// representation: 5 legal cells, constant in n, and the saturated tower
/// keeps the flat-oracle cardinal.
#[test]
fn test_tower_saturation_engines_compute_the_module() {
    use lisage_bench::saturation::SaturationVariant;
    use lisage_bench::tower_reach::{module_by_saturation, reach_tower_saturated_unchecked};
    for variant in [SaturationVariant::Jacobi, SaturationVariant::Chained] {
        let cells = module_by_saturation(variant);
        assert_eq!(
            cells, 5,
            "the saturated module has its 5 cells ({variant:?})"
        );
        for n in [6u64, 10, 12] {
            let tower = reach_tower_saturated_unchecked(n, variant).expect("tower");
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
    use lisage_bench::tower_reach::{module_cells_by_saturation, saturate_ring_bottom_up_unchecked};
    for variant in [SaturationVariant::Jacobi, SaturationVariant::Chained] {
        // The generalist engine derives the module: the same 5 cells as
        // the hand-built controller module.
        let cells = module_cells_by_saturation(variant);
        assert_eq!(cells.len(), 5, "engine-derived module cells ({variant:?})");
        for n in [6u64, 10, 12] {
            let saturated = saturate_ring_bottom_up_unchecked(n, variant).expect("bottom-up saturation");
            let fold = lisage_bench::tower_reach::reach_tower_unchecked(n).expect("tower");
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

/// Step 2: the certificate. `decompose` on the philosophers ring yields
/// n as an output; `reach_tower(certificate)` reproduces exactly the
/// unchecked numbers (416 at n=6), and a chain certificate is refused.
#[test]
fn test_decompose_certificate_feeds_the_tower() {
    use lisage_bench::hsdd::ErrorHsdd;
    use lisage_bench::tower_reach::{decompose, reach_tower, reach_tower_unchecked};
    let phil = load_pnml_network("models/philosophers-n6.pnml").expect("parsed");
    let certificate = decompose(&phil).expect("certificate");
    assert!(!certificate.chain);
    assert_eq!(certificate.positions, 6);
    assert_eq!(certificate.module_size, 4);
    assert_eq!(certificate.closure_ops.len(), 2);
    let certified = reach_tower(&certificate).expect("certified tower");
    let unchecked = reach_tower_unchecked(6).expect("unchecked tower");
    assert!(matches!(certified.states, RingCount::Exact(416)));
    assert!(matches!(unchecked.states, RingCount::Exact(416)));
    assert_eq!(certified.dd_nodes, unchecked.dd_nodes);

    // A chain certificate is refused by the consuming entry points.
    let chain = lisage_bench::tower_reach::RingDecomposition {
        module_size: 4,
        positions: 3,
        local_ops: vec![],
        closure_ops: vec![],
        chain: true,
        module_signature: vec![],
    };
    assert!(matches!(
        reach_tower(&chain),
        Err(ErrorHsdd::ChainWithoutClosure)
    ));
}

/// Step 3: the phased sweep (closure as an explicit phase at the
/// bounds) reaches the SAME fixpoint as the legacy wrap-inside sweep,
/// in a bounded number of rounds, and the counts stay pinned to the
/// oracle (416 at n=6, 172928 at n=12).
#[test]
fn test_phased_closure_matches_legacy_and_oracle() {
    use lisage_bench::tower_reach::{
        closure_sets, closure_sets_phased, decompose, module_cells_by_saturation, ring_adjacency,
        saturate_ring_bottom_up,
    };
    use lisage_bench::saturation::SaturationVariant;
    for n in [6u64, 12] {
        let cells = module_cells_by_saturation(SaturationVariant::Chained);
        let adjacent = ring_adjacency(&cells);
        let (legacy_sets, legacy_sweeps) = closure_sets(&adjacent, n).expect("legacy fixpoint");
        let (phased_sets, rounds) =
            closure_sets_phased(&adjacent, n, true).expect("phased fixpoint");
        assert_eq!(legacy_sets, phased_sets, "same fixpoint at n={n}");
        assert!(rounds <= 4, "rounds {rounds} <= 4 at n={n}");
        assert!(legacy_sweeps <= 4, "legacy sweeps {legacy_sweeps} <= 4 at n={n}");

        let path = format!("models/philosophers-n{n}.pnml");
        let net = load_pnml_network(&path).expect("parsed");
        let certificate = decompose(&net).expect("certificate");
        let sweep = saturate_ring_bottom_up(&certificate, SaturationVariant::Chained)
            .expect("phased sweep");
        let oracle = reachable_count(&net).expect("oracle") as u128;
        let states = match sweep.states {
            RingCount::Exact(value) => value,
            other => panic!("expected exact count, got {other:?}"),
        };
        assert_eq!(states, oracle, "phased sweep count == oracle at n={n}");
        assert!(sweep.sweeps_to_fixpoint <= 4);
    }
    // philosophers-n6 pinned: 416.
    let net = load_pnml_network("models/philosophers-n6.pnml").expect("parsed");
    let certificate = decompose(&net).expect("certificate");
    let sweep =
        saturate_ring_bottom_up(&certificate, SaturationVariant::Chained).expect("sweep");
    assert!(matches!(sweep.states, RingCount::Exact(416)));
}

/// Step 4: the library verify mode - one flat symbolic round over the
/// net must not see any state beyond the tower count (416 at n=6).
#[test]
fn test_verify_tower_against_net() {
    use lisage_bench::saturation::SaturationVariant;
    use lisage_bench::tower_reach::{decompose, verify_tower_against_net};
    let net = load_pnml_network("models/philosophers-n6.pnml").expect("parsed");
    let certificate = decompose(&net).expect("certificate");
    let report =
        verify_tower_against_net(&certificate, &net, SaturationVariant::Chained).expect("verify");
    assert!(report.verified);
    assert!(matches!(report.tower_states, RingCount::Exact(416)));
    assert_eq!(report.flat_states, 416);
}
