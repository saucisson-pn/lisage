//! Bench of the interleaved attributed lane (task D) against the
//! existing lanes on the philosophers: per n, one JSON line with the
//! machine DP count, the flat interleaved DD node count, the shifted
//! form count, and wall-clock times; the flat symbolic lane is
//! measured alongside on the PNML model when it exists. Oracle-gated:
//! BFS count must equal the machine count for every n measured.

use std::process::ExitCode;
use std::time::Instant;

use lisage_bench::charges::{load_pnml_network, reachable_count};
use lisage_bench::interleaved_lane::{InterleavedDd, machine_count, reachable_set, word_of};
use lisage_bench::reach_symbolic::reachable_symbolic;

fn main() -> ExitCode {
    let sizes: Vec<usize> = std::env::args()
        .skip(1)
        .filter_map(|arg| arg.parse().ok())
        .collect();
    let sizes = if sizes.is_empty() {
        vec![3, 4, 5, 6, 7, 8, 12]
    } else {
        sizes
    };
    for n in sizes {
        // Machine DP count (the (ℕ,+,×) fold) + BFS oracle.
        let started = Instant::now();
        let machine = machine_count(n);
        let machine_ms = started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        let language: std::collections::BTreeSet<Vec<u8>> =
            reachable_set(n).iter().map(word_of).collect();
        let bfs = language.len() as u128;
        let bfs_ms = started.elapsed().as_secs_f64() * 1000.0;
        if machine != bfs {
            eprintln!(
                "interleaved_lane_bench: ORACLE VIOLATION at n={n}: machine {machine} != bfs {bfs}"
            );
            return ExitCode::FAILURE;
        }
        // Flat interleaved DD + shift.
        let started = Instant::now();
        let (dd, _root) = InterleavedDd::build(&language, n);
        let dd_ms = started.elapsed().as_secs_f64() * 1000.0;
        let nodes = dd.internal_nodes();
        let forms = dd.shift_form_count(n);
        // Existing flat lane on the PNML model, when present.
        let path = format!("crates/bench/models/philosophers-n{n}.pnml");
        let (flat_nodes, flat_states, flat_ms) = if std::path::Path::new(&path).exists() {
            let net = load_pnml_network(&path).expect("parsed");
            let oracle = reachable_count(&net).expect("oracle") as u128;
            if oracle != machine {
                eprintln!(
                    "interleaved_lane_bench: ORACLE VIOLATION at n={n}: pnml {oracle} != {machine}"
                );
                return ExitCode::FAILURE;
            }
            let started = Instant::now();
            let (nodes, states) = reachable_symbolic(&net).expect("flat lane");
            (nodes, states, started.elapsed().as_secs_f64() * 1000.0)
        } else {
            (0, 0, 0.0)
        };
        println!(
            "{{\"lane\":\"interleaved\",\"n\":{n},\"count\":{machine},\"dd_nodes\":{nodes},\"shift_forms\":{forms},\"dd_ms\":{dd_ms:.3},\"machine_ms\":{machine_ms:.3},\"bfs_ms\":{bfs_ms:.3},\"flat_nodes\":{flat_nodes},\"flat_states\":{flat_states},\"flat_ms\":{flat_ms:.3}}}"
        );
    }
    ExitCode::SUCCESS
}
