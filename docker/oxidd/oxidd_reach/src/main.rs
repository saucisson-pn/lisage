//! Problem-level witness for OxiDD (M11-8, issue #167): reads a 1-safe
//! PNML model on stdin, computes the reachable-state space by symbolic
//! fixpoint following the MCC adapter pattern (bdd-benchmark's
//! oxidd/adapter.h): interleaved variables (2i = current marking of
//! place i, 2i+1 = next), one `apply_exists(AND, rel, next_cube)` plus a
//! `substitute` renaming primed onto unprimed per round. Variant
//! "reach"; the cross-check constant is satisfactions = the reachable
//! marking count, nodes = the node count of the reachable-set BDD.

use oxidd::bdd::{new_manager, BDDFunction};
use oxidd::util::AllocResult;
use oxidd::util::SatCountCache;
use oxidd::{BooleanFunction, BooleanFunctionQuant, BooleanOperator, Function, FunctionSubst, Manager, ManagerRef, Subst};

const INNER_NODE_CAPACITY_DEFAULT: usize = 1 << 22;
const APPLY_CACHE_CAPACITY_DEFAULT: usize = 1 << 20;
const WORKER_THREADS_DEFAULT: u32 = 1;
const MAX_VARIABLES: u32 = 128;
/// Variables per place in the interleaved layout: 2i = current marking
/// of place i, 2i+1 = next marking.
const VARIABLES_PER_PLACE: u32 = 2;

/// Nanoseconds per millisecond: the statistics export's unit conversion.
const NANOS_PER_MILLI: f64 = 1.0e6;

/// Environment key enabling the statistics export (one JSON line on
/// stderr at the end of a run).
const STATISTICS_ENVIRONMENT_KEY: &str = "OXIDD_STATISTICS";

/// A place, transition or arc identifier of the PNML model.
#[derive(Clone, PartialEq, Eq)]
struct Identifier(String);

/// Reads a numeric environment setting; a set-but-unparseable value is
/// an error, never a silent fallback.
fn environment_number<T: std::str::FromStr>(name: &str, fallback: T) -> Result<T, String> {
    match std::env::var(name) {
        Ok(raw) => raw
            .parse::<T>()
            .map_err(|_| format!("{name}={raw} is not a valid number")),
        Err(_) => Ok(fallback),
    }
}

fn inner_node_capacity() -> Result<usize, String> {
    environment_number("OXIDD_INNER_CAPACITY", INNER_NODE_CAPACITY_DEFAULT)
}

fn apply_cache_capacity() -> Result<usize, String> {
    environment_number("OXIDD_APPLY_CACHE_CAPACITY", APPLY_CACHE_CAPACITY_DEFAULT)
}

fn worker_threads() -> Result<u32, String> {
    environment_number("OXIDD_THREADS", WORKER_THREADS_DEFAULT)
}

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

struct Net {
    places: Vec<(Identifier, u64)>,
    transitions: Vec<Identifier>,
    arcs: Vec<(Identifier, Identifier)>,
}

fn attribute(tag: &str, name: &str) -> Option<Identifier> {
    let pattern = format!("{}=\"", name);
    let hit = tag.find(&pattern)? + pattern.len();
    let end = tag[hit..].find('"')? + hit;
    Some(Identifier(tag[hit..end].to_string()))
}

/// Minimal PNML reader (flat net, one page, unit arcs, 1-safe guard),
/// mirroring docker/pnml_mini.c.
fn parse_pnml(doc: &str) -> Result<Net, String> {
    let mut places = Vec::new();
    let mut transitions = Vec::new();
    let mut arcs = Vec::new();
    let mut rest = doc;
    while let Some(position) = rest.find("<place ") {
        let tag_end = rest[position..].find('>').ok_or("unterminated place tag")? + position;
        let id = attribute(&rest[position..tag_end], "id").ok_or("place without id")?;
        let body_start = tag_end + 1;
        let close = rest[body_start..].find("</place>").ok_or("unclosed place")? + body_start;
        let body = &rest[body_start..close];
        let initial = match body.find("<initialMarking>") {
            None => 0,
            Some(marking_start) => {
                let text_start = body[marking_start..]
                    .find("<text>")
                    .ok_or("initialMarking without text")?
                    + marking_start
                    + "<text>".len();
                let text_end = body[text_start..]
                    .find("</text>")
                    .ok_or("unterminated marking text")?
                    + text_start;
                body[text_start..text_end]
                    .parse::<u64>()
                    .map_err(|_| format!("malformed initial marking {:?}", &body[text_start..text_end]))?
            }
        };
        if initial > 1 {
            return Err(format!("model is not 1-safe (place {} has {initial} tokens)", id.0));
        }
        places.push((id, initial));
        rest = &rest[close..];
    }
    rest = doc;
    while let Some(position) = rest.find("<transition ") {
        let tag_end = rest[position..].find('>').ok_or("unterminated transition tag")? + position;
        transitions.push(attribute(&rest[position..tag_end], "id").ok_or("transition without id")?);
        rest = &rest[tag_end..];
    }
    rest = doc;
    while let Some(position) = rest.find("<arc ") {
        let tag_end = rest[position..].find('>').ok_or("unterminated arc tag")? + position;
        let tag = &rest[position..tag_end];
        arcs.push((
            attribute(tag, "source").ok_or("arc without source")?,
            attribute(tag, "target").ok_or("arc without target")?,
        ));
        rest = &rest[tag_end..];
    }
    if places.is_empty() || places.len() as u32 > MAX_VARIABLES / VARIABLES_PER_PLACE {
        return Err(format!("unsupported place count {}", places.len()));
    }
    Ok(Net { places, transitions, arcs })
}


