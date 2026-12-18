//! Iteration 5 bench (issue lineage #167): the lisage lanes on the
//! dining-philosophers ring - sweep (count-only), materialized, and
//! flat saturation-chained - emitting v2 JSONL traces on stdout, one
//! line per (engine, n, repetition). Witness lanes (libsdd, oxidd) are
//! driven by bench/run_materialization.py through the same containers
//! as the confrontation campaigns; this binary is the lisage side.
//!
//! Usage: mat_bench --n 6,12,63,256,1024 --reps 3 --flat 6,12,63 \
//!        --model-dir crates/bench/models

use std::time::Instant;

use lisage_bench::charges::load_pnml_network;
use lisage_bench::hsdd::RingCount;
use lisage_bench::materialize::{
    count, dematerialize, enumerate_first, ex, materialize, membership, union,
};
use lisage_bench::saturation::{SaturationVariant, reachable_symbolic_saturation};
use lisage_bench::tower_reach::saturate_ring_bottom_up_unchecked;

/// Peak RSS of this process, from /proc (the same figure the witness
/// containers report under the 1 GB campaign cap).
fn rss_max_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            return rest
                .trim()
                .trim_end_matches("kB")
                .trim()
                .parse()
                .unwrap_or(0);
        }
    }
    0
}

fn count_json(value: RingCount) -> String {
    match value {
        RingCount::Exact(exact) => format!("{{\"kind\":\"exact\",\"value\":{exact}}}"),
        RingCount::Approx(approx) if approx.is_finite() => {
            format!("{{\"kind\":\"approx\",\"value\":{approx:.6e}}}")
        }
        RingCount::Approx(_) => "{\"kind\":\"overflow\",\"value\":null}".to_string(),
    }
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if values.is_empty() {
        return 0.0;
    }
    values[values.len() / 2]
}

/// One sampled query set: half reachable words (from the bounded
/// enumeration), half negatives (one cell corrupted into a pair-illegal
/// cell, so the answer is known without any oracle).
fn query_sample(set: &lisage_bench::materialize::Materialized, wanted: usize) -> Vec<Vec<u32>> {
    let n = set.provenance.n as usize;
    let positives = enumerate_first(set, wanted / 2);
    let mut sample = positives.clone();
    let mut index = 0usize;
    while sample.len() < wanted {
        let base = &positives[index % positives.len()];
        let position = index % n;
        let left = base[(position + n - 1) % n] as usize;
        let illegal = set.provenance.adjacent[left]
            .iter()
            .position(|&legal| !legal)
            .expect("some pair is illegal on the ring");
        let mut corrupted = base.clone();
        corrupted[position] = illegal as u32;
        sample.push(corrupted);
        index += 1;
    }
    sample
}

fn bench_materialized(n: u64, rep: usize) {
    let variant = SaturationVariant::Chained;
    let mut pool = lisage_bench::hsdd::pool_tower();

    // Build (materialize): the sweep fold plus one intern per position.
    let started = Instant::now();
    let set = materialize(&mut pool, n, variant).expect("materialize");
    let build_ms = started.elapsed().as_secs_f64() * 1000.0;
    let build_nodes = pool.live() as u64;
    let distinct_sheets = set.distinct_sheets;
    // Sheet interning hits/misses over the whole build: re-interning the
    // same masks must hit (canonical form precedes every lookup).
    let mut hits = 0u64;
    let mut misses = 0u64;
    for &mask in &set.masks {
        let (_, hit) = lisage_bench::materialize::intern_sheet(&mut pool, mask);
        if hit {
            hits += 1;
        } else {
            misses += 1;
        }
    }

    // Dematerialize counters: one round-trip (Some) and one broken
    // provenance (None, via a union).
    let started = Instant::now();
    let round_trip = dematerialize(&set);
    let demat_ok_ms = started.elapsed().as_secs_f64() * 1000.0;
    let dirty = union(&mut pool, &set, &set).expect("union");
    let started = Instant::now();
    let broken = dematerialize(&dirty);
    let demat_none_ms = started.elapsed().as_secs_f64() * 1000.0;
    assert!(broken.is_none(), "union breaks provenance");

    // Count.
    let started = Instant::now();
    let counted = count(&set);
    let count_ms = started.elapsed().as_secs_f64() * 1000.0;

    // Query: 1000 membership tests, per-op times.
    let sample = query_sample(&set, 1000);
    let mut per_op_ns = Vec::with_capacity(sample.len());
    for word in &sample {
        let started = Instant::now();
        let _ = membership(&set, word);
        per_op_ns.push(started.elapsed().as_nanos() as f64);
    }
    let query_median_ns = median(per_op_ns);

    // Predecessor: one EX over all positions.
    let started = Instant::now();
    let ex_set = ex(&mut pool, &set);
    let ex_ms = started.elapsed().as_secs_f64() * 1000.0;
    let ex_nodes = pool.live() as u64;
    assert!(ex_set.dirty, "EX breaks provenance");

    let states_json = count_json(counted);
    let round_trip_ok = round_trip.is_some();
    let demat_total_ms = demat_ok_ms + demat_none_ms;
    let rss = rss_max_kib();
    println!(
        "{{\"engine\":\"materialized\",\"n\":{n},\"rep\":{rep},\"task\":\"all\",\
\"build_ms\":{build_ms:.3},\"build_nodes\":{build_nodes},\
\"sheet_intern\":{{\"hits\":{hits},\"misses\":{misses}}},\
\"materialize\":{{\"calls\":1,\"time_ms\":{build_ms:.3}}},\
\"dematerialize\":{{\"calls\":2,\"time_ms\":{demat_total_ms:.3},\"none_count\":1}},\
\"distinct_sheets\":{distinct_sheets},\
\"count\":{{\"time_ms\":{count_ms:.3},\"states\":{states_json}}},\
\"query\":{{\"op\":\"membership\",\"n\":{n},\"samples\":1000,\"median_ns\":{query_median_ns:.0}}},\
\"ex\":{{\"time_ms\":{ex_ms:.3},\"nodes\":{ex_nodes}}},\
\"round_trip_ok\":{round_trip_ok},\"demat_ok_ms\":{demat_ok_ms:.3},\"demat_none_ms\":{demat_none_ms:.3},\
\"rss_max_kib\":{rss}}}"
    );
}

