#!/usr/bin/env python3
"""Validate bench/configs/tools.json: schema, fairness rule present, and
every documented env knob actually read by the witness sources it
names. Reproducibility check from a clean checkout:
    python3 bench/check_tools_registry.py
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
REGISTRY = REPO / "bench" / "configs" / "tools.json"

# witness source file(s) per tool, for the env-knob cross-check
TOOL_SOURCES = {
    "oxidd": ["docker/oxidd/oxidd_reach/src"],
    "sylvan": ["docker/sylvan/sylvan_reach.c"],
    "cudd": ["docker/cudd/cudd_reach.c"],
    "libsdd-ddd": ["docker/libsdd/libsdd_reach.cpp"],
    "libsdd-sdd": ["docker/libsdd/libsdd_reach.cpp"],
    "libsdd-hsdd": ["docker/libsdd/libsdd_reach.cpp"],
    "lisage": ["crates/bench/src/bin/confrontation.rs"],
}


def main() -> int:
    raw = json.loads(REGISTRY.read_text())
    errors: list[str] = []
    if raw.get("schema") != "fair-campaign/v1":
        errors.append(f"schema: {raw.get('schema')!r}")
    if "fairness_rule" not in raw:
        errors.append("fairness_rule missing")
    protocol = raw.get("uniform_protocol", {})
    for key in ("memory_cap_kib", "repetitions", "stats_passes", "aggregation", "oracle_gates"):
        if key not in protocol:
            errors.append(f"uniform_protocol.{key} missing")
    if protocol.get("repetitions") != 5:
        errors.append(f"repetitions must be uniform 5, got {protocol.get('repetitions')!r}")
    tools = raw.get("tools", {})
    expected = {"oxidd", "sylvan", "cudd", "libsdd-ddd", "libsdd-sdd", "libsdd-hsdd", "lisage"}
    if set(tools) != expected:
        errors.append(f"tools: {sorted(tools)} != {sorted(expected)}")
    # every documented env knob must appear in the tool's sources
    for tool, spec in tools.items():
        blob = ""
        for rel in TOOL_SOURCES.get(tool, []):
            path = REPO / rel
            if path.is_dir():
                blob += "\n".join(p.read_text() for p in path.rglob("*.rs"))
            elif path.exists():
                blob += path.read_text()
        for knob in re.findall(r"\b[A-Z][A-Z0-9_]{3,}\b", json.dumps(spec)):
            if knob.startswith(("REACH_", "OXIDD_", "SYLVAN_", "CUDD_")) and knob not in blob:
                errors.append(f"{tool}: knob {knob} documented but not read by its sources")
    if errors:
        for error in errors:
            print(f"tools.json: {error}", file=sys.stderr)
        return 1
    print(f"tools.json ok: {len(tools)} tools, uniform protocol "
          f"cap={protocol.get('memory_cap_kib')} KiB, reps={protocol.get('repetitions')}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
