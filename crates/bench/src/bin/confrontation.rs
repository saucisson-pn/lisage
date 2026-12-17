//! Charge dumper and measurement lane of the witness harness
//! (M2-15, issue #27, ADR-0107; the measurement lane lands with
//! M2-16, issue #28): `confrontation dump-charge <charge>
//! <argument>` serializes a charge in the standard stdin protocol on
//! stdout - the exact input the orchestrator feeds to every
//! containerized witness, so every tool builds its diagram from the
//! same bytes. `confrontation measure-charge <charge> <argument>`
//! runs the lisage lane: the same table the dumper serializes,
//! compiled into the pool's classic BDD instance, measured - one
//! JSON protocol line on stdout, the same keys the witnesses report.
//! The lisage process runs on the host (no container cap): the
//! orchestrator enforces the 1 GB rule on the reported peak.
//! The lane builds over LISAGE_THREADS independent pools when the
//! environment asks for them (M11-2, issue #161), one thread per
//! shard, merged into the measurement pool - the counts never
//! depend on the thread count.

use std::process::ExitCode;
use std::time::Instant;

use lisage_bench::confrontation::{
    Charge, ChargeError, MAXIMUM_TRUTH_TABLE_VARIABLES, load_cnf, load_pnml, load_pnml_reach,
    serialize_charge, table_lcg,
};
use lisage_core::arena::Arena;
use lisage_core::bdd::{BddController, compiler_bdd_parallel, count_nodes, count_satisfying};
use lisage_core::interface::ControllerId;
use lisage_core::observer::NoOperationObserver;
use lisage_core::transduction::ANCHOR;

/// Exit code: incorrect usage.
const CODE_USAGE: u8 = 2;

/// Environment key of the lane's core budget (M11-2, issue #161).
const THREAD_BUDGET_ENVIRONMENT_KEY: &str = "LISAGE_THREADS";

/// Default core budget of the lane: one thread - the sequential
/// compiler, today's measured protocol.
const DEFAULT_THREAD_BUDGET: usize = 1;

/// Usage line, written as-is on stderr.
const USAGE_CHARGES: &str = "charges: alea-lcg <n> | cnf <path> | pnml <path>";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("dump-charge") => run_dump_charge(&arguments[1..]),
        Some("measure-charge") => run_measure_charge(&arguments[1..]),
        _ => usage(),
    }
}

/// Usage error: the line and the exit code, printed once.
fn usage() -> ExitCode {
    eprintln!("usage: confrontation <dump-charge|measure-charge> <charge> <argument>");
    eprintln!("{USAGE_CHARGES}");
    ExitCode::from(CODE_USAGE)
}

/// Parses the charge name and argument of a subcommand.
fn parse_charge(arguments: &[String]) -> Result<(Charge, &str), ExitCode> {
    let (name_charge, argument) = match (arguments.first(), arguments.get(1)) {
        (Some(name_charge), Some(argument)) => (name_charge, argument),
        _ => return Err(usage()),
    };
    match Charge::from_name(name_charge) {
        Some(charge) => Ok((charge, argument.as_str())),
        None => {
            eprintln!("unknown charge: {name_charge}");
            eprintln!("{USAGE_CHARGES}");
            Err(ExitCode::from(CODE_USAGE))
        }
    }
}

