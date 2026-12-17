//! Saturation engine tests: oracle cross-check of both variants
//! (`saturation-jacobi`, `saturation-chained`) against the explicit
//! reachable-state oracle and the frontier engine on the three PNML
//! models, plus a small `collapse-demo` net exercising a transparent
//! level (a place no transition touches).

use lisage_bench::charges::{load_pnml_network, reachable_count};
use lisage_bench::pnml::{NetworkPetri, PnmlDocument};
use lisage_bench::reach_symbolic::reachable_symbolic;
use lisage_bench::saturation::{SaturationVariant, reachable_symbolic_saturation};

fn saturation_both_variants(network: &NetworkPetri) -> (u64, u64) {
    let jacobi = reachable_symbolic_saturation(network, SaturationVariant::Jacobi)
        .expect("saturation-jacobi");
    let chained = reachable_symbolic_saturation(network, SaturationVariant::Chained)
        .expect("saturation-chained");
    assert_eq!(jacobi, chained, "the two saturation variants diverge");
    jacobi
}

/// The frontier engine is the oracle of the symbolic lane.
fn assert_matches_oracle(network: &NetworkPetri, expected_states: u64) {
    let oracle = reachable_count(network).expect("explicit oracle");
    assert_eq!(oracle, expected_states, "explicit oracle golden value");
    let frontier = reachable_symbolic(network).expect("frontier engine");
    assert_eq!(frontier.1, expected_states, "frontier engine satisfactions");
    let (nodes, states) = saturation_both_variants(network);
    assert_eq!(states, expected_states, "saturation satisfactions");
    assert_eq!(
        nodes, frontier.0,
        "saturation and frontier node counts agree"
    );
}

#[test]
fn test_saturation_erk_matches_oracle() {
    let network = load_pnml_network("models/erk-000001.pnml").expect("erk parsed");
    assert_matches_oracle(&network, 13);
}

#[test]
fn test_saturation_philosophers_n6_matches_oracle() {
    let network = load_pnml_network("models/philosophers-n6.pnml").expect("n6 parsed");
    assert_matches_oracle(&network, 416);
}

#[test]
fn test_saturation_philosophers_n10_matches_oracle() {
    let network = load_pnml_network("models/philosophers-n10.pnml").expect("n10 parsed");
    assert_matches_oracle(&network, 23168);
}

/// collapse-demo: places a=1, b=0, c=5; one transition a -> b. The
/// reachable markings are (1,0,5) and (0,1,5); the level of c is
/// transparent (no transition touches it), exercising the collapse path.
const COLLAPSE_DEMO_PNML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<pnml xmlns="http://www.pnml.org/version-2009/grammar/pnml">
  <net id="collapse-demo" type="http://www.pnml.org/version-2009/grammar/ptnet">
    <page id="page0">
      <place id="a"><initialMarking><text>1</text></initialMarking></place>
      <place id="b"><initialMarking><text>0</text></initialMarking></place>
      <place id="c"><initialMarking><text>5</text></initialMarking></place>
      <transition id="t0"/>
      <arc id="a-t0" source="a" target="t0"/>
      <arc id="t0-b" source="t0" target="b"/>
    </page>
  </net>
</pnml>
"#;

#[test]
fn test_saturation_collapse_demo_matches_oracle() {
    let network = NetworkPetri::from_pnml(&PnmlDocument(COLLAPSE_DEMO_PNML.to_string()))
        .expect("demo parsed");
    assert_matches_oracle(&network, 2);
}

// ---------------------------------------------------------------------------
// remontee-demo: a synthetic upward flow - a write at level 0 computed
// from a read at level 1 (a := min(b, 1)) - on a hand-built DD. The
// oracle is the explicit pointwise enumeration of the paths.
// ---------------------------------------------------------------------------

use lisage_bench::reach_symbolic::{MarkingController, MarkingPool, terminal};
use lisage_bench::saturation::demo_saturate;
use lisage_core::arena::Arena;
use lisage_core::interface::{ArcRun, Form, Level, NodeId, Pool};
use lisage_core::observer::NoOperationObserver;
use lisage_core::transduction::ANCHOR;

fn demo_pool(places: u32) -> MarkingPool {
    Arena::new(
        lisage_core::interface::ControllerId(0),
        MarkingController::new(places),
        Box::new(NoOperationObserver),
    )
}

