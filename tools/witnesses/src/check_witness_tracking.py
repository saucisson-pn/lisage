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


def list_tracked_paths(*, repository: Path) -> list[str]:
    """Return index paths and paths from every reachable commit, NUL-safe."""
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
    references = subprocess.run(
        ["git", "show-ref", "--head"],
        cwd=repository,
        env=environment,
        capture_output=True,
        check=False,
    )
    if references.returncode not in (0, 1):
        raise TrackingCheckError(
            f"git show-ref failed: {references.stderr.decode().strip()}"
        )
    raw_paths = index.stdout
    if references.returncode == 0:
        revisions = subprocess.run(
            ["git", "rev-list", "--all"],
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
        if any(line.endswith(b" HEAD") for line in references.stdout.splitlines()):
            head = subprocess.run(
                ["git", "rev-list", "HEAD"],
                cwd=repository,
                env=environment,
                capture_output=True,
                check=False,
            )
            if head.returncode != 0:
                raise TrackingCheckError(
                    f"git rev-list HEAD failed: {head.stderr.decode().strip()}"
                )
            commit_shas.update(
                line.decode("ascii") for line in head.stdout.splitlines()
            )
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
