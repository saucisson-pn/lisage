"""Fetch and pin-verify the local witness clones (docs/witnesses.md).

Stdlib only. Clones each manifest entry into the ignored `.witnesses/`
directory, checks out the pinned commit, and verifies the clone root,
origin URL, and checked-out commit against the manifest. Re-running
over an existing clone re-verifies the pin instead of re-cloning; a
mismatch is a hard error, never a silent update.
"""

from __future__ import annotations

import argparse
import logging
import os
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import unquote

LOGGER = logging.getLogger(__name__)

DEFAULT_MANIFEST = Path("tools/witnesses-manifest.txt")
DEFAULT_TARGET_DIRECTORY = Path(".witnesses")
COMMIT_LENGTH = 40
HEX_DIGITS = frozenset("0123456789abcdef")
# A witness name is a bare directory name: no separators, no dots, no
# absolute paths - a manifest entry can never escape the target
# directory (path traversal through `../` or `/` is refused).
NAME_PATTERN = re.compile(r"^[a-z0-9][a-z0-9-]*$")
REQUIRED_WITNESS_NAMES = frozenset({"libsdd", "sylvan", "oxidd", "pnmc"})
# Credentials embedded in URL userinfo, query, or fragment values are
# redacted everywhere the URL is logged or printed.
URL_USERINFO_PATTERN = re.compile(r"://[^\s/]+@")
URL_PARAMETER_PATTERN = re.compile(
    r"(?P<prefix>[?&#](?P<key>[a-z0-9_%+.-]+)=)[^&#\s]*",
    re.IGNORECASE,
)
SENSITIVE_URL_PARAMETER_PATTERN = re.compile(
    r"^[a-z0-9_.-]*(?:api[-_.]?key|private[-_.]?key|key|token|secret|password|passwd|credential|auth|sig|signature)[a-z0-9_.-]*$",
    re.IGNORECASE,
)


class WitnessError(Exception):
    """A witness fetch or pin verification failed."""


@dataclass(frozen=True)
class Witness:
    """One pinned witness entry of the manifest."""

    name: str
    url: str
    commit: str


def redact_url(*, url: str) -> str:
    """Redact URL userinfo and sensitive query/fragment values."""
    redacted = URL_USERINFO_PATTERN.sub("://<redacted>@", url)

    def redact_parameter(match: re.Match[str]) -> str:
        key = match.group("key")
        while True:
            decoded = unquote(key)
            if decoded == key:
                break
            key = decoded
        if SENSITIVE_URL_PARAMETER_PATTERN.fullmatch(key):
            return match.group("prefix") + "<redacted>"
        return match.group(0)

    return URL_PARAMETER_PATTERN.sub(redact_parameter, redacted)


def load_manifest(
    *, manifest_path: Path, required_names: frozenset[str] = REQUIRED_WITNESS_NAMES
) -> list[Witness]:
    """Parse the manifest and require every requested witness identity."""
    witnesses: list[Witness] = []
    names: set[str] = set()
    lines = manifest_path.read_text(encoding="utf-8").splitlines()
    for line_number, raw_line in enumerate(lines, start=1):
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split()
        if len(fields) != 3:
            raise WitnessError(
                f"{manifest_path}:{line_number}: expected "
                f"'<name> <url> <commit>', got {redact_url(url=raw_line)!r}"
            )
        name, url, commit = fields
        if not NAME_PATTERN.match(name):
            raise WitnessError(
                f"{manifest_path}:{line_number}: witness name {name!r} is not "
                "a bare lowercase directory name"
            )
        if len(commit) != COMMIT_LENGTH or not set(commit) <= HEX_DIGITS:
            raise WitnessError(
                f"{manifest_path}:{line_number}: commit must be "
                f"{COMMIT_LENGTH} lowercase hex characters, got {commit!r}"
            )
        if name in names:
            raise WitnessError(
                f"{manifest_path}:{line_number}: duplicate witness name {name!r}"
            )
        names.add(name)
        witnesses.append(Witness(name=name, url=url, commit=commit))
    if not witnesses:
        raise WitnessError(f"{manifest_path}: no witness entry found")
    missing = required_names - names
    if missing:
        raise WitnessError(
            f"{manifest_path}: missing required witness entries: "
            + ", ".join(sorted(missing))
        )
    return witnesses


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


def run_git(*, arguments: list[str], cwd: Path | None = None) -> str:
    """Run one git command; raise WitnessError on failure.

    URLs are redacted in the debug fields and the error message so a
    credential-bearing remote never appears in a log or a console.
    """
    command = ["git", *arguments]
    safe_arguments = [
        redact_url(url=argument) if "://" in argument else argument
        for argument in arguments
    ]
    LOGGER.debug(
        "running git", extra={"command": ["git", *safe_arguments], "cwd": str(cwd)}
    )
    completed = subprocess.run(
        command,
        cwd=cwd,
        env=deterministic_git_environment(),
        capture_output=True,
        text=True,
        check=False,
    )
    if completed.returncode != 0:
        raise WitnessError(
            f"git {' '.join(safe_arguments)} failed: "
            f"{redact_url(url=completed.stderr.strip())}"
        )
    return completed.stdout.strip()