/// Build the DD of an explicit marking set (one arc per place per path).
fn marking_dd(pool: &mut MarkingPool, markings: &[Vec<u32>], places: usize) -> NodeId {
    let mut root = terminal(pool, false);
    for marking in markings {
        let mut node = terminal(pool, true);
        for index in (0..places).rev() {
            node = pool.intern(
                ANCHOR,
                Form::Node {
                    level: Level(index as u32),
                    arcs: ArcRun::from_pairs([(marking[index], node)]),
                },
            );
        }
        root = lisage_bench::reach_symbolic::union(pool, root, node, &mut Default::default());
    }
    root
}

/// Explicit pointwise oracle: enumerate the paths of `root`, apply the
/// upward op per path until stability, return the marking set.
fn oracle_upward(markings: &[[u64; 2]], compute: fn(u64) -> u64) -> Vec<[u64; 2]> {
    let mut set: Vec<[u64; 2]> = markings.to_vec();
    loop {
        let mut next = set.clone();
        for m in &set {
            let mut m2 = *m;
            m2[0] = compute(m[1]);
            if !next.contains(&m2) {
                next.push(m2);
            }
        }
        if next.len() == set.len() && next.iter().all(|m| set.contains(m)) {
            return set;
        }
        set = next;
    }
}

/// Enumerate the paths of a DD as marking vectors.
fn enumerate(pool: &MarkingPool, node: NodeId, places: usize) -> Vec<Vec<u64>> {
    fn walk(
        pool: &MarkingPool,
        node: NodeId,
        places: usize,
        path: &mut Vec<u64>,
        out: &mut Vec<Vec<u64>>,
    ) {
        match pool.resolve(node).expect("live") {
            Form::Terminal(true) => out.push(path.clone()),
            Form::Terminal(false) => {}
            Form::Node { level, arcs } => {
                for (key, child) in arcs.iter() {
                    while path.len() <= level.0 as usize {
                        path.push(0);
                    }
                    path[level.0 as usize] = u64::from(*key);
                    walk(pool, *child, places, path, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(pool, node, places, &mut vec![0; places], &mut out);
    out
}

#[test]
fn test_saturation_remontee_demo_upward_flow() {
    // Two places a (level 0), b (level 1); initial markings (1,0),(0,2).
    // The upward op writes a := min(b, 1) at level 0 from the read of b
    // at level 1; the P/T part is the identity.
    let initial_markings: Vec<[u64; 2]> = vec![[1, 0], [0, 2]];
    let compute: fn(u64) -> u64 = |b| b.min(1);
    let oracle = oracle_upward(&initial_markings, compute);

    for variant in [SaturationVariant::Jacobi, SaturationVariant::Chained] {
        let mut pool = demo_pool(2);
        let root = marking_dd(
            &mut pool,
            &initial_markings
                .iter()
                .map(|m| vec![m[0] as u32, m[1] as u32])
                .collect::<Vec<_>>(),
            2,
        );
        let op = lisage_bench::saturation::DemoOp {
            pre: vec![0, 0],
            post: vec![0, 0],
            top: 0,
            up_writes: vec![(1, 0, compute)],
        };
        let (saturated, stats) = demo_saturate(&mut pool, root, vec![op], variant, 2);
        let got = enumerate(&pool, saturated, 2);
        let mut got_sorted = got.clone();
        got_sorted.sort();
        let mut oracle_sorted = oracle.iter().map(|m| vec![m[0], m[1]]).collect::<Vec<_>>();
        oracle_sorted.sort();
        assert_eq!(
            got_sorted, oracle_sorted,
            "upward flow matches the pointwise oracle ({variant:?})"
        );
        assert!(
            stats.memo_invalidate > 0,
            "memo_invalidate must count the upward-memo invalidations ({variant:?})"
        );
        assert!(
            stats.saturate_restart > 0,
            "the ancestral iteration must be re-triggered ({variant:?})"
        );
        assert!(
            stats.op_annotations.iter().any(|(_, rbw)| *rbw),
            "op_annotations must report the upward operation ({variant:?})"
        );
    }
}

#[test]
fn test_saturation_pt_models_have_no_upward_flow_and_never_invalidate() {
    // On the P/T models every operation is level-local (constant arcs),
    // so memo_invalidate must stay silent.
    for path in [
        "models/erk-000001.pnml",
        "models/philosophers-n6.pnml",
        "models/philosophers-n10.pnml",
    ] {
        let network = load_pnml_network(path).expect("parsed");
        let (_, stats) = lisage_bench::saturation::reachable_symbolic_saturation_with_stats(
            &network,
            SaturationVariant::Chained,
        )
        .expect("saturation");
        assert!(
            stats.op_annotations.iter().all(|(_, rbw)| !*rbw),
            "no upward operation expected on {path}"
        );
        assert_eq!(
            stats.memo_invalidate, 0,
            "memo_invalidate stays 0 on {path}"
        );
    }
}
