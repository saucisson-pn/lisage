#!/usr/bin/env python3
"""Ablation bench (iteration 4, issue #167): lisage against itself, one
configuration factor at a time around the baseline, over every engine and
model. Reads the named configurations from bench/configs/registry.json -
never a bare file name - and writes one schema-v2 trace JSON per
(engine, model, config_id) into bench/traces/, plus ABLATION-MANIFEST.json.

Protocol per configuration: 1 warmup, 10 repetitions with stats ON
(per-op counters, medians), 10 repetitions with stats OFF (wall time,
median in time_stats_off_ms). Every run is oracle cross-checked by the
confrontation binary itself (REACH_ORACLE on): a non-zero exit is recorded
as "oracle": "fail" in the trace, never silently measured.

Usage: bench/run_ablation.py [path-to-confrontation-binary] [--repeats N]
"""

import json
import os
import statistics
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
TRACES = os.path.join(HERE, "traces")
REGISTRY = os.path.join(HERE, "configs", "registry.json")

MODELS = {
    "erk-000001": "crates/bench/models/erk-000001.pnml",
    "philosophers-n6": "crates/bench/models/philosophers-n6.pnml",
    "philosophers-n10": "crates/bench/models/philosophers-n10.pnml",
    "collapse-demo": "crates/bench/models/collapse-demo.pnml",
}

# Registry factor -> environment variable of the confrontation binary.
FACTOR_ENV = {
    "collapse": "REACH_COLLAPSE",
    "default": "REACH_DEFAULT",
    "memo": "REACH_MEMO",
    "representation": "REACH_REPRESENTATION",
    "engine": "REACH_ENGINE",
}


RUN_TIMEOUT_S = int(os.environ.get("ABLATION_RUN_TIMEOUT_S", "90"))


def run_once(binary, engine, model_path, config_id, factors, stats_on):
    env = dict(os.environ)
    env.pop("REACH_STATS", None)
    for factor, value in factors.items():
        env[FACTOR_ENV[factor]] = value
    env["REACH_CONFIG_ID"] = config_id
    env["REACH_CONFIGURATION"] = json.dumps(factors, sort_keys=True)
    if engine != "tower":
        env["REACH_ENGINE"] = factors.get("engine", engine)
    else:
        env["REACH_REPRESENTATION"] = "tower"
    if stats_on:
        env["REACH_STATS"] = "1"
    try:
        proc = subprocess.run(
            [binary, "measure-charge", "pnml-reach", model_path],
            cwd=ROOT,
            env=env,
            capture_output=True,
            text=True,
            timeout=RUN_TIMEOUT_S,
            check=False,
        )
    except subprocess.TimeoutExpired:
        # A run that exceeds the per-run budget (e.g. memo off on the
        # frontier engines, where the call volume explodes) is a
        # measurement result, not a hang: it is recorded as a timeout.
        return None
    return proc


def parse_runs(proc):
    """Split a run into (v2 stats line, stdout measure line, oracle ok)."""
    v2 = None
    for line in proc.stderr.splitlines():
        line = line.strip()
        if line.startswith('{"schema":"v2"'):
            v2 = json.loads(line)
    stdout = None
    for line in proc.stdout.splitlines():
        line = line.strip()
        if line.startswith('{"tool":"lisage"'):
            stdout = json.loads(line)
    return v2, stdout, proc.returncode == 0


