"""Fail when any tracked path sits under the ignored `.witnesses/` directory.

CI control of docs/witnesses.md (roadmap amendment 2.2.7): no
third-party source code is tracked. Fail-closed: an error running the
control is itself a failure.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from collections.abc import Iterable
from pathlib import Path

WITNESS_DIRECTORY = ".witnesses"
# A probe path UNDER the directory: `git check-ignore` cannot match a
# directory pattern (trailing slash) against the bare directory name
# when the directory does not exist yet, but it matches any path below.
IGNORE_PROBE = f"{WITNESS_DIRECTORY}/.ignore-probe"
NESTED_IGNORE_PROBE = f"{WITNESS_DIRECTORY}/libsdd/sdd.c"


class TrackingCheckError(Exception):
    """The tracking control could not run or found a violation."""


def find_tracked_witness_paths(*, tracked_paths: Iterable[str]) -> list[str]:
    """Return the tracked paths that sit under the witness directory."""
    prefix = WITNESS_DIRECTORY + "/"
    return sorted(
        path
        for path in tracked_paths
        if path == WITNESS_DIRECTORY or path.startswith(prefix)
    )


def list_tracked_paths(*, repository: Path) -> list[str]:
    """Return the tracked paths of the repository, zero-byte separated.

    `git ls-files -z` disables path quoting (core.quotePath) and
    terminates paths with zero bytes, so unusual names - non-ASCII
    bytes, embedded newlines - cannot bypass the prefix check through
    quoting.
    """
    completed = subprocess.run(
        ["git", "ls-files", "-z"],
        cwd=repository,
        capture_output=True,
        check=False,
    )
    if completed.returncode != 0:
        raise TrackingCheckError(
            f"git ls-files failed: {completed.stderr.decode().strip()}"
        )
    return [
        path.decode("utf-8", errors="surrogateescape")
        for path in completed.stdout.split(b"\0")
        if path
    ]


def require_witness_directory_ignored(*, repository: Path) -> None:
    """Raise TrackingCheckError unless real witness clone paths are ignored."""
    for probe in (IGNORE_PROBE, NESTED_IGNORE_PROBE):
        completed = subprocess.run(
            ["git", "check-ignore", "--no-index", probe],
            cwd=repository,
            capture_output=True,
            text=True,
            check=False,
        )
        if completed.returncode != 0:
            raise TrackingCheckError(
                f"the {WITNESS_DIRECTORY}/ directory is not gitignored (probe {probe})"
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