def checked_out_commit(*, repository: Path) -> str:
    """Return the checked-out commit only when its object actually exists."""
    return run_git(arguments=["rev-parse", "--verify", "HEAD^{commit}"], cwd=repository)


def verify_object_store(
    *, witness: Witness, repository: Path, git_directory: Path
) -> None:
    """Require every witness object to be stored inside the clone itself."""
    objects = git_directory / "objects"
    try:
        if (
            not objects.is_dir()
            or objects.is_symlink()
            or objects.resolve().parent != git_directory.resolve()
        ):
            raise WitnessError(
                f"witness {witness.name}: {repository} does not have a direct, "
                "self-contained object directory"
            )
        for name in ("alternates", "http-alternates"):
            alternate = objects / "info" / name
            if alternate.exists() or alternate.is_symlink():
                raise WitnessError(
                    f"witness {witness.name}: {repository} uses an external "
                    f"object store through {name}"
                )
        for candidate in objects.rglob("*"):
            if candidate.is_symlink():
                raise WitnessError(
                    f"witness {witness.name}: {repository} contains an object-store "
                    f"symlink at {candidate}"
                )
    except OSError as error:
        raise WitnessError(
            f"witness {witness.name}: could not inspect the self-contained "
            f"object store at {objects}: {error}"
        ) from error


def verify_clone(*, witness: Witness, repository: Path) -> None:
    """Verify the clone root, origin URL, object store, and checked-out commit."""
    top_level = Path(
        os.path.abspath(
            run_git(arguments=["rev-parse", "--show-toplevel"], cwd=repository)
        )
    )
    repository_path = Path(os.path.abspath(repository))
    if repository.is_symlink() or top_level != repository_path:
        raise WitnessError(
            f"witness {witness.name}: {repository} is not the root of its own clone"
        )
    git_directory = repository / ".git"
    if (
        not git_directory.is_dir()
        or git_directory.is_symlink()
        or git_directory.resolve().parent != repository_path.resolve()
    ):
        raise WitnessError(
            f"witness {witness.name}: {repository} is not a self-contained clone "
            "with its own .git directory"
        )
    verify_object_store(
        witness=witness, repository=repository, git_directory=git_directory
    )
    origin_url = run_git(arguments=["remote", "get-url", "origin"], cwd=repository)
    if origin_url != witness.url:
        raise WitnessError(
            f"witness {witness.name}: origin URL {redact_url(url=origin_url)} "
            f"differs from the pinned {redact_url(url=witness.url)}"
        )
    actual = checked_out_commit(repository=repository)
    if actual != witness.commit:
        raise WitnessError(
            f"witness {witness.name}: checked-out commit {actual} "
            f"differs from the pinned {witness.commit}"
        )


def verify_target_directory(*, target_directory: Path) -> None:
    """Refuse parent traversal and any target root resolving through a symlink."""
    if ".." in target_directory.parts:
        raise WitnessError(
            f"witness target directory {target_directory} must not contain '..'"
        )
    absolute = Path(os.path.abspath(target_directory))
    if target_directory.is_symlink() or absolute.resolve() != absolute:
        raise WitnessError(
            f"witness target directory {target_directory} must not contain symlinks"
        )


def fetch_witness(*, witness: Witness, target_directory: Path) -> Path:
    """Clone or re-verify one witness; return its local clone path."""
    verify_target_directory(target_directory=target_directory)
    destination = target_directory / witness.name
    if destination.is_symlink():
        raise WitnessError(f"witness clone root {destination} must not be a symlink")
    if destination.exists():
        LOGGER.debug("verifying existing clone", extra={"witness": witness.name})
        verify_clone(witness=witness, repository=destination)
        return destination
    target_directory.mkdir(parents=True, exist_ok=True)
    LOGGER.debug(
        "cloning witness",
        extra={"witness": witness.name, "url": redact_url(url=witness.url)},
    )
    run_git(arguments=["clone", witness.url, str(destination)])
    run_git(arguments=["checkout", witness.commit], cwd=destination)
    verify_clone(witness=witness, repository=destination)
    return destination


def fetch_witnesses(
    *,
    manifest_path: Path,
    target_directory: Path,
    required_names: frozenset[str] = REQUIRED_WITNESS_NAMES,
) -> list[Path]:
    """Fetch every manifest entry; return the local clone paths."""
    witnesses = load_manifest(
        manifest_path=manifest_path, required_names=required_names
    )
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
