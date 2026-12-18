//! Scalability bench of the faithful HSDD lane (task C): for each n,
//! the philosophers reachability by homomorphism fixpoint, one JSON line
//! per n on stdout with nodes, satisfactions (count_combinations) and
//! time_ms. The count is cross-checked against the enumeration oracle
//! when the PNML model exists (the oracle gate stays on); larger n run
//! without it, measured only.

use std::process::ExitCode;
use std::time::Instant;

use lisage_bench::charges::{load_pnml_network, reachable_count};
use lisage_bench::hsdd_lane::{count_combinations, philosophers_reach_by_hom_fixpoint};

fn main() -> ExitCode {
    let sizes: Vec<u64> = std::env::args()
        .skip(1)
        .filter_map(|arg| arg.parse().ok())
        .collect();
    let sizes = if sizes.is_empty() {
        vec![3, 4, 5, 6, 7, 8, 12, 16]
    } else {
        sizes
    };
    for n in sizes {
        let started = Instant::now();
        let (table, reach) = philosophers_reach_by_hom_fixpoint(n);
        let time_ms = started.elapsed().as_secs_f64() * 1000.0;
        let counted = count_combinations(&table, reach);
        let mut line = format!(
            "{{\"lane\":\"hsdd-lane\",\"n\":{n},\"nodes\":{},\"satisfactions\":{counted},\"time_ms\":{time_ms:.3}}}",
            table.len()
        );
        // Oracle gate when the model file exists.
        let path = format!("crates/bench/models/philosophers-n{n}.pnml");
        if std::path::Path::new(&path).exists() {
            match load_pnml_network(&path).and_then(|net| {
                reachable_count(&net).map(|oracle| (net, oracle))
            }) {
                Ok((_, oracle)) => {
                    let oracle = oracle as u128;
                    line = line.replace(
                        "}",
                        &format!(",\"oracle\":{oracle},\"oracle_ok\":{}}}",
                            counted == oracle
                        ),
                    );
                    if counted != oracle {
                        eprintln!("hsdd_lane_bench: ORACLE VIOLATION at n={n}: {counted} != {oracle}");
                        return ExitCode::FAILURE;
                    }
                }
                Err(error) => {
                    eprintln!("hsdd_lane_bench: oracle unreadable at n={n}: {error}");
                    return ExitCode::FAILURE;
                }
            }
        }
        println!("{line}");
    }
    ExitCode::SUCCESS
}
