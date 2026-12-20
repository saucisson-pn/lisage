//! Bench of the hierarchical SDD lane (hsdd_vtree) on the philosophers:
//! per n, one JSON line with the machine DP count (oracle), the lane count,
//! the interned node count ("nodes"), the live node count ("live", the
//! figure the libsdd-hsdd bench reports), the saturation wall-clock, and
//! the wrap share. The lane model is the harness one
//! (gen_philosophers_pnml.py): with it, "live" must equal the libsdd-hsdd
//! node count, 4n + 8.
//! The lane is WIP: a count mismatch is REPORTED in the trace, not hidden.
//! The default is the identity path; pass `--lowered` to opt into the
//! canonical compiled controller plan.

use std::process::ExitCode;
use std::time::Instant;

use lisage_bench::hsdd_vtree::{
    count_combinations, live_nodes, philosophers_events, saturate_with_mode,
};
use lisage_bench::interleaved_lane::machine_count;
use lisage_core::lowering::LoweringMode;

fn main() -> ExitCode {
    let mut mode = LoweringMode::Disabled;
    let sizes: Vec<u64> = std::env::args()
        .skip(1)
        .filter_map(|arg| {
            if arg == "--lowered" {
                mode = LoweringMode::Enabled;
                None
            } else {
                arg.parse().ok()
            }
        })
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
        let (table, root, stats) = match saturate_with_mode(&events, n, mode) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("hsdd-vtree lowering failed for n={n}: {error:?}");
                return ExitCode::FAILURE;
            }
        };
        let sat_ms = started.elapsed().as_secs_f64() * 1000.0;
        let count = count_combinations(&table, root);
        let total_firings: u64 = stats.firings_per_level.iter().sum();
        println!(
            "{{\"lane\":\"hsdd-vtree\",\"n\":{n},\"oracle\":{machine},\"count\":{count},\"count_ok\":{},\"nodes\":{},\"live\":{},\"sat_ms\":{sat_ms:.3},\"wrap_firings\":{},\"total_firings\":{total_firings}}}",
            count == machine,
            table.len(),
            live_nodes(&table, root),
            stats.wrap_firings
        );
    }
    ExitCode::SUCCESS
}
