"""Confrontation orchestrator (M2-15, issue #27, ADR-0107 protocol).

Runs the charges against each containerized witness - CUDD, Sylvan,
OxiDD, libDDD - with **one fresh container per measurement** (the
peak RSS is a whole-process measurement, it does not divide into
in-process repetitions), each capped at 1 GB of memory. Raw JSONL
lines are deposited in bench-results/<run-id>/<charge>-<tool>.jsonl,
the aggregates (median, min, max) in
bench-results/<run-id>/aggregates.json, and the run README carries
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
the campaign enforces the same 1 GB rule on that report.

Local only, never run in CI (ADR-0107); Docker required for the
witnesses (the lisage lane runs on the host).
"""

import json
import statistics
import subprocess
import sys
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import TYPE_CHECKING, cast

from scripts import machine_fingerprint
from scripts._shared import (
    EXIT_CODE_CRITERIA_UNMET,
    EXIT_CODE_PROTOCOL_FAILURE,
    EXIT_CODE_SUCCESS,
)

if TYPE_CHECKING:
    import argparse
    from collections.abc import Sequence

DEFAULT_REPETITIONS = 5
DEFAULT_OUTPUT_DIRECTORY = Path("bench-results")
DEFAULT_BINARY = Path("target/release/confrontation")
DEFAULT_REGISTER = Path("bench-results") / "machines.md"
DEFAULT_TOOLS = ("oxidd", "cudd", "libddd", "sylvan")
ACCEPTED_TOOLS = (*DEFAULT_TOOLS, "lisage")
MEMORY_LIMIT = "1g"
MEMORY_LIMIT_KIB = 1 << 20

