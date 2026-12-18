#!/usr/bin/env python3
"""Regenerate the ablation effects table from the trace JSON alone
(iteration 4, issue #167, acceptance criterion 3: one command
regenerates the table, never hand-written).

Reads bench/traces/<engine>-<model>-<config_id>.json and writes
bench/traces/ablation-effects.json and ablation-effects.md:
- one row per (factor, engine, model): delta nodes, delta median
  stats-off time, delta rss, delta per-op calls, with repetition bounds
  where the trace carries them;
- an interactions section for the targeted combos;
- a negative-results section: effects inside the repetition noise are
  reported as such, with the bounds;
- the instrumentation overhead per trace (stats on vs stats off).
"""

import glob
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
TRACES = os.path.join(HERE, "traces")

# (config_id, factor label) pairs: each ablation config against base.
FACTOR_CONFIGS = [
    ("no-collapse", "collapse off"),
    ("default-on", "default on"),
    ("no-memo", "memo off"),
    ("no-memo-chained", "memo off (chained engine)"),
    ("tower", "representation tower"),
    ("tower-collapse-on", "tower + collapse forced on"),
    ("no-collapse-tower", "tower + collapse off"),
]

# Scheduling factor: read off the base traces (jacobi vs chained).
SCHEDULING = ("saturation-chained", "saturation-jacobi", "chained vs jacobi")

ORACLE = {
    "erk-000001": 13,
    "philosophers-n6": 416,
    "philosophers-n10": 23168,
    "collapse-demo": 2,
}


def load_traces():
    traces = {}
    for path in glob.glob(os.path.join(TRACES, "*-*-*.json")):
        name = os.path.basename(path)[:-5]
        if name.startswith("lisage-"):
            continue  # the pre-ablation v2 traces are not ablation configs
        with open(path) as handle:
            trace = json.load(handle)
        # The engine may itself contain a dash (saturation-jacobi):
        # the key comes from the trace content, not the file name.
        config_id = trace["config_id"]
        key = (trace["engine"], trace["model"], config_id)
        traces[key] = trace
    return traces


def op_calls(trace):
    return {op["op"]: op["calls"] for op in trace.get("ops", [])}


def row(trace, base):
    delta = {
        "delta_nodes": (trace["nodes"] or 0) - (base["nodes"] or 0),
        "delta_time_off_ms": round(
            trace["time_stats_off_ms"] - base["time_stats_off_ms"], 3
        ),
        "delta_rss_kib": trace["rss_max_kib"] - base["rss_max_kib"],
        "delta_calls": {
            op: trace_calls - base_calls
            for op, trace_calls in op_calls(trace).items()
            for base_calls in [op_calls(base).get(op, 0)]
        },
        "time_off_bounds_ms": [
            trace["time_stats_off_min_ms"],
            trace["time_stats_off_max_ms"],
        ],
        "base_time_off_bounds_ms": [
            base["time_stats_off_min_ms"],
            base["time_stats_off_max_ms"],
        ],
    }
    return delta


