#!/usr/bin/env python3
"""Comparative campaign: lisage (flat, sweep) vs libsdd (ddd, sdd, hsdd)
on the philosophers ring, with the CTL EF task, then the MCC model
corpus via the confrontation harness (issue #167 lineage).

Part A - philosophers n in {6,12,63,256,1024}:
  - lisage lanes from mat_bench (sweep count-only, materialized,
    flat saturation-chained at n<=63, explicit CTL EF at n in {6,12})
  - libsdd-ddd/sdd/hsdd reach in 1 GiB containers (raw PNML on stdin)
  - libsdd-*-ctl EF(eating_0)/EF(eating_0 & eating_1) at n in {6,12,63}

Part B - other models: the MCC pnml-reach charges through
scripts/bench_confrontation.py with tools lisage (saturation-chained
flat lane), libsdd-ddd, libsdd-sdd, libsdd-hsdd - the sweep lane is
ring-specific and does not apply off the philosophers family.

Everything lands in bench/results/<run-id>/ as JSONL + one script-
generated table. Witnesses: fresh container per measurement, 1 GiB
cap, timeout = failed measurement, never silent.

Usage: python3 bench/run_compare.py --run-id cmp-1 --reps 3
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

MEMORY_LIMIT_KIB = 1048576  # 1 GiB campaign cap

PHIL_N = [6, 12, 63, 256, 1024]
PHIL_FLAT_N = [6, 12, 63]
PHIL_CTL_N = [6, 12, 63]
LIBSDD_REACH = {"libsdd-ddd": "libsdd_ddd_reach", "libsdd-sdd": "libsdd_sdd_reach",
                "libsdd-hsdd": "libsdd_hsdd_reach"}
LIBSDD_CTL = {"libsdd-ddd-ctl": "libsdd_ddd_ctl", "libsdd-sdd-ctl": "libsdd_sdd_ctl",
              "libsdd-hsdd-ctl": "libsdd_hsdd_ctl"}
WITNESS_TIMEOUT = {6: 300, 12: 300, 63: 600, 256: 900, 1024: 1800}

SCRATCH_MODELS = REPO / "target" / "order-exp"
# "Other models": the MCC corpus in document order (the campaign-standard
# serialization), including the non-1-safe Kanban / CSRepetitions that the
# fixed libsdd witness now handles.
MCC_MODELS = [
    SCRATCH_MODELS / "mcc-angiogenesis-01.pnml.doc.pnml",
    SCRATCH_MODELS / "mcc-circadian-000001.pnml.doc.pnml",
    SCRATCH_MODELS / "mcc-databasewithmutex-2.pnml.doc.pnml",
    SCRATCH_MODELS / "mcc-simpleloadbal-2.pnml.doc.pnml",
    SCRATCH_MODELS / "mcc-rwmutex-r10w10.pnml.doc.pnml",
    SCRATCH_MODELS / "mcc-sharedmemory-5.pnml.doc.pnml",
    SCRATCH_MODELS / "mcc-egfr-020.pnml.doc.pnml",
    SCRATCH_MODELS / "mcc-dekker-10.pnml.doc.pnml",
    SCRATCH_MODELS / "new" / "mcc-peterson-2.pnml.doc.pnml",
    SCRATCH_MODELS / "new" / "mcc-kanban-5.pnml.doc.pnml",
    SCRATCH_MODELS / "new" / "mcc-csrepetitions-2.pnml.doc.pnml",
]

MAT_BENCH = REPO / "target" / "release" / "mat_bench"
CONFRONTATION = REPO / "target" / "release" / "confrontation"
MODEL_TIMEOUT = 600


def run(command: list[str], **kwargs) -> subprocess.CompletedProcess:
    return subprocess.run(command, capture_output=True, text=True, check=False, **kwargs)


def philosophers_pnml(n: int) -> Path:
    checked_in = REPO / "crates" / "bench" / "models" / f"philosophers-n{n}.pnml"
    if checked_in.exists():
        return checked_in
    SCRATCH.mkdir(parents=True, exist_ok=True)
    target = SCRATCH / f"philosophers-n{n}.pnml"
    if not target.exists():
        done = run([sys.executable, "scripts/gen_philosophers_pnml.py", str(n), str(target)])
        if done.returncode != 0:
            raise RuntimeError(f"PNML generation failed for n={n}: {done.stderr}")
    return target


def witness(label: str, binary: str, charge_stdin: str, timeout: int, extra_args: list[str]) -> dict:
    container = f"cmp-{label}-{binary}"
    argv = ["docker", "run", "--rm", "-i", "--name", container,
            "--memory", f"{MEMORY_LIMIT_KIB}k",
            "lisage-libsdd:latest", binary, label, *extra_args]
    try:
        done = subprocess.run(argv, input=charge_stdin, capture_output=True, text=True,
                              check=False, timeout=timeout)
    except subprocess.TimeoutExpired:
        run(["docker", "kill", container])
        return {"binary": binary, "label": label, "failed": True,
                "reason": f"timeout > {timeout}s under the 1 GiB cap"}
    if done.returncode != 0:
        return {"binary": binary, "label": label, "failed": True,
                "reason": f"exit {done.returncode}: {done.stderr.strip()[:200]}"}
    return json.loads(done.stdout.strip().splitlines()[-1])


def part_a_philosophers(reps: int) -> tuple[list[dict], list[dict]]:
    """Lisage lanes (mat_bench) + libsdd reach/ctl containers."""
    lisage: list[dict] = []
    done = run([str(MAT_BENCH), "--n", ",".join(map(str, PHIL_N)), "--flat", "",
                "--ctl", "", "--reps", str(reps)])
    lisage += [json.loads(line) for line in done.stdout.splitlines() if line.strip()]
    for n in PHIL_FLAT_N:
        done = run([str(MAT_BENCH), "--n", str(n), "--flat", str(n), "--ctl", "",
                    "--reps", str(reps), "--model-dir", str(philosophers_pnml(n).parent)],
                   timeout=1500)
        lisage += [json.loads(line) for line in done.stdout.splitlines()
                   if line.strip() and '"engine":"flat"' in line]
    for n in [6, 12]:
        done = run([str(MAT_BENCH), "--n", str(n), "--flat", "", "--ctl", str(n),
                    "--reps", str(reps), "--model-dir", str(philosophers_pnml(n).parent)],
                   timeout=1500)
        lisage += [json.loads(line) for line in done.stdout.splitlines()
                   if line.strip() and "ctl" in line]

    witnesses: list[dict] = []
    for n in PHIL_N:
        pnml = philosophers_pnml(n)
        charge = pnml.read_text()
        for tool, binary in LIBSDD_REACH.items():
            for rep in range(reps):
                record = witness(f"phil-n{n}", binary, charge, WITNESS_TIMEOUT[n], [])
                record["tool"] = tool
                record["n"] = n
                record["rep"] = rep
                record["task"] = "reach"
                witnesses.append(record)
                print(f"{tool} reach n={n} rep={rep}: "
                      + ("FAILED " + record.get("reason", "") if record.get("failed")
                         else f"{record['time_ms']:.1f} ms, {record['nodes']} nodes"), flush=True)
        if n in PHIL_CTL_N:
            for tool, binary in LIBSDD_CTL.items():
                for rep in range(reps):
                    record = witness(f"phil-n{n}", binary, charge, WITNESS_TIMEOUT[n],
                                     ["eating_0", "eating_1"])
                    record["tool"] = tool
                    record["n"] = n
                    record["rep"] = rep
                    record["task"] = "ctl-EF"
                    witnesses.append(record)
                    print(f"{tool} ctl n={n} rep={rep}: "
                          + ("FAILED " + record.get("reason", "") if record.get("failed")
                             else f"EF_A={record['satisfactions_EF_A_in_R']}, "
                                  f"ctl {record['ctl_ms']:.1f} ms"), flush=True)
    return lisage, witnesses


def part_b_mcc(reps: int) -> list[dict]:
    """Other models: raw PNML to the libsdd containers (1 GiB cap), and
    the same file through lisage's own host lane (confrontation
    measure-charge, saturation-chained engine, RSS-guarded)."""
    import os
    records: list[dict] = []
    for model in MCC_MODELS:
        if not model.exists():
            print(f"skip missing model {model.name}", flush=True)
            continue
        label = model.name.replace(".pnml", "")
        charge = model.read_text()
        # lisage host lane: explicit RSS guard like the flat lane.
        import threading
        env = dict(os.environ)
        env["REACH_ENGINE"] = "saturation-chained"

        def lisage_measure(rep: int) -> None:
            proc = subprocess.Popen(
                [str(CONFRONTATION), "measure-charge", "pnml-reach", str(model)],
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env)

            def watch(p=proc):
                while p.poll() is None:
                    try:
                        for line in Path(f"/proc/{p.pid}/status").read_text().splitlines():
                            if line.startswith("VmHWM:") and int(line.split()[1]) > 1536 * 1024:
                                p.kill()
                                return
                    except OSError:
                        return
                    time.sleep(0.2)
            threading.Thread(target=watch, daemon=True).start()
            try:
                stdout, stderr = proc.communicate(timeout=MODEL_TIMEOUT)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.communicate()
                records.append({"tool": "lisage", "model": label, "rep": rep, "failed": True,
                                "reason": f"timeout > {MODEL_TIMEOUT}s"})
                return
            if stdout.strip():
                line = json.loads(stdout.strip().splitlines()[-1])
                line["model"] = label
                line["rep"] = rep
                records.append(line)
                print(f"lisage {label} rep={rep}: {line['satisfactions']} states, "
                      f"{line['time_ms']:.1f} ms", flush=True)
            else:
                records.append({"tool": "lisage", "model": label, "rep": rep, "failed": True,
                                "reason": stderr.strip()[:200] or "no output"})

        for rep in range(reps):
            lisage_measure(rep)
        for tool, binary in LIBSDD_REACH.items():
            for rep in range(reps):
                record = witness(label, binary, charge, MODEL_TIMEOUT, [])
                record["tool"] = tool
                record["model"] = label
                record["rep"] = rep
                records.append(record)
                print(f"{tool} {label} rep={rep}: "
                      + ("FAILED " + record.get("reason", "") if record.get("failed")
                         else f"{record['satisfactions']} states, {record['time_ms']:.1f} ms, "
                              f"{record['nodes']} nodes"), flush=True)
    return records


def render_mcc_table(records: list[dict]) -> str:
    lines = [
        "# Comparative campaign - MCC models (medians of 3, 1 GiB cap on witnesses)",
        "",
        "| model | tool | time ms | nodes | peak RSS KiB | satisfactions |",
        "|-------|------|--------:|------:|-------------:|---:|",
    ]
    models = sorted({r["model"] for r in records})
    for model in models:
        for tool in ("lisage", "libsdd-ddd", "libsdd-sdd", "libsdd-hsdd"):
            recs = [r for r in records if r.get("model") == model and r.get("tool") == tool]
            if not recs:
                continue
            failed = next((r for r in recs if r.get("failed")), None)
            if failed is not None:
                lines.append(f"| {model} | {tool} | FAILED: {failed['reason']} | | | |")
                continue
            times = [float(r["time_ms"]) for r in recs]
            nodes = [float(r["nodes"]) for r in recs]
            rss = [float(r["rss_max_kib"]) for r in recs]
            sat = recs[0]["satisfactions"]
            lines.append(f"| {model} | {tool} | {statistics.median(times):.3f} | "
                         f"{statistics.median(nodes):.0f} | {statistics.median(rss):.0f} | {sat} |")
    return "\n".join(lines)


def render_table(out_dir: Path, lisage: list[dict], witnesses: list[dict]) -> str:
    def med(records: list[dict], field: str) -> float:
        values = [float(r[field]) for r in records if not r.get("failed") and field in r]
        return statistics.median(values) if values else float("nan")

    lines = [
        "# Comparative campaign - philosophers ring (medians of 3)",
        "",
        "| n | lane | task | time ms | nodes | peak RSS KiB | |R| / EF |",
        "|--:|------|------|--------:|------:|-------------:|---:|",
    ]
    for n in PHIL_N:
        for engine in ("sweep", "materialized", "flat", "lisage-explicit-ctl"):
            records = [t for t in lisage if t.get("engine") == engine and t.get("n") == n]
            if not records:
                continue
            failed = next((t for t in records if t.get("failed")), None)
            if failed is not None:
                lines.append(f"| {n} | {engine} | - | FAILED: {failed['reason']} | | | |")
                continue
            if engine == "sweep":
                lines.append(f"| {n} | lisage sweep (count-only) | count | {med(records, 'time_ms'):.3f} | "
                             f"{med(records, 'dd_nodes'):.0f} | {med(records, 'rss_max_kib'):.0f} | "
                             f"{records[0]['states'].get('value') if isinstance(records[0]['states'], dict) else records[0]['states']} |")
            elif engine == "materialized":
                lines.append(f"| {n} | lisage materialized | build | {med(records, 'build_ms'):.3f} | "
                             f"{med(records, 'build_nodes'):.0f} | {med(records, 'rss_max_kib'):.0f} | - |")
                lines.append(f"| {n} | lisage materialized | count | "
                             f"{float(statistics.median(r['count']['time_ms'] for r in records)):.3f} | - | - | "
                             f"{records[0]['count']['states'].get('value') if isinstance(records[0]['count']['states'], dict) else records[0]['count']['states']} |")
            elif engine == "flat":
                lines.append(f"| {n} | lisage flat (sat-chained) | build+count | {med(records, 'time_ms'):.3f} | "
                             f"{med(records, 'nodes'):.0f} | {med(records, 'rss_max_kib'):.0f} | {records[0]['states']} |")
            else:
                lines.append(f"| {n} | lisage explicit CTL | EF | "
                             f"{float(statistics.median(r['ef_A_ms'] for r in records)):.3f} | - | - | "
                             f"EF_A={records[0]['satisfactions_EF_A_in_R']}, EF_AB={records[0]['satisfactions_EF_AB_in_R']} |")
        for tool in ("libsdd-ddd", "libsdd-sdd", "libsdd-hsdd"):
            records = [t for t in witnesses if t.get("tool") == tool and t.get("n") == n
                       and t.get("task") == "reach"]
            if not records:
                continue
            failed = next((t for t in records if t.get("failed")), None)
            if failed is not None:
                lines.append(f"| {n} | {tool} | reach | FAILED: {failed['reason']} | | | |")
                continue
            lines.append(f"| {n} | {tool} | build+count | {med(records, 'time_ms'):.3f} | "
                         f"{med(records, 'nodes'):.0f} | {med(records, 'rss_max_kib'):.0f} | {records[0]['satisfactions']} |")
        for tool in ("libsdd-ddd-ctl", "libsdd-sdd-ctl", "libsdd-hsdd-ctl"):
            records = [t for t in witnesses if t.get("tool") == tool and t.get("n") == n
                       and t.get("task") == "ctl-EF"]
            if not records:
                continue
            failed = next((t for t in records if t.get("failed")), None)
            if failed is not None:
                lines.append(f"| {n} | {tool} | EF | FAILED: {failed['reason']} | | | |")
                continue
            lines.append(f"| {n} | {tool} | EF(eating_0), EF(e0∧e1) | {med(records, 'ctl_ms'):.3f} | "
                         f"{med(records, 'nodes'):.0f} | {med(records, 'rss_max_kib'):.0f} | "
                         f"EF_A={records[0]['satisfactions_EF_A_in_R']}, EF_AB={records[0]['satisfactions_EF_AB_in_R']} |")
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-id", default="cmp-1")
    parser.add_argument("--reps", type=int, default=3)
    parser.add_argument("--skip-mcc", action="store_true")
    args = parser.parse_args()
    out_dir = RESULTS / args.run_id
    out_dir.mkdir(parents=True, exist_ok=True)

    lisage, witnesses = part_a_philosophers(args.reps)
    (out_dir / "traces_lisage.jsonl").write_text(
        "\n".join(json.dumps(t) for t in lisage) + "\n")
    (out_dir / "traces_witness.jsonl").write_text(
        "\n".join(json.dumps(t) for t in witnesses) + "\n")

    table = render_table(out_dir, lisage, witnesses)
    (out_dir / "table_philosophers.md").write_text(table + "\n")
    print(table)

    if not args.skip_mcc:
        mcc = part_b_mcc(args.reps)
        (out_dir / "traces_mcc.jsonl").write_text(
            "\n".join(json.dumps(t) for t in mcc) + "\n")
        mcc_table = render_mcc_table(mcc)
        (out_dir / "table_mcc.md").write_text(mcc_table + "\n")
        print(mcc_table)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