# Containerized witnesses (ADR-0107, local only): image and stdin command
# of each external tool. oxidd_env carries per-charge environment
# overrides for the OxiDD witness (capacities of the unique table / apply
# cache).
WITNESS_IMAGES = {
    "oxidd": "lisage-oxidd:latest",
    "cudd": "lisage-cudd:latest",
    "libddd": "lisage-libddd:latest",
    "sylvan": "lisage-sylvan:latest",
}
WITNESS_COMMANDS = {
    "oxidd": ["oxidd_count"],
    "cudd": ["cudd_measure"],
    "libddd": ["libddd_measure"],
    "sylvan": ["sylvan_measure"],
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


@dataclass(frozen=True)
class Charge:
    """One confrontation charge: label, kind, parameters, optional input.

    kind is the charge name of the dumper (alea-lcg, cnf, pnml);
    parameters are the dumper arguments after the kind name
    (alea-lcg <n>, cnf <path>, pnml <path>); when empty, the charge is
    file-based and the single parameter is the input path. tools
    restricts the witnesses measured for this charge. oxidd_env
    overrides the environment of the OxiDD witness for this charge
    (unique-table / apply-cache capacities).
    """

    label: str
    kind: str
    path: Path | None = None
    parameters: tuple[str, ...] = ()
    tools: tuple[str, ...] = DEFAULT_TOOLS
    oxidd_env: tuple[tuple[str, str], ...] = ()


def charge_parameters(*, charge: Charge) -> tuple[str, ...]:
    """Dumper arguments of a charge (default: the input path alone)."""
    if charge.parameters:
        return charge.parameters
    if charge.path is not None:
        return (str(charge.path),)
    return ()


CHARGES: tuple[Charge, ...] = (
    Charge(
        "cnf-uf20-01",
        "cnf",
        Path("crates/bench/models/uf20-01.cnf"),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
    Charge(
        "pnml-swimmingpool-1",
        "pnml",
        Path("crates/bench/models/SwimmingPool-1.pnml"),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
    Charge(
        "pnml-erk-000001",
        "pnml",
        Path("crates/bench/models/erk-000001.pnml"),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
)

# Crossover charges (M2-15, issue #27): alea-lcg at several n to track
# time and RSS against the node count, plus two real charges - all
# measured against every witness. alea-lcg-24 reaches ~1.4M nodes,
# beyond the default 2^20 unique-table capacity of the OxiDD witness:
# its capacities are raised via the environment (documented in the
# campaign report; the default image stays the reference).
CROSSOVER_CHARGES: tuple[Charge, ...] = (
    Charge(
        "alea-lcg-20",
        "alea-lcg",
        parameters=("20",),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
    Charge(
        "alea-lcg-22",
        "alea-lcg",
        parameters=("22",),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
    Charge(
        "alea-lcg-24",
        "alea-lcg",
        parameters=("24",),
        tools=(*DEFAULT_TOOLS, "lisage"),
        oxidd_env=(
            ("OXIDD_INNER_CAPACITY", str(1 << 23)),
            ("OXIDD_APPLY_CACHE_CAPACITY", str(1 << 23)),
        ),
    ),
    Charge(
        "cnf-uf20-01",
        "cnf",
        Path("crates/bench/models/uf20-01.cnf"),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
    Charge(
        "pnml-swimmingpool-1",
        "pnml",
        Path("crates/bench/models/SwimmingPool-1.pnml"),
        tools=(*DEFAULT_TOOLS, "lisage"),
    ),
)


def parse_measure_line(*, line: str) -> dict[str, object]:
    """Parse one JSONL measurement line and validate the protocol keys."""
    measure = json.loads(line)
    if not isinstance(measure, dict):
        raise ValueError(f"measurement line is not an object: {line!r}")
    missing = [key for key in MEASURE_KEYS if key not in measure]
    if missing:
        raise ValueError(f"measurement line misses keys {missing}: {line!r}")
    return measure


def aggregate_measures(*, measures: Sequence[dict[str, object]]) -> dict[str, object]:
    """Aggregate one charge x one tool.

    Median/min/max of the time and memory, plus the constant cross-check
    values (nodes, satisfactions).
    """
    if not measures:
        raise ValueError("no measurement to aggregate")
    for key in ("nodes", "satisfactions"):
        values = {measure[key] for measure in measures}
        if len(values) != 1:
            raise ValueError(f"non-constant {key} across repetitions: {values}")
    times = [float(cast("float", measure["time_ms"])) for measure in measures]
    rss = [int(cast("int", measure["rss_max_kib"])) for measure in measures]
    return {
        "tool": measures[0]["tool"],
        "charge": measures[0]["charge"],
        "repetitions": len(measures),
        "time_ms": {
            "median": statistics.median(times),
            "min": min(times),
            "max": max(times),
        },
        "rss_max_kib": {
            "median": statistics.median(rss),
            "min": min(rss),
            "max": max(rss),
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
        for key in ("nodes", "satisfactions"):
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
    tool: str,
    charge_stdin: str,
    label: str,
    oxidd_env: tuple[tuple[str, str], ...] = (),
) -> dict[str, object]:
    """One external-witness measurement: a fresh container, charge on stdin.

    The container is capped at 1 GB of memory (issue #27): a breach is a
    failed measurement, never a silent one.
    """
    command = ["docker", "run", "--rm", "-i", "--memory", MEMORY_LIMIT]
    for key, value in oxidd_env:
        command += ["-e", f"{key}={value}"]
    command += [WITNESS_IMAGES[tool], *WITNESS_COMMANDS[tool], label]
    completed = subprocess.run(
        command,
        input=charge_stdin,
        capture_output=True,
        text=True,
        check=False,
    )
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
    completed = subprocess.run(
        [str(binary), "measure-charge", charge.kind, *charge_parameters(charge=charge)],
        capture_output=True,
        text=True,
        check=False,
    )
    if completed.returncode != EXIT_CODE_SUCCESS:
        raise RuntimeError(f"lisage measurement failed: {completed.stderr.strip()}")
    measure = parse_measure_line(line=completed.stdout.strip())
    peak = int(cast("int", measure["rss_max_kib"]))
    if peak > MEMORY_LIMIT_KIB:
        raise RuntimeError(
            f"lisage peak {peak} KiB exceeds the 1 GB cap "
            f"({MEMORY_LIMIT_KIB} KiB): failed measurement, never a silent one"
        )
    return measure


def write_run_readme(
    *,
    run_directory: Path,
    run_identifier: str,
    charges: Sequence[Charge],
    tools: Sequence[str],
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
        "- Memory cap per measurement: 1 GB (docker run --memory 1g)",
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
    tools: Sequence[str],
    repetitions: int,
    binary: Path,
    output_directory: Path,
    run_identifier: str,
    register_path: Path,
) -> int:
    """Run the whole campaign and deposit raw lines + aggregates + README."""
    run_directory = output_directory / run_identifier
    run_directory.mkdir(parents=True, exist_ok=True)
    aggregates: list[dict[str, object]] = []
    for charge in charges:
        charge_stdin: str | None = None
        for tool in [selected for selected in tools if selected in charge.tools]:
            measures: list[dict[str, object]] = []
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
                        oxidd_env=charge.oxidd_env if tool == "oxidd" else (),
                    )
                else:
                    raise ValueError(f"unknown tool: {tool}")
                # The witness reports its own charge label; the campaign
                # identifies the charge by the campaign label, uniformly
                # across tools.
                measure["charge"] = charge.label
                measures.append(measure)
                line = json.dumps(measure, sort_keys=True)
                print(f"[{run_identifier}] {charge.label} / {tool}: {line}")
            raw_path = run_directory / f"{charge.label}-{tool}.jsonl"
            raw_path.write_text(
                "".join(json.dumps(measure, sort_keys=True) + "\n" for measure in measures),
                encoding="utf-8",
            )
            aggregates.append(aggregate_measures(measures=measures))
    divergences = cross_check_aggregates(aggregates=aggregates)
    aggregates_path = run_directory / "aggregates.json"
    aggregates_path.write_text(
        json.dumps(
            {"run": run_identifier, "aggregates": aggregates, "divergences": divergences},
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
    print(f"[{run_identifier}] raw lines + aggregates deposited in {run_directory}")
    if divergences:
        for divergence in divergences:
            print(f"DIVERGENCE: {divergence}", file=sys.stderr)
        return EXIT_CODE_CRITERIA_UNMET
    return EXIT_CODE_SUCCESS


def register(subparsers: argparse._SubParsersAction[argparse.ArgumentParser]) -> None:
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
        default="",
        help="Run identifier (default: UTC timestamp).",
    )
    subparser.add_argument(
        "--register",
        type=Path,
        default=DEFAULT_REGISTER,
        help="Machine register used to deduce the machine identifier.",
    )
    subparser.set_defaults(runner=run)


def run(*, arguments: argparse.Namespace) -> int:
    """Entry point: run the campaign, deposit results, report divergences."""
    all_charges = CHARGES + CROSSOVER_CHARGES
    if arguments.crossover:
        charges = list(CROSSOVER_CHARGES)
    else:
        labels = [label.strip() for label in arguments.charges.split(",") if label.strip()]
        charges = [charge for charge in all_charges if not labels or charge.label in labels]
        if not labels:
            charges = list(CHARGES)
    if not charges:
        print("Error: no charge selected", file=sys.stderr)
        return EXIT_CODE_PROTOCOL_FAILURE
    for charge in charges:
        if charge.path is not None and not charge.path.is_file():
            print(f"Error: charge input missing: {charge.path}", file=sys.stderr)
            return EXIT_CODE_PROTOCOL_FAILURE
    tools = [tool.strip() for tool in arguments.tools.split(",") if tool.strip()]
    unknown = [tool for tool in tools if tool not in ACCEPTED_TOOLS]
    if unknown:
        print(f"Error: unknown tools: {unknown}", file=sys.stderr)
        return EXIT_CODE_PROTOCOL_FAILURE
    run_identifier = arguments.run_id or datetime.now(UTC).strftime("%Y%m%dT%H%M%SZ")
    try:
        return run_campaign(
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
    except ValueError as error:
        # Usage/config error: protocol failure (exit 2).
        print(f"Error: {error}", file=sys.stderr)
        return EXIT_CODE_PROTOCOL_FAILURE