fn bench_sweep(n: u64, rep: usize) {
    let started = Instant::now();
    let sweep = saturate_ring_bottom_up_unchecked(n, SaturationVariant::Chained).expect("sweep");
    let time_ms = started.elapsed().as_secs_f64() * 1000.0;
    // Count-only lane: the sweep reports the cardinality and discards
    // its working data; there is no queryable form here by design.
    println!(
        "{{\"engine\":\"sweep\",\"n\":{n},\"rep\":{rep},\"task\":\"count-only\",\
\"time_ms\":{time_ms:.3},\"sweeps\":{},\"dd_nodes\":{},\"states\":{},\"rss_max_kib\":{}}}",
        sweep.sweeps_to_fixpoint,
        sweep.dd_nodes,
        count_json(sweep.states),
        rss_max_kib()
    );
}

fn bench_flat(n: u64, rep: usize, model_dir: &str) {
    let path = format!("{model_dir}/philosophers-n{n}.pnml");
    let network = match load_pnml_network(&path) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("mat_bench: flat lane n={n}: {error}");
            return;
        }
    };
    let started = Instant::now();
    let (nodes, states) = match reachable_symbolic_saturation(&network, SaturationVariant::Chained)
    {
        Ok(result) => result,
        Err(error) => {
            eprintln!("mat_bench: flat lane n={n}: {error}");
            return;
        }
    };
    let time_ms = started.elapsed().as_secs_f64() * 1000.0;
    println!(
        "{{\"engine\":\"flat\",\"n\":{n},\"rep\":{rep},\"task\":\"build+count\",\
\"time_ms\":{time_ms:.3},\"nodes\":{nodes},\"states\":{states},\"rss_max_kib\":{}}}",
        rss_max_kib()
    );
}

