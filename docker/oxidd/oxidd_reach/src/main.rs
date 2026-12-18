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
const MAX_VARIABLES: u32 = 256;

fn inner_node_capacity() -> usize {
    std::env::var("OXIDD_INNER_CAPACITY")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(INNER_NODE_CAPACITY_DEFAULT)
}

fn apply_cache_capacity() -> usize {
    std::env::var("OXIDD_APPLY_CACHE_CAPACITY")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(APPLY_CACHE_CAPACITY_DEFAULT)
}

fn worker_threads() -> u32 {
    std::env::var("OXIDD_THREADS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(WORKER_THREADS_DEFAULT)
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
    places: Vec<(String, u64)>,
    transitions: Vec<String>,
    arcs: Vec<(String, String)>,
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let pattern = format!("{}=\"", name);
    let hit = tag.find(&pattern)? + pattern.len();
    let end = tag[hit..].find('"')? + hit;
    Some(tag[hit..end].to_string())
}

/// Minimal PNML reader (flat net, one page, unit arcs, 1-safe guard),
/// mirroring docker/pnml_mini.c.
fn parse_pnml(doc: &str) -> Result<Net, String> {
    let mut places = Vec::new();
    let mut transitions = Vec::new();
    let mut arcs = Vec::new();
    let mut rest = doc;
    while let Some(pos) = rest.find("<place ") {
        let tag_end = rest[pos..].find('>').ok_or("unterminated place tag")? + pos;
        let id = attribute(&rest[pos..tag_end], "id").ok_or("place without id")?;
        let body_start = tag_end + 1;
        let close = rest[body_start..].find("</place>").ok_or("unclosed place")? + body_start;
        let body = &rest[body_start..close];
        let initial = body
            .find("<initialMarking>")
            .and_then(|p| body[p..].find("<text>").map(|t| p + t + "<text>".len()))
            .map(|t| {
                let digits: String = body[t..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                digits.parse::<u64>().unwrap_or(0)
            })
            .unwrap_or(0);
        if initial > 1 {
            return Err(format!("model is not 1-safe (place {id} has {initial} tokens)"));
        }
        places.push((id, initial));
        rest = &rest[close..];
    }
    rest = doc;
    while let Some(pos) = rest.find("<transition ") {
        let tag_end = rest[pos..].find('>').ok_or("unterminated transition tag")? + pos;
        transitions.push(attribute(&rest[pos..tag_end], "id").ok_or("transition without id")?);
        rest = &rest[tag_end..];
    }
    rest = doc;
    while let Some(pos) = rest.find("<arc ") {
        let tag_end = rest[pos..].find('>').ok_or("unterminated arc tag")? + pos;
        let tag = &rest[pos..tag_end];
        arcs.push((
            attribute(tag, "source").ok_or("arc without source")?,
            attribute(tag, "target").ok_or("arc without target")?,
        ));
        rest = &rest[tag_end..];
    }
    if places.is_empty() || places.len() as u32 > MAX_VARIABLES / 2 {
        return Err(format!("unsupported place count {}", places.len()));
    }
    Ok(Net { places, transitions, arcs })
}

fn main() -> AllocResult<()> {
    let charge = std::env::args().nth(1).unwrap_or_else(|| "stdin".to_string());
    let mut input = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).expect("failed to read stdin");
    let net = parse_pnml(&input).map_err(|e| {
        eprintln!("oxidd_reach: {e}");
        std::process::exit(1);
    })?;
    let p = net.places.len() as u32;
    if std::env::var("OXIDD_REACH_DEBUG").is_ok() {
        eprintln!("places={} transitions={} arcs={} initial={:?}",
            net.places.len(), net.transitions.len(), net.arcs.len(),
            net.places.iter().map(|(_, m)| *m).collect::<Vec<_>>());
    }

    // Library initialization, outside the measured block.
    let manager_ref = new_manager(inner_node_capacity(), apply_cache_capacity(), worker_threads());
    manager_ref.with_manager_exclusive(|manager| {
        manager.add_vars(2 * p);
    });

    let start = std::time::Instant::now();
    let stats_on = std::env::var("OXIDD_STATS").is_ok();
    let mut op_calls: Vec<(&'static str, u64)> = vec![
        ("and", 0), ("or", 0), ("xor", 0), ("apply_exists", 0), ("substitute", 0), ("fixpoint_round", 0),
    ];
    let mut op_nanos: Vec<(&'static str, u128)> = vec![
        ("and", 0), ("or", 0), ("xor", 0), ("apply_exists", 0), ("substitute", 0), ("fixpoint_round", 0),
    ];
    let mut count_op = |op: &'static str, t: std::time::Instant| {
        if stats_on {
            if let Some(e) = op_calls.iter_mut().find(|(o, _)| *o == op) { e.1 += 1; }
            if let Some(e) = op_nanos.iter_mut().find(|(o, _)| *o == op) { e.1 += t.elapsed().as_nanos(); }
        }
    };
    let (satisfactions, nodes, time_ms) = manager_ref.with_manager_shared(|manager| {
        let cur: Vec<BDDFunction> = (0..p).map(|i| BDDFunction::var(manager, 2 * i)).collect::<AllocResult<Vec<_>>>()?;
        let nxt: Vec<BDDFunction> = (0..p).map(|i| BDDFunction::var(manager, 2 * i + 1)).collect::<AllocResult<Vec<_>>>()?;

        // Merged transition relation over the interleaved variables.
        let mut relation = BDDFunction::f(manager);
        for t in &net.transitions {
            let mut pre_mask: u64 = 0;
            let mut post_mask: u64 = 0;
            for (source, target) in &net.arcs {
                if target == t {
                    if let Some(index) = net.places.iter().position(|(id, _)| id == source) {
                        pre_mask |= 1 << index;
                    }
                }
                if source == t {
                    if let Some(index) = net.places.iter().position(|(id, _)| id == target) {
                        post_mask |= 1 << index;
                    }
                }
            }
            let mut conj = BDDFunction::t(manager);
            for i in 0..p as usize {
                if (pre_mask >> i) & 1 == 1 {
                    let t0 = std::time::Instant::now();
                    let r = conj.and(&cur[i])?;
                    count_op("and", t0);
                    conj = r;
                }
            }
            for i in 0..p as usize {
                let pre = ((pre_mask >> i) & 1) == 1;
                let post = ((post_mask >> i) & 1) == 1;
                // next_i = (x_i AND NOT pre) OR post
                let next_i = if post {
                    BDDFunction::t(manager)
                } else if pre {
                    BDDFunction::f(manager)
                } else {
                    cur[i].clone()
                };
                // x'_i <-> next_i
                let t0 = std::time::Instant::now();
                let eq = nxt[i].xor(&next_i)?.not()?;
                count_op("xor", t0);
                let t0 = std::time::Instant::now();
                let r = conj.and(&eq)?;
                count_op("and", t0);
                conj = r;
            }
            let t0 = std::time::Instant::now();
            let r = relation.or(&conj)?;
            count_op("or", t0);
            relation = r;
        }

        // Initial marking over the current variables.
        let mut visited = BDDFunction::t(manager);
        for (i, (_, initial)) in net.places.iter().enumerate() {
            let lit = if *initial > 0 { cur[i].clone() } else { cur[i].not()? };
            let t0 = std::time::Instant::now();
            let r = visited.and(&lit)?;
            count_op("and", t0);
            visited = r;
        }

        // Rename next vars onto current vars (MCC adapter pattern).
        let rename_vars: Vec<u32> = (0..p).map(|i| 2 * i + 1).collect();
        let rename_repl: Vec<BDDFunction> = (0..p).map(|i| cur[i as usize].clone()).collect();
        let rename = Subst::new(rename_vars, rename_repl);
        // Abstract the CURRENT variables: the image is over the next vars.
        let mut cur_cube = BDDFunction::t(manager);
        for i in 0..p {
            cur_cube = cur_cube.and(&cur[i as usize])?;
        }

        // Fixpoint: visited <- visited OR relnext(visited, relation).
        loop {
            count_op("fixpoint_round", std::time::Instant::now());
            let t0 = std::time::Instant::now();
            let image = visited.apply_exists(BooleanOperator::And, &relation, &cur_cube)?;
            count_op("apply_exists", t0);
            let t0 = std::time::Instant::now();
            let renamed = image.substitute(&rename)?;
            count_op("substitute", t0);
            let t0 = std::time::Instant::now();
            let next = visited.or(&renamed)?;
            count_op("or", t0);
            if next == visited {
                break;
            }
            visited = next;
        }

        // visited depends only on the p current variables: the count over
        // all 2p levels is the reachable count times 2^p.
        // u128: at 2p = 64 levels the minterm count overflows u64.
        let mut cache = SatCountCache::<u128, std::collections::hash_map::RandomState>::default();
        let minterms =
            visited.sat_count::<u128, std::collections::hash_map::RandomState>(2 * p, &mut cache);
        let satisfactions = minterms / (1u128 << p);
        let nodes = visited.node_count();
        let time_ms = start.elapsed().as_secs_f64() * 1000.0;
        Ok((satisfactions, nodes, time_ms))
    })?;

    let rss = rss_max_kib();
    if stats_on {
        let mut trace = format!("{{\"tool\":\"oxidd\",\"charge\":\"{charge}\",\"total_ms\":{time_ms:.3},\"ops\":[");
        for (i, (op, calls)) in op_calls.iter().enumerate() {
            let nanos = op_nanos[i].1;
            let sep = if i + 1 == op_calls.len() { "" } else { "," };
            trace.push_str(&format!("{{\"op\":\"{op}\",\"calls\":{calls},\"time_ms\":{:.3}}}{sep}", nanos as f64 / 1.0e6));
        }
        trace.push_str("]}");
        eprintln!("{trace}");
    }
    println!(
        "{{\"tool\":\"oxidd\",\"variant\":\"reach\",\"representation\":\"grouped\",\"charge\":\"{}\",\"parameters\":{{\"p\":\"{}\"}},\"time_ms\":{:.3},\"rss_max_kib\":{},\"nodes\":{},\"satisfactions\":{}}}",
        charge, p, time_ms, rss, nodes, satisfactions
    );
    Ok(())
}
