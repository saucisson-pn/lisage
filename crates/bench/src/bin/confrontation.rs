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
        let representation =
            std::env::var("REACH_REPRESENTATION").unwrap_or_else(|_| "flat".to_string());
        // Ablation configuration (iteration 4): the named configuration of
        // the bench registry, echoed verbatim in every trace line.
        let config_id = std::env::var("REACH_CONFIG_ID").unwrap_or_else(|_| "base".to_string());
        let configuration =
            std::env::var("REACH_CONFIGURATION").unwrap_or_else(|_| "{}".to_string());
        // Tower representation (iteration 3): when the net decomposes
        // into replicated modules of 4 places (the ring), the reachable
        // set is represented by the constant-size tower and counted by
        // structural folds; the flat oracle still cross-checks the count.
        // The gate's verdict is reported in the result as `tower_gate`.
        let mut tower_gate = String::new();
        if representation == "tower" || representation == "tower-sweep" {
            // Step-1 gate, loud and early: every transition is classified
            // in module coordinates. A non-local footprint is an immediate
            // explicit error, never a silent count; a chain (empty closure)
            // or a non-ring net falls back to the flat lanes with the
            // fallback announced in the trace and the result. No
            // place-count fallback: a net whose place count is divisible
            // by 4 is not thereby a ring, and the tower closure on a
            // non-ring counts wrong (caught by the explicit oracle on
            // egfr-020 / simpleloadbal-2).
            use lisage_bench::tower_reach::DecompositionError;
            let gate = lisage_bench::tower_reach::decompose(&network);
            let certificate = match &gate {
                Err(DecompositionError::NonLocalFootprint { .. }) => {
                    eprintln!("confrontation: tower lane refused: {gate:?}");
                    return ExitCode::FAILURE;
                }
                Ok(certificate) if certificate.chain => {
                    tower_gate = "chain: empty closure, announced flat-lane fallback".to_string();
                    eprintln!(
                        "confrontation: tower lane: chain (empty closure), announced flat-lane fallback"
                    );
                    None
                }
                Ok(certificate) => Some(certificate),
                Err(_) => {
                    tower_gate = "not a ring of 4-place modules, announced flat-lane fallback"
                        .to_string();
                    eprintln!("confrontation: tower lane: {tower_gate}");
                    None
                }
            };
            if let Some(certificate) = certificate {
                let n = certificate.positions;
                // tower-sweep: the bottom-up saturation on the cyclic
                // controller (module derived by the generalist engine,
                // position sweeps with the wrap-around closure) instead of
                // the closed-form fold - same count, measured honestly.
                let tower = if representation == "tower-sweep" {
                    let sweep = match lisage_bench::tower_reach::saturate_ring_bottom_up(
                        certificate,
                        lisage_bench::saturation::SaturationVariant::Chained,
                    ) {
                        Ok(sweep) => sweep,
                        Err(error) => {
                            eprintln!("confrontation: {error}");
                            return ExitCode::FAILURE;
                        }
                    };
                    lisage_bench::tower_reach::TowerReach {
                        dd_nodes: sweep.dd_nodes,
                        controller_nodes: 6,
                        residual_diversity: sweep.module_cells as u64,
                        states: sweep.states,
                    }
                } else {
                    match lisage_bench::tower_reach::reach_tower(certificate) {
                        Ok(tower) => tower,
                        Err(error) => {
                            eprintln!("confrontation: {error}");
                            return ExitCode::FAILURE;
                        }
                    }
                };
                let tower_time_ms = symbolic_started.elapsed().as_secs_f64() * 1000.0;
                if let Err(failure) =
                    cross_check_oracle(argument, tower.states, network.place_count())
                {
                    eprintln!("confrontation: {failure}");
                    return ExitCode::FAILURE;
                }
                if lisage_bench::reach_symbolic::trace_enabled() {
                    eprintln!(
                        "{{\"schema\":\"v2\",\"tool\":\"lisage\",\"engine\":\"tower\",\"representation\":\"hierarchical\",\"config_id\":\"{config_id}\",\"configuration\":{configuration},\"model\":\"{argument}\",\"charge\":\"{}\",\"parameters\":{{\"n\":{n}}},\"stats_enabled\":true,\"repeats\":1,\"time_ms\":{tower_time_ms:.3},\"time_min_ms\":{tower_time_ms:.3},\"time_max_ms\":{tower_time_ms:.3},\"time_stats_off_ms\":{tower_time_ms:.3},\"representation_detail\":{{\"controller_nodes\":{},\"dd_nodes\":{},\"residual_diversity\":{}}},\"ops\":[],\"firings_by_level\":[],\"op_annotations\":[]}}",
                        charge.label(),
                        tower.controller_nodes,
                        tower.dd_nodes,
                        tower.residual_diversity,
                    );
                }
                // The count prints as an exact integer while it fits
                // u128, as a float beyond, and as null beyond f64
                // (n > ~1020): always a valid JSON number or null.
                let satisfactions_json = match tower.states {
                    lisage_bench::hsdd::RingCount::Exact(value) => value.to_string(),
                    lisage_bench::hsdd::RingCount::Approx(value) if value.is_finite() => {
                        format!("{value:e}")
                    }
                    lisage_bench::hsdd::RingCount::Approx(_) => "null".to_string(),
                };
                let variant_label = if representation == "tower-sweep" {
                    "reach-tower-sweep"
                } else {
                    "reach-tower"
                };
                // Step 4: library verify mode, behind a flag, independent
                // of the bench oracle gate above. One flat symbolic round
                // over the actual net; any new state is a loud failure.
                let tower_verify = if std::env::var("REACH_TOWER_VERIFY").as_deref() == Ok("1") {
                    let started = Instant::now();
                    match lisage_bench::tower_reach::verify_tower_against_net(
                        certificate,
                        &network,
                        lisage_bench::saturation::SaturationVariant::Chained,
                    ) {
                        Ok(report) if report.verified => {
                            format!("ok ({:.3} ms)", started.elapsed().as_secs_f64() * 1000.0)
                        }
                        Ok(report) => {
                            eprintln!(
                                "confrontation: tower verify failed: tower {:?} vs flat {}",
                                report.tower_states, report.flat_states
                            );
                            return ExitCode::FAILURE;
                        }
                        Err(error) => {
                            eprintln!("confrontation: tower verify error: {error}");
                            return ExitCode::FAILURE;
                        }
                    }
                } else {
                    "off".to_string()
                };
                println!(
                    "{{\"tool\":\"lisage\",\"variant\":\"{variant_label}\",\"representation\":\"hierarchical\",\"config_id\":\"{config_id}\",\"configuration\":{configuration},\"charge\":\"{}\",\"parameters\":{{\"n\":{n}}},\"time_ms\":{tower_time_ms:.3},\"rss_max_kib\":{},\"nodes\":{},\"satisfactions\":{},\"tower_verify\":\"{tower_verify}\"}}",
                    charge.label(),
                    peak_rss_kib(),
                    tower.dd_nodes,
                    satisfactions_json
                );
                return ExitCode::SUCCESS;
            }
        }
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
                "{{\"schema\":\"v2\",\"tool\":\"lisage\",\"engine\":\"{engine_name}\",\"representation\":\"{representation}\",\"config_id\":\"{config_id}\",\"configuration\":{configuration},\"model\":\"{argument}\",\"charge\":\"{}\",\"parameters\":{{}},\"stats_enabled\":true,\"repeats\":1,\"time_ms\":{symbolic_time_ms:.3},\"time_min_ms\":{symbolic_time_ms:.3},\"time_max_ms\":{symbolic_time_ms:.3},\"time_stats_off_ms\":{symbolic_time_ms:.3},\"ops\":[{},{},{},{},{{\"op\":\"memo_invalidate\",\"calls\":{memo_invalidate},\"hits\":null,\"misses\":null,\"nodes\":0,\"time_ms\":0.0}}],\"firings_by_level\":{firings},\"op_annotations\":{op_annotations}}}",
                charge.label(),
                dump("image", &trace.image),
                dump("union", &trace.union),
                dump("difference", &trace.difference),
                format!(
                    "{{\"op\":\"fixpoint_round\",\"calls\":{rounds},\"hits\":null,\"misses\":null,\"nodes\":0,\"time_ms\":0.0}}"
                ),
            );
        }
        if let Err(failure) = cross_check_oracle(
            argument,
            lisage_bench::hsdd::RingCount::Exact(u128::from(states)),
            network.place_count(),
        ) {
            eprintln!("confrontation: {failure}");
            return ExitCode::FAILURE;
        }
        let _ = started;
        let tower_gate = if tower_gate.is_empty() {
            "none".to_string()
        } else {
            tower_gate
        };
        println!(
            "{{\"tool\":\"lisage\",\"variant\":\"{}\",\"representation\":\"{}\",\"config_id\":\"{config_id}\",\"configuration\":{configuration},\"charge\":\"{}\",\"parameters\":{{\"model\":\"{}\"}},\"time_ms\":{:.3},\"rss_max_kib\":{},\"nodes\":{},\"satisfactions\":{},\"tower_gate\":\"{tower_gate}\"}}",
            charge.variant(),
            representation,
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

/// Explicit-oracle cross-check guard. The oracle enumerates every
/// reachable marking in a HashSet<Vec<u64>>; on a wide model (e.g.
/// philosophers-n16 flat: 9.6M markings x 64 places) that allocation
/// exceeds the machine and the process is OOM-killed. The cross-check
/// therefore runs only within the place bound, unless REACH_ORACLE
/// forces it (`on`) or skips it (`off`); a skipped cross-check is
/// reported on stderr, never silent.
const ORACLE_PLACE_BOUND: usize = 48;

fn cross_check_oracle(
    argument: &str,
    counted: lisage_bench::hsdd::RingCount,
    place_count: usize,
) -> Result<(), String> {
    match std::env::var("REACH_ORACLE").as_deref() {
        Ok("off") => {
            eprintln!("confrontation: explicit oracle cross-check skipped (REACH_ORACLE=off)");
            return Ok(());
        }
        Ok("on") => {}
        _ if place_count > ORACLE_PLACE_BOUND => {
            eprintln!(
                "confrontation: explicit oracle cross-check skipped (p={place_count} > {ORACLE_PLACE_BOUND}; the enumeration would OOM)"
            );
            return Ok(());
        }
        _ => {}
    }
    match load_pnml_reach(argument) {
        Ok(oracle) if counted == lisage_bench::hsdd::RingCount::Exact(u128::from(oracle)) => Ok(()),
        Ok(oracle) => Err(format!(
            "symbolic lane counted {counted} reachable markings, the explicit oracle counts {oracle}"
        )),
        Err(error) => Err(format!("{error}")),
    }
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
