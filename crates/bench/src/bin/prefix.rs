//! Prefix bench driver (ADR-0114): cumulative activation of the R-*
//! rules in chain order on the CNF charge uf20-01, deposited to
//! bench-results/prefix-adr0114/report.json. The hardware hash is
//! passed verbatim from `make machine-fingerprint` (--hardware-hash).

use std::process::ExitCode;

// The counting allocator (ADR-0113): the binary installs it so the
// per-row alloc_count/alloc_bytes are measured, not zero.
#[global_allocator]
static ALLOCATOR: lisage_core::counting::CountingAllocator =
    lisage_core::counting::CountingAllocator;

fn main() -> ExitCode {
    let mut hardware_hash = "unknown".to_string();
    let mut out_path = "bench-results/prefix-adr0114/report.json".to_string();
    let mut charge = "cnf".to_string();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--hardware-hash" => {
                hardware_hash = args.next().unwrap_or_else(|| "unknown".to_string());
            }
            "--out" => {
                out_path = args.next().unwrap_or_else(|| out_path.clone());
            }
            "--charge" => {
                charge = args.next().unwrap_or_else(|| charge.clone());
            }
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::from(2);
            }
        }
    }
    let (label, variables, table) = match charge.as_str() {
        "cnf" => match lisage_bench::charges::load_cnf("crates/bench/models/uf20-01.cnf") {
            Ok(loaded) => ("uf20-01.cnf".to_string(), loaded.0, loaded.1),
            Err(error) => {
                eprintln!("cannot load the CNF charge: {error}");
                return ExitCode::FAILURE;
            }
        },
        lcg => {
            let Some(variables) = lcg.strip_prefix("lcg:").and_then(|n| n.parse::<u32>().ok())
            else {
                eprintln!("unknown charge: {charge} (cnf | lcg:<n>)");
                return ExitCode::from(2);
            };
            let table = lisage_bench::charges::table_lcg(variables);
            (format!("lcg-{variables}"), variables, table)
        }
    };
    let report =
        lisage_bench::prefix::report_with_charge(&label, variables, &table, &hardware_hash);
    if let Some(parent) = std::path::Path::new(&out_path).parent()
        && std::fs::create_dir_all(parent).is_err()
    {
        eprintln!("cannot create {parent:?}");
        return ExitCode::FAILURE;
    }
    match std::fs::write(&out_path, &report) {
        Ok(()) => {
            println!("wrote {out_path}");
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cannot write {out_path}: {error}");
            ExitCode::FAILURE
        }
    }
}
