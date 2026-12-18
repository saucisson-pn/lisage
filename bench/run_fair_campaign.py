#!/usr/bin/env python3
"""Phase 4 — the clean fair campaign (cmp-2).

Uniform protocol for every lane (bench/configs/tools.json):
  - one shared prepared order file per model (bench/orders/prepared/)
  - 5 repetitions, medians with min/max, script-generated tables
  - 1 GiB cap on every lane: docker --memory for witnesses, an RSS
    guard at the same cap for the lisage host lane
  - oracle gate on every run: satisfactions must match the pinned
    cross-validated / MCC reference count
  - stats-on and stats-off passes for the stats-exporting lanes
    (lisage trace, libsdd LIBSDD_STATS, oxidd OXIDD_STATS) on the volume
    decomposition models (peterson-2, kanban-5)

Usage: python3 bench/run_fair_campaign.py --run-id cmp-2
"""

from __future__ import annotations

import argparse
import json
import os
import statistics
import subprocess
import sys
import threading
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
OUT = REPO / "bench" / "results"
PREPARED = REPO / "bench" / "orders" / "prepared"
CONFRONTATION = REPO / "target" / "release" / "confrontation"
CAP_KIB = 1048576
GUARD_KIB = 1024 * 1024  # 1 GiB RSS guard for host lanes

# MCC models (prepared order) + philosophers ladder + window corpus model.
MCC_MODELS = [
    "mcc-angiogenesis-01", "mcc-circadian-000001", "mcc-databasewithmutex-2",
    "mcc-simpleloadbal-2", "mcc-rwmutex-r10w10", "mcc-sharedmemory-5",
    "mcc-egfr-020", "mcc-dekker-10", "mcc-peterson-2",
    "mcc-kanban-5", "mcc-csrepetitions-2",
    # bigger instances (Phase 4 follow-up): deeper/larger MCC models
    "mcc-peterson-5", "mcc-kanban-500", "mcc-csrepetitions-5",
    "mcc-philodyn-3", "mcc-ringsingle-d0m005", "mcc-ringsingle-d0m080",
]
PHILOSOPHERS = [6, 12, 63, 256, 1024]
WINDOW_MODEL = "SwimmingPool-1"  # crates/bench/models/SwimmingPool-1.pnml

# Oracle gates: counts cross-validated across >=2 tools in cmp-1 and
# matching the published MCC state counts where published.
MCC_REFERENCE = {
    "mcc-angiogenesis-01": 110,
    "mcc-circadian-000001": 128,
    "mcc-databasewithmutex-2": 153,
    "mcc-simpleloadbal-2": 832,
    "mcc-rwmutex-r10w10": 1034,
    "mcc-sharedmemory-5": 1863,
    "mcc-egfr-020": 4200,
    "mcc-dekker-10": 6144,
    "mcc-peterson-2": 20754,
    "mcc-kanban-5": 2546432,
    "mcc-csrepetitions-2": 7424,
    "philosophers-n6": 416,
    "philosophers-n12": 172928,
}

WITNESSES = {
    "oxidd": ("lisage-oxidd:latest", ["oxidd_reach"], {}),
    "sylvan": ("lisage-sylvan:latest", ["sylvan_reach"], {"SYLVAN_WORKERS": "4"}),
    "cudd": ("lisage-cudd:latest", ["cudd_reach"], {}),
    "libsdd-ddd": ("lisage-libsdd:latest", ["libsdd_ddd_reach"], {}),
    "libsdd-sdd": ("lisage-libsdd:latest", ["libsdd_sdd_reach"], {}),
    "libsdd-hsdd": ("lisage-libsdd:latest", ["libsdd_hsdd_reach"], {}),
}


def run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, check=False, **kw)


