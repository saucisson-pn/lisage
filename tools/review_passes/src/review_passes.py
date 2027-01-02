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
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Protocol, cast

REPOSITORY_ROOT = Path(__file__).resolve().parents[3]
RECORDS_DIRECTORY = REPOSITORY_ROOT / ".review" / "passes"
BUNDLES_DIRECTORY = REPOSITORY_ROOT / ".review" / "bundles"

PASS_NAMES = ("semantic", "experimental")
# A backtick-fence info string cannot contain a backtick. The start pattern
# still counts that malformed opening so an earlier verdict cannot be ignored.
JSON_FENCE_PATTERN = re.compile(
    r"^[ ]{0,3}(?!`{3,}[ \t]*json[ \t]+[^\r\n]*`)"
    r"(?P<fence>`{3,}|~{3,})[ \t]*json"
    r"(?:[ \t]+[^\r\n]*?)?[ \t]*\r?\n"
    r"(.*?)^[ ]{0,3}(?P=fence)[ \t]*\r?$",
    re.DOTALL | re.MULTILINE | re.IGNORECASE,
)
JSON_FENCE_START_PATTERN = re.compile(
    r"^[ ]{0,3}(?:`{3,}|~{3,})[ \t]*json"
    r"(?:[ \t]+[^\r\n]*?)?[ \t]*\r?$",
    re.MULTILINE | re.IGNORECASE,
)
REPOSITORY_WITH_OWNER = "saucisson-pn/lisage"
ISSUE_REFERENCE_TEXT = r"(?:[a-z0-9_.-]+/[a-z0-9_.-]+)?#\d+"
CLOSING_DIRECTIVE_PATTERN = re.compile(
    r"\b(?:close[sd]?|fix(?:es|ed)?|resolve[sd]?)\s+"
    rf"(?P<references>{ISSUE_REFERENCE_TEXT}(?:(?:\s*,\s*(?:and\s+)?|\s+and\s+|\s*&\s*){ISSUE_REFERENCE_TEXT})*)",
    re.IGNORECASE,
)
ISSUE_REFERENCE_PATTERN = re.compile(
    r"(?:(?P<repository>[a-z0-9_.-]+/[a-z0-9_.-]+))?#(?P<number>\d+)\b",
    re.IGNORECASE,
)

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

# The review-free merge class is narrower than a simple author/branch
# check (engineering rule A2): identity and an explicit mechanical
# lockfile/pin payload are both required. Unknown payloads get review.
DEPENDABOT_AUTHOR_LOGIN = "dependabot[bot]"
DEPENDABOT_BRANCH_PREFIX = "dependabot/"
GABARIT_AUTHOR_LOGIN = "saucisson"
GABARIT_UPDATE_BRANCH_PREFIXES = ("gabarit/", "gabarit-sync/", "sync/gabarit/")
DEPENDABOT_MECHANICAL_PATHS = frozenset({"uv.lock", ".python-version"})
# Template updates are exempt only for the owner-authorized identity and
# actual pin/lock artifacts. Quality policy (gates.yaml), build config,
# source, and unknown paths always receive the full review.
GABARIT_MECHANICAL_PATHS = frozenset(
    {
        "uv.lock",
        ".python-version",
        "platform-lock.txt",
        "tools/witnesses-manifest.txt",
    }
)
PYTHON_VERSION_PATTERN = re.compile(r"[0-9]+(?:\.[0-9]+){1,2}")
HUNK_HEADER_PATTERN = re.compile(r"@@ -\d+(?:,\d+)? \+\d+(?:,\d+)? @@")
UV_LOCK_SECTION_PATTERN = re.compile(r"\[+?[a-z0-9_.-]+(?:\.[a-z0-9_.-]+)*\]+?")
UV_LOCK_SECTIONS = frozenset(
    {
        "[[package]]",
        "[package.dev-dependencies]",
        "[package.metadata]",
        "[package.metadata.requires-dev]",
    }
)
UV_LOCK_KEY_PATTERN = re.compile(r"([a-z][a-z0-9_-]*)\s*=")
UV_LOCK_ALLOWED_KEYS = frozenset(
    {
        "name",
        "version",
        "source",
        "registry",
        "virtual",
        "editable",
        "path",
        "git",
        "rev",
        "tag",
        "branch",
        "subdirectory",
        "dependencies",
        "dev",
        "dev-dependencies",
        "requires-dist",
        "specifier",
        "sdist",
        "wheels",
        "url",
        "hash",
        "size",
        "upload-time",
    }
)
UV_LOCK_STRUCTURAL_PATTERN = re.compile(r"[\[\]{},]+")
PLATFORM_PIN_PATTERN = re.compile(r"pin: (?:[0-9a-f]{40}|[0-9a-f]{64})")
PLATFORM_DOMAIN_PATTERN = re.compile(r"[a-z0-9.-]+: \S+(?: \S+)*")
WITNESS_MANIFEST_PATTERN = re.compile(
    r"(?:libsdd|sylvan|oxidd|pnmc) "
    r"https://github\.com/[a-z0-9_.-]+/[a-z0-9_.-]+ [0-9a-f]{40}",
)


class RunnerError(Exception):
    """The pass could not be run or evaluated."""


