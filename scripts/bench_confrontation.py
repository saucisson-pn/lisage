"""Confrontation orchestrator (M2-15, issue #27, ADR-0107 protocol).

Runs the charges against each containerized witness - CUDD, Sylvan,
OxiDD, libDDD - with **one fresh container per measurement** (the
peak RSS is a whole-process measurement, it does not divide into
in-process repetitions), each capped at 1 GB of memory. Raw JSONL
lines are deposited in bench/results/<run-id>/<charge>-<tool>.jsonl,
the aggregates (median, min, max) in
bench/results/<run-id>/aggregates.json, and the run README carries
the mandatory machine header and fingerprint.

Fairness (protocol): same input, same object built, same cross-check
pair. The witnesses receive the exact charge serialized by the
repository's own dumper (confrontation dump-charge, crates/bench),
and nodes / satisfactions must be identical across tools for the
same charge - any divergence invalidates the campaign (exit 1).
The lisage measurement lane (M2-16, issue #28): lisage in --tools
runs the repository's own classic BDD instance (confrontation
measure-charge, crates/bench) as a fresh host process per
measurement - no container; the process reports its own peak and
the campaign enforces the same campaign-class cap
(CONFRONTATION_MEMORY_LIMIT, default 1 GB) on that report.

Local only, never run in CI (ADR-0107); Docker required for the
witnesses (the lisage lane runs on the host). Each measurement is
optionally bounded by CONFRONTATION_MEASUREMENT_TIMEOUT_SECONDS: a
timeout is a failed measurement, never a silent one (M11-4, #163).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import statistics
import subprocess
import sys
from collections.abc import Sequence
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Literal, NewType, TypedDict, TypeGuard

from scripts import machine_fingerprint
from scripts._shared import (
    EXIT_CODE_CRITERIA_UNMET,
    EXIT_CODE_PROTOCOL_FAILURE,
    EXIT_CODE_SUCCESS,
)

# The witness tool set is closed (checklist section 3): a literal union
# carries it at the type level, the parser narrows CLI tokens into it.
Tool = Literal[
    "oxidd",
    "cudd",
    "libddd",
    "sylvan",
    "libsdd-ddd",
    "libsdd-sdd",
    "libsdd-hsdd",
    "lisage",
]
WitnessTool = Literal[
    "oxidd", "cudd", "libddd", "sylvan", "libsdd-ddd", "libsdd-sdd", "libsdd-hsdd"
]
# The charge kinds of the repository's own dumper
# (crates/bench/src/confrontation.rs), a closed set.
ChargeKind = Literal["alea-lcg", "cnf", "pnml", "pnml-reach"]
# A run identifier is one safe path segment under bench/results/.
RunIdentifier = NewType("RunIdentifier", str)
# A charge label is one safe path segment too: it names the deposit
# files bench/results/<run-id>/<charge>-<tool>.jsonl (no '../evil').
ChargeLabel = NewType("ChargeLabel", str)
# The engine variants of the witness protocol: construction-level BDD
# charges, and the problem-level reach lane (M11-8, issue #167).
Variant = Literal["bdd", "reach"]

WITNESS_TOOLS: tuple[Tool, ...] = ("oxidd", "cudd", "libddd", "sylvan")
DEFAULT_TOOLS: tuple[Tool, ...] = WITNESS_TOOLS
ACCEPTED_TOOLS: tuple[Tool, ...] = (
    *WITNESS_TOOLS,
    "libsdd-ddd",
    "libsdd-sdd",
    "libsdd-hsdd",
    "lisage",
)
VARIANTS: tuple[Variant, ...] = ("bdd", "reach")
DEFAULT_REPETITIONS = 5
DEFAULT_OUTPUT_DIRECTORY = Path("bench/results")
DEFAULT_BINARY = Path("target/release/confrontation")
DEFAULT_REGISTER = Path("bench/results") / "machines.md"


def memory_limit_kib(limit: str) -> int:
    """Parse a campaign-class memory limit (<number>[k|m|g], default m) to KiB."""
    digits = limit[:-1] if limit[-1].isalpha() else limit
    unit = limit[-1].lower() if limit[-1].isalpha() else "m"
    if not digits.isdigit() or unit not in {"k", "m", "g"}:
        raise ValueError(f"memory limit must be <number>[k|m|g]: {limit!r}")
    factor = {"k": 1, "m": 1 << 10, "g": 1 << 20}[unit]
    return int(digits) * factor


# Campaign-class memory cap (M11-4, issue #163): from
# CONFRONTATION_MEMORY_LIMIT, default 1g, parsed once to the KiB the
# host lane enforces - the witnesses take that same parsed KiB through
# docker --memory, so every lane enforces the identical cap for any
# class spelling (a bare number is MiB here, never docker's bytes).
MEMORY_LIMIT = os.environ.get("CONFRONTATION_MEMORY_LIMIT", "1g")
PATH_SEGMENT_PATTERN = re.compile(r"[0-9A-Za-z][0-9A-Za-z_-]*")
RUN_IDENTIFIER_TIMESTAMP_FORMAT = "%Y%m%dT%H%M%SZ"
MEMORY_LIMIT_KIB = memory_limit_kib(MEMORY_LIMIT)
# Measurement bound (M11-4, issue #163): from
# CONFRONTATION_MEASUREMENT_TIMEOUT_SECONDS, none when unset - a bound
# is what keeps a bounded suite bounded (M11-6); a timeout is a failed
# measurement, never a silent one.
MEASUREMENT_TIMEOUT_SECONDS: float | None = None
if _raw_timeout := os.environ.get("CONFRONTATION_MEASUREMENT_TIMEOUT_SECONDS", ""):
    MEASUREMENT_TIMEOUT_SECONDS = float(_raw_timeout)
# CPU class of the witness containers (M11-1, issue #160): from
# CONFRONTATION_CPUS, unset = the host's whole CPU set - disclosed in
# the run README either way, next to the lane's own thread budget.
CONTAINER_CPUS = os.environ.get("CONFRONTATION_CPUS", "")

# Core budget of the lisage lane (M11-2, issue #161): from
# LISAGE_THREADS, default 1 - the sequential compiler, today's
# measured protocol; the run README discloses the effective budget
# the lane used.
THREAD_BUDGET_ENVIRONMENT_KEY = "LISAGE_THREADS"
DEFAULT_THREAD_BUDGET = 1
# usize::MAX on the 64-bit hosts the lane runs on: the Rust lane's
# parse::<usize> rejects any larger value, the Python side mirrors it.
USIZE_MAX = 2**64 - 1


def lane_thread_budget(*, environment: tuple[tuple[str, str], ...] = ()) -> int:
    """The effective core budget of the lisage lane (M11-2, issue #161).

    Read from LISAGE_THREADS in the environment the measurement process
    runs with - the run environment, overridden by the charge's
    per-charge overrides - and sanitized exactly the way the Rust lane
    sanitizes it: a non-negative integer that fits a usize; anything
    else falls back to the default.
    """
    effective = {**os.environ, **dict(environment)}
    raw = effective.get(THREAD_BUDGET_ENVIRONMENT_KEY, "")
    if re.fullmatch(r"\+?[0-9]+", raw):
        threads = int(raw)
        if 0 < threads <= USIZE_MAX:
            return threads
    return DEFAULT_THREAD_BUDGET


# Containerized witnesses (ADR-0107, local only): image and stdin command
# of each external tool. environment carries per-charge environment
# overrides for the measurement process of any tool (M11-1, issue #160) -
# the OxiDD capacities of the crossover charge are one use of it.
WITNESS_IMAGES: dict[WitnessTool, str] = {
    "oxidd": "lisage-oxidd:latest",
    "cudd": "lisage-cudd:latest",
    "libddd": "lisage-libddd:latest",
    "sylvan": "lisage-sylvan:latest",
    # libsdd ships both flavors in one image (flat DDD + hierarchical SDD).
    "libsdd-ddd": "lisage-libsdd:latest",
    "libsdd-sdd": "lisage-libsdd:latest",
    "libsdd-hsdd": "lisage-libsdd:latest",
}
WITNESS_COMMANDS: dict[WitnessTool, list[str]] = {
    "oxidd": ["oxidd_count"],
    "cudd": ["cudd_measure"],
    "libddd": ["libddd_measure"],
    "sylvan": ["sylvan_measure"],
}
# Problem-level binaries (M11-8, issue #167): same stdin PNML model, native
# reachability per tool. libddd joins with its saturation engine later.
WITNESS_REACH_COMMANDS: dict[str, list[str]] = {
    "oxidd": ["oxidd_reach"],
    "cudd": ["cudd_reach"],
    "sylvan": ["sylvan_reach"],
    "libddd": ["libddd_reach"],
    "libsdd-ddd": ["libsdd_ddd_reach"],
    "libsdd-sdd": ["libsdd_sdd_reach"],
    "libsdd-hsdd": ["libsdd_hsdd_reach"],
}

MEASURE_KEYS = (
    "tool",
    "variant",
    "charge",
    "parameters",
    "time_ms",
    "rss_max_kib",
    "nodes",
    "satisfactions",
)


class MeasureLine(TypedDict):
    """One parsed measurement line of the confrontation protocol.

    parse_measure_line narrows every field at the boundary, so the
    consumers read typed values and never cast: tool, variant and charge
    are narrowed to their closed types, time_ms is a number, rss_max_kib /
    nodes / satisfactions are integers (booleans excluded) and parameters
    an object.
    """

    tool: Tool
    variant: Variant
    charge: ChargeLabel
    parameters: dict[str, object]
    time_ms: float
    rss_max_kib: int
    nodes: int
    satisfactions: int


def require_string(*, raw: dict[str, object], key: str, line: str) -> str:
    """Narrow one witness-supplied field to a string."""
    value = raw[key]
    if not isinstance(value, str):
        raise TypeError(f"measurement field {key} is not a string: {line!r}")
    return value


def require_int(*, raw: dict[str, object], key: str, line: str) -> int:
    """Narrow one witness-supplied field to an integer (booleans excluded)."""
    value = raw[key]
    if isinstance(value, bool) or not isinstance(value, int):
        raise TypeError(f"measurement field {key} is not an integer: {line!r}")
    return value


def require_number(*, raw: dict[str, object], key: str, line: str) -> float:
    """Narrow one witness-supplied field to a number (booleans excluded)."""
    value = raw[key]
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise TypeError(f"measurement field {key} is not a number: {line!r}")
    return float(value)


@dataclass(frozen=True, kw_only=True)
class Charge:
    """One confrontation charge: label, kind, parameters, optional input.

    kind is the charge name of the dumper (alea-lcg, cnf, pnml);
    parameters are the dumper arguments after the kind name
    (alea-lcg <n>, cnf <path>, pnml <path>); when empty, the charge is
    file-based and the single parameter is the input path. tools
    restricts the witnesses measured for this charge. environment
    carries per-charge environment overrides for the measurement
    process of any tool (M11-1, issue #160): docker -e for the
    witnesses, the host environment for the lisage lane - the OxiDD
    capacities of the crossover charge are one use of it.
    """

    label: ChargeLabel
    kind: ChargeKind
    path: Path | None = None
    parameters: tuple[str, ...] = ()
    tools: tuple[Tool, ...] = DEFAULT_TOOLS
    environment: tuple[tuple[str, str], ...] = ()


def parse_tool(raw: str) -> Tool:
    """Narrow one CLI token to the closed tool set (parse, don't validate)."""
    for tool in ACCEPTED_TOOLS:
        if tool == raw:
            return tool
    raise ValueError(f"unknown tool: {raw}")


def is_witness_tool(tool: Tool) -> TypeGuard[WitnessTool]:
    """Narrow a tool to the containerized witnesses (lisage is staged)."""
    return tool in WITNESS_TOOLS


def parse_run_identifier(*, raw: str | None) -> RunIdentifier:
    """Narrow the CLI run id to one safe path segment under bench/results/.

    A bare string would allow path traversal (--run-id '../outside'), so
    the boundary validates the format; the default is the UTC timestamp.
    """
    if raw is None:
        return RunIdentifier(
            datetime.now(UTC).strftime(RUN_IDENTIFIER_TIMESTAMP_FORMAT)
        )
    if PATH_SEGMENT_PATTERN.fullmatch(raw) is None:
        raise ValueError(f"run id must match /{PATH_SEGMENT_PATTERN.pattern}/: {raw!r}")
    return RunIdentifier(raw)


def parse_charge_label(*, raw: str) -> ChargeLabel:
    """Narrow a charge label to one safe path segment (it names deposit files)."""
    if PATH_SEGMENT_PATTERN.fullmatch(raw) is None:
        raise ValueError(
            f"charge label must match /{PATH_SEGMENT_PATTERN.pattern}/: {raw!r}"
        )
    return ChargeLabel(raw)


def parse_variant(raw: str) -> Variant:
    """Narrow one protocol token to the closed variant set (parse, don't validate)."""
    for variant in VARIANTS:
        if variant == raw:
            return variant
    raise ValueError(f"unknown variant: {raw}")


def charge_parameters(*, charge: Charge) -> tuple[str, ...]:
    """Dumper arguments of a charge (default: the input path alone)."""
    if charge.parameters:
        return charge.parameters
    if charge.path is not None:
        return (str(charge.path),)
    return ()


CHARGES: tuple[Charge, ...] = (
    Charge(
        label=ChargeLabel("cnf-uf20-01"),
        kind="cnf",
        path=Path("crates/bench/models/uf20-01.cnf"),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
    Charge(
        label=ChargeLabel("pnml-swimmingpool-1"),
        kind="pnml",
        path=Path("crates/bench/models/SwimmingPool-1.pnml"),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
    Charge(
        label=ChargeLabel("pnml-erk-000001"),
        kind="pnml",
        path=Path("crates/bench/models/erk-000001.pnml"),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
)

# Crossover charges (M2-15, issue #27): alea-lcg at several n to track
# time and RSS against the node count, plus two real charges - all
# measured against every witness. alea-lcg-24 reaches ~1.4M nodes,
# beyond the default 2^20 unique-table capacity of the OxiDD witness:
# its capacities are raised via the environment (documented in the
# campaign report; the default image stays the reference).
OXIDD_CAPACITY_CROSSOVER: int = 1 << 23
# Problem-level lane (M11-8, issue #167): the raw model on stdin, the
# reachable-state count as the cross-check constant. Only the lisage
# lane for now; the witnesses join with their native reachability engines.
REACH_CHARGES: tuple[Charge, ...] = (
    Charge(
        label=ChargeLabel("pnml-reach-erk-000001"),
        kind="pnml-reach",
        path=Path("crates/bench/models/erk-000001.pnml"),
        tools=(
            "oxidd",
            "cudd",
            "sylvan",
            "libddd",
            "libsdd-ddd",
            "libsdd-sdd",
            "libsdd-hsdd",
            "lisage",
        ),
    ),
    Charge(
        label=ChargeLabel("pnml-reach-philosophers-n12"),
        kind="pnml-reach",
        path=Path("crates/bench/models/philosophers-n12.pnml"),
        tools=(
            "oxidd",
            "cudd",
            "sylvan",
            "libddd",
            "libsdd-ddd",
            "libsdd-sdd",
            "libsdd-hsdd",
            "lisage",
        ),
    ),
    Charge(
        label=ChargeLabel("pnml-reach-philosophers-n10"),
        kind="pnml-reach",
        path=Path("crates/bench/models/philosophers-n10.pnml"),
        tools=(
            "oxidd",
            "cudd",
            "sylvan",
            "libddd",
            "libsdd-ddd",
            "libsdd-sdd",
            "libsdd-hsdd",
            "lisage",
        ),
    ),
    Charge(
        label=ChargeLabel("pnml-reach-philosophers-n8"),
        kind="pnml-reach",
        path=Path("crates/bench/models/philosophers-n8.pnml"),
        tools=(
            "oxidd",
            "cudd",
            "sylvan",
            "libddd",
            "libsdd-ddd",
            "libsdd-sdd",
            "libsdd-hsdd",
            "lisage",
        ),
    ),
    Charge(
        label=ChargeLabel("pnml-reach-philosophers-n6"),
        kind="pnml-reach",
        path=Path("crates/bench/models/philosophers-n6.pnml"),
        tools=(
            "oxidd",
            "cudd",
            "sylvan",
            "libddd",
            "libsdd-ddd",
            "libsdd-sdd",
            "libsdd-hsdd",
            "lisage",
        ),
    ),
)

# Diversity corpus (M11-3, issue #162): 1-safe P/T instances of the
# Model Checking Contest 2024 (unit arcs, <= 64 places, verified safe
# by explicit token-count enumeration), chosen for structural diversity
# against the symmetric philosophers ring: a signaling network
# (Angiogenesis-01), an oscillator (CircadianClock-000001), a database
# with mutex (DatabaseWithMutex database2 unfolded), a load balancer
# (SimpleLoadBal-2), a readers/writers mutex (RwMutex r10w10), a shared
# memory protocol (SharedMemory-5), a receptor model (EGFr-020) and
# Dekker's mutual exclusion (dekker-10). Sources:
# https://mcc.lip6.fr/2024/models.php
REACH_TOOLS: tuple[Tool, ...] = (
    "oxidd",
    "cudd",
    "sylvan",
    "libddd",
    "libsdd-ddd",
    "libsdd-sdd",
    "libsdd-hsdd",
    "lisage",
)


def reach_charge(*, label: str, path: str) -> Charge:
    """One problem-level reach charge over every tool of the lane."""
    return Charge(
        label=ChargeLabel(label),
        kind="pnml-reach",
        path=Path(path),
        tools=REACH_TOOLS,
    )


MCC_REACH_CHARGES: tuple[Charge, ...] = (
    reach_charge(
        label="pnml-reach-mcc-angiogenesis-01",
        path="crates/bench/models/mcc-angiogenesis-01.pnml",
    ),
    reach_charge(
        label="pnml-reach-mcc-circadian-000001",
        path="crates/bench/models/mcc-circadian-000001.pnml",
    ),
    reach_charge(
        label="pnml-reach-mcc-databasewithmutex-2",
        path="crates/bench/models/mcc-databasewithmutex-2.pnml",
    ),
    reach_charge(
        label="pnml-reach-mcc-simpleloadbal-2",
        path="crates/bench/models/mcc-simpleloadbal-2.pnml",
    ),
    reach_charge(
        label="pnml-reach-mcc-rwmutex-r10w10",
        path="crates/bench/models/mcc-rwmutex-r10w10.pnml",
    ),
    reach_charge(
        label="pnml-reach-mcc-sharedmemory-5",
        path="crates/bench/models/mcc-sharedmemory-5.pnml",
    ),
    reach_charge(
        label="pnml-reach-mcc-egfr-020",
        path="crates/bench/models/mcc-egfr-020.pnml",
    ),
    reach_charge(
        label="pnml-reach-mcc-dekker-10",
        path="crates/bench/models/mcc-dekker-10.pnml",
    ),
)

REACH_CHARGES = REACH_CHARGES + MCC_REACH_CHARGES

CROSSOVER_CHARGES: tuple[Charge, ...] = (
    Charge(
        label=ChargeLabel("alea-lcg-20"),
        kind="alea-lcg",
        parameters=("20",),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
    Charge(
        label=ChargeLabel("alea-lcg-22"),
        kind="alea-lcg",
        parameters=("22",),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
    Charge(
        label=ChargeLabel("alea-lcg-24"),
        kind="alea-lcg",
        parameters=("24",),
        tools=(*DEFAULT_TOOLS, "lisage"),
        environment=(
            ("OXIDD_INNER_CAPACITY", str(OXIDD_CAPACITY_CROSSOVER)),
            ("OXIDD_APPLY_CACHE_CAPACITY", str(OXIDD_CAPACITY_CROSSOVER)),
        ),
    ),
    Charge(
        label=ChargeLabel("cnf-uf20-01"),
        kind="cnf",
        path=Path("crates/bench/models/uf20-01.cnf"),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
    Charge(
        label=ChargeLabel("pnml-swimmingpool-1"),
        kind="pnml",
        path=Path("crates/bench/models/SwimmingPool-1.pnml"),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
)


def parse_measure_line(*, line: str) -> MeasureLine:
    """Parse one JSONL measurement line, validating keys and value types.

    The boundary is the only place witness-supplied values are trusted:
    every field is narrowed here, so the consumers never cast.
    """
    raw = json.loads(line)
    if not isinstance(raw, dict):
        raise TypeError(f"measurement line is not an object: {line!r}")
    missing = [key for key in MEASURE_KEYS if key not in raw]
    if missing:
        raise ValueError(f"measurement line misses keys {missing}: {line!r}")
    parameters = raw["parameters"]
    if not isinstance(parameters, dict):
        raise TypeError(f"measurement field parameters is not an object: {line!r}")
    return MeasureLine(
        tool=parse_tool(raw=require_string(raw=raw, key="tool", line=line)),
        variant=parse_variant(raw=require_string(raw=raw, key="variant", line=line)),
        charge=parse_charge_label(raw=require_string(raw=raw, key="charge", line=line)),
        parameters=parameters,
        time_ms=require_number(raw=raw, key="time_ms", line=line),
        rss_max_kib=require_int(raw=raw, key="rss_max_kib", line=line),
        nodes=require_int(raw=raw, key="nodes", line=line),
        satisfactions=require_int(raw=raw, key="satisfactions", line=line),
    )


def aggregate_measures(*, measures: Sequence[MeasureLine]) -> dict[str, object]:
    """Aggregate one charge x one tool.

    Median/min/max of the time and memory, plus the constant cross-check
    values (nodes, satisfactions).
    """
    if not measures:
        raise ValueError("no measurement to aggregate")
    nodes_values = {measure["nodes"] for measure in measures}
    if len(nodes_values) != 1:
        raise ValueError(f"non-constant nodes across repetitions: {nodes_values}")
    satisfactions_values = {measure["satisfactions"] for measure in measures}
    if len(satisfactions_values) != 1:
        raise ValueError(
            f"non-constant satisfactions across repetitions: {satisfactions_values}"
        )
    times = [measure["time_ms"] for measure in measures]
    memory = [measure["rss_max_kib"] for measure in measures]
    return {
        "tool": measures[0]["tool"],
        "variant": measures[0]["variant"],
        "charge": measures[0]["charge"],
        "repetitions": len(measures),
        "time_ms": {
            "median": statistics.median(times),
            "min": min(times),
            "max": max(times),
        },
        "rss_max_kib": {
            "median": statistics.median(memory),
            "min": min(memory),
            "max": max(memory),
        },
        "nodes": measures[0]["nodes"],
        "satisfactions": measures[0]["satisfactions"],
    }


def cross_check_aggregates(*, aggregates: Sequence[dict[str, object]]) -> list[str]:
    """Cross-tool check: one charge, one constant cross-check pair.

    For one charge, nodes and satisfactions must be identical across
    tools. Returns the list of divergences.
    """
    by_charge: dict[str, list[dict[str, object]]] = {}
    for aggregate in aggregates:
        by_charge.setdefault(str(aggregate["charge"]), []).append(aggregate)
    divergences: list[str] = []
    for charge, group in sorted(by_charge.items()):
        keys = (
            ("satisfactions",)
            if group[0].get("variant") == "reach"
            else ("nodes", "satisfactions")
        )
        for key in keys:
            values = {(str(aggregate["tool"]), aggregate[key]) for aggregate in group}
            distinct = {value for _, value in values}
            if len(distinct) != 1:
                divergences.append(
                    f"charge {charge}: {key} diverges across tools: {sorted(values)}"
                )
    return divergences


def dump_charge(*, binary: Path, charge: Charge) -> str:
    """Serialize the charge in the standard stdin protocol of the witnesses.

    The witnesses receive the exact input serialized by the repository's
    own dumper (crates/bench/src/confrontation.rs), the same truth table
    the CI tests pin their constants against.
    """
    completed = subprocess.run(
        [str(binary), "dump-charge", charge.kind, *charge_parameters(charge=charge)],
        capture_output=True,
        text=True,
        check=False,
    )
    if completed.returncode != EXIT_CODE_SUCCESS:
        raise RuntimeError(f"dump-charge failed: {completed.stderr.strip()}")
    return completed.stdout


def run_witness_measurement(
    *,
    tool: WitnessTool,
    charge_stdin: str,
    label: str,
    environment: tuple[tuple[str, str], ...] = (),
    reach: bool = False,
) -> MeasureLine:
    """One external-witness measurement: a fresh container, charge on stdin.

    The container is capped at the campaign-class memory limit
    (CONFRONTATION_MEMORY_LIMIT, default 1 GB, issue #27): a breach is
    a failed measurement, never a silent one. A named container and
    the measurement bound (CONFRONTATION_MEASUREMENT_TIMEOUT_SECONDS)
    make a hung witness a killed, failed measurement (M11-4, #163).
    """
    container = f"confrontation-{label}-{tool}"
    command = [
        "docker",
        "run",
        "--rm",
        "-i",
        "--name",
        container,
        "--memory",
        f"{MEMORY_LIMIT_KIB}k",
        *(["--cpus", CONTAINER_CPUS] if CONTAINER_CPUS else []),
    ]
    for key, value in environment:
        command += ["-e", f"{key}={value}"]
    witness_command = WITNESS_REACH_COMMANDS[tool] if reach else WITNESS_COMMANDS[tool]
    command += [WITNESS_IMAGES[tool], *witness_command, label]
    try:
        completed = subprocess.run(
            command,
            input=charge_stdin,
            capture_output=True,
            text=True,
            check=False,
            timeout=MEASUREMENT_TIMEOUT_SECONDS,
        )
    except subprocess.TimeoutExpired as timeout:
        subprocess.run(
            ["docker", "kill", container],
            capture_output=True,
            check=False,
        )
        raise RuntimeError(
            f"{tool} measurement exceeded the bound of "
            f"{MEASUREMENT_TIMEOUT_SECONDS}s: failed measurement, never a silent one"
        ) from timeout
    if completed.returncode != EXIT_CODE_SUCCESS:
        raise RuntimeError(f"{tool} measurement failed: {completed.stderr.strip()}")
    return parse_measure_line(line=completed.stdout.strip())


def run_lisage_measurement(*, binary: Path, charge: Charge) -> dict[str, object]:
    """One lisage measurement: a fresh host process per measurement.

    The lane runs the repository's own binary (measure-charge): the
    charge generator is the same code the dump-charge lane
    serializes, so the diagram is built from the same table the
    witnesses receive. The process reports its own peak RSS; the
    campaign enforces the 1 GB rule on that report - the host process
    carries no container cap, the asymmetry is the disclosed price of
    the in-tree lane (the witnesses stay container-capped).
    """
    process_environment: dict[str, str] | None = (
        {**os.environ, **dict(charge.environment)} if charge.environment else None
    )
    try:
        completed = subprocess.run(
            [
                str(binary),
                "measure-charge",
                charge.kind,
                *charge_parameters(charge=charge),
            ],
            capture_output=True,
            text=True,
            check=False,
            timeout=MEASUREMENT_TIMEOUT_SECONDS,
            env=process_environment,
        )
    except subprocess.TimeoutExpired as timeout:
        raise RuntimeError(
            "lisage measurement exceeded the bound of "
            f"{MEASUREMENT_TIMEOUT_SECONDS}s: failed measurement, never a silent one"
        ) from timeout
    if completed.returncode != EXIT_CODE_SUCCESS:
        raise RuntimeError(f"lisage measurement failed: {completed.stderr.strip()}")
    measure = parse_measure_line(line=completed.stdout.strip())
    peak = measure["rss_max_kib"]
    if peak > MEMORY_LIMIT_KIB:
        raise RuntimeError(
            f"lisage peak {peak} KiB exceeds the campaign cap "
            f"({MEMORY_LIMIT_KIB} KiB): failed measurement, never a silent one"
        )
    return measure


def disclose_thread_budgets(*, charges: Sequence[Charge]) -> str:
    """The lisage lane's thread-budget disclosure (M11-2, issue #161).

    The run-level budget, plus every per-charge override the campaign
    sets: the lane's measurement process runs with the charge's
    environment on top of the run environment, so a charge-level
    LISAGE_THREADS is the budget that charge's lane actually ran.
    """
    disclosure = f"{lane_thread_budget()} thread(s) ({THREAD_BUDGET_ENVIRONMENT_KEY})"
    overrides = [
        f"{charge.label}: {lane_thread_budget(environment=charge.environment)} thread(s)"
        for charge in charges
        if THREAD_BUDGET_ENVIRONMENT_KEY in dict(charge.environment)
    ]
    if overrides:
        disclosure += (
            f"; per-charge {THREAD_BUDGET_ENVIRONMENT_KEY} overrides: "
            + ", ".join(overrides)
        )
    return disclosure


def write_run_readme(
    *,
    run_directory: Path,
    run_identifier: RunIdentifier,
    charges: Sequence[Charge],
    tools: Sequence[Tool],
    repetitions: int,
    register_path: Path,
) -> None:
    """Write the run README: the mandatory machine header and fingerprint."""
    machine = machine_fingerprint.fingerprint(register_path=register_path)
    machine_line = (
        f"{machine['machine_id']} (hardware hash {machine['hardware_hash']})"
        if machine["machine_id"] is not None
        else f"unregistered machine (hardware hash {machine['hardware_hash']})"
    )
    lines = [
        f"# Confrontation run {run_identifier}",
        "",
        f"- Charges: {', '.join(charge.label for charge in charges)}",
        f"- Tools: {', '.join(tools)}",
        f"- Repetitions per charge and tool: {repetitions}",
        (
            f"- Memory cap per measurement: campaign class {MEMORY_LIMIT} = {MEMORY_LIMIT_KIB} KiB"
            f" on every lane (docker run --memory {MEMORY_LIMIT_KIB}k)"
        ),
        (
            "- Measurement bound: "
            f"{MEASUREMENT_TIMEOUT_SECONDS}s per measurement"
            " (CONFRONTATION_MEASUREMENT_TIMEOUT_SECONDS; none when unset)."
        ),
        (
            "- Witness CPU class: "
            f"{CONTAINER_CPUS or 'the host CPU set (no --cpus cap)'}"
            " (CONFRONTATION_CPUS); the lisage lane runs on the host"
            " without a container cap, at the thread budget disclosed below."
        ),
        (
            "- Witness usage disclosures (M11-1 audit, issue #160): "
            "libddd runs as a raw DDD node store without homomorphisms, "
            "automatic saturation or the SDD hierarchy - a floor of usage, "
            "not its claim; oxidd workers, sylvan Lace workers and CUDD "
            "slots come from the axis environment, the values this README "
            f"lists; the lisage lane runs "
            f"{disclose_thread_budgets(charges=charges)}."
        ),
        "- Cross-machine comparisons stay ratio-only (issue #27).",
        "",
        "## Machine (mandatory header)",
        "",
        f"- Machine: {machine_line}",
        "- Fingerprint (one normalized JSON line, make machine-fingerprint):",
        "",
        "```",
        json.dumps(machine, sort_keys=True),
        "```",
        "",
    ]
    (run_directory / "README.md").write_text("\n".join(lines), encoding="utf-8")


def run_campaign(
    *,
    charges: Sequence[Charge],
    tools: Sequence[Tool],
    repetitions: int,
    binary: Path,
    output_directory: Path,
    run_identifier: RunIdentifier,
    register_path: Path,
) -> tuple[int, list[str], list[str]]:
    """Run the campaign and deposit raw lines + aggregates + README.

    Returns (exit code, console lines, divergences): the entry point owns
    the console, helpers never write to stdout/stderr directly.
    """
    run_directory = output_directory / run_identifier
    run_directory.mkdir(parents=True, exist_ok=True)
    aggregates: list[dict[str, object]] = []
    console_lines: list[str] = []
    for charge in charges:
        charge_stdin: str | None = None
        for tool in [selected for selected in tools if selected in charge.tools]:
            measures: list[MeasureLine] = []
            for _ in range(repetitions):
                if tool == "lisage":
                    measure = run_lisage_measurement(binary=binary, charge=charge)
                elif tool in WITNESS_IMAGES:
                    if charge_stdin is None:
                        charge_stdin = dump_charge(binary=binary, charge=charge)
                    measure = run_witness_measurement(
                        tool=tool,
                        charge_stdin=charge_stdin,
                        label=charge.label,
                        environment=charge.environment,
                        reach=charge.kind == "pnml-reach",
                    )
                else:
                    raise ValueError(f"unknown tool: {tool}")
                # The witness reports its own charge label; the campaign
                # identifies the charge by the campaign label, uniformly
                # across tools.
                measure["charge"] = charge.label
                measures.append(measure)
                line = json.dumps(measure, sort_keys=True)
                console_lines.append(
                    f"[{run_identifier}] {charge.label} / {tool}: {line}"
                )
            raw_path = run_directory / f"{charge.label}-{tool}.jsonl"
            raw_path.write_text(
                "".join(
                    json.dumps(measure, sort_keys=True) + "\n" for measure in measures
                ),
                encoding="utf-8",
            )
            aggregates.append(aggregate_measures(measures=measures))
    divergences = cross_check_aggregates(aggregates=aggregates)
    aggregates_path = run_directory / "aggregates.json"
    aggregates_path.write_text(
        json.dumps(
            {
                "run": run_identifier,
                "aggregates": aggregates,
                "divergences": divergences,
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )
    write_run_readme(
        run_directory=run_directory,
        run_identifier=run_identifier,
        charges=charges,
        tools=tools,
        repetitions=repetitions,
        register_path=register_path,
    )
    console_lines.append(
        f"[{run_identifier}] raw lines + aggregates deposited in {run_directory}"
    )
    if divergences:
        return EXIT_CODE_CRITERIA_UNMET, console_lines, divergences
    return EXIT_CODE_SUCCESS, console_lines, divergences


def register(
    *, subparsers: argparse._SubParsersAction[argparse.ArgumentParser]
) -> None:
    """Register the bench-confrontation subcommand."""
    subparser = subparsers.add_parser(
        "bench-confrontation",
        help="Run the witness confrontation campaign (local, ADR-0107; never in CI).",
        description=(
            "Run the charges against the containerized witnesses, one "
            "fresh container per measurement (M2-15, issue #27)."
        ),
    )
    subparser.add_argument(
        "--repetitions",
        type=int,
        default=DEFAULT_REPETITIONS,
        help="Measurements per charge x tool.",
    )
    subparser.add_argument(
        "--tools",
        type=str,
        default=",".join(DEFAULT_TOOLS),
        help="Comma-separated tools: oxidd,cudd,libddd,sylvan,lisage (the host lane of M2-16).",
    )
    subparser.add_argument(
        "--charges",
        type=str,
        default="",
        help="Comma-separated charge labels (real + crossover; default: all real charges).",
    )
    subparser.add_argument(
        "--crossover",
        action="store_true",
        help="Run the crossover charges (alea-lcg 20/22/24, cnf, pnml; issue #27).",
    )
    subparser.add_argument(
        "--binary",
        type=Path,
        default=DEFAULT_BINARY,
        help="Path of the release dump-charge binary (crates/bench).",
    )
    subparser.add_argument(
        "--output-dir",
        type=Path,
        default=DEFAULT_OUTPUT_DIRECTORY,
        help="Directory of the deposited results.",
    )
    subparser.add_argument(
        "--run-id",
        type=str,
        default=None,
        help="Run identifier (default: UTC timestamp).",
    )
    subparser.add_argument(
        "--register",
        type=Path,
        default=DEFAULT_REGISTER,
        help="Machine register used to deduce the machine identifier.",
    )
    subparser.set_defaults(runner=run)


def resolve_selection(
    *, arguments: argparse.Namespace
) -> tuple[list[Charge], list[Tool], RunIdentifier]:
    """Validate the CLI selection: narrow charges, tools and the run id.

    Raises ValueError on any usage error (the entry point maps it to the
    protocol-failure exit code); the lisage lane stays staged (fails
    closed until M2-16, issue #28).
    """
    all_charges = CHARGES + CROSSOVER_CHARGES + REACH_CHARGES
    if arguments.crossover:
        charges = list(CROSSOVER_CHARGES)
    else:
        labels = [
            label.strip() for label in arguments.charges.split(",") if label.strip()
        ]
        charges = [
            charge for charge in all_charges if not labels or charge.label in labels
        ]
        if not labels:
            charges = list(CHARGES)
    if not charges:
        raise ValueError("no charge selected")
    for charge in charges:
        if charge.path is not None and not charge.path.is_file():
            raise ValueError(f"charge input missing: {charge.path}")
    tools = [
        parse_tool(raw=token.strip())
        for token in arguments.tools.split(",")
        if token.strip()
    ]
    return charges, tools, parse_run_identifier(raw=arguments.run_id)


def run(*, arguments: argparse.Namespace) -> int:
    """Entry point: run the campaign, deposit results, report divergences."""
    try:
        charges, tools, run_identifier = resolve_selection(arguments=arguments)
        exit_code, console_lines, divergences = run_campaign(
            charges=charges,
            tools=tools,
            repetitions=arguments.repetitions,
            binary=arguments.binary,
            output_directory=arguments.output_dir,
            run_identifier=run_identifier,
            register_path=arguments.register,
        )
    except RuntimeError as error:
        # A measurement failed: the campaign criteria are unmet (exit 1).
        print(f"Error: {error}", file=sys.stderr)
        return EXIT_CODE_CRITERIA_UNMET
    except (TypeError, ValueError) as error:
        # Usage/config error or malformed witness output: protocol
        # failure (exit 2), never an unhandled traceback.
        print(f"Error: {error}", file=sys.stderr)
        return EXIT_CODE_PROTOCOL_FAILURE
    for line in console_lines:
        print(line)
    for divergence in divergences:
        print(f"DIVERGENCE: {divergence}", file=sys.stderr)
    return exit_code
