#!/usr/bin/env python3
"""cmp-3 — per-(tool, model) optimal order campaign.

For each model x tool, run every order variant (doc/bfs/mindeg, prepared by
bench/orders/prepare_orders.py into bench/orders/variants/) and keep the
variant with the best passing median. Answers the question: "with the best
order each tool can be given, who wins?" — versus cmp-2's single shared order.

Protocol: 3 repetitions per variant, 10 s timeout, 1 GiB cap on every lane,
oracle gates on every controllable count. The lisage tower-sweep lane is
order-free and is measured once (on the shared prepared file), not per
variant.
"""
from __future__ import annotations

import argparse
import json
import statistics
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "bench"))

from run_fair_campaign import (  # noqa: E402
    MCC_MODELS,
    MCC_REFERENCE,
    PHILOSOPHERS,
    PREPARED,
    REPO as _REPO,
    WINDOW_MODEL,
    WITNESSES,
    lisage_run,
    oracle_gate,
    witness_run,
)

OUT = REPO / "bench" / "results"
VARIANTS = REPO / "bench" / "orders" / "variants"
VARIANT_NAMES = ("doc", "bfs", "mindeg")

CMP3_MODELS = list(MCC_MODELS) + [f"philosophers-n{n}" for n in (6, 12, 63)] + [WINDOW_MODEL]
# philosophers n=256/1024: tower lane is order-free; flat lane variants excluded
# (build cost already prohibitive at one order — the per-variant spread is
# covered by n<=63).


def median_pass(records: list[dict]) -> float | None:
    ok = [r["time_ms"] for r in records if not r.get("failed")]
    return statistics.median(ok) if ok else None


def render_best_table(best: dict) -> str:
    lines = [
        "| Modèle | outil | meilleur ordre | médiane (ms) | min–max (ms) | nœuds | états | vs cmp-2 |",
        "|---|---|---|---|---|---|---|---|",
    ]
    for model in CMP3_MODELS:
        for tool in list(WITNESSES) + ["lisage"]:
            entry = best.get((model, tool))
            if entry is None:
                continue
            times = [r["time_ms"] for r in entry["records"] if not r.get("failed")]
            span = f"{min(times):.1f}–{max(times):.1f}" if times else "—"
            nodes = next((r.get("nodes") for r in entry["records"] if not r.get("failed")), "—")
            states = next((r.get("satisfactions") for r in entry["records"] if not r.get("failed")), "—")
            lines.append(
                f"| {model} | {tool} | {entry['variant']} | {entry['median']:.1f} | {span} "
                f"| {nodes} | {states} | {entry.get('note', '')} |"
            )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-id", default="cmp-3")
    parser.add_argument("--reps", type=int, default=3)
    parser.add_argument("--models", default="")
    parser.add_argument("--tools", default="")
    args = parser.parse_args()
    out_dir = OUT / args.run_id
    out_dir.mkdir(parents=True, exist_ok=True)
    reps = args.reps

    models = [m for m in CMP3_MODELS if not args.models or m in args.models.split(",")]
    tools = [t for t in list(WITNESSES) + ["lisage"] if not args.tools or t in args.tools.split(",")]

    all_records: list[dict] = []
    best: dict[tuple[str, str], dict] = {}
    for model in models:
        if model == WINDOW_MODEL:
            prepared = REPO / "crates" / "bench" / "models" / f"{model}.pnml"
        else:
            prepared = PREPARED / f"{model}.pnml"
        if not prepared.exists():
            print(f"skip {model}: no prepared file", file=sys.stderr)
            continue
        for tool in tools:
            if tool == "lisage":
                # tower-sweep is order-free: one run on the shared prepared file
                if model.startswith("philosophers-"):
                    recs = lisage_run(model, prepared, reps, representation="tower-sweep")
                    for r in recs:
                        r["variant"] = "shared"
                    all_records += recs
                    oracle_gate(model, recs)
                    entry = {"variant": "shared (order-free)", "records": recs,
                             "median": median_pass(recs)}
                    if entry["median"] is not None:
                        best[(model, "lisage-tower")] = entry
                # flat lane: one run per order variant
                per_variant = {}
                for variant in VARIANT_NAMES:
                    vfile = VARIANTS / f"{model}.{variant}.pnml"
                    if not vfile.exists():
                        continue
                    recs = lisage_run(model, vfile, reps)
                    for r in recs:
                        r["variant"] = variant
                    all_records += recs
                    oracle_gate(model, recs)
                    per_variant[variant] = (median_pass(recs), recs)
                ok = {v: (m, recs) for v, (m, recs) in per_variant.items() if m is not None}
                if ok:
                    variant, (med, recs) = min(ok.items(), key=lambda kv: kv[1][0])
                    best[(model, "lisage")] = {"variant": variant, "records": recs, "median": med}
            else:
                per_variant = {}
                for variant in VARIANT_NAMES:
                    vfile = VARIANTS / f"{model}.{variant}.pnml"
                    if not vfile.exists():
                        continue
                    charge = vfile.read_text()
                    recs = witness_run(tool, model, charge, reps)
                    for r in recs:
                        r["variant"] = variant
                    all_records += recs
                    oracle_gate(model, recs)
                    per_variant[variant] = (median_pass(recs), recs)
                ok = {v: (m, recs) for v, (m, recs) in per_variant.items() if m is not None}
                if ok:
                    variant, (med, recs) = min(ok.items(), key=lambda kv: kv[1][0])
                    best[(model, tool)] = {"variant": variant, "records": recs, "median": med}

    (out_dir / "traces.jsonl").write_text("\n".join(json.dumps(r) for r in all_records) + "\n")
    table = render_best_table(best)
    (out_dir / "table.md").write_text(table + "\n")
    print(table)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