/// CTL reachability (EF) on the *real* P/T net, at the n where the
/// explicit marking domain is tractable: forward BFS for R, then a
/// backward BFS over the net's own transition relation for
/// EF(eating_0) and EF(eating_0 and eating_1). This is the same
/// semantics libsdd evaluates symbolically; the materialized form's EX
/// is the cell-automaton transposition (oracle-tested in its own
/// domain) and is not the net's transition relation.
fn bench_ctl(n: u64, rep: usize, model_dir: &str) {
    use lisage_bench::pnml::{NodeId, PlaceId};
    use std::collections::{HashMap, HashSet, VecDeque};

    let path = format!("{model_dir}/philosophers-n{n}.pnml");
    let net = load_pnml_network(&path).expect("net");
    let initial: Vec<u64> = net
        .places
        .iter()
        .map(|place| place.initial_marking)
        .collect();
    // Per-transition pre/post place index lists (unit-weight philosophers).
    let mut pre: Vec<Vec<usize>> = vec![Vec::new(); net.transition_count()];
    let mut post: Vec<Vec<usize>> = vec![Vec::new(); net.transition_count()];
    for arc in &net.arcs {
        match (&arc.source, &arc.target) {
            (NodeId::Place(src), NodeId::Transition(tgt)) => {
                let t = net
                    .transitions
                    .iter()
                    .position(|tr| &tr.identifier == tgt)
                    .expect("transition");
                let s = net.place_index(src).expect("place");
                pre[t].push(s);
            }
            (NodeId::Transition(src), NodeId::Place(tgt)) => {
                let t = net
                    .transitions
                    .iter()
                    .position(|tr| &tr.identifier == src)
                    .expect("transition");
                let s = net.place_index(tgt).expect("place");
                post[t].push(s);
            }
            _ => {}
        }
    }
    let fire = |m: &[u64], t: usize| -> Option<Vec<u64>> {
        if pre[t].iter().any(|&i| m[i] == 0) {
            return None;
        }
        let mut next = m.to_vec();
        for &i in &pre[t] {
            next[i] -= 1;
        }
        for &i in &post[t] {
            next[i] += 1;
        }
        Some(next)
    };

    // Forward BFS: the reachable set R, indexed, with the edge list
    // kept so the backward EF pass is linear in the edges.
    let started = Instant::now();
    let mut ids: HashMap<Vec<u64>, u32> = HashMap::new();
    let mut states: Vec<Vec<u64>> = Vec::new();
    let mut forward: Vec<Vec<u32>> = Vec::new();
    let mut queue: VecDeque<u32> = VecDeque::new();
    ids.insert(initial.clone(), 0);
    states.push(initial.clone());
    forward.push(Vec::new());
    queue.push_back(0);
    while let Some(id) = queue.pop_front() {
        let marking = states[id as usize].clone();
        for t in 0..net.transition_count() {
            if let Some(next) = fire(&marking, t) {
                let next_id = *ids.entry(next.clone()).or_insert_with(|| {
                    states.push(next);
                    forward.push(Vec::new());
                    queue.push_back(states.len() as u32 - 1);
                    states.len() as u32 - 1
                });
                forward[id as usize].push(next_id);
            }
        }
    }
    let build_ms = started.elapsed().as_secs_f64() * 1000.0;
    let total = states.len() as u64;
    let reverse: Vec<Vec<u32>> = {
        let mut rev: Vec<Vec<u32>> = vec![Vec::new(); states.len()];
        for (src, outs) in forward.iter().enumerate() {
            for &dst in outs {
                rev[dst as usize].push(src as u32);
            }
        }
        rev
    };

    // Backward BFS over the real relation for EF(phi) cap R.
    let ef_count = |prop: &dyn Fn(&[u64]) -> bool| -> (u64, f64) {
        let started = Instant::now();
        let mut seen: HashSet<u32> = states
            .iter()
            .enumerate()
            .filter(|(_, m)| prop(m))
            .map(|(i, _)| i as u32)
            .collect();
        let mut frontier: Vec<u32> = seen.iter().copied().collect();
        while let Some(target) = frontier.pop() {
            for &predecessor in &reverse[target as usize] {
                if seen.insert(predecessor) {
                    frontier.push(predecessor);
                }
            }
        }
        (seen.len() as u64, started.elapsed().as_secs_f64() * 1000.0)
    };

    let eat0 = net
        .place_index(&PlaceId("eating_0".to_string()))
        .expect("eating_0");
    let eat1 = net
        .place_index(&PlaceId("eating_1".to_string()))
        .expect("eating_1");
    let is_eat0 = |m: &[u64]| m[eat0] >= 1;
    let is_eat01 = |m: &[u64]| m[eat0] >= 1 && m[eat1] >= 1;
    let (ef_a, ef_a_ms) = ef_count(&is_eat0);
    let (ef_ab, ef_ab_ms) = ef_count(&is_eat01);
    println!(
        "{{\"engine\":\"lisage-explicit-ctl\",\"n\":{n},\"rep\":{rep},\"ctl\":\"EF\",\
\"satisfactions_R\":{total},\"satisfactions_EF_A_in_R\":{ef_a},\"ef_A_ms\":{ef_a_ms:.3},\
\"satisfactions_EF_AB_in_R\":{ef_ab},\"ef_AB_ms\":{ef_ab_ms:.3},\"build_ms\":{build_ms:.3},\
\"verdict_A_covers_R\":{},\"verdict_AB_empty\":{}}}",
        ef_a == total,
        ef_ab == 0
    );
}

fn main() {
    let mut n_list: Vec<u64> = vec![6, 12, 63, 256, 1024];
    let mut flat_list: Vec<u64> = vec![6, 12];
    let mut ctl_list: Vec<u64> = Vec::new();
    let mut reps = 3usize;
    let mut model_dir = "crates/bench/models".to_string();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--ctl" => {
                let raw = args.next().expect("--ctl value");
                ctl_list = raw
                    .split(',')
                    .filter(|part| !part.trim().is_empty())
                    .map(|part| part.trim().parse().expect("n"))
                    .collect();
            }
            "--n" => {
                n_list = args
                    .next()
                    .expect("--n value")
                    .split(',')
                    .map(|part| part.trim().parse().expect("n"))
                    .collect();
            }
            "--flat" => {
                let raw = args.next().expect("--flat value");
                flat_list = raw
                    .split(',')
                    .filter(|part| !part.trim().is_empty())
                    .map(|part| part.trim().parse().expect("n"))
                    .collect();
            }
            "--reps" => {
                reps = args.next().expect("--reps value").parse().expect("reps");
            }
            "--model-dir" => {
                model_dir = args.next().expect("--model-dir value");
            }
            other => panic!("unknown argument: {other}"),
        }
    }
    for &n in &n_list {
        for rep in 0..reps {
            bench_sweep(n, rep);
            bench_materialized(n, rep);
        }
    }
    for &n in &flat_list {
        for rep in 0..reps {
            bench_flat(n, rep, &model_dir);
        }
    }
    for &n in &ctl_list {
        for rep in 0..reps {
            bench_ctl(n, rep, &model_dir);
        }
    }
}
