//! Ablation report driver (ADR-0114, step 4): writes the ablation
//! matrix of the full-reduction family over the philosophers charge to
//! bench-results/ablation-adr0114/report.json. The hardware hash is
//! passed verbatim from `make machine-fingerprint` (--hardware-hash).

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut hardware_hash = "unknown".to_string();
    let mut out_path = "bench-results/ablation-adr0114/report.json".to_string();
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
    let report = lisage_bench::ablation::report(&[3, 4, 5, 6, 7, 8], &hardware_hash);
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