/// `dump-charge`: serializes the charge in the standard stdin
/// protocol on stdout.
fn run_dump_charge(arguments: &[String]) -> ExitCode {
    let (charge, argument) = match parse_charge(arguments) {
        Ok(parsed) => parsed,
        Err(code) => return code,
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

/// `measure-charge`: builds the charge table through the same
/// generators the dumper reads, compiles the classic BDD instance of
/// the pool, counts the nodes and the satisfying assignments, and
/// prints the JSON protocol line.
fn run_measure_charge(arguments: &[String]) -> ExitCode {
    let (charge, argument) = match parse_charge(arguments) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let started = Instant::now();
    if charge == Charge::PnmlReach {
        let network = match lisage_bench::confrontation::load_pnml_network(argument) {
            Ok(parsed) => parsed,
            Err(error) => {
                eprintln!("confrontation: {error}");
                return ExitCode::FAILURE;
            }
        };
        // The reach variant's cross-check constant is the reachable-state
        // count (satisfactions); nodes is tool-specific, not cross-checked.
        // The lisage lane computes it symbolically (integer-keyed DD over
        // the pool, M11-8) and cross-checks against the explicit oracle:
        // a divergence is a protocol failure, never a reported number.
        // The measured block is the symbolic lane only; the explicit
        // oracle cross-check runs after the timer stops.
        let symbolic_started = Instant::now();
        let engine = std::env::var("REACH_ENGINE").unwrap_or_default();
        let result = if engine == "relprod" {
            lisage_bench::reach_symbolic::reachable_symbolic_relprod(&network)
        } else if engine == "merged" {
            lisage_bench::reach_symbolic::reachable_symbolic_merged(&network)
        } else if engine == "saturation-jacobi" {
            lisage_bench::saturation::reachable_symbolic_saturation(
                &network,
                lisage_bench::saturation::SaturationVariant::Jacobi,
            )
        } else if engine == "saturation-chained" {
            lisage_bench::saturation::reachable_symbolic_saturation(
                &network,
                lisage_bench::saturation::SaturationVariant::Chained,
            )
        } else {
            lisage_bench::reach_symbolic::reachable_symbolic(&network)
        };
        let (nodes, states) = match result {
            Ok(measured) => measured,
            Err(error) => {
                eprintln!("confrontation: {error}");
                return ExitCode::FAILURE;
            }
        };
        let symbolic_time_ms = symbolic_started.elapsed().as_secs_f64() * 1000.0;
        // The reported peak RSS is the peak of the measurement itself,
        // captured now: the explicit oracle cross-check runs after the
        // timer stops and must not inflate rss_max_kib (its marking
        // enumeration dominates the process peak - 123 MiB on n12).
        let measured_peak_rss_kib = peak_rss_kib();
        if lisage_bench::reach_symbolic::trace_enabled() {
            let trace = lisage_bench::reach_symbolic::OpTrace::global();
            let relaxed = std::sync::atomic::Ordering::Relaxed;
            let dump = |name: &str, st: &lisage_bench::reach_symbolic::OpStats| {
                let calls = st.calls.load(relaxed);
                let hits = st.hits.load(relaxed);
                format!(
                    "{{\"op\":\"{name}\",\"calls\":{calls},\"hits\":{hits},\"misses\":{},\"nodes\":{},\"time_ms\":{:.3}}}",
                    calls.saturating_sub(hits),
                    st.nodes.load(relaxed),
                    st.nanos.load(relaxed) as f64 / 1.0e6
                )
            };
            // firings_by_level is filled only by the saturation engines.
            let firings = match lisage_bench::saturation::SaturationTrace::global().stats() {
                Some(guard) => {
                    let stats = guard.as_ref().expect("installed");
                    let mut rows = String::new();
                    for (level, row) in stats.firings_by_level.iter().enumerate() {
                        for (index, firings) in row.iter().enumerate() {
                            let count = firings.load(relaxed);
                            if count > 0 {
                                if !rows.is_empty() {
                                    rows.push(',');
                                }
                                rows.push_str(&format!(
                                    "{{\"level\":{level},\"transition\":{index},\"firings\":{count}}}"
                                ));
                            }
                        }
                    }
                    format!("[{rows}]")
                }
                None => "[]".to_string(),
            };
            let rounds = trace.rounds.load(relaxed);
            let engine_name =
                std::env::var("REACH_ENGINE").unwrap_or_else(|_| "frontier".to_string());
            // op_annotations and memo_invalidate are filled only by the
            // saturation engines (iteration 2 of issue #167).
            let (op_annotations, memo_invalidate) =
                match lisage_bench::saturation::SaturationTrace::global().stats() {
                    Some(guard) => {
                        let stats = guard.as_ref().expect("installed");
                        let annotations = stats
                            .op_annotations
                            .iter()
                            .map(|(index, reads_below_writes)| {
                                format!(
                                    "{{\"op\":{index},\"reads_below_writes\":{reads_below_writes}}}"
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(",");
                        (
                            format!("[{annotations}]"),
                            stats.memo_invalidate.load(relaxed),
                        )
                    }
                    None => ("[]".to_string(), 0),
                };
            eprintln!(
                "{{\"schema\":\"v2\",\"tool\":\"lisage\",\"engine\":\"{engine_name}\",\"model\":\"{argument}\",\"charge\":\"{}\",\"parameters\":{{}},\"stats_enabled\":true,\"repeats\":1,\"time_ms\":{symbolic_time_ms:.3},\"time_min_ms\":{symbolic_time_ms:.3},\"time_max_ms\":{symbolic_time_ms:.3},\"time_stats_off_ms\":{symbolic_time_ms:.3},\"ops\":[{},{},{},{},{{\"op\":\"memo_invalidate\",\"calls\":{memo_invalidate},\"hits\":null,\"misses\":null,\"nodes\":0,\"time_ms\":0.0}}],\"firings_by_level\":{firings},\"op_annotations\":{op_annotations}}}",
                charge.label(),
                dump("image", &trace.image),
                dump("union", &trace.union),
                dump("difference", &trace.difference),
                format!(
                    "{{\"op\":\"fixpoint_round\",\"calls\":{rounds},\"hits\":null,\"misses\":null,\"nodes\":0,\"time_ms\":0.0}}"
                ),
            );
        }
        match load_pnml_reach(argument) {
            Ok(oracle) if oracle == states => {}
            Ok(oracle) => {
                eprintln!(
                    "confrontation: symbolic lane counted {states} reachable markings, the explicit oracle counts {oracle}"
                );
                return ExitCode::FAILURE;
            }
            Err(error) => {
                eprintln!("confrontation: {error}");
                return ExitCode::FAILURE;
            }
        }
        let _ = started;
        println!(
            "{{\"tool\":\"lisage\",\"variant\":\"{}\",\"charge\":\"{}\",\"parameters\":{{\"model\":\"{}\"}},\"time_ms\":{:.3},\"rss_max_kib\":{},\"nodes\":{},\"satisfactions\":{}}}",
            charge.variant(),
            charge.label(),
            argument,
            symbolic_time_ms,
            measured_peak_rss_kib,
            nodes,
            states
        );
        return ExitCode::SUCCESS;
    }
    let (number_variables, table) = match charge_table(&charge, argument) {
        Ok(built) => built,
        Err(error) => {
            eprintln!("confrontation: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut pool = Arena::new(
        ControllerId(0),
        BddController::new(number_variables),
        Box::new(NoOperationObserver),
    );
    let root = compiler_bdd_parallel(&mut pool, ANCHOR, number_variables, &table, lane_threads());
    let nodes = match count_nodes(&pool, root) {
        Ok(counted) => counted,
        Err(error) => {
            eprintln!("confrontation: {error}");
            return ExitCode::FAILURE;
        }
    };
    let satisfactions = match count_satisfying(&pool, root, number_variables) {
        Ok(counted) => counted,
        Err(error) => {
            eprintln!("confrontation: {error}");
            return ExitCode::FAILURE;
        }
    };
    let time_ms = started.elapsed().as_secs_f64() * 1000.0;
    println!(
        "{{\"tool\":\"lisage\",\"variant\":\"{}\",\"charge\":\"{}\",\"parameters\":{{\"n\":\"{}\"}},\"time_ms\":{:.3},\"rss_max_kib\":{},\"nodes\":{},\"satisfactions\":{}}}",
        charge.variant(),
        charge.label(),
        number_variables,
        time_ms,
        peak_rss_kib(),
        nodes,
        satisfactions
    );
    ExitCode::SUCCESS
}

/// Core budget of the lisage lane (M11-2, issue #161): from
/// LISAGE_THREADS, default 1 - the sequential compiler, today's
/// measured protocol. The budget is disclosed in the run README of
/// the campaign next to the witnesses' worker counts; the canonic
/// result never depends on it.
fn lane_threads() -> usize {
    std::env::var(THREAD_BUDGET_ENVIRONMENT_KEY)
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|threads| *threads > 0)
        .unwrap_or(DEFAULT_THREAD_BUDGET)
}

/// Builds the charge table - the same generator the serialization
/// reads, so the lane measures the same input the witnesses receive.
fn charge_table(charge: &Charge, argument: &str) -> Result<(u32, Vec<bool>), ChargeError> {
    match charge {
        Charge::AleaLcg => {
            let number_variables =
                argument
                    .parse::<u32>()
                    .map_err(|_| ChargeError::GuardViolated {
                        charge: charge.label(),
                        detail: format!("unreadable variable count: {argument}"),
                    })?;
            if number_variables == 0 || number_variables > MAXIMUM_TRUTH_TABLE_VARIABLES {
                return Err(ChargeError::GuardViolated {
                    charge: charge.label(),
                    detail: format!(
                        "variable count {number_variables} outside 1..={MAXIMUM_TRUTH_TABLE_VARIABLES}"
                    ),
                });
            }
            Ok((number_variables, table_lcg(number_variables)))
        }
        Charge::Cnf => load_cnf(argument),
        Charge::Pnml => load_pnml(argument),
        Charge::PnmlReach => unreachable!("handled above"),
    }
}

/// Peak resident set of the process in KiB - the whole-process peak
/// the containerized witnesses report equivalently. On Linux it
/// reads VmHWM of /proc/self/status.
#[cfg(target_os = "linux")]
fn peak_rss_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kib = rest.trim().trim_end_matches("kB").trim();
            if let Ok(value) = kib.parse::<u64>() {
                return value;
            }
        }
    }
    0
}

/// Peak resident set elsewhere: the lane targets the Linux hosts of
/// the confrontation (the containerized witnesses report the same
/// whole-process peak); the honest report is zero, never a guess.
#[cfg(not(target_os = "linux"))]
fn peak_rss_kib() -> u64 {
    0
}