/// Pre/post masks of one transition over the place bits.
fn transition_masks(net: &Net, transition: &Identifier) -> (u64, u64) {
    let mut pre_mask: u64 = 0;
    let mut post_mask: u64 = 0;
    for (source, target) in &net.arcs {
        if target == transition {
            if let Some(index) = net.places.iter().position(|(id, _)| id == source) {
                pre_mask |= 1 << index;
            }
        }
        if source == transition {
            if let Some(index) = net.places.iter().position(|(id, _)| id == target) {
                post_mask |= 1 << index;
            }
        }
    }
    (pre_mask, post_mask)
}

/// Conjunction of one transition: enabledness literals on the current
/// variables and the next-state equations x'_i <-> next_i.
fn transition_relation(
    manager: &Manager,
    current_variables: &[BDDFunction],
    next_variables: &[BDDFunction],
    pre_mask: u64,
    post_mask: u64,
) -> AllocResult<BDDFunction> {
    let mut conjunction = BDDFunction::t(manager);
    let place_count = current_variables.len();
    for i in 0..place_count {
        if (pre_mask >> i) & 1 == 1 {
            let started = std::time::Instant::now();
            conjunction = conjunction.and(&current_variables[i])?;
            count_operation("and", started);
        }
    }
    for i in 0..place_count {
        let pre = ((pre_mask >> i) & 1) == 1;
        let post = ((post_mask >> i) & 1) == 1;
        // next_i = (x_i AND NOT pre) OR post
        let next_value = if post {
            BDDFunction::t(manager)
        } else if pre {
            BDDFunction::f(manager)
        } else {
            current_variables[i].clone()
        };
        // x'_i <-> next_i
        let started = std::time::Instant::now();
        let equation = next_variables[i].xor(&next_value)?.not()?;
        count_operation("xor", started);
        let started = std::time::Instant::now();
        conjunction = conjunction.and(&equation)?;
        count_operation("and", started);
    }
    Ok(conjunction)
}

/// Merged transition relation over the interleaved variables.
fn build_relation(
    manager: &Manager,
    net: &Net,
    current_variables: &[BDDFunction],
    next_variables: &[BDDFunction],
) -> AllocResult<BDDFunction> {
    let mut relation = BDDFunction::f(manager);
    for transition in &net.transitions {
        let (pre_mask, post_mask) = transition_masks(net, transition);
        let conjunction =
            transition_relation(manager, current_variables, next_variables, pre_mask, post_mask)?;
        let started = std::time::Instant::now();
        relation = relation.or(&conjunction)?;
        count_operation("or", started);
    }
    Ok(relation)
}

/// Initial marking over the current variables.
fn initial_marking(
    manager: &Manager,
    net: &Net,
    current_variables: &[BDDFunction],
) -> AllocResult<BDDFunction> {
    let mut marking = BDDFunction::t(manager);
    for (i, (_, initial)) in net.places.iter().enumerate() {
        let literal = if *initial > 0 {
            current_variables[i].clone()
        } else {
            current_variables[i].not()?
        };
        let started = std::time::Instant::now();
        marking = marking.and(&literal)?;
        count_operation("and", started);
    }
    Ok(marking)
}

/// Fixpoint: visited <- visited OR relnext(visited, relation), renaming
/// the primed variables of the image back onto the current ones (MCC
/// adapter pattern).
fn reach_fixpoint(
    manager: &Manager,
    mut visited: BDDFunction,
    relation: &BDDFunction,
    current_variables: &[BDDFunction],
    place_count: u32,
) -> AllocResult<BDDFunction> {
    let rename_vars: Vec<u32> = (0..place_count).map(|i| VARIABLES_PER_PLACE * i + 1).collect();
    let rename_replacements: Vec<BDDFunction> =
        (0..place_count).map(|i| current_variables[i as usize].clone()).collect();
    let rename = Subst::new(rename_vars, rename_replacements);
    // Abstract the CURRENT variables: the image is over the next vars.
    let mut current_cube = BDDFunction::t(manager);
    for i in 0..place_count {
        current_cube = current_cube.and(&current_variables[i as usize])?;
    }
    loop {
        let started = std::time::Instant::now();
        let image = visited.apply_exists(BooleanOperator::And, relation, &current_cube)?;
        count_operation("apply_exists", started);
        let started = std::time::Instant::now();
        let renamed = image.substitute(&rename)?;
        count_operation("substitute", started);
        let started = std::time::Instant::now();
        let next_set = visited.or(&renamed)?;
        count_operation("or", started);
        count_operation("fixpoint_round", std::time::Instant::now());
        if next_set == visited {
            break;
        }
        visited = next_set;
    }
    Ok(visited)
}

