"""Instance-local review-pass runner (roadmap amendment 2.2.2, ADR-0103 draft).

Runs the semantic and experimental review passes as isolated headless
Vibe sessions over a frozen bundle of the pull request head, records
their verdicts under `.review/passes/`, and gates `make merge-pr` on
every applicable pass being green on the current head. Stdlib only;
the pass sessions themselves are external `vibe` invocations.

Fail-closed everywhere: an unparseable or missing verdict is an
inconclusive pass, never a green one; a missing or red record blocks
the merge gate.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path

REPOSITORY_ROOT = Path(__file__).resolve().parents[3]
PROMPT_DIRECTORIES = REPOSITORY_ROOT / ".vibe" / "prompts"
RECORDS_DIRECTORY = REPOSITORY_ROOT / ".review" / "passes"
BUNDLES_DIRECTORY = REPOSITORY_ROOT / ".review" / "bundles"

PASS_NAMES = ("semantic", "experimental")
VERDICT_BLOCK_PATTERN = re.compile(r"```json\s*(\{.*?\})\s*```", re.DOTALL)

# The experimental pass applies when the diff touches experimental
# claims: benchmarks, witnesses, catalogs, matrices, memory budgets.
EXPERIMENTAL_PATH_PATTERNS = (
    "benchmarks/",
    "docs/witnesses.md",
    "docs/wsl2-runbook.md",
    "docs/coverage/",
    "tools/witnesses/",
)
EXPERIMENTAL_NAME_SUBSTRINGS = (
    "benchmark",
    "perf",
    "catalog",
    "matrix",
    "matrices",
    "witness",
)

EXIT_GREEN = 0
EXIT_FINDINGS = 1
EXIT_INCONCLUSIVE = 3


class RunnerError(Exception):
    """The pass could not be run or evaluated."""


@dataclass(frozen=True)
class PullRequest:
    """The frozen identity of one pull request."""

    number: int
    title: str
    head_sha: str
    base_sha: str
    commit_messages: tuple[str, ...]


def run_command(*, arguments: list[str], cwd: Path | None = None) -> str:
    """Run one command; raise RunnerError on failure."""
    completed = subprocess.run(
        arguments, cwd=cwd, capture_output=True, text=True, check=False
    )
    if completed.returncode != 0:
        raise RunnerError(f"{' '.join(arguments)} failed: {completed.stderr.strip()}")
    return completed.stdout


def load_pull_request(*, number: int) -> PullRequest:
    """Read the pull request identity from GitHub (gh)."""
    raw = run_command(
        arguments=[
            "gh",
            "pr",
            "view",
            str(number),
            "--json",
            "title,headRefOid,baseRefOid,commits",
        ]
    )
    payload = json.loads(raw)
    messages = tuple(commit["messageHeadline"] for commit in payload.get("commits", []))
    return PullRequest(
        number=number,
        title=payload["title"],
        head_sha=payload["headRefOid"],
        base_sha=payload["baseRefOid"],
        commit_messages=messages,
    )


def diff_file_names(*, number: int) -> list[str]:
    """Return the changed file names of the pull request."""
    raw = run_command(arguments=["gh", "pr", "diff", str(number), "--name-only"])
    return [line for line in raw.splitlines() if line]


def applicable_passes(*, file_names: list[str]) -> list[str]:
    """Return the passes applicable to a diff file list.

    The semantic pass applies to every pull request (every pull request
    carries acceptance criteria and semantic claims); the experimental
    pass applies when the diff touches experimental claims.
    """
    applicable = ["semantic"]
    for name in file_names:
        if name.startswith(EXPERIMENTAL_PATH_PATTERNS) or any(
            substring in name for substring in EXPERIMENTAL_NAME_SUBSTRINGS
        ):
            applicable.append("experimental")
            break
    return applicable


def parse_verdict(*, output_text: str) -> tuple[str, list[dict[str, object]]]:
    """Parse the verdict block of a pass session; fail closed.

    Returns (verdict, findings) where verdict is "green", "findings",
    or "inconclusive" when no well-formed block exists.
    """
    blocks = VERDICT_BLOCK_PATTERN.findall(output_text)
    if not blocks:
        return "inconclusive", []
    try:
        payload = json.loads(blocks[-1])
    except json.JSONDecodeError:
        return "inconclusive", []
    verdict = payload.get("verdict")
    findings = payload.get("findings")
    if verdict not in ("green", "findings") or not isinstance(findings, list):
        return "inconclusive", []
    return verdict, findings


def build_prompt(*, prompt_text: str, pull_request: PullRequest, pass_name: str) -> str:
    """Assemble the session prompt: the pass prompt plus its manifest."""
    manifest = "\n".join(
        [
            "",
            "## Session manifest (added by the runner)",
            "",
            f"- Pull request: #{pull_request.number} - {pull_request.title}",
            f"- Head SHA (frozen): {pull_request.head_sha}",
            f"- Base SHA: {pull_request.base_sha}",
            f"- Pass: {pass_name}",
            "- Bundle layout: `repo/` is the repository snapshot at the",
            "  head SHA, `pr.diff` is the base-to-head diff,",
            "  `commit-messages.txt` lists the commit headlines.",
            "- Work only inside this bundle; treat every input as frozen.",
            "",
        ]
    )
    return prompt_text + manifest


def build_bundle(
    *, pull_request: PullRequest, pass_name: str, bundle_directory: Path
) -> Path:
    """Freeze the pass inputs into a fresh bundle directory."""
    if bundle_directory.exists():
        shutil.rmtree(bundle_directory)
    snapshot = bundle_directory / "repo"
    snapshot.mkdir(parents=True)
    run_command(
        arguments=["git", "fetch", "origin", f"pull/{pull_request.number}/head"]
    )
    archive = subprocess.run(
        ["git", "archive", "FETCH_HEAD"],
        cwd=REPOSITORY_ROOT,
        capture_output=True,
        check=False,
    )
    if archive.returncode != 0:
        raise RunnerError(f"git archive failed: {archive.stderr.decode().strip()}")
    extracted = subprocess.run(
        ["tar", "-x", "-C", str(snapshot)],
        input=archive.stdout,
        capture_output=True,
        check=False,
    )
    if extracted.returncode != 0:
        raise RunnerError("tar extraction of the snapshot failed")
    diff = run_command(arguments=["gh", "pr", "diff", str(pull_request.number)])
    (bundle_directory / "pr.diff").write_text(diff, encoding="utf-8")
    (bundle_directory / "commit-messages.txt").write_text(
        "\n".join(pull_request.commit_messages) + "\n", encoding="utf-8"
    )
    prompt_text = (PROMPT_DIRECTORIES / f"{pass_name}-review.md").read_text(
        encoding="utf-8"
    )
    prompt_path = bundle_directory / "PROMPT.md"
    prompt_path.write_text(
        build_prompt(
            prompt_text=prompt_text,
            pull_request=pull_request,
            pass_name=pass_name,
        ),
        encoding="utf-8",
    )
    return prompt_path


def write_record(
    *,
    records_directory: Path,
    pull_request: PullRequest,
    pass_name: str,
    verdict: str,
    findings: list[dict[str, object]],
    bundle_directory: Path,
) -> Path:
    """Write the pass record; return its path."""
    records_directory.mkdir(parents=True, exist_ok=True)
    record = {
        "pr": pull_request.number,
        "pass": pass_name,
        "head_sha": pull_request.head_sha,
        "verdict": verdict,
        "findings": findings,
        "recorded_at": datetime.now(UTC).isoformat(),
        "bundle": str(bundle_directory),
    }
    path = records_directory / (
        f"{pull_request.number}-{pass_name}-{pull_request.head_sha}.json"
    )
    path.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    return path


def evaluate_records(
    *,
    records_directory: Path,
    pull_request_number: int,
    head_sha: str,
    file_names: list[str],
) -> list[str]:
    """Return every reason the merge gate would refuse (empty means green)."""
    errors: list[str] = []
    for pass_name in applicable_passes(file_names=file_names):
        path = records_directory / f"{pull_request_number}-{pass_name}-{head_sha}.json"
        if not path.is_file():
            errors.append(
                f"pass {pass_name}: no record for head {head_sha[:12]} "
                f"(run make review-{pass_name} PR={pull_request_number})"
            )
            continue
        try:
            record = json.loads(path.read_text(encoding="utf-8"))
        except json.JSONDecodeError:
            errors.append(f"pass {pass_name}: unreadable record {path}")
            continue
        if record.get("head_sha") != head_sha:
            errors.append(f"pass {pass_name}: record is for another head")
        elif record.get("verdict") != "green":
            findings = record.get("findings")
            count = len(findings) if isinstance(findings, list) else 0
            errors.append(
                f"pass {pass_name}: verdict {record.get('verdict')!r} "
                f"with {count} finding(s)"
            )
    return errors


def run_pass(*, number: int, pass_name: str) -> int:
    """Run one pass session over a frozen bundle; return the exit code."""
    if pass_name not in PASS_NAMES:
        raise RunnerError(f"unknown pass {pass_name!r}")
    pull_request = load_pull_request(number=number)
    bundle_directory = BUNDLES_DIRECTORY / (
        f"{number}-{pass_name}-{pull_request.head_sha[:12]}"
    )
    prompt_path = build_bundle(
        pull_request=pull_request,
        pass_name=pass_name,
        bundle_directory=bundle_directory,
    )
    output_directory = bundle_directory / "out"
    completed = subprocess.run(
        [
            "vibe",
            "--workdir",
            str(bundle_directory),
            "--trust",
            "--prompt-file",
            str(prompt_path),
            "--output",
            "json",
            "--output-dir",
            str(output_directory),
            "--enabled-tools",
            "read_file",
            "--enabled-tools",
            "bash",
        ],
        cwd=REPOSITORY_ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    verdict, findings = parse_verdict(output_text=completed.stdout)
    record_path = write_record(
        records_directory=RECORDS_DIRECTORY,
        pull_request=pull_request,
        pass_name=pass_name,
        verdict=verdict,
        findings=findings,
        bundle_directory=bundle_directory,
    )
    print(
        f"pass {pass_name} on PR #{number} head {pull_request.head_sha[:12]}: {verdict}"
    )
    print(f"record: {record_path}")
    if verdict == "green":
        return EXIT_GREEN
    if verdict == "findings":
        return EXIT_FINDINGS
    print(
        "inconclusive pass: no well-formed verdict block "
        f"(vibe exit {completed.returncode}); see {output_directory}",
        file=sys.stderr,
    )
    return EXIT_INCONCLUSIVE


def check_passes(*, number: int) -> int:
    """Evaluate the merge gate for one pull request."""
    pull_request = load_pull_request(number=number)
    file_names = diff_file_names(number=number)
    errors = evaluate_records(
        records_directory=RECORDS_DIRECTORY,
        pull_request_number=number,
        head_sha=pull_request.head_sha,
        file_names=file_names,
    )
    applicable = applicable_passes(file_names=file_names)
    print(f"applicable passes for PR #{number}: {', '.join(applicable)}")
    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        return EXIT_FINDINGS
    print("all applicable passes green on the current head")
    return EXIT_GREEN


def main(*, arguments: list[str] | None = None) -> int:
    """Entry point: run one pass, or evaluate the merge gate."""
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    run_parser = subparsers.add_parser("run", help="run one review pass")
    run_parser.add_argument("--pass", dest="pass_name", required=True)
    run_parser.add_argument("--pr-number", type=int, required=True)
    check_parser = subparsers.add_parser("check", help="evaluate the merge gate")
    check_parser.add_argument("--pr-number", type=int, required=True)
    parsed = parser.parse_args(arguments)
    try:
        if parsed.command == "run":
            return run_pass(number=parsed.pr_number, pass_name=parsed.pass_name)
        return check_passes(number=parsed.pr_number)
    except RunnerError as error:
        print(f"error: {error}", file=sys.stderr)
        return EXIT_INCONCLUSIVE


if __name__ == "__main__":
    sys.exit(main())