def aggregate(binary, engine, model_name, model_path, config_id, factors, repeats):
    # Warmup (not recorded); a warmup that hits the budget means the whole
    # configuration is infeasible at this model - bail out immediately.
    if run_once(binary, engine, model_path, config_id, factors, stats_on=False) is None:
        return None
    stats_runs, off_runs, oracle_ok, timeouts = [], [], True, 0
    for _ in range(repeats):
        proc = run_once(binary, engine, model_path, config_id, factors, stats_on=True)
        if proc is None:
            timeouts += 1
            continue
        v2, _stdout, ok = parse_runs(proc)
        oracle_ok = oracle_ok and ok and v2 is not None
        if v2 is not None:
            stats_runs.append(v2)
    for _ in range(repeats):
        proc = run_once(binary, engine, model_path, config_id, factors, stats_on=False)
        if proc is None:
            timeouts += 1
            continue
        _v2, stdout, ok = parse_runs(proc)
        oracle_ok = oracle_ok and ok and stdout is not None
        if stdout is not None:
            off_runs.append(stdout)
    if timeouts >= repeats:
        return None  # every run hit the budget: infeasible config, reported as such
    if not stats_runs or not off_runs:
        raise RuntimeError(f"no usable runs for {engine}/{model_name}/{config_id}")

    first = stats_runs[0]
    times_on = [run["time_ms"] for run in stats_runs]
    times_off = [run["time_ms"] for run in off_runs]
    rss = [run.get("rss_max_kib", 0) for run in off_runs]

    # Per-op medians over the stats-on runs.
    op_names = sorted({op["op"] for run in stats_runs for op in run.get("ops", [])})
    ops_out = []
    for name in op_names:
        per_run = [
            next((op for op in run.get("ops", []) if op["op"] == name), None)
            for run in stats_runs
        ]
        calls = statistics.median(op["calls"] for op in per_run if op)
        hits = statistics.median(
            op["hits"] if op and op["hits"] is not None else 0 for op in per_run if op
        )
        misses = statistics.median(
            op["misses"] if op and op["misses"] is not None else 0
            for op in per_run
            if op
        )
        nodes = statistics.median(
            op["nodes"] if op and op["nodes"] is not None else 0 for op in per_run if op
        )
        time_ms = statistics.median(
            op["time_ms"] if op and op["time_ms"] is not None else 0.0
            for op in per_run
            if op
        )
        ops_out.append(
            {
                "op": name,
                "calls": int(calls),
                "hits": int(hits),
                "misses": int(misses),
                "nodes": int(nodes),
                "time_ms": round(time_ms, 3),
            }
        )

    firings = []
    for run in stats_runs:
        for firing in run.get("firings_by_level", []):
            key = (firing["level"], firing["transition"])
            if not any(
                f["level"] == key[0] and f["transition"] == key[1] for f in firings
            ):
                firings.append({"level": key[0], "transition": key[1], "firings": 0})
    for firing in firings:
        values = [
            f["firings"]
            for run in stats_runs
            for f in run.get("firings_by_level", [])
            if f["level"] == firing["level"] and f["transition"] == firing["transition"]
        ]
        firing["firings"] = int(statistics.median(values))

    trace = {
        "schema": "v2",
        "tool": "lisage",
        "engine": engine,
        "representation": first.get("representation", "flat"),
        "model": model_name,
        "charge": first["charge"],
        "config_id": config_id,
        "configuration": factors,
        "oracle": "ok" if oracle_ok else "fail",
        "run_timeouts": timeouts,
        "run_timeout_s": RUN_TIMEOUT_S,
        "stats_enabled": True,
        "repeats": repeats,
        "time_ms": round(statistics.median(times_on), 3),
        "time_min_ms": round(min(times_on), 3),
        "time_max_ms": round(max(times_on), 3),
        "time_stats_off_ms": round(statistics.median(times_off), 3),
        "time_stats_off_min_ms": round(min(times_off), 3),
        "time_stats_off_max_ms": round(max(times_off), 3),
        "rss_max_kib": int(statistics.median(rss)),
        "rss_max_kib_max": int(max(rss)),
        "nodes": off_runs[0].get("nodes"),
        "satisfactions": off_runs[0].get("satisfactions"),
        "ops": ops_out,
        "firings_by_level": firings,
        "op_annotations": first.get("op_annotations", []),
    }
    if "representation_detail" in first:
        trace["representation_detail"] = first["representation_detail"]
    return trace


def main():
    binary = (
        sys.argv[1]
        if len(sys.argv) > 1 and not sys.argv[1].startswith("--")
        else os.path.join(ROOT, "target", "release", "confrontation")
    )
    repeats = 10
    if "--repeats" in sys.argv:
        repeats = int(sys.argv[sys.argv.index("--repeats") + 1])
    with open(REGISTRY) as handle:
        registry = json.load(handle)
    os.makedirs(TRACES, exist_ok=True)

    written = []
    infeasible = []
    for config_id, config in registry["configs"].items():
        factors = config["factors"]
        for engine in config["engines"]:
            for model_name, model_path in MODELS.items():
                name = f"{engine}-{model_name}-{config_id}.json"
                if (
                    os.path.exists(os.path.join(TRACES, name))
                    and "--force" not in sys.argv
                ):
                    written.append(name)
                    print(f"kept {name} (exists)")
                    continue
                trace = aggregate(
                    binary, engine, model_name, model_path, config_id, factors, repeats
                )
                if trace is None:
                    print(
                        f"INFEASIBLE {name}: every run exceeded the "
                        f"{RUN_TIMEOUT_S}s budget (recorded in the manifest)"
                    )
                    infeasible.append(name)
                    continue
                with open(os.path.join(TRACES, name), "w") as handle:
                    json.dump(trace, handle, indent=2)
                    handle.write("\n")
                written.append(name)
                print(
                    f"wrote {name} oracle={trace['oracle']} nodes={trace['nodes']} "
                    f"states={trace['satisfactions']} t_off={trace['time_stats_off_ms']}ms "
                    f"timeouts={trace['run_timeouts']}",
                    flush=True,
                )

    manifest = {
        "schema": "v2",
        "lisage_rev": subprocess.run(
            ["git", "rev-parse", "HEAD"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=False,
        ).stdout.strip(),
        "lisage_branch": subprocess.run(
            ["git", "rev-parse", "--abbrev-ref", "HEAD"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=False,
        ).stdout.strip(),
        "host": os.uname().machine,
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "repeats": repeats,
        "configs": sorted(registry["configs"]),
        "traces": written,
        "infeasible": infeasible,
    }
    with open(os.path.join(TRACES, "ABLATION-MANIFEST.json"), "w") as handle:
        json.dump(manifest, handle, indent=2)
        handle.write("\n")
    print("wrote ABLATION-MANIFEST.json")


if __name__ == "__main__":
    main()