/// One operation's counters of the statistics export.
#[derive(Default)]
struct OperationCounters {
    calls: u64,
    nanos: u128,
}

fn main() -> AllocResult<()> {
    let charge = std::env::args().nth(1).unwrap_or_else(|| "stdin".to_string());
    let mut input = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).expect("failed to read stdin");
    let net = parse_pnml(&input).map_err(|e| {
        eprintln!("oxidd_reach: {e}");
        std::process::exit(1);
    })?;
    let place_count = net.places.len() as u32;
    if std::env::var("OXIDD_REACH_DEBUG").is_ok() {
        eprintln!("places={} transitions={} arcs={} initial={:?}",
            net.places.len(), net.transitions.len(), net.arcs.len(),
            net.places.iter().map(|(_, m)| *m).collect::<Vec<_>>());
    }

    // Library initialization, outside the measured block.
    let configuration = || -> Result<(usize, usize, u32), String> {
        Ok((inner_node_capacity()?, apply_cache_capacity()?, worker_threads()?))
    };
    let (inner_capacity, apply_cache, threads) = match configuration() {
        Ok(values) => values,
        Err(error) => {
            eprintln!("oxidd_reach: {error}");
            std::process::exit(2);
        }
    };
    let manager_ref = new_manager(inner_capacity, apply_cache, threads);
    manager_ref.with_manager_exclusive(|manager| {
        manager.add_vars(VARIABLES_PER_PLACE * place_count);
    });

    let statistics_enabled = std::env::var(STATISTICS_ENVIRONMENT_KEY).is_ok();
    let mut operation_counters: Vec<(&'static str, OperationCounters)> = vec![
        ("and", OperationCounters::default()),
        ("or", OperationCounters::default()),
        ("xor", OperationCounters::default()),
        ("apply_exists", OperationCounters::default()),
        ("substitute", OperationCounters::default()),
        ("fixpoint_round", OperationCounters::default()),
    ];
    let mut count_operation = |operation: &'static str, started: std::time::Instant| {
        if statistics_enabled {
            if let Some(entry) = operation_counters.iter_mut().find(|(name, _)| *name == operation)
            {
                entry.1.calls += 1;
                entry.1.nanos += started.elapsed().as_nanos();
            }
        }
    };

    let start = std::time::Instant::now();
    let (satisfactions, nodes, time_ms) = manager_ref.with_manager_shared(|manager| {
        let current_variables: Vec<BDDFunction> = (0..place_count)
            .map(|i| BDDFunction::var(manager, VARIABLES_PER_PLACE * i))
            .collect::<AllocResult<Vec<_>>>()?;
        let next_variables: Vec<BDDFunction> = (0..place_count)
            .map(|i| BDDFunction::var(manager, VARIABLES_PER_PLACE * i + 1))
            .collect::<AllocResult<Vec<_>>>()?;

        let relation = build_relation(manager, &net, &current_variables, &next_variables)?;
        let visited = initial_marking(manager, &net, &current_variables)?;
        let visited = reach_fixpoint(manager, visited, &relation, &current_variables, place_count)?;

        // visited depends only on the p current variables: the count over
        // all 2p levels is the reachable count times 2^p.
        // u128: at 2p = 64 levels the minterm count reaches
        // reachable * 2^32, and the intermediate 2^64 scale overflows u64.
        let mut cache = SatCountCache::<u128, std::collections::hash_map::RandomState>::default();
        let minterms = visited
            .sat_count::<u128, std::collections::hash_map::RandomState>(
                VARIABLES_PER_PLACE * place_count,
                &mut cache,
            );
        let satisfactions = minterms / (1u128 << place_count);
        let nodes = visited.node_count();
        let time_ms = start.elapsed().as_secs_f64() * 1000.0;
        Ok((satisfactions, nodes, time_ms))
    })?;

    let rss = rss_max_kib();
    println!(
        "{{\"tool\":\"oxidd\",\"variant\":\"reach\",\"charge\":\"{}\",\"parameters\":{{\"places\":\"{}\"}},\"time_ms\":{:.3},\"rss_max_kib\":{},\"nodes\":{},\"satisfactions\":{}}}",
        charge, place_count, time_ms, rss, nodes, satisfactions
    );
    if statistics_enabled {
        let mut trace = format!(
            "{{\"tool\":\"oxidd\",\"charge\":\"{charge}\",\"total_ms\":{time_ms:.3},\"operations\":["
        );
        for (index, (operation, counters)) in operation_counters.iter().enumerate() {
            let separator = if index + 1 == operation_counters.len() {
                ""
            } else {
                ","
            };
            trace.push_str(&format!(
                "{{\"operation\":\"{operation}\",\"calls\":{},\"time_ms\":{:.3}}}{separator}",
                counters.calls,
                counters.nanos as f64 / NANOS_PER_MILLI
            ));
        }
        trace.push_str("]}");
        eprintln!("{trace}");
    }
    Ok(())
}
