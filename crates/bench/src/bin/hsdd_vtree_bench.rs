//! Bench of the hierarchical SDD lane (hsdd_vtree) on the philosophers:
//! per n, one JSON line with the machine DP count (oracle), the lane's
//! count, the node count, the saturation wall-clock, and the wrap share.
//! The lane is WIP: a count mismatch is REPORTED in the trace, not hidden.

use std::process::ExitCode;
use std::time::Instant;

use lisage_bench::hsdd_vtree::{count_combinations, saturate};
use lisage_bench::interleaved_lane::{machine_count, philosophers_events};

fn main() -> ExitCode {
    let sizes: Vec<u64> = std::env::args()
        .skip(1)
        .filter_map(|arg| arg.parse().ok())
        .collect();
    let sizes = if sizes.is_empty() {
        vec![3, 4, 5, 6, 7, 8, 10, 12]
    } else {
        sizes
    };
    for n in sizes {
        let machine = machine_count(n as usize);
        let events = philosophers_events(n);
        let started = Instant::now();
        let (table, root, stats) = saturate(&events, n);
        let sat_ms = started.elapsed().as_secs_f64() * 1000.0;
        let count = count_combinations(&table, root);
        let total_firings: u64 = stats.firings_per_level.iter().sum();
        println!(
            "{{\"lane\":\"hsdd-vtree\",\"n\":{n},\"oracle\":{machine},\"count\":{count},\"count_ok\":{},\"nodes\":{},\"sat_ms\":{sat_ms:.3},\"wrap_firings\":{},\"total_firings\":{total_firings}}}",
            count == machine,
            table.len(),
            stats.wrap_firings
        );
    }
    ExitCode::SUCCESS
}
