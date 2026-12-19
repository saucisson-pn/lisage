//! Oracle-free bench of the enumeration-free interleaved lane (task D
//! follow-up): per n, one JSON line with the machine DP count (no BFS),
//! the saturated DD canonical node count, the saturation wall-clock, the
//! wrap (seam) event share, the DAG fold time, and - on the same n set -
//! the in-repo flat symbolic lane and the hsdd hom-fixpoint lane, so the
//! ratios are on one machine. No enumeration anywhere: the certificates
//! (fixpoint, canonical identity, double count) live in the test suite.

use std::process::ExitCode;
use std::time::Instant;

use lisage_bench::hsdd_lane::philosophers_reach_by_hom_fixpoint;
use lisage_bench::interleaved_lane::{
    canonical_key_set, dag_fold, machine_count, philosophers_events, saturate,
};

fn measures_hsdd(n: u64) -> bool {
    n <= 24
}

fn main() -> ExitCode {
    let sizes: Vec<u64> = std::env::args()
        .skip(1)
        .filter_map(|arg| arg.parse().ok())
        .collect();
    let sizes = if sizes.is_empty() {
        vec![3, 4, 5, 6, 7, 8, 12, 13, 16, 20, 24, 28, 32]
    } else {
        sizes
    };
    for n in sizes {
        // Machine DP count (the (N,+,x) fold) - the pin, no BFS.
        let started = Instant::now();
        let machine = machine_count(n as usize);
        let machine_ms = started.elapsed().as_secs_f64() * 1000.0;
        // Enumeration-free saturation lane.
        let events = philosophers_events(n);
        let started = Instant::now();
        let (table, root, stats) = saturate(&events, n);
        let sat_ms = started.elapsed().as_secs_f64() * 1000.0;
        let dd_nodes = canonical_key_set(&table, root).len() as u64;
        let wrap_share = if stats.firings_per_level.iter().sum::<u64>() > 0 {
            stats.wrap_firings as f64 / stats.firings_per_level.iter().sum::<u64>() as f64
        } else {
            0.0
        };
        let started = Instant::now();
        let folded = dag_fold(&table, root);
        let fold_ms = started.elapsed().as_secs_f64() * 1000.0;
        if folded != machine {
            eprintln!(
                "interleaved_saturate_bench: DOUBLE-COUNT VIOLATION at n={n}: fold {folded} != machine {machine}"
            );
            return ExitCode::FAILURE;
        }
        // hsdd hom-fixpoint lane on the same machine, capped at n <= 24
        // (its cost grows super-linearly; the saturate lane is the one
        // measured up to n = 32).
        let (hsdd_nodes, hsdd_ms) = if measures_hsdd(n) {
            let started = Instant::now();
            let (htable, hroot) = philosophers_reach_by_hom_fixpoint(n);
            let hsdd_ms = started.elapsed().as_secs_f64() * 1000.0;
            let hsdd_nodes = htable.len() as u64;
            let hsdd_count = lisage_bench::hsdd_lane::count_combinations(&htable, hroot);
            if hsdd_count != machine {
                eprintln!(
                    "interleaved_saturate_bench: HSDD COUNT VIOLATION at n={n}: {hsdd_count} != {machine}"
                );
                return ExitCode::FAILURE;
            }
            (hsdd_nodes, hsdd_ms)
        } else {
            (0, 0.0)
        };
        println!(
            "{{\"lane\":\"interleaved-saturate\",\"n\":{n},\"count\":{machine},\"dd_nodes\":{dd_nodes},\"sat_ms\":{sat_ms:.3},\"wrap_share\":{wrap_share:.4},\"wrap_firings\":{},\"total_firings\":{},\"fold_ms\":{fold_ms:.3},\"machine_ms\":{machine_ms:.3},\"hsdd_nodes\":{hsdd_nodes},\"hsdd_ms\":{hsdd_ms:.3}}}",
            stats.wrap_firings,
            stats.firings_per_level.iter().sum::<u64>()
        );
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::measures_hsdd;

    #[test]
    fn hsdd_cap_includes_24_and_excludes_25() {
        assert!(measures_hsdd(24));
        assert!(!measures_hsdd(25));
    }
}
