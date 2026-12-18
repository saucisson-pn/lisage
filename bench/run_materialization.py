#!/usr/bin/env python3
"""Iteration 5 bench driver (issue lineage #167): materialization of the
sweep closure vs the sweep (count-only), the flat saturation-chained
lane, and the libsdd / oxidd witnesses, on the dining-philosophers ring
at n = 6, 12, 63, 256, 1024.

Protocol v2: repetitions with medians, every witness in a container
capped at 1 GiB (campaign-class memory limit), lisage lanes on the host
reporting their own peak RSS, JSONL traces under bench/results/<run-id>/,
and a script-generated markdown table from those traces only. A witness
timeout or cap breach is a failed measurement, never a silent one.

Usage: python3 bench/run_materialization.py --run-id mat-1 --reps 3
"""

from __future__ import annotations

import argparse
import json
import statistics
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
RESULTS = REPO / "bench" / "results"
SCRATCH = REPO / "target" / "order-exp" / "mat-models"

N_VALUES = [6, 12, 63, 256, 1024]
# The flat lane is host-side and uncapped by construction; it is run at
# the small n only (its DD grows exponentially, that growth is the
# headline, not a measurement target beyond n=63).
FLAT_N_VALUES = [6, 12, 63]
# oxidd is compiled with a 128-place cap (MAX_VARIABLES=256, 2 vars per
# place): philosophers-n has 4n places, so n=32 is its ceiling and the
# bench models n>=63 are out of its reach - recorded as failed, honestly.
OXIDD_N_VALUES = [6, 12]

MEMORY_LIMIT_KIB = 1048576  # 1 GiB, campaign-class cap
WITNESS_TIMEOUT = {6: 300, 12: 300, 63: 600, 256: 900, 1024: 1800}

WITNESSES: dict[str, tuple[str, list[str]]] = {
    "libsdd-ddd": ("lisage-libsdd:latest", ["libsdd_ddd_reach"]),
    "libsdd-hsdd": ("lisage-libsdd:latest", ["libsdd_hsdd_reach"]),
    "oxidd": ("lisage-oxidd:latest", ["oxidd_reach"]),
}

CONFRONTATION = REPO / "target" / "release" / "confrontation"
MAT_BENCH = REPO / "target" / "release" / "mat_bench"


def run(command: list[str], **kwargs) -> subprocess.CompletedProcess:
    return subprocess.run(command, capture_output=True, text=True, check=False, **kwargs)


def generate_models() -> dict[int, Path]:
    """PNML path per n: the checked-in models for n<=16, generated
    beyond (target/ is gitignored scratch)."""
    SCRATCH.mkdir(parents=True, exist_ok=True)
    paths: dict[int, Path] = {}
    for n in N_VALUES:
        checked_in = REPO / "crates" / "bench" / "models" / f"philosophers-n{n}.pnml"
        if checked_in.exists():
            paths[n] = checked_in
            continue
        target = SCRATCH / f"philosophers-n{n}.pnml"
        if not target.exists():
            done = run([sys.executable, "scripts/gen_philosophers_pnml.py", str(n), str(target)])
            if done.returncode != 0:
                raise RuntimeError(f"PNML generation failed for n={n}: {done.stderr}")
        paths[n] = target
    return paths


def dump_charge(pnml: Path) -> str:
    done = run([str(CONFRONTATION), "dump-charge", "pnml-reach", str(pnml)])
    if done.returncode != 0:
        raise RuntimeError(f"dump-charge failed for {pnml}: {done.stderr.strip()}")
    return done.stdout


def run_witness(tool: str, n: int, pnml: Path, charge: str) -> dict:
    image, command = WITNESSES[tool]
    label = f"philosophers-n{n}"
    container = f"mat-bench-{label}-{tool}"
    argv = [
        "docker", "run", "--rm", "-i", "--name", container,
        "--memory", f"{MEMORY_LIMIT_KIB}k",
        image, *command, label,
    ]
    started = time.monotonic()
    try:
        done = subprocess.run(
            argv, input=charge, capture_output=True, text=True,
            check=False, timeout=WITNESS_TIMEOUT[n],
        )
    except subprocess.TimeoutExpired:
        run(["docker", "kill", container])
        return {"tool": tool, "n": n, "failed": True,
                "reason": f"timeout > {WITNESS_TIMEOUT[n]}s under the 1 GiB cap"}
    elapsed_ms = (time.monotonic() - started) * 1000.0
    if done.returncode != 0:
        return {"tool": tool, "n": n, "failed": True,
                "reason": f"exit {done.returncode}: {done.stderr.strip()[:200]}"}
    line = json.loads(done.stdout.strip().splitlines()[-1])
    return {
        "engine": tool, "n": n, "rep": 0, "task": "build+count",
        "time_ms": line["time_ms"], "rss_max_kib": line["rss_max_kib"],
        "nodes": line["nodes"], "states": line["satisfactions"],
        "wall_ms": round(elapsed_ms, 3), "failed": False,
    }


