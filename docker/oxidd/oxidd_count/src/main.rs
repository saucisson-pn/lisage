//! Local differential witness for OxiDD (M2-15, issue #27, ADR-0107
//! pattern: local Docker only, never in CI).
//!
//! Reads on stdin: `n` (number of variables) then `2^n` values `0`/`1`
//! (truth table, same input format as `cudd_count`). Optional argv[1]:
//! the charge label serialized in the JSON line. Writes on stdout one
//! JSON line in the confrontation protocol (same key order as the
//! orchestrator, `scripts/bench_confrontation.py`): `tool`,
//! `variant`, `charge`, `parameters`, `time_ms`, `rss_max_kib`,
//! `nodes`, `satisfactions`.
//!
//! Measured block (protocol): input reading + diagram construction +
//! verification counting. Library initialization (manager, variables) is
//! outside the block. Peak RSS is the whole-process `VmHWM` (one fresh
//! container per measurement, orchestrator convention).

use oxidd::bdd::{BDDFunction, new_manager};
use oxidd::util::AllocResult;
use oxidd::{BooleanFunction, BooleanOperator, Function, Manager, ManagerRef};

/// Default capacity of the manager's unique table (witness sizing, not a
/// protocol value): sized for the real charges (ERK-PT-000001 needs
/// 9 721 nodes). Overridable via `OXIDD_INNER_CAPACITY` for the large-n
/// crossover charges (M2-15, issue #27).
const INNER_NODE_CAPACITY_DEFAULT: usize = 1 << 20;
/// Default capacity of the manager's apply cache (witness sizing, not a
/// protocol value). Overridable via `OXIDD_APPLY_CACHE_CAPACITY`.
const APPLY_CACHE_CAPACITY_DEFAULT: usize = 1 << 20;
/// Default worker threads: counting is single-threaded, one worker is
/// enough (the measured protocol today). Overridable via `OXIDD_THREADS`
/// (M11-1, issue #160).
const WORKER_THREADS_DEFAULT: u32 = 1;

/// Capacity of the manager's unique table, from the environment if set.
fn inner_node_capacity() -> usize {
    std::env::var("OXIDD_INNER_CAPACITY")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(INNER_NODE_CAPACITY_DEFAULT)
}

/// Capacity of the manager's apply cache, from the environment if set.
fn apply_cache_capacity() -> usize {
    std::env::var("OXIDD_APPLY_CACHE_CAPACITY")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(APPLY_CACHE_CAPACITY_DEFAULT)
}
/// Worker threads: from OXIDD_THREADS when set, the compiled default
/// otherwise - the axis turns the multi-threaded capability on when a
/// campaign asks for it (M11-1, issue #160).
fn worker_threads() -> u32 {
    std::env::var("OXIDD_THREADS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(WORKER_THREADS_DEFAULT)
}
/// Maximum number of variables pre-declared at init (the `pnml` charges use
/// 2p <= 24): declaring the variables upfront keeps library initialization
/// outside the measured block.
const MAX_VARIABLES: u32 = 24;

/// Seconds-to-milliseconds factor of the protocol's `time_ms`.
const MILLISECONDS_PER_SECOND: f64 = 1000.0;

/// Peak process RSS in kibibytes (`VmHWM` of `/proc/self/status`).
fn rss_max_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("failed to read /proc/self/status");
    for line in status.lines() {
        if let Some(values) = line.strip_prefix("VmHWM:") {
            return values
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<u64>().ok())
                .expect("unexpected VmHWM line");
        }
    }
    panic!("VmHWM absent from /proc/self/status");
}

fn main() -> AllocResult<()> {
    let charge = std::env::args().nth(1).unwrap_or_else(|| "stdin".to_string());
    // Library initialization, outside the measured block.
    let manager_ref = new_manager(inner_node_capacity(), apply_cache_capacity(), worker_threads());
    manager_ref.with_manager_exclusive(|manager| {
        manager.add_vars(MAX_VARIABLES);
    });
    // Measured block: input reading + construction + verification counting.
    let start = std::time::Instant::now();
    let mut input = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).expect("failed to read stdin");
    let mut tokens = input.split_whitespace();
    let n: u32 = tokens
        .next()
        .expect("missing variable count")
        .parse()
        .expect("invalid variable count");
    assert!(n <= MAX_VARIABLES, "n exceeds the pre-declared variables");
    let table: Vec<bool> = tokens.map(|token| token == "1").collect();
    assert_eq!(table.len(), 1usize << n, "truth table size mismatch");
    let satisfactions = table.iter().filter(|value| **value).count() as u64;
    let function = manager_ref.with_manager_shared(|manager| {
        let vars: Vec<BDDFunction> = (0..n)
            .map(|var| BDDFunction::var(manager, var))
            .collect::<AllocResult<Vec<_>>>()?;
        // Bottom-up Shannon expansion: layer starts as the 2^n constants,
        // then each level combines pairs with ITE(var, high, low).
        let mut layer: Vec<BDDFunction> = table
            .iter()
            .map(|&value| {
                if value {
                    BDDFunction::t(manager)
                } else {
                    BDDFunction::f(manager)
                }
            })
            .collect();
        // bit l of the table index = variable l, variable 0 at the root
        // (same convention as the internal mini-BDD witness): combine
        // entries that differ in bit `level`, i.e. at stride 2^level.
        for level in (0..n).rev() {
            let stride = 1usize << level;
            let mut next = Vec::with_capacity(stride);
            for j in 0..stride {
                next.push(vars[level as usize].ite(&layer[j + stride], &layer[j])?);
            }
            layer = next;
        }
        Ok(layer[0].clone())
    })?;
    // node_count() counts reachable nodes including terminals - the same
    // convention as the internal mini-BDD witness
    // (crates/bench/src/witness_bdd.rs), pinned by the CI tests.
    let nodes = function.node_count();
    let time_ms = start.elapsed().as_secs_f64() * MILLISECONDS_PER_SECOND;
    let rss = rss_max_kib();
    println!(
        "{{\"tool\":\"oxidd\",\"variant\":\"bdd\",\"charge\":\"{charge}\",\"parameters\":{{\"n\":\"{n}\"}},\"time_ms\":{time_ms:.3},\"rss_max_kib\":{rss},\"nodes\":{nodes},\"satisfactions\":{satisfactions}}}"
    );
    Ok(())
}