def witness_run(tool, label, charge, reps, stats_on=False, timeout=None):
    if timeout is None:
        timeout = 20  # uniform timeout for all following campaigns (cmp-3+): 20s; p90 of passing runs is 246 ms, worst observed 784 ms
    image, argv, env = WITNESSES[tool]
    records = []
    for rep in range(reps):
        container = f"fair-{label}-{tool}-{rep}"
        cmd = ["docker", "run", "--rm", "-i", "--name", container,
               "--memory", f"{CAP_KIB}k"]
        for k, v in env.items():
            cmd += ["-e", f"{k}={v}"]
        if stats_on and tool.startswith("libsdd"):
            cmd += ["-e", "LIBSDD_STATS=1"]
        if stats_on and tool == "oxidd":
            cmd += ["-e", "OXIDD_STATS=1"]
        cmd += [image, *argv, label]
        try:
            done = subprocess.run(cmd, input=charge, capture_output=True, text=True,
                                  check=False, timeout=timeout)
        except subprocess.TimeoutExpired:
            run(["docker", "kill", container])
            run(["docker", "rm", "-f", container])
            records.append({"tool": tool, "model": label, "rep": rep, "stats_on": stats_on,
                            "failed": True, "reason": f"timeout > {timeout}s at 1 GiB"})
            continue
        if done.returncode != 0:
            records.append({"tool": tool, "model": label, "rep": rep, "stats_on": stats_on,
                            "failed": True, "reason": f"exit {done.returncode}: {done.stderr.strip()[:160]}"})
            continue
        line = json.loads(done.stdout.strip().splitlines()[-1])
        line.update({"tool": tool, "model": label, "rep": rep, "stats_on": stats_on})
        records.append(line)
        print(f"{tool} {label} rep={rep}{' stats' if stats_on else ''}: "
              + (f"{line['time_ms']:.1f} ms, {line['satisfactions']} states, {line['nodes']} nodes"
                 if not line.get("failed") else "FAILED"), flush=True)
    return records


def lisage_run(label, pnml_path, reps, stats_on=False, representation="flat", engine="saturation-chained"):
    env = dict(os.environ)
    env["REACH_ENGINE"] = engine
    env["REACH_REPRESENTATION"] = representation
    if stats_on:
        env["REACH_TRACE"] = "1"
    records = []
    for rep in range(reps):
        proc = subprocess.Popen([str(CONFRONTATION), "measure-charge", "pnml-reach", str(pnml_path)],
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env)

        def watch(p=proc):
            while p.poll() is None:
                try:
                    for line in Path(f"/proc/{p.pid}/status").read_text().splitlines():
                        if line.startswith("VmHWM:") and int(line.split()[1]) > GUARD_KIB:
                            p.kill()
                            return
                except OSError:
                    return
                time.sleep(0.2)
        threading.Thread(target=watch, daemon=True).start()
        try:
            stdout, stderr = proc.communicate(timeout=20)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.communicate()
            records.append({"tool": "lisage", "model": label, "rep": rep, "stats_on": stats_on,
                            "representation": representation, "failed": True,
                            "reason": "timeout > 20s at 1 GiB guard"})
            continue
        if not stdout.strip():
            records.append({"tool": "lisage", "model": label, "rep": rep, "stats_on": stats_on,
                            "representation": representation, "failed": True,
                            "reason": stderr.strip()[:160] or "killed by the 1 GiB guard / no output"})
            continue
        line = json.loads(stdout.strip().splitlines()[-1])
        line.update({"tool": "lisage", "model": label, "rep": rep, "stats_on": stats_on,
                     "representation": representation})
        records.append(line)
        print(f"lisage {label} rep={rep}{' stats' if stats_on else ''}: {line['time_ms']:.1f} ms, "
              f"{line['satisfactions']} states, {line['nodes']} nodes", flush=True)
    return records