def run_lisage_lanes(reps: int, models: dict[int, Path]) -> list[dict]:
    """One mat_bench invocation for all n (fast lanes), then one
    invocation per flat n so a flat blow-up cannot eat the other
    measurements."""
    traces: list[dict] = []
    done = run([str(MAT_BENCH), "--n", ",".join(map(str, N_VALUES)),
                "--flat", "", "--reps", str(reps)])
    if done.returncode != 0:
        raise RuntimeError(f"mat_bench failed: {done.stderr}")
    traces += [json.loads(line) for line in done.stdout.splitlines() if line.strip()]
    for n in FLAT_N_VALUES:
        traces += run_flat_lane(n, reps, models[n].parent)
    return traces


def median_field(traces: list[dict], engine: str, n: int, field: str):
    values = [t[field] for t in traces
              if t.get("engine") == engine and t.get("n") == n
              and not t.get("failed") and field in t]
    return statistics.median(values) if values else None


def run_flat_lane(n: int, reps: int, model_dir: Path) -> list[dict]:
    """One flat-lane invocation on the host, guarded: a watcher kills the
    process if its peak RSS crosses 1.5 GiB (the host has no container
    cap; the guard keeps a flat blow-up from taking the machine down -
    the failed measurement is recorded, never silently absorbed)."""
    import threading

    proc = subprocess.Popen(
        [str(MAT_BENCH), "--n", str(n), "--flat", str(n), "--reps", str(reps),
         "--model-dir", str(model_dir)],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
    )
    limit_kib = 1536 * 1024

    def watch():
        while proc.poll() is None:
            try:
                status = Path(f"/proc/{proc.pid}/status").read_text()
                for line in status.splitlines():
                    if line.startswith("VmHWM:"):
                        if int(line.split()[1]) > limit_kib:
                            proc.kill()
                            return
            except OSError:
                return
            time.sleep(0.2)

    thread = threading.Thread(target=watch, daemon=True)
    thread.start()
    try:
        stdout, stderr = proc.communicate(timeout=1200)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.communicate()
        return [{"engine": "flat", "n": n, "rep": 0, "task": "build+count",
                 "failed": True, "reason": "timeout > 1200s on the host"}]
    if proc.returncode != 0:
        reason = stderr.strip()[:200] or f"exit {proc.returncode}"
        if proc.returncode == -9:
            reason = "killed by the 1.5 GiB host RSS guard"
        return [{"engine": "flat", "n": n, "rep": 0, "task": "build+count",
                 "failed": True, "reason": reason}]
    return [json.loads(line) for line in stdout.splitlines()
            if line.strip() and '"engine":"flat"' in line]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-id", default="mat-1")
    parser.add_argument("--reps", type=int, default=3)
    parser.add_argument("--render-only", action="store_true",
                        help="re-render the table from the existing traces of the run")
    args = parser.parse_args()
    out_dir = RESULTS / args.run_id
    out_dir.mkdir(parents=True, exist_ok=True)

    if args.render_only:
        lisage = [json.loads(line) for line in
                  (out_dir / "traces_lisage.jsonl").read_text().splitlines() if line.strip()]
        witnesses = [json.loads(line) for line in
                     (out_dir / "traces_witness.jsonl").read_text().splitlines() if line.strip()]
        table = render_table(lisage, witnesses)
        (out_dir / "table.md").write_text(table + "\n")
        print(table)
        return 0

    models = generate_models()
    lisage = run_lisage_lanes(args.reps, models)
    witnesses: list[dict] = []
    for n in N_VALUES:
        charge = dump_charge(models[n])
        for tool in WITNESSES:
            if tool == "oxidd" and n not in OXIDD_N_VALUES:
                witnesses.append({"tool": tool, "n": n, "failed": True,
                                  "reason": f"oxidd 128-place cap exceeded (4*{n} places)"})
                continue
            for rep in range(args.reps):
                record = run_witness(tool, n, models[n], charge)
                record["rep"] = rep
                witnesses.append(record)
                print(f"witness {tool} n={n} rep={rep}: "
                      + ("FAILED " + record.get("reason", "") if record.get("failed")
                         else f"{record['time_ms']:.1f} ms, {record['nodes']} nodes"), flush=True)

    (out_dir / "traces_lisage.jsonl").write_text(
        "\n".join(json.dumps(t) for t in lisage) + "\n")
    (out_dir / "traces_witness.jsonl").write_text(
        "\n".join(json.dumps(t) for t in witnesses) + "\n")

    manifest = {
        "run_id": args.run_id,
        "branch": run(["git", "rev-parse", "--abbrev-ref", "HEAD"]).stdout.strip(),
        "revision": run(["git", "rev-parse", "HEAD"]).stdout.strip(),
        "repetitions": args.reps,
        "memory_limit_kib": MEMORY_LIMIT_KIB,
        "machine": json.loads(run([sys.executable, "-m", "scripts", "machine-fingerprint"]).stdout),
        "n_values": N_VALUES,
    }
    (out_dir / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")

    table = render_table(lisage, witnesses)
    (out_dir / "table.md").write_text(table + "\n")
    print(table)
    return 0


def render_table(lisage: list[dict], witnesses: list[dict]) -> str:
    """Script-generated comparison table from the JSONL traces."""
    all_traces = lisage + witnesses

    def med(engine: str, n: int, field: str) -> float:
        value = median_field(all_traces, engine, n, field)
        return float(value) if value is not None else float("nan")

    def states_of(engine: str, n: int) -> str:
        for t in all_traces:
            if t.get("engine") == engine and t.get("n") == n and not t.get("failed"):
                raw = t.get("states", t.get("count", {}).get("states"))
                if raw is None:
                    return "-"
                if isinstance(raw, dict):
                    if raw.get("kind") == "overflow":
                        return "overflow (beyond f64)"
                    return str(raw.get("value"))
                return str(raw)
        return "-"

    def flat_states_note(engine: str, n: int) -> str:
        # The flat lane counts in u64: beyond ~n=63 the true cardinal
        # exceeds u64 and the figure is wrapped - flagged, not hidden.
        if engine == "flat" and n >= 63:
            return " (u64-wrapped)"
        return ""

    lines = [
        "# Iteration 5 - materialization bench (philosophers ring)",
        "",
        "Medians over the JSONL repetitions. The sweep lane is count-only by",
        "design; the flat lane is saturation-chained on the host; libsdd and",
        "oxidd run in containers capped at 1 GiB and report build+count as one",
        "figure (their reach harness does not split them).",
        "",
        "| n | lane | build ms | count ms | query median ns | EX ms | nodes | distinct sheets | peak RSS KiB | |R| |",
        "|--:|-------|---------:|---------:|----------------:|------:|------:|----------------:|-------------:|---:|",
    ]
    for n in N_VALUES:
        for engine in ("sweep", "materialized", "flat", "libsdd-ddd", "libsdd-hsdd", "oxidd"):
            traces = [t for t in all_traces if t.get("engine") == engine and t.get("n") == n]
            if not traces:
                continue
            failed = next((t for t in traces if t.get("failed")), None)
            if failed is not None:
                lines.append(f"| {n} | {engine} | FAILED: {failed['reason']} | | | | | | | | |")
                continue
            if engine == "sweep":
                lines.append(
                    f"| {n} | sweep (count-only) | - | {med(engine, n, 'time_ms'):.3f} | - | - | "
                    f"{med(engine, n, 'dd_nodes'):.0f} | - | {med(engine, n, 'rss_max_kib'):.0f} | {states_of(engine, n)} |")
            elif engine == "materialized":
                q = next(t for t in traces if "query" in t)["query"]
                ex = next(t for t in traces if "ex" in t)["ex"]
                lines.append(
                    f"| {n} | materialized | {med(engine, n, 'build_ms'):.3f} | "
                    f"{float(statistics.median(t['count']['time_ms'] for t in traces)):.3f} | "
                    f"{float(q['median_ns']):.0f} | {float(ex['time_ms']):.3f} | {med(engine, n, 'build_nodes'):.0f} | "
                    f"{traces[0]['distinct_sheets']} | {med(engine, n, 'rss_max_kib'):.0f} | {states_of(engine, n)} |")
            elif engine == "flat":
                lines.append(
                    f"| {n} | flat (sat-chained) | {med(engine, n, 'time_ms'):.3f} (build+count) | - | - | - | "
                    f"{med(engine, n, 'nodes'):.0f} | - | {med(engine, n, 'rss_max_kib'):.0f} | {states_of(engine, n)}{flat_states_note(engine, n)} |")
            else:
                lines.append(
                    f"| {n} | {engine} | {med(engine, n, 'time_ms'):.3f} (build+count) | - | - | - | "
                    f"{med(engine, n, 'nodes'):.0f} | - | {med(engine, n, 'rss_max_kib'):.0f} | {states_of(engine, n)} |")
    return "\n".join(lines)


if __name__ == "__main__":
    raise SystemExit(main())
