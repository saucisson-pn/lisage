//! Charge dumper of the witness harness (M2-15, issue #27,
//! ADR-0107): `confrontation dump-charge <charge> <argument>`
//! serializes a charge in the standard stdin protocol on stdout - the
//! exact input the orchestrator feeds to every containerized
//! witness, so every tool builds its diagram from the same bytes. The
//! lisage measurement lane lands with M2-16 (issue #28); this binary
//! carries no measurement.

use std::process::ExitCode;

use lisage_bench::confrontation::{Charge, serialize_charge};

/// Exit code: incorrect usage.
const CODE_USAGE: u8 = 2;

/// Usage line, written as-is on stderr.
const USAGE_CHARGES: &str = "charges: alea-lcg <n> | cnf <path> | pnml <path>";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.first().map(String::as_str) != Some("dump-charge") {
        eprintln!("usage: confrontation dump-charge <charge> <argument>");
        eprintln!("{USAGE_CHARGES}");
        return ExitCode::from(CODE_USAGE);
    }
    let (name_charge, argument) = match (arguments.get(1), arguments.get(2)) {
        (Some(name_charge), Some(argument)) => (name_charge, argument),
        _ => {
            eprintln!("usage: confrontation dump-charge <charge> <argument>");
            eprintln!("{USAGE_CHARGES}");
            return ExitCode::from(CODE_USAGE);
        }
    };
    let Some(charge) = Charge::from_name(name_charge) else {
        eprintln!("unknown charge: {name_charge}");
        eprintln!("{USAGE_CHARGES}");
        return ExitCode::from(CODE_USAGE);
    };
    match serialize_charge(&charge, argument) {
        Ok(serialized) => {
            print!("{serialized}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("confrontation: {error}");
            ExitCode::FAILURE
        }
    }
}