def main():
    traces = load_traces()
    oracle_failures = []
    for key, trace in sorted(traces.items()):
        expected = ORACLE.get(trace["model"])
        if trace.get("oracle") != "ok":
            oracle_failures.append(
                {"trace": key, "reason": "binary oracle cross-check failed"}
            )
        elif expected is not None and trace.get("satisfactions") != expected:
            oracle_failures.append(
                {
                    "trace": key,
                    "reason": f"satisfactions {trace.get('satisfactions')} != {expected}",
                }
            )

    effects = []
    for config_id, label in FACTOR_CONFIGS:
        for (engine, model, cfg), trace in sorted(traces.items()):
            if cfg != config_id:
                continue
            base = traces.get((engine, model, "base"))
            if base is None and engine == "tower":
                # The representation factor is read against the flat
                # saturation-chained base on the same model.
                base = traces.get(("saturation-chained", model, "base"))
            if base is None:
                continue
            effects.append(
                {
                    "factor": label,
                    "config_id": config_id,
                    "engine": engine,
                    "model": model,
                    **row(trace, base),
                }
            )

    # Scheduling factor from the base traces.
    scheduling = []
    for model in sorted({key[1] for key in traces}):
        chained = traces.get(("saturation-chained", model, "base"))
        jacobi = traces.get(("saturation-jacobi", model, "base"))
        if chained and jacobi:
            scheduling.append(
                {
                    "factor": SCHEDULING[2],
                    "engine": "saturation-chained vs saturation-jacobi",
                    "model": model,
                    **row(chained, jacobi),
                }
            )

    # Instrumentation overhead per trace.
    overhead = [
        {
            "engine": trace["engine"],
            "model": trace["model"],
            "config_id": trace["config_id"],
            "time_stats_on_ms": trace["time_ms"],
            "time_stats_off_ms": trace["time_stats_off_ms"],
            "overhead_ms": round(trace["time_ms"] - trace["time_stats_off_ms"], 3),
            "overhead_pct": round(
                100.0
                * (trace["time_ms"] - trace["time_stats_off_ms"])
                / max(trace["time_stats_off_ms"], 1e-9),
                1,
            ),
        }
        for trace in sorted(
            traces.values(), key=lambda t: (t["engine"], t["model"], t["config_id"])
        )
    ]

    # Negative results: |delta time| inside the union of repetition bounds.
    negative = []
    for effect in effects:
        # The time effect is significant only when the repetition intervals
        # of the two configs do not overlap; otherwise it is noise.
        trace_lo, trace_hi = effect["time_off_bounds_ms"]
        base_lo, base_hi = effect["base_time_off_bounds_ms"]
        if trace_hi < base_lo or trace_lo > base_hi:
            continue
        negative.append(
            {
                "factor": effect["factor"],
                "engine": effect["engine"],
                "model": effect["model"],
                "delta_time_off_ms": effect["delta_time_off_ms"],
                "trace_bounds_ms": [trace_lo, trace_hi],
                "base_bounds_ms": [base_lo, base_hi],
                "note": "repetition intervals overlap; the time effect is not measurable beyond noise",
            }
        )

    document = {
        "schema": "v2",
        "oracle_failures": oracle_failures,
        "effects": effects,
        "scheduling": scheduling,
        "negative_results": negative,
        "instrumentation_overhead": overhead,
    }
    with open(os.path.join(TRACES, "ablation-effects.json"), "w") as handle:
        json.dump(document, handle, indent=2)
        handle.write("\n")

    lines = [
        "# Ablation effects (iteration 4, issue #167)",
        "",
        "Generated by `python3 bench/ablation_effects.py` from the trace JSON alone.",
        "",
        f"Oracle failures: {len(oracle_failures)}",
        "",
        "## Effects per factor (delta vs base, same engine and model)",
        "",
        "| factor | engine | model | d nodes | d time off (ms) | d rss (KiB) | d calls |",
        "|---|---|---|---|---|---|---|",
    ]
    for effect in effects:
        calls = ", ".join(
            f"{op}: {delta:+d}"
            for op, delta in sorted(effect["delta_calls"].items())
            if delta
        )
        lines.append(
            f"| {effect['factor']} | {effect['engine']} | {effect['model']} | "
            f"{effect['delta_nodes']:+d} | {effect['delta_time_off_ms']:+.3f} | "
            f"{effect['delta_rss_kib']:+d} | {calls or '-'} |"
        )
    lines += [
        "",
        "## Scheduling (chained vs jacobi, base traces)",
        "",
        "| engine | model | d nodes | d time off (ms) | d rss (KiB) | d calls |",
        "|---|---|---|---|---|---|",
    ]
    for effect in scheduling:
        calls = ", ".join(
            f"{op}: {delta:+d}"
            for op, delta in sorted(effect["delta_calls"].items())
            if delta
        )
        lines.append(
            f"| {effect['engine']} | {effect['model']} | {effect['delta_nodes']:+d} | "
            f"{effect['delta_time_off_ms']:+.3f} | {effect['delta_rss_kib']:+d} | {calls or '-'} |"
        )
    lines += ["", "## Negative results (inside repetition noise)", ""]
    if negative:
        for item in negative:
            lines.append(
                f"- {item['factor']} / {item['engine']} / {item['model']}: "
                f"d time {item['delta_time_off_ms']:+.3f} ms, trace {item['trace_bounds_ms']} vs base {item['base_bounds_ms']} - {item['note']}"
            )
    else:
        lines.append(
            "- none: every factor moved at least one measure beyond the repetition bounds."
        )
    lines += [
        "",
        "## Instrumentation overhead (stats on vs off, median)",
        "",
        "| engine | model | config | stats on (ms) | stats off (ms) | overhead |",
        "|---|---|---|---|---|---|",
    ]
    for item in overhead:
        lines.append(
            f"| {item['engine']} | {item['model']} | {item['config_id']} | "
            f"{item['time_stats_on_ms']} | {item['time_stats_off_ms']} | "
            f"{item['overhead_ms']:+.3f} ms ({item['overhead_pct']:+.1f}%) |"
        )
    lines.append("")
    with open(os.path.join(TRACES, "ablation-effects.md"), "w") as handle:
        handle.write("\n".join(lines))
    print(
        f"wrote ablation-effects.json/.md: {len(effects)} effect rows, "
        f"{len(scheduling)} scheduling rows, {len(negative)} negative, "
        f"{len(oracle_failures)} oracle failures"
    )


if __name__ == "__main__":
    main()