class FetchPullRequest(Protocol):
    """Typed view of the pinned merge driver's runtime reexport."""

    def __call__(
        self, *, repository_slug: str, pull_request_number: int
    ) -> dict[str, object]: ...


def _reject_duplicate_keys(pairs: list[tuple[str, object]], /) -> dict[str, object]:
    """Build a JSON object while refusing contradictory duplicate keys."""
    result: dict[str, object] = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON key {key!r}")
        result[key] = value
    return result


def _reject_json_constant(constant: str, /) -> object:
    """Refuse the non-JSON NaN and infinity extensions accepted by Python."""
    raise ValueError(f"non-JSON numeric constant {constant!r}")


def parse_json_object(*, text: str) -> dict[str, object]:
    """Parse strict JSON, rejecting duplicate keys and non-finite numbers."""
    payload = json.loads(
        text,
        object_pairs_hook=_reject_duplicate_keys,
        parse_constant=_reject_json_constant,
    )
    if not isinstance(payload, dict):
        raise TypeError("JSON payload is not an object")
    return payload


@dataclass(frozen=True)
class ClosingIssue:
    """The full acceptance specification of one closing issue."""

    number: int
    title: str
    body: str
    state: str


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
    closing_issues: tuple[ClosingIssue, ...]


def run_command(
    *,
    arguments: list[str],
    cwd: Path | None = None,
    environment: dict[str, str] | None = None,
) -> str:
    """Run one command; raise RunnerError on failure."""
    completed = subprocess.run(
        arguments,
        cwd=cwd,
        env=environment,
        capture_output=True,
        check=False,
    )
    stdout = completed.stdout.decode("utf-8", errors="surrogateescape")
    stderr = completed.stderr.decode("utf-8", errors="surrogateescape")
    if completed.returncode != 0:
        raise RunnerError(f"{' '.join(arguments)} failed: {stderr.strip()}")
    return stdout


def git_output_bytes(*, text: str) -> bytes:
    """Round-trip Git output bytes, including non-UTF-8 tracked content."""
    return text.encode("utf-8", errors="surrogateescape")


def deterministic_git_environment() -> dict[str, str]:
    """Return a Git environment stripped of caller/repository overrides."""
    environment = {
        key: value
        for key, value in os.environ.items()
        if not key.startswith("GIT_") and key not in {"PAGER", "LC_ALL", "LANG"}
    }
    environment.update(
        {
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_ATTR_NOSYSTEM": "1",
            "GIT_NO_REPLACE_OBJECTS": "1",
            "GIT_PAGER": "cat",
            "PAGER": "cat",
            "LC_ALL": "C",
        }
    )
    return environment


def closing_issue_numbers(*, body: str) -> tuple[int, ...]:
    """Return every distinct issue named by a GitHub closing directive."""
    numbers: list[int] = []
    seen: set[int] = set()
    for directive in CLOSING_DIRECTIVE_PATTERN.finditer(body):
        for reference in ISSUE_REFERENCE_PATTERN.finditer(
            directive.group("references")
        ):
            repository = reference.group("repository")
            if (
                repository is not None
                and repository.casefold() != REPOSITORY_WITH_OWNER.casefold()
            ):
                continue
            number = int(reference.group("number"))
            if number not in seen:
                numbers.append(number)
                seen.add(number)
    return tuple(numbers)


def load_closing_issues(*, body: str) -> tuple[ClosingIssue, ...]:
    """Read every issue named by a GitHub closing directive, in full."""
    issues: list[ClosingIssue] = []
    for number in closing_issue_numbers(body=body):
        raw = run_command(
            arguments=[
                "gh",
                "issue",
                "view",
                str(number),
                "--json",
                "number,title,body,state",
            ]
        )
        payload = json.loads(raw)
        issues.append(
            ClosingIssue(
                number=payload["number"],
                title=payload["title"],
                body=payload.get("body") or "",
                state=payload["state"],
            )
        )
    return tuple(issues)


