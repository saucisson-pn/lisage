//! Scalability bench of the two lisage representations (iteration 3,
//! issue #167): for n = 4..=16 step 2, the flat symbolic lane (no
//! explicit oracle: n16 would enumerate millions of markings) and
//! the tower representation, one JSON line per (representation, n)
//! on stdout with nodes, satisfactions and time_ms. The flat lane
//! runs without the cross-check oracle on purpose: this bench
//! measures the representation, the oracle is pinned in the tests.

use std::process::ExitCode;
use std::time::Instant;

use lisage_bench::charges::load_pnml_network;
use lisage_bench::reach_symbolic::reachable_symbolic;
use lisage_bench::tower_reach::reach_tower_unchecked;

fn main() -> ExitCode {
    for n in (4..=16u64).step_by(2) {
        let path = format!("crates/bench/models/philosophers-n{n}.pnml");
        // Flat lane: symbolic only, the explicit oracle is a test pin.
        let network = match load_pnml_network(&path) {
            Ok(parsed) => parsed,
            Err(error) => {
                eprintln!("tower_bench: {error}");
                return ExitCode::FAILURE;
            }
        };
        let started = Instant::now();
        let (nodes, states) = match reachable_symbolic(&network) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("tower_bench: {error}");
                return ExitCode::FAILURE;
            }
        };
        let time_ms = started.elapsed().as_secs_f64() * 1000.0;
        println!(
            "{{\"representation\":\"flat\",\"n\":{n},\"nodes\":{nodes},\"satisfactions\":{states},\"time_ms\":{time_ms:.3}}}"
        );
        // Tower lane.
        let started = Instant::now();
        let tower = match reach_tower_unchecked(n) {
            Ok(tower) => tower,
            Err(error) => {
                eprintln!("tower_bench: {error}");
                return ExitCode::FAILURE;
            }
        };
        let time_ms = started.elapsed().as_secs_f64() * 1000.0;
        println!(
            "{{\"representation\":\"hierarchical\",\"n\":{n},\"nodes\":{},\"satisfactions\":{},\"time_ms\":{time_ms:.3},\"representation_detail\":{{\"controller_nodes\":{},\"dd_nodes\":{},\"residual_diversity\":{}}}}}",
            tower.dd_nodes,
            tower.states,
            tower.controller_nodes,
            tower.dd_nodes,
            tower.residual_diversity
        );
    }
    ExitCode::SUCCESS
}
