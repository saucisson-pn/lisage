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