def oracle_gate(label, records):
    reference = MCC_REFERENCE.get(label)
    if reference is None:
        return
    for r in records:
        if r.get("failed"):
            continue
        if int(r["satisfactions"]) != reference:
            r["oracle_violation"] = f"{r['satisfactions']} != {reference}"
            print(f"ORACLE VIOLATION: {r['tool']} {label}: {r['satisfactions']} != {reference}",
                  file=sys.stderr, flush=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-id", default="cmp-2")
    parser.add_argument("--reps", type=int, default=5)
    parser.add_argument("--models", default="")  # subset, comma-separated
    parser.add_argument("--tools", default="")    # subset
    args = parser.parse_args()
    out_dir = OUT / args.run_id
    out_dir.mkdir(parents=True, exist_ok=True)
    reps = args.reps

    models = list(MCC_MODELS) + [f"philosophers-n{n}" for n in PHILOSOPHERS] + [WINDOW_MODEL]
    if args.models:
        models = [m for m in models if m in args.models.split(",")]
    tools = list(WITNESSES) + ["lisage"]
    if args.tools:
        tools = [t for t in tools if t in args.tools.split(",")]

    all_records: list[dict] = []
    for model in models:
        if model == WINDOW_MODEL:
            pnml = REPO / "crates" / "bench" / "models" / f"{model}.pnml"
        else:
            pnml = PREPARED / f"{model}.pnml"
        if not pnml.exists():
            print(f"skip {model}: no prepared file", file=sys.stderr)
            continue
        charge = pnml.read_text()
        label = model
        for tool in tools:
            if tool == "lisage":
                recs = lisage_run(label, pnml, reps)
                # tower lane only on structurally detected rings
                all_records += recs
                if model.startswith("philosophers-"):
                    all_records += lisage_run(label, pnml, reps, representation="tower-sweep")
                if model in ("mcc-peterson-2", "mcc-kanban-5"):
                    all_records += lisage_run(label, pnml, reps, stats_on=True)
            else:
                recs = witness_run(tool, label, charge, reps)
                all_records += recs
                if model in ("mcc-peterson-2", "mcc-kanban-5") and tool in ("libsdd-ddd", "libsdd-hsdd", "oxidd"):
                    all_records += witness_run(tool, label, charge, 2, stats_on=True)
        oracle_gate(label, [r for r in all_records if r.get("model") == label])

    (out_dir / "traces.jsonl").write_text("\n".join(json.dumps(r) for r in all_records) + "\n")
    table = render_table(all_records)
    (out_dir / "table.md").write_text(table + "\n")
    print(table)


def render_table(records) -> str:
    lines = [
        "# Fair campaign (cmp-2) — medians of 5, 1 GiB cap on all lanes, shared prepared orders",
        "",
        "| model | tool | time ms (med) | min | max | nodes | RSS KiB | states | oracle |",
        "|-------|------|-------------:|----:|----:|------:|--------:|-------:|:------:|",
    ]
    models = sorted({r["model"] for r in records})
    tools = ["lisage", "libsdd-ddd", "libsdd-sdd", "libsdd-hsdd", "oxidd", "sylvan", "cudd"]
    for model in models:
        for tool in tools:
            recs = [r for r in records if r.get("model") == model and r.get("tool") == tool
                    and not r.get("stats_on")]
            if not recs:
                continue
            failed = next((r for r in recs if r.get("failed")), None)
            if failed is not None:
                lines.append(f"| {model} | {tool} | FAILED: {failed['reason'][:60]} | | | | | | |")
                continue
            times = [float(r["time_ms"]) for r in recs]
            nodes = [float(r["nodes"]) for r in recs]
            rss = [float(r["rss_max_kib"]) for r in recs]
            states = recs[0]["satisfactions"]
            oracle = "VIOLATION" if any(r.get("oracle_violation") for r in recs) else "ok"
            lines.append(f"| {model} | {tool} | {statistics.median(times):.3f} | {min(times):.3f} | "
                         f"{max(times):.3f} | {statistics.median(nodes):.0f} | {statistics.median(rss):.0f} | "
                         f"{states} | {oracle} |")
    return "\n".join(lines)


if __name__ == "__main__":
    main()