def specification_json(*, pull_request: PullRequest) -> str:
    """Serialize the complete mutable acceptance specification canonically."""
    payload = {
        "pull_request": pull_request.number,
        "body": pull_request.body,
        "closing_issues": [
            {
                "number": issue.number,
                "title": issue.title,
                "body": issue.body,
                "state": issue.state,
            }
            for issue in pull_request.closing_issues
        ],
    }
    return (
        json.dumps(payload, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
        + "\n"
    )


def specification_sha256(*, pull_request: PullRequest) -> str:
    """Hash the complete acceptance specification reviewed by a pass."""
    return hashlib.sha256(
        specification_json(pull_request=pull_request).encode("utf-8")
    ).hexdigest()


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
    body = payload.get("body") or ""
    return PullRequest(
        number=number,
        title=payload["title"],
        body=body,
        author_login=author.get("login") or "",
        head_ref=payload["headRefName"],
        head_sha=payload["headRefOid"],
        base_sha=payload["baseRefOid"],
        commit_messages=messages,
        closing_issues=load_closing_issues(body=body),
    )


def mechanical_line_error(*, path: str, text: str, section: str) -> str | None:
    """Return why one changed line is not a mechanical pin/lock edit."""
    stripped = text.strip()
    if path == ".python-version":
        if PYTHON_VERSION_PATTERN.fullmatch(stripped) is None:
            return "expected one Python version line"
        return None
    if path == "platform-lock.txt":
        if stripped.startswith("pin:"):
            if PLATFORM_PIN_PATTERN.fullmatch(stripped) is None:
                return "malformed platform pin"
            return None
        if PLATFORM_DOMAIN_PATTERN.fullmatch(stripped) is None:
            return "malformed platform domain globs"
        return None
    if path == "tools/witnesses-manifest.txt":
        if WITNESS_MANIFEST_PATTERN.fullmatch(stripped) is None:
            return "malformed witness name, HTTPS URL, or commit pin"
        return None
    if path != "uv.lock":
        return f"unknown mechanical path {path!r}"
    if not stripped or UV_LOCK_STRUCTURAL_PATTERN.fullmatch(stripped) is not None:
        return None
    if stripped in UV_LOCK_SECTIONS:
        return None
    if UV_LOCK_SECTION_PATTERN.fullmatch(stripped) is not None:
        return f"unknown lock section {stripped!r}"
    keys = UV_LOCK_KEY_PATTERN.findall(stripped)
    if not keys or any(key not in UV_LOCK_ALLOWED_KEYS for key in keys):
        return f"non-mechanical lock content {stripped!r}"
    if not section:
        return "lock edit without a confirmed package section"
    return None


def mechanical_diff_error(*, file_names: list[str], diff_text: str) -> str | None:
    """Fail closed unless a unified diff is entirely mechanical pin/lock edits."""
    expected_paths = set(file_names)
    if not expected_paths or not diff_text:
        return "empty mechanical payload"
    chunks = re.split(r"(?m)^diff --git ", diff_text)
    if chunks[0].strip():
        return "unexpected preamble before the first file diff"
    seen_paths: list[str] = []
    for chunk in chunks[1:]:
        lines = chunk.splitlines()
        if not lines:
            return "empty file diff"
        matching_paths = [
            name for name in expected_paths if lines[0] == f"a/{name} b/{name}"
        ]
        if len(matching_paths) != 1:
            return f"unexpected or ambiguous file header {lines[0]!r}"
        path = matching_paths[0]
        seen_paths.append(path)
        section = ""
        additions = 0
        deletions = 0
        saw_index = False
        saw_old_header = False
        saw_new_header = False
        saw_hunk = False
        in_hunk = False
        for line in lines[1:]:
            if not in_hunk:
                if line.startswith("index "):
                    if (
                        re.fullmatch(
                            r"index (?:[0-9a-f]{40}|[0-9a-f]{64})\.\."
                            r"(?:[0-9a-f]{40}|[0-9a-f]{64})",
                            line,
                        )
                        is None
                    ):
                        return f"{path}: malformed or mode-changing index header"
                    saw_index = True
                    continue
                if line.startswith("--- "):
                    if line != f"--- a/{path}" or saw_old_header:
                        return f"{path}: invalid, duplicate, or deleted old header"
                    saw_old_header = True
                    continue
                if line.startswith("+++ "):
                    if line != f"+++ b/{path}" or saw_new_header:
                        return f"{path}: invalid, duplicate, or new-file header"
                    saw_new_header = True
                    continue
                if HUNK_HEADER_PATTERN.match(line) is not None:
                    saw_hunk = True
                    in_hunk = True
                    continue
                return f"{path}: non-mechanical header or binary payload {line!r}"
            if line.startswith("@@ ") and HUNK_HEADER_PATTERN.match(line) is not None:
                continue
            if line.startswith("+"):
                additions += 1
                content = line[1:]
                error = mechanical_line_error(path=path, text=content, section=section)
            elif line.startswith("-"):
                deletions += 1
                content = line[1:]
                error = mechanical_line_error(path=path, text=content, section=section)
            elif line.startswith(" "):
                content = line[1:]
                error = None
                if path == ".python-version":
                    error = mechanical_line_error(
                        path=path, text=content, section=section
                    )
            elif line == "\\ No newline at end of file":
                continue
            else:
                return f"{path}: malformed hunk line {line!r}"
            if error is not None:
                return f"{path}: {error}"
            if path == "uv.lock":
                stripped = content.strip()
                if UV_LOCK_SECTION_PATTERN.fullmatch(stripped) is not None:
                    section = stripped
        if not all((saw_index, saw_old_header, saw_new_header, saw_hunk)):
            return f"{path}: incomplete unified diff headers"
        if additions + deletions == 0:
            return f"{path}: no mechanical content change"
        if path == ".python-version" and (additions != 1 or deletions != 1):
            return f"{path}: expected exactly one replaced version line"
    if len(seen_paths) != len(expected_paths) or set(seen_paths) != expected_paths:
        return "file diff set differs from the changed-path set"
    return None


def bot_pull_request_reason(
    *,
    author_login: str,
    head_ref: str,
    file_names: list[str],
    diff_text: str | None = None,
) -> str | None:
    """Return the review-free reason only for a mechanical bot payload."""
    changed_paths = set(file_names)
    reason: str | None = None
    if (
        author_login == DEPENDABOT_AUTHOR_LOGIN
        and head_ref.startswith(DEPENDABOT_BRANCH_PREFIX)
        and changed_paths
        and changed_paths <= DEPENDABOT_MECHANICAL_PATHS
    ):
        reason = f"authored by {author_login} (Dependabot dependency-only changes)"
    elif (
        author_login == GABARIT_AUTHOR_LOGIN
        and head_ref.startswith(GABARIT_UPDATE_BRANCH_PREFIXES)
        and changed_paths
        and changed_paths <= GABARIT_MECHANICAL_PATHS
    ):
        reason = (
            f"owner-authorized head branch {head_ref!r} carries only "
            "template pin/lock changes"
        )
    if reason is None or diff_text is None:
        return None
    if mechanical_diff_error(file_names=file_names, diff_text=diff_text) is not None:
        return None
    return reason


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


def frozen_diff(
    *, repository_root: Path, base_sha: str, head_sha: str, name_only: bool = False
) -> str:
    """Compute diff bytes without repository config or attribute state."""
    environment = deterministic_git_environment()
    object_format = run_command(
        arguments=["git", "rev-parse", "--show-object-format"],
        cwd=repository_root,
        environment=environment,
    ).strip()
    if object_format not in {"sha1", "sha256"}:
        raise RunnerError(f"unsupported Git object format {object_format!r}")
    objects_value = run_command(
        arguments=["git", "rev-parse", "--git-path", "objects"],
        cwd=repository_root,
        environment=environment,
    ).strip()
    objects_path = Path(objects_value)
    if not objects_path.is_absolute():
        objects_path = repository_root / objects_path
    objects_path = objects_path.resolve()
    with tempfile.TemporaryDirectory() as temporary_directory:
        frozen_git_directory = Path(temporary_directory)
        (frozen_git_directory / "HEAD").write_text(
            "ref: refs/heads/main\n", encoding="ascii"
        )
        repository_format = "1" if object_format == "sha256" else "0"
        config = (
            f"[core]\n\trepositoryformatversion = {repository_format}\n\tbare = true\n"
        )
        if object_format == "sha256":
            config += "[extensions]\n\tobjectformat = sha256\n"
        (frozen_git_directory / "config").write_text(config, encoding="ascii")
        (frozen_git_directory / "refs").mkdir()
        (frozen_git_directory / "objects").symlink_to(
            objects_path, target_is_directory=True
        )
        environment.update(
            {
                "GIT_DIR": str(frozen_git_directory),
                "GIT_WORK_TREE": str(frozen_git_directory),
            }
        )
        arguments = [
            "git",
            "-c",
            "core.autocrlf=false",
            "-c",
            "core.eol=native",
            "-c",
            "core.quotePath=false",
            "-c",
            f"core.attributesFile={os.devnull}",
            "-c",
            "diff.algorithm=myers",
            "-c",
            "diff.context=3",
            "-c",
            "diff.interHunkContext=0",
            "-c",
            f"diff.orderFile={os.devnull}",
            "-c",
            "diff.relative=false",
            "-c",
            "diff.renames=false",
            "-c",
            "diff.external=",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--binary",
            "--full-index",
            "--no-color",
            "--default-prefix",
            "--unified=3",
            "--inter-hunk-context=0",
        ]
        if name_only:
            arguments.extend(["--name-only", "-z"])
        arguments.append(f"{base_sha}...{head_sha}")
        return run_command(
            arguments=arguments,
            cwd=frozen_git_directory,
            environment=environment,
        )


def local_diff(*, pull_request: PullRequest, name_only: bool = False) -> str:
    """Compute the base-to-head diff locally from the frozen SHAs."""
    ensure_object(sha=pull_request.base_sha)
    ensure_object(sha=pull_request.head_sha)
    return frozen_diff(
        repository_root=REPOSITORY_ROOT,
        base_sha=pull_request.base_sha,
        head_sha=pull_request.head_sha,
        name_only=name_only,
    )


def diff_sha256(*, pull_request: PullRequest) -> str:
    """Hash the exact base-to-head diff reviewed by a pass."""
    return hashlib.sha256(
        git_output_bytes(text=local_diff(pull_request=pull_request))
    ).hexdigest()


def diff_file_names(*, pull_request: PullRequest) -> list[str]:
    """Return the changed file names of the pull request, computed locally."""
    raw = local_diff(pull_request=pull_request, name_only=True)
    return [name for name in raw.split("\0") if name]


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
    """Parse exactly one final verdict fence; fail closed on any deviation."""
    blocks = list(JSON_FENCE_PATTERN.finditer(output_text))
    fence_starts = JSON_FENCE_START_PATTERN.findall(output_text)
    if len(blocks) != 1 or len(fence_starts) != 1:
        return "inconclusive", []
    block = blocks[0]
    if output_text[block.end() :].strip():
        return "inconclusive", []
    try:
        payload = parse_json_object(text=block.group(2))
    except ValueError, TypeError:
        return "inconclusive", []
    if set(payload) != {"verdict", "findings"}:
        return "inconclusive", []
    verdict = payload.get("verdict")
    findings = payload.get("findings")
    if verdict not in ("green", "findings") or not isinstance(findings, list):
        return "inconclusive", []
    if (verdict == "green" and findings) or (verdict == "findings" and not findings):
        return "inconclusive", []
    for finding in findings:
        if not isinstance(finding, dict):
            return "inconclusive", []
        if set(finding) != {"file", "line", "rule", "evidence"}:
            return "inconclusive", []
        if not isinstance(finding.get("file"), str) or not finding["file"]:
            return "inconclusive", []
        if type(finding.get("line")) is not int:
            return "inconclusive", []
        for name in ("rule", "evidence"):
            if not isinstance(finding.get(name), str) or not finding[name]:
                return "inconclusive", []
    return verdict, findings


def build_prompt(
    *, prompt_text: str, pull_request: PullRequest, pass_name: str, diff_sha256: str
) -> str:
    """Assemble the session prompt: the pass prompt plus its manifest."""
    manifest = "\n".join(
        [
            "",
            "## Session manifest (added by the runner)",
            "",
            f"- Pull request: #{pull_request.number} - {pull_request.title}",
            f"- Head SHA (frozen): {pull_request.head_sha}",
            f"- Base SHA: {pull_request.base_sha}",
            f"- Diff SHA-256: {diff_sha256}",
            f"- Pass: {pass_name}",
            f"- Specification SHA-256: {specification_sha256(pull_request=pull_request)}",
            "- Bundle layout: `repo/` is the repository snapshot at the",
            "  head SHA, `pr.diff` is the base-to-head diff computed",
            "  from the frozen SHAs, `pr-body.md` is the pull request",
            "  body (acceptance criteria mapping), `specification.json`",
            "  carries that body and every closing issue in full,",
            "  `commit-messages.txt` lists the commit headlines, and",
            "  the pass prompt itself is the snapshot's copy.",
            "- Work only inside this bundle; treat every input as frozen.",
            "",
        ]
    )
    return prompt_text + manifest


@dataclass(frozen=True)
class SnapshotEntry:
    """One blob entry in the frozen head tree."""

    mode: str
    object_sha: str
    path: str


def head_snapshot_entries(
    *, repository_root: Path, head_sha: str
) -> list[SnapshotEntry]:
    """Read the exact head tree without attributes or replace-object overrides."""
    completed = subprocess.run(
        ["git", "ls-tree", "-r", "-z", head_sha],
        cwd=repository_root,
        env=deterministic_git_environment(),
        capture_output=True,
        check=False,
    )
    if completed.returncode != 0:
        raise RunnerError(f"git ls-tree failed: {completed.stderr.decode().strip()}")
    entries: list[SnapshotEntry] = []
    for record in completed.stdout.split(b"\0"):
        if not record:
            continue
        metadata, raw_path = record.split(b"\t", 1)
        raw_mode, kind, raw_sha = metadata.split(b" ", 2)
        if raw_mode == b"120000":
            raise RunnerError(
                f"symbolic links are forbidden in frozen head snapshots: "
                f"{os.fsdecode(raw_path)!r}"
            )
        if kind != b"blob":
            raise RunnerError(
                f"unsupported non-blob head entry {os.fsdecode(raw_path)!r}"
            )
        entries.append(
            SnapshotEntry(
                mode=raw_mode.decode("ascii"),
                object_sha=raw_sha.decode("ascii"),
                path=os.fsdecode(raw_path),
            )
        )
    return entries


def read_blob(*, repository_root: Path, object_sha: str) -> bytes:
    """Read one raw blob, bypassing smudge filters and export-ignore."""
    completed = subprocess.run(
        ["git", "cat-file", "blob", object_sha],
        cwd=repository_root,
        env=deterministic_git_environment(),
        capture_output=True,
        check=False,
    )
    if completed.returncode != 0:
        raise RunnerError(f"git cat-file failed: {completed.stderr.decode().strip()}")
    return completed.stdout


def blob_digest(*, content: bytes, object_format: str) -> str:
    """Compute the Git blob object name for raw content."""
    header = f"blob {len(content)}\0".encode("ascii")
    return hashlib.new(object_format, header + content).hexdigest()


def verify_snapshot(*, repository_root: Path, head_sha: str, snapshot: Path) -> None:
    """Verify every snapshot path, mode, symlink target, and blob hash."""
    entries = head_snapshot_entries(repository_root=repository_root, head_sha=head_sha)
    expected = {entry.path: entry for entry in entries}
    actual = {
        path.relative_to(snapshot).as_posix()
        for path in snapshot.rglob("*")
        if path.is_file() or path.is_symlink()
    }
    if actual != set(expected):
        missing = sorted(set(expected) - actual)
        extra = sorted(actual - set(expected))
        raise RunnerError(
            f"snapshot file set mismatch: missing={missing}, extra={extra}"
        )
    object_format = run_command(
        arguments=["git", "rev-parse", "--show-object-format"],
        cwd=repository_root,
        environment=deterministic_git_environment(),
    ).strip()
    for relative_path, entry in expected.items():
        path = snapshot / relative_path
        if not path.is_file() or path.is_symlink():
            raise RunnerError(f"snapshot file mismatch: {relative_path}")
        content = path.read_bytes()
        actual_mode = "100755" if path.stat().st_mode & 0o111 else "100644"
        if (
            actual_mode != entry.mode
            or blob_digest(content=content, object_format=object_format)
            != entry.object_sha
        ):
            raise RunnerError(f"snapshot content mismatch: {relative_path}")


def snapshot_head(*, repository_root: Path, head_sha: str, snapshot: Path) -> None:
    """Write and verify every raw head blob, including export-ignored tests."""
    snapshot.mkdir(parents=True, exist_ok=True)
    for entry in head_snapshot_entries(
        repository_root=repository_root, head_sha=head_sha
    ):
        content = read_blob(
            repository_root=repository_root, object_sha=entry.object_sha
        )
        destination = snapshot / entry.path
        destination.parent.mkdir(parents=True, exist_ok=True)
        if entry.mode in {"100644", "100755"}:
            destination.write_bytes(content)
            destination.chmod(0o755 if entry.mode == "100755" else 0o644)
        else:
            raise RunnerError(
                f"unsupported mode {entry.mode!r} for head path {entry.path!r}"
            )
    verify_snapshot(
        repository_root=repository_root, head_sha=head_sha, snapshot=snapshot
    )


def build_bundle(
    *, pull_request: PullRequest, pass_name: str, bundle_directory: Path
) -> tuple[Path, str]:
    """Freeze the complete head snapshot and base-to-head diff."""
    if bundle_directory.exists():
        shutil.rmtree(bundle_directory)
    fetch_head_sha(pull_request=pull_request)
    ensure_object(sha=pull_request.base_sha)
    diff_text = local_diff(pull_request=pull_request)
    digest = hashlib.sha256(git_output_bytes(text=diff_text)).hexdigest()
    snapshot = bundle_directory / "repo"
    snapshot_head(
        repository_root=REPOSITORY_ROOT,
        head_sha=pull_request.head_sha,
        snapshot=snapshot,
    )
    (bundle_directory / "pr.diff").write_text(
        diff_text, encoding="utf-8", errors="surrogateescape"
    )
    (bundle_directory / "pr-body.md").write_text(pull_request.body, encoding="utf-8")
    (bundle_directory / "specification.json").write_text(
        specification_json(pull_request=pull_request), encoding="utf-8"
    )
    (bundle_directory / "commit-messages.txt").write_text(
        "\n".join(pull_request.commit_messages) + "\n", encoding="utf-8"
    )
    prompt_snapshot = snapshot / ".vibe" / "prompts" / f"{pass_name}-review.md"
    if not prompt_snapshot.is_file() or prompt_snapshot.is_symlink():
        raise RunnerError(f"the head snapshot carries no {pass_name}-review.md prompt")
    prompt_path = bundle_directory / "PROMPT.md"
    prompt_path.write_text(
        build_prompt(
            prompt_text=prompt_snapshot.read_text(encoding="utf-8"),
            pull_request=pull_request,
            pass_name=pass_name,
            diff_sha256=digest,
        ),
        encoding="utf-8",
    )
    return prompt_path, digest


def write_record(
    *,
    records_directory: Path,
    pull_request: PullRequest,
    pass_name: str,
    verdict: str,
    findings: list[dict[str, object]],
    bundle_directory: Path,
    diff_sha256: str,
) -> Path:
    """Write the pass record; return its path."""
    records_directory.mkdir(parents=True, exist_ok=True)
    record = {
        "pr": pull_request.number,
        "pass": pass_name,
        "head_sha": pull_request.head_sha,
        "base_sha": pull_request.base_sha,
        "diff_sha256": diff_sha256,
        "specification_sha256": specification_sha256(pull_request=pull_request),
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


def session_export_error(*, bundle_directory: Path, pass_name: str) -> str | None:
    """Return why a session export is missing, malformed, or unsuccessful."""
    export_path = bundle_directory / "out" / "export.json"
    if not export_path.is_file():
        return f"pass {pass_name}: green record without a session export"
    try:
        export = parse_json_object(text=export_path.read_text(encoding="utf-8"))
    except OSError, UnicodeError, ValueError, TypeError:
        return f"pass {pass_name}: unreadable session export"
    if type(export.get("exit_code")) is not int:
        return f"pass {pass_name}: malformed session export exit code"
    if export["exit_code"] != 0:
        return f"pass {pass_name}: session export exit code {export['exit_code']!r}"
    return None


def verify_session_evidence(
    *,
    record: dict[str, object],
    pull_request_number: int,
    head_sha: str,
    base_sha: str,
    pass_name: str,
    expected_specification_sha256: str,
    expected_diff_sha256: str,
    pull_request: PullRequest,
    repository_root: Path = REPOSITORY_ROOT,
) -> str | None:
    """Bind a green record to its actual session output; return an error or None.

    A green record must point at a bundle whose frozen manifest names
    the same pull request, pass, head, and specification hash, whose
    specification artifact has that hash, whose stdout parses to the
    same verdict, and whose session export has integer exit code 0. The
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
    if f"- Base SHA: {base_sha}" not in prompt_lines:
        return f"pass {pass_name}: session manifest base mismatch"
    if f"- Diff SHA-256: {expected_diff_sha256}" not in prompt_lines:
        return f"pass {pass_name}: session manifest diff mismatch"
    if f"- Pass: {pass_name}" not in prompt_lines:
        return f"pass {pass_name}: session manifest pass mismatch"
    if f"- Specification SHA-256: {expected_specification_sha256}" not in prompt_lines:
        return f"pass {pass_name}: session manifest specification mismatch"
    specification_path = bundle_path / "specification.json"
    if not specification_path.is_file():
        return f"pass {pass_name}: no specification artifact in {bundle_path}"
    bundle_specification_sha256 = hashlib.sha256(
        specification_path.read_bytes()
    ).hexdigest()
    if bundle_specification_sha256 != expected_specification_sha256:
        return f"pass {pass_name}: session specification mismatch"
    diff_path = bundle_path / "pr.diff"
    if not diff_path.is_file():
        return f"pass {pass_name}: no diff artifact in {bundle_path}"
    bundle_diff_sha256 = hashlib.sha256(diff_path.read_bytes()).hexdigest()
    if bundle_diff_sha256 != expected_diff_sha256:
        return f"pass {pass_name}: session diff mismatch"
    pr_body_path = bundle_path / "pr-body.md"
    if not pr_body_path.is_file():
        return f"pass {pass_name}: no pull request body artifact in {bundle_path}"
    if pr_body_path.read_text(encoding="utf-8") != pull_request.body:
        return f"pass {pass_name}: session pull request body mismatch"
    messages_path = bundle_path / "commit-messages.txt"
    if not messages_path.is_file():
        return f"pass {pass_name}: no commit messages artifact in {bundle_path}"
    expected_messages = "\n".join(pull_request.commit_messages) + "\n"
    if messages_path.read_text(encoding="utf-8") != expected_messages:
        return f"pass {pass_name}: session commit messages mismatch"
    try:
        verify_snapshot(
            repository_root=repository_root,
            head_sha=head_sha,
            snapshot=bundle_path / "repo",
        )
    except (OSError, UnicodeError, RunnerError) as error:
        return f"pass {pass_name}: session snapshot mismatch: {error}"
    prompt_snapshot = (
        bundle_path / "repo" / ".vibe" / "prompts" / f"{pass_name}-review.md"
    )
    if not prompt_snapshot.is_file() or prompt_snapshot.is_symlink():
        return f"pass {pass_name}: no prompt snapshot in {bundle_path}"
    expected_prompt = build_prompt(
        prompt_text=prompt_snapshot.read_text(encoding="utf-8"),
        pull_request=pull_request,
        pass_name=pass_name,
        diff_sha256=expected_diff_sha256,
    )
    if prompt_path.read_text(encoding="utf-8") != expected_prompt:
        return f"pass {pass_name}: session prompt mismatch"
    if record.get("verdict") == "green":
        return session_export_error(bundle_directory=bundle_path, pass_name=pass_name)
    return None


def evaluate_records(
    *,
    records_directory: Path,
    pull_request_number: int,
    head_sha: str,
    base_sha: str,
    file_names: list[str],
    expected_specification_sha256: str,
    expected_diff_sha256: str,
    pull_request: PullRequest,
    repository_root: Path = REPOSITORY_ROOT,
) -> list[str]:
    """Return every reason the merge gate would refuse (empty means green).

    A record counts only when its content matches the expected pull
    request, pass, and head, and a green record binds to a verifiable
    session output in its bundle.
    """
    if (
        pull_request.number != pull_request_number
        or pull_request.head_sha != head_sha
        or pull_request.base_sha != base_sha
    ):
        return ["pass gate: inconsistent pull request identity arguments"]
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
            record = parse_json_object(text=path.read_text(encoding="utf-8"))
        except ValueError, TypeError:
            errors.append(f"pass {pass_name}: unreadable record {path}")
            continue
        if record.get("pr") != pull_request_number or record.get("pass") != pass_name:
            errors.append(f"pass {pass_name}: record identity mismatch")
        elif record.get("head_sha") != head_sha:
            errors.append(f"pass {pass_name}: record is for another head")
        elif record.get("base_sha") != base_sha:
            errors.append(f"pass {pass_name}: record is for another base")
        elif record.get("diff_sha256") != expected_diff_sha256:
            errors.append(f"pass {pass_name}: record is for another diff")
        elif record.get("specification_sha256") != expected_specification_sha256:
            errors.append(f"pass {pass_name}: record is for another specification")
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
                base_sha=base_sha,
                pass_name=pass_name,
                expected_specification_sha256=expected_specification_sha256,
                expected_diff_sha256=expected_diff_sha256,
                pull_request=pull_request,
                repository_root=repository_root,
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
    prompt_path, current_diff_sha256 = build_bundle(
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
    export_error: str | None = None
    verdict: str
    findings: list[dict[str, object]]
    if completed.returncode != 0:
        # A failed session is inconclusive regardless of its output:
        # fail closed, never write a green record from a failed run.
        verdict, findings = "inconclusive", []
    else:
        export_error = session_export_error(
            bundle_directory=bundle_directory, pass_name=pass_name
        )
        if export_error is not None:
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
        diff_sha256=current_diff_sha256,
    )
    print(
        f"pass {pass_name} on PR #{number} head {pull_request.head_sha[:12]}: {verdict}"
    )
    print(f"record: {record_path}")
    if verdict == "green":
        return EXIT_GREEN
    if verdict == "findings":
        return EXIT_FINDINGS
    reason = export_error or (
        f"no consistent well-formed verdict block (vibe exit {completed.returncode})"
    )
    print(
        f"inconclusive pass: {reason}; see {output_directory} and "
        f"{bundle_directory / 'vibe-stdout.txt'}",
        file=sys.stderr,
    )
    return EXIT_INCONCLUSIVE


def check_passes(*, number: int) -> int:
    """Evaluate the merge gate for one pull request."""
    pull_request = load_pull_request(number=number)
    fetch_head_sha(pull_request=pull_request)
    diff_text = local_diff(pull_request=pull_request)
    file_names = diff_file_names(pull_request=pull_request)
    bot_reason = bot_pull_request_reason(
        author_login=pull_request.author_login,
        head_ref=pull_request.head_ref,
        file_names=file_names,
        diff_text=diff_text,
    )
    if bot_reason is not None:
        # Mechanical bot pull requests keep their review-free merge class
        # (ADR-0005 amendment, owner directive of 2026-12-11).
        print(
            f"PR #{number} is a bot pull request ({bot_reason}): "
            "pass gate not applicable (review-free merge class)"
        )
        return EXIT_GREEN
    errors = evaluate_records(
        records_directory=RECORDS_DIRECTORY,
        pull_request_number=number,
        head_sha=pull_request.head_sha,
        base_sha=pull_request.base_sha,
        file_names=file_names,
        expected_specification_sha256=specification_sha256(pull_request=pull_request),
        expected_diff_sha256=hashlib.sha256(
            git_output_bytes(text=diff_text)
        ).hexdigest(),
        pull_request=pull_request,
    )
    applicable = applicable_passes(file_names=file_names)
    print(f"applicable passes for PR #{number}: {', '.join(applicable)}")
    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        return EXIT_FINDINGS
    print("all applicable passes green on the current head")
    return EXIT_GREEN


def verify_merge_identity(
    *,
    current: PullRequest,
    expected_head_sha: str,
    expected_base_sha: str,
    expected_specification_sha256: str,
) -> None:
    """Refuse a head, base, or acceptance-specification change during merge."""
    if current.head_sha != expected_head_sha:
        raise RunnerError("pull request head changed during merge")
    if current.base_sha != expected_base_sha:
        raise RunnerError("pull request base changed during merge")
    if specification_sha256(pull_request=current) != expected_specification_sha256:
        raise RunnerError("acceptance specification changed during merge")


def merge_pull_request(*, number: int) -> int:
    """Run the pinned driver with specification guards at fetch and push."""
    expected = load_pull_request(number=number)
    expected_specification = specification_sha256(pull_request=expected)
    initial_status = check_passes(number=number)
    if initial_status != EXIT_GREEN:
        return initial_status

    from gabarit import merge as driver

    # The pinned module reexports this function at runtime without an
    # explicit typed reexport; keep the adapter typed, not ignored.
    original_fetch = cast(
        FetchPullRequest,
        getattr(driver, "fetch_pull_request"),  # noqa: B009
    )
    original_push = driver.push_head_onto_daily

    def verify_current() -> PullRequest:
        current = load_pull_request(number=number)
        verify_merge_identity(
            current=current,
            expected_head_sha=expected.head_sha,
            expected_base_sha=expected.base_sha,
            expected_specification_sha256=expected_specification,
        )
        status = check_passes(number=number)
        if status != EXIT_GREEN:
            raise RunnerError("the review-pass gate is no longer green")
        return current

    def verified_fetch(
        *, repository_slug: str, pull_request_number: int
    ) -> dict[str, object]:
        payload = original_fetch(
            repository_slug=repository_slug,
            pull_request_number=pull_request_number,
        )
        current = verify_current()
        payload_head = payload.get("head")
        payload_base = payload.get("base")
        if (
            not isinstance(payload_head, dict)
            or payload_head.get("sha") != current.head_sha
        ):
            raise RunnerError("driver fetched a different pull request head")
        if (
            not isinstance(payload_base, dict)
            or payload_base.get("sha") != current.base_sha
        ):
            raise RunnerError("driver fetched a different pull request base")
        return payload

    def verified_push(*, head_sha: str) -> None:
        current = verify_current()
        if head_sha != current.head_sha:
            raise RunnerError("driver push head differs from the reviewed head")
        original_push(head_sha=head_sha)

    setattr(driver, "fetch_pull_request", verified_fetch)  # noqa: B010
    driver.push_head_onto_daily = verified_push
    try:
        arguments = argparse.Namespace(
            pr_number=number,
            report_file=driver.DEFAULT_REPORT_FILE_NAME,
            context_file=driver.DEFAULT_CONTEXT_FILE_NAME,
        )
        return driver.run(arguments=arguments)
    finally:
        setattr(driver, "fetch_pull_request", original_fetch)  # noqa: B010
        driver.push_head_onto_daily = original_push


def main(*, arguments: list[str] | None = None) -> int:
    """Entry point: run one pass, evaluate the gate, or merge with guards."""
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    run_parser = subparsers.add_parser("run", help="run one review pass")
    run_parser.add_argument("--pass", dest="pass_name", required=True)
    run_parser.add_argument("--pr-number", type=int, required=True)
    check_parser = subparsers.add_parser("check", help="evaluate the merge gate")
    check_parser.add_argument("--pr-number", type=int, required=True)
    merge_parser = subparsers.add_parser(
        "merge", help="merge with specification guards"
    )
    merge_parser.add_argument("--pr-number", type=int, required=True)
    parsed = parser.parse_args(arguments)
    try:
        if parsed.command == "run":
            return run_pass(number=parsed.pr_number, pass_name=parsed.pass_name)
        if parsed.command == "check":
            return check_passes(number=parsed.pr_number)
        return merge_pull_request(number=parsed.pr_number)
    except RunnerError as error:
        print(f"error: {error}", file=sys.stderr)
        return EXIT_INCONCLUSIVE


if __name__ == "__main__":
    sys.exit(main())
