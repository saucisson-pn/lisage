"""Fetch and pin-verify the local witness clones (docs/witnesses.md).

Stdlib only. Clones each manifest entry into the ignored `.witnesses/`
directory, checks out the pinned commit, and verifies the checked-out
commit against the manifest. Re-running over an existing clone
re-verifies the pin instead of re-cloning; a mismatch is a hard error,
never a silent update.
"""

from __future__ import annotations

import argparse
import logging
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

LOGGER = logging.getLogger(__name__)

DEFAULT_MANIFEST = Path("tools/witnesses/witnesses-manifest.txt")
DEFAULT_TARGET_DIRECTORY = Path(".witnesses")
COMMIT_LENGTH = 40
HEX_DIGITS = frozenset("0123456789abcdef")


class WitnessError(Exception):
    """A witness fetch or pin verification failed."""


@dataclass(frozen=True)
class Witness:
    """One pinned witness entry of the manifest."""

    name: str
    url: str
    commit: str


def load_manifest(*, manifest_path: Path) -> list[Witness]:
    """Parse the manifest; raise WitnessError on a malformed line."""
    witnesses: list[Witness] = []
    lines = manifest_path.read_text(encoding="utf-8").splitlines()
    for line_number, raw_line in enumerate(lines, start=1):
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split()
        if len(fields) != 3:
            raise WitnessError(
                f"{manifest_path}:{line_number}: expected "
                f"'<name> <url> <commit>', got {raw_line!r}"
            )
        name, url, commit = fields
        if len(commit) != COMMIT_LENGTH or not set(commit) <= HEX_DIGITS:
            raise WitnessError(
                f"{manifest_path}:{line_number}: commit must be "
                f"{COMMIT_LENGTH} lowercase hex characters, got {commit!r}"
            )
        witnesses.append(Witness(name=name, url=url, commit=commit))
    if not witnesses:
        raise WitnessError(f"{manifest_path}: no witness entry found")
    return witnesses


def run_git(*, arguments: list[str], cwd: Path | None = None) -> str:
    """Run one git command; raise WitnessError on failure."""
    command = ["git", *arguments]
    LOGGER.debug("running git", extra={"command": command, "cwd": str(cwd)})
    completed = subprocess.run(
        command, cwd=cwd, capture_output=True, text=True, check=False
    )
    if completed.returncode != 0:
        raise WitnessError(
            f"git {' '.join(arguments)} failed: {completed.stderr.strip()}"
        )
    return completed.stdout.strip()


def checked_out_commit(*, repository: Path) -> str:
    """Return the commit currently checked out in the repository."""
    return run_git(arguments=["rev-parse", "HEAD"], cwd=repository)


def fetch_witness(*, witness: Witness, target_directory: Path) -> Path:
    """Clone or re-verify one witness; return its local clone path."""
    destination = target_directory / witness.name
    if destination.exists():
        LOGGER.debug("verifying existing clone", extra={"witness": witness.name})
        actual = checked_out_commit(repository=destination)
        if actual != witness.commit:
            raise WitnessError(
                f"witness {witness.name}: checked-out commit {actual} "
                f"differs from the pinned {witness.commit}"
            )
        return destination
    target_directory.mkdir(parents=True, exist_ok=True)
    LOGGER.debug(
        "cloning witness",
        extra={"witness": witness.name, "url": witness.url},
    )
    run_git(arguments=["clone", witness.url, str(destination)])
    run_git(arguments=["checkout", witness.commit], cwd=destination)
    actual = checked_out_commit(repository=destination)
    if actual != witness.commit:
        raise WitnessError(
            f"witness {witness.name}: checkout landed on {actual}, "
            f"expected the pinned {witness.commit}"
        )
    return destination


def fetch_witnesses(*, manifest_path: Path, target_directory: Path) -> list[Path]:
    """Fetch every manifest entry; return the local clone paths."""
    witnesses = load_manifest(manifest_path=manifest_path)
    return [
        fetch_witness(witness=witness, target_directory=target_directory)
        for witness in witnesses
    ]


def main(*, arguments: list[str] | None = None) -> int:
    """Entry point: fetch and verify every witness of the manifest."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST)
    parser.add_argument(
        "--target-directory", type=Path, default=DEFAULT_TARGET_DIRECTORY
    )
    parsed = parser.parse_args(arguments)
    logging.basicConfig(level=logging.INFO, format="%(levelname)s %(message)s")
    try:
        paths = fetch_witnesses(
            manifest_path=parsed.manifest,
            target_directory=parsed.target_directory,
        )
    except WitnessError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    for path in paths:
        print(f"verified {path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
