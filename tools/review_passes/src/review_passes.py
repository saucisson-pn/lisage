"""Instance-local review-pass runner (roadmap amendment 2.2.2, ADR-0103 draft).

Runs the semantic and experimental review passes as isolated headless
Vibe sessions over a frozen bundle of the pull request head, records
their verdicts under `.review/passes/`, and gates `make merge-pr` on
every applicable pass being green on the current head. Stdlib only;
the pass sessions themselves are external `vibe` invocations.

Fail-closed everywhere: an unparseable, contradictory, or missing
verdict is an inconclusive pass, never a green one; a nonzero session
exit is inconclusive regardless of its output; a missing, red, or
mismatched record blocks the merge gate. Bot pull requests keep their
review-free merge class (ADR-0005 amendment) and skip the pass gate.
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
    "tools/memory_runner/",
)
EXPERIMENTAL_NAME_SUBSTRINGS = (
    "benchmark",
    "perf",
    "catalog",
    "matrix",
    "matrices",
    "witness",
    "memory",
    "wsl2",
)

EXIT_GREEN = 0
EXIT_FINDINGS = 1
EXIT_INCONCLUSIVE = 3

# The review-free merge class mirrors the pinned merge driver's
# fail-closed detection (ADR-0005 amendment, owner directive of
# 2026-12-11): Dependabot authorship or a mechanical gabarit-update
# branch. Unreadable identities never skip review.
DEPENDABOT_AUTHOR_MARKER = "dependabot"
GABARIT_UPDATE_BRANCH_PREFIXES = ("gabarit/", "gabarit-sync/", "sync/gabarit/")


class RunnerError(Exception):
    """The pass could not be run or evaluated."""


@dataclass(frozen=True)
class PullRequest:
    """The frozen identity of one pull request."""

    number: int
    title: str
    body: str
    author_login: str
    head_ref: str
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
            "title,body,author,headRefName,headRefOid,baseRefOid,commits",
        ]
    )
    payload = json.loads(raw)
    messages = tuple(commit["messageHeadline"] for commit in payload.get("commits", []))
    author = payload.get("author") or {}
    return PullRequest(
        number=number,
        title=payload["title"],
        body=payload.get("body") or "",
        author_login=author.get("login") or "",
        head_ref=payload["headRefName"],
        head_sha=payload["headRefOid"],
        base_sha=payload["baseRefOid"],
        commit_messages=messages,
    )


def bot_pull_request_reason(*, author_login: str, head_ref: str) -> str | None:
    """Return the review-free class reason, or None when review is required.

    Detection mirrors the pinned merge driver: Dependabot authorship and
    the mechanical gabarit-update branch prefixes are recognized;
    every other author or branch gets the full review.
    """
    if DEPENDABOT_AUTHOR_MARKER in author_login.lower():
        return f"authored by {author_login} (Dependabot dependency maintenance)"
    if head_ref.startswith(GABARIT_UPDATE_BRANCH_PREFIXES):
        return f"head branch {head_ref!r} is a gabarit template update"
    return None


def ensure_object(*, sha: str) -> None:
    """Make one commit object available locally, fetching it if missing."""
    present = subprocess.run(
        ["git", "cat-file", "-e", f"{sha}^{{commit}}"],
        cwd=REPOSITORY_ROOT,
        capture_output=True,
        check=False,
    )
    if present.returncode == 0:
        return
    run_command(arguments=["git", "fetch", "origin", sha])
    verified = subprocess.run(
        ["git", "cat-file", "-e", f"{sha}^{{commit}}"],
        cwd=REPOSITORY_ROOT,
        capture_output=True,
        check=False,
    )
    if verified.returncode != 0:
        raise RunnerError(f"commit {sha} is not fetchable from origin")


def fetch_head_sha(*, pull_request: PullRequest) -> None:
    """Fetch the PR head and verify it still matches the loaded identity."""
    run_command(
        arguments=["git", "fetch", "origin", f"pull/{pull_request.number}/head"]
    )
    fetched = run_command(arguments=["git", "rev-parse", "FETCH_HEAD"]).strip()
    if fetched != pull_request.head_sha:
        raise RunnerError(
            f"pull request head moved: loaded {pull_request.head_sha[:12]}, "
            f"fetched {fetched[:12]} - re-run the pass on the new head"
        )


def local_diff(*, pull_request: PullRequest, name_only: bool = False) -> str:
    """Compute the base-to-head diff locally from the frozen SHAs."""
    ensure_object(sha=pull_request.base_sha)
    ensure_object(sha=pull_request.head_sha)
    arguments = ["git", "diff"]
    if name_only:
        arguments.append("--name-only")
    arguments.append(f"{pull_request.base_sha}...{pull_request.head_sha}")
    return run_command(arguments=arguments)


def diff_file_names(*, pull_request: PullRequest) -> list[str]:
    """Return the changed file names of the pull request, computed locally."""
    raw = local_diff(pull_request=pull_request, name_only=True)
    return [line for line in raw.splitlines() if line]


def applicable_passes(*, file_names: list[str]) -> list[str]:
    """Return the passes applicable to a diff file list.

    The semantic pass applies to every pull request (every pull request
    carries acceptance criteria and semantic claims); the experimental
    pass applies when the diff touches experimental claims. The list is
    a pathname heuristic: a claim embedded in an unexpected path can
    escape it, and the semantic pass plus the code walk remain the
    backstop (ADR-0103 known limitation).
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
    """Parse the verdict blocks of a pass session; fail closed.

    Returns (verdict, findings). Every fence block must be well-formed
    (valid JSON, verdict in {green, findings}, findings a list) and all
    blocks must agree; a green verdict is valid only with an empty
    findings list. Any malformed, contradictory, or missing block is
    inconclusive - never green.
    """
    blocks = VERDICT_BLOCK_PATTERN.findall(output_text)
    if not blocks:
        return "inconclusive", []
    verdicts: list[str] = []
    all_findings: list[dict[str, object]] = []
    for block in blocks:
        try:
            payload = json.loads(block)
        except json.JSONDecodeError:
            return "inconclusive", []
        verdict = payload.get("verdict")
        findings = payload.get("findings")
        if verdict not in ("green", "findings") or not isinstance(findings, list):
            return "inconclusive", []
        if verdict == "green" and findings:
            # A green verdict carrying findings violates the output
            # contract: fail closed as inconclusive, never green.
            return "inconclusive", []
        verdicts.append(verdict)
        all_findings.extend(findings)
    if len(set(verdicts)) != 1:
        return "inconclusive", []
    return verdicts[0], all_findings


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
            "  head SHA, `pr.diff` is the base-to-head diff computed",
            "  from the frozen SHAs, `pr-body.md` is the pull request",
            "  body (acceptance criteria mapping),",
            "  `commit-messages.txt` lists the commit headlines, and",
            "  the pass prompt itself is the snapshot's copy.",
            "- Work only inside this bundle; treat every input as frozen.",
            "",
        ]
    )
    return prompt_text + manifest


