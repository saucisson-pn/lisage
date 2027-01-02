"""Fail when any tracked path sits under the ignored `.witnesses/` directory.

CI control of docs/witnesses.md (roadmap amendment 2.2.7): no
third-party source code is tracked. Fail-closed: an error running the
control is itself a failure.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path

WITNESS_DIRECTORY = ".witnesses"
# The trailing slash asks Git about the directory itself, even when it
# does not exist. File-specific ignore rules cannot satisfy this probe.
IGNORE_PROBE = f"{WITNESS_DIRECTORY}/"


def deterministic_git_environment() -> dict[str, str]:
    """Strip caller Git repository, index, worktree, and config overrides."""
    environment = {
        key: value
        for key, value in os.environ.items()
        if not key.startswith("GIT_") and key not in {"LC_ALL", "LANG"}
    }
    environment.update(
        {
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_ATTR_NOSYSTEM": "1",
            "GIT_NO_REPLACE_OBJECTS": "1",
            "LC_ALL": "C",
        }
    )
    return environment


class TrackingCheckError(Exception):
    """The tracking control could not run or found a violation."""


def find_tracked_witness_paths(*, tracked_paths: Iterable[str]) -> list[str]:
    """Return tracked paths with a witness-directory component at any depth."""
    return sorted(
        path for path in tracked_paths if WITNESS_DIRECTORY in path.split("/")
    )


@dataclass(frozen=True)
class RegisteredWorktree:
    """One worktree registered in the repository's common Git directory."""

    path: Path
    head_sha: str | None
    prunable: bool


def list_registered_worktrees(
    *, repository: Path, environment: dict[str, str]
) -> list[RegisteredWorktree]:
    """Read every registered worktree HEAD and index location, NUL-safe."""
    completed = subprocess.run(
        ["git", "worktree", "list", "--porcelain", "-z"],
        cwd=repository,
        env=environment,
        capture_output=True,
        check=False,
    )
    if completed.returncode != 0:
        raise TrackingCheckError(
            f"git worktree list failed: {completed.stderr.decode().strip()}"
        )
    records: list[list[bytes]] = []
    record: list[bytes] = []
    for token in completed.stdout.split(b"\0"):
        if token:
            record.append(token)
        elif record:
            records.append(record)
            record = []
    if record:
        records.append(record)
    if not records:
        raise TrackingCheckError("git worktree list returned no worktree")
    worktrees: list[RegisteredWorktree] = []
    for fields in records:
        if not fields[0].startswith(b"worktree "):
            raise TrackingCheckError("malformed git worktree record")
        head_fields = [field for field in fields if field.startswith(b"HEAD ")]
        if len(head_fields) != 1:
            raise TrackingCheckError("worktree record must carry exactly one HEAD")
        try:
            path = Path(
                fields[0][len(b"worktree ") :].decode("utf-8", errors="surrogateescape")
            )
            head_sha = head_fields[0][len(b"HEAD ") :].decode("ascii")
        except UnicodeError as error:
            raise TrackingCheckError("undecodable git worktree record") from error
        if len(head_sha) not in (40, 64) or any(
            character not in "0123456789abcdef" for character in head_sha
        ):
            raise TrackingCheckError(f"malformed worktree HEAD {head_sha!r}")
        worktrees.append(
            RegisteredWorktree(
                path=path,
                head_sha=None if int(head_sha, 16) == 0 else head_sha,
                prunable=any(field.startswith(b"prunable ") for field in fields),
            )
        )
    return worktrees


def list_tracked_paths(*, repository: Path) -> list[str]:
    """Return every worktree index and reachable commit path, NUL-safe."""
    environment = deterministic_git_environment()
    index = subprocess.run(
        ["git", "ls-files", "-z"],
        cwd=repository,
        env=environment,
        capture_output=True,
        check=False,
    )
    if index.returncode != 0:
        raise TrackingCheckError(
            f"git ls-files failed: {index.stderr.decode().strip()}"
        )
    raw_paths = index.stdout
    worktrees = list_registered_worktrees(
        repository=repository, environment=environment
    )
    repository_path = repository.resolve()
    for worktree in worktrees:
        if worktree.path.resolve() == repository_path:
            continue
        if not worktree.path.exists():
            if worktree.prunable:
                continue
            raise TrackingCheckError(f"registered worktree is missing: {worktree.path}")
        if not worktree.path.is_dir():
            raise TrackingCheckError(
                f"registered worktree is not a directory: {worktree.path}"
            )
        worktree_index = subprocess.run(
            ["git", "ls-files", "-z"],
            cwd=worktree.path,
            env=environment,
            capture_output=True,
            check=False,
        )
        if worktree_index.returncode != 0:
            raise TrackingCheckError(
                f"git ls-files failed for {worktree.path}: "
                f"{worktree_index.stderr.decode().strip()}"
            )
        raw_paths += b"\0" + worktree_index.stdout
    head_shas = sorted(
        {worktree.head_sha for worktree in worktrees if worktree.head_sha is not None}
    )
    revisions = subprocess.run(
        ["git", "rev-list", "--all", *head_shas],
        cwd=repository,
        env=environment,
        capture_output=True,
        check=False,
    )
    if revisions.returncode != 0:
        raise TrackingCheckError(
            f"git rev-list failed: {revisions.stderr.decode().strip()}"
        )
    commit_shas = {line.decode("ascii") for line in revisions.stdout.splitlines()}
    for commit_sha in sorted(commit_shas):
        tree = subprocess.run(
            ["git", "ls-tree", "-r", "--name-only", "-z", commit_sha],
            cwd=repository,
            env=environment,
            capture_output=True,
            check=False,
        )
        if tree.returncode != 0:
            raise TrackingCheckError(
                f"git ls-tree failed: {tree.stderr.decode().strip()}"
            )
        raw_paths += b"\0" + tree.stdout
    return sorted(
        {
            path.decode("utf-8", errors="surrogateescape")
            for path in raw_paths.split(b"\0")
            if path
        }
    )


def require_witness_directory_ignored(*, repository: Path) -> None:
    """Raise TrackingCheckError unless the whole witness directory is ignored."""
    completed = subprocess.run(
        ["git", "check-ignore", "--no-index", IGNORE_PROBE],
        cwd=repository,
        env=deterministic_git_environment(),
        capture_output=True,
        text=True,
        check=False,
    )
    if completed.returncode != 0:
        raise TrackingCheckError(
            f"the {WITNESS_DIRECTORY}/ directory is not gitignored "
            f"(probe {IGNORE_PROBE})"
        )


def main(*, arguments: list[str] | None = None) -> int:
    """Entry point: run the tracking control over one repository."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", type=Path, default=Path.cwd())
    parsed = parser.parse_args(arguments)
    try:
        require_witness_directory_ignored(repository=parsed.repository)
        offenders = find_tracked_witness_paths(
            tracked_paths=list_tracked_paths(repository=parsed.repository)
        )
    except TrackingCheckError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    if offenders:
        print(
            "tracked paths under .witnesses/ - third-party sources "
            "must stay untracked (docs/witnesses.md):",
            file=sys.stderr,
        )
        for path in offenders:
            print(f"  {path}", file=sys.stderr)
        return 1
    print("no tracked path under .witnesses/ - witness clones stay local")
    return 0


if __name__ == "__main__":
    sys.exit(main())
