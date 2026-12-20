//! Prefix bench driver (ADR-0114): cumulative activation of the R-*
//! rules in chain order on the CNF charge uf20-01, deposited to
//! bench-results/prefix-adr0114/report.json. The hardware hash is
//! passed verbatim from `make machine-fingerprint` (--hardware-hash).

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut hardware_hash = "unknown".to_string();
    let mut out_path = "bench-results/prefix-adr0114/report.json".to_string();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--hardware-hash" => {
                hardware_hash = args.next().unwrap_or_else(|| "unknown".to_string());
            }
            "--out" => {
                out_path = args.next().unwrap_or_else(|| out_path.clone());
            }
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::from(2);
            }
        }
    }
    let (variables, table) =
        match lisage_bench::charges::load_cnf("crates/bench/models/uf20-01.cnf") {
            Ok(loaded) => loaded,
            Err(error) => {
                eprintln!("cannot load the CNF charge: {error}");
                return ExitCode::FAILURE;
            }
        };
    let report = lisage_bench::prefix::report(variables, &table, &hardware_hash);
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