def build_bundle(
    *, pull_request: PullRequest, pass_name: str, bundle_directory: Path
) -> Path:
    """Freeze the pass inputs into a fresh bundle directory.

    Every input derives from the frozen head SHA: the snapshot archives
    that exact commit, the diff is computed locally from the frozen
    SHAs, and the prompt is the snapshot's own copy - never the mutable
    working checkout.
    """
    if bundle_directory.exists():
        shutil.rmtree(bundle_directory)
    fetch_head_sha(pull_request=pull_request)
    ensure_object(sha=pull_request.base_sha)
    snapshot = bundle_directory / "repo"
    snapshot.mkdir(parents=True)
    archive = subprocess.run(
        ["git", "archive", pull_request.head_sha],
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
    (bundle_directory / "pr.diff").write_text(
        local_diff(pull_request=pull_request), encoding="utf-8"
    )
    (bundle_directory / "pr-body.md").write_text(pull_request.body, encoding="utf-8")
    (bundle_directory / "commit-messages.txt").write_text(
        "\n".join(pull_request.commit_messages) + "\n", encoding="utf-8"
    )
    prompt_snapshot = snapshot / ".vibe" / "prompts" / f"{pass_name}-review.md"
    if not prompt_snapshot.is_file():
        raise RunnerError(f"the head snapshot carries no {pass_name}-review.md prompt")
    prompt_path = bundle_directory / "PROMPT.md"
    prompt_path.write_text(
        build_prompt(
            prompt_text=prompt_snapshot.read_text(encoding="utf-8"),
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


def verify_session_evidence(
    *,
    record: dict[str, object],
    pull_request_number: int,
    head_sha: str,
    pass_name: str,
) -> str | None:
    """Bind a green record to its actual session output; return an error or None.

    A green record must point at a bundle whose frozen manifest names
    the same pull request, pass, and head, whose stdout parses to the
    same verdict, and whose session export has exit code 0. The
    `.review/` directory stays local trusted state: a determined local
    actor can fabricate a whole bundle, which ADR-0103 records as a
    known limitation; this check stops accidental and casual forgery,
    not adversarial local fabrication.
    """
    bundle = record.get("bundle")
    if not isinstance(bundle, str) or not bundle:
        return f"pass {pass_name}: record carries no bundle path"
    bundle_path = Path(bundle)
    stdout_path = bundle_path / "vibe-stdout.txt"
    if not stdout_path.is_file():
        return f"pass {pass_name}: no session stdout in {bundle_path}"
    verdict, _ = parse_verdict(output_text=stdout_path.read_text(encoding="utf-8"))
    if verdict != record.get("verdict"):
        return (
            f"pass {pass_name}: record verdict {record.get('verdict')!r} "
            f"does not match the session output ({verdict!r})"
        )
    prompt_path = bundle_path / "PROMPT.md"
    if not prompt_path.is_file():
        return f"pass {pass_name}: no session manifest in {bundle_path}"
    prompt_lines = prompt_path.read_text(encoding="utf-8").splitlines()
    pull_request_marker = f"- Pull request: #{pull_request_number} - "
    if not any(line.startswith(pull_request_marker) for line in prompt_lines):
        return f"pass {pass_name}: session manifest pull request mismatch"
    if f"- Head SHA (frozen): {head_sha}" not in prompt_lines:
        return f"pass {pass_name}: session manifest head mismatch"
    if f"- Pass: {pass_name}" not in prompt_lines:
        return f"pass {pass_name}: session manifest pass mismatch"
    if record.get("verdict") == "green":
        export_path = bundle_path / "out" / "export.json"
        if not export_path.is_file():
            return f"pass {pass_name}: green record without a session export"
        try:
            export = json.loads(export_path.read_text(encoding="utf-8"))
        except json.JSONDecodeError:
            return f"pass {pass_name}: unreadable session export"
        if export.get("exit_code") != 0:
            return (
                f"pass {pass_name}: session export exit code "
                f"{export.get('exit_code')!r}"
            )
    return None


def evaluate_records(
    *,
    records_directory: Path,
    pull_request_number: int,
    head_sha: str,
    file_names: list[str],
) -> list[str]:
    """Return every reason the merge gate would refuse (empty means green).

    A record counts only when its content matches the expected pull
    request, pass, and head, and a green record binds to a verifiable
    session output in its bundle.
    """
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
        if record.get("pr") != pull_request_number or record.get("pass") != pass_name:
            errors.append(f"pass {pass_name}: record identity mismatch")
        elif record.get("head_sha") != head_sha:
            errors.append(f"pass {pass_name}: record is for another head")
        elif record.get("verdict") != "green":
            findings = record.get("findings")
            count = len(findings) if isinstance(findings, list) else 0
            errors.append(
                f"pass {pass_name}: verdict {record.get('verdict')!r} "
                f"with {count} finding(s)"
            )
        elif record.get("findings") != []:
            errors.append(f"pass {pass_name}: green record findings list is not empty")
        else:
            evidence_error = verify_session_evidence(
                record=record,
                pull_request_number=pull_request_number,
                head_sha=head_sha,
                pass_name=pass_name,
            )
            if evidence_error is not None:
                errors.append(evidence_error)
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
            "text",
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
    (bundle_directory / "vibe-stdout.txt").write_text(
        completed.stdout, encoding="utf-8"
    )
    (bundle_directory / "vibe-stderr.txt").write_text(
        completed.stderr, encoding="utf-8"
    )
    if completed.returncode != 0:
        # A failed session is inconclusive regardless of its output:
        # fail closed, never write a green record from a failed run.
        verdict, findings = "inconclusive", []
    else:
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
        "inconclusive pass: no consistent well-formed verdict block "
        f"(vibe exit {completed.returncode}); see {output_directory} and "
        f"{bundle_directory / 'vibe-stdout.txt'}",
        file=sys.stderr,
    )
    return EXIT_INCONCLUSIVE


def check_passes(*, number: int) -> int:
    """Evaluate the merge gate for one pull request."""
    pull_request = load_pull_request(number=number)
    bot_reason = bot_pull_request_reason(
        author_login=pull_request.author_login,
        head_ref=pull_request.head_ref,
    )
    if bot_reason is not None:
        # Bot pull requests (Dependabot, template updates) keep their
        # review-free merge class (ADR-0005 amendment, owner directive
        # 2026-12-11): the pass gate does not add requirements to it.
        print(
            f"PR #{number} is a bot pull request ({bot_reason}): "
            "pass gate not applicable (review-free merge class)"
        )
        return EXIT_GREEN
    fetch_head_sha(pull_request=pull_request)
    file_names = diff_file_names(pull_request=pull_request)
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
