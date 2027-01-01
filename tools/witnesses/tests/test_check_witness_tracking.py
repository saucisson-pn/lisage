"""Tests of the witness tracking control (stdlib unittest).

The end-to-end cases run the control's entry point against temporary
git repositories: one with a tracked file under `.witnesses/` (must
fail), one clean (must pass), one without the gitignore entry (must
fail closed).
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from check_witness_tracking import (
    find_tracked_witness_paths,
    main,
)


def run_git(*, arguments: list[str], cwd: Path) -> None:
    """Run one git command in the fixture repository."""
    completed = subprocess.run(
        ["git", *arguments],
        cwd=cwd,
        capture_output=True,
        text=True,
        check=False,
    )
    if completed.returncode != 0:
        raise RuntimeError(completed.stderr)


def make_repository(*, directory: Path, gitignore: str | None) -> None:
    """Create a git repository with an optional .gitignore committed."""
    directory.mkdir(parents=True)
    run_git(arguments=["init", "-b", "main"], cwd=directory)
    run_git(arguments=["config", "user.email", "tests@example.invalid"], cwd=directory)
    run_git(arguments=["config", "user.name", "Tests"], cwd=directory)
    if gitignore is not None:
        (directory / ".gitignore").write_text(gitignore, encoding="utf-8")
        run_git(arguments=["add", ".gitignore"], cwd=directory)
        run_git(arguments=["commit", "-m", "gitignore"], cwd=directory)


class FindTrackedWitnessPathsTest(unittest.TestCase):
    """The pure detection function over tracked path lists."""

    def test_detects_paths_under_the_witness_directory(self) -> None:
        offenders = find_tracked_witness_paths(
            tracked_paths=[
                "docs/witnesses.md",
                ".witnesses/libsdd/src/sdd.c",
                ".witnesses",
                "tools/witnesses/src/fetch_witnesses.py",
            ]
        )
        self.assertEqual(offenders, [".witnesses", ".witnesses/libsdd/src/sdd.c"])

    def test_accepts_a_clean_tracked_list(self) -> None:
        self.assertEqual(
            find_tracked_witness_paths(
                tracked_paths=["docs/witnesses.md", ".gitignore"]
            ),
            [],
        )


class MainTest(unittest.TestCase):
    """The entry point over real temporary repositories."""

    def setUp(self) -> None:
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary_directory.cleanup)
        self.root = Path(self.temporary_directory.name)

    def test_fails_when_a_witness_path_is_tracked(self) -> None:
        repository = self.root / "offending"
        make_repository(directory=repository, gitignore=".witnesses/\n")
        witness_file = repository / ".witnesses" / "libsdd" / "sdd.c"
        witness_file.parent.mkdir(parents=True)
        witness_file.write_text("third-party source\n", encoding="utf-8")
        run_git(arguments=["add", "-f", ".witnesses/libsdd/sdd.c"], cwd=repository)
        run_git(arguments=["commit", "-m", "smuggled source"], cwd=repository)
        self.assertEqual(main(arguments=["--repository", str(repository)]), 1)

    def test_passes_on_a_clean_repository(self) -> None:
        repository = self.root / "clean"
        make_repository(directory=repository, gitignore=".witnesses/\n")
        (repository / "notes.md").write_text("original notes\n", encoding="utf-8")
        run_git(arguments=["add", "notes.md"], cwd=repository)
        run_git(arguments=["commit", "-m", "notes"], cwd=repository)
        self.assertEqual(main(arguments=["--repository", str(repository)]), 0)

    def test_fails_closed_when_the_directory_is_not_gitignored(self) -> None:
        repository = self.root / "unignored"
        make_repository(directory=repository, gitignore=None)
        self.assertEqual(main(arguments=["--repository", str(repository)]), 1)

    def test_detects_quoted_tracked_paths(self) -> None:
        # Regression: line-oriented `git ls-files` quotes unusual paths
        # (core.quotePath), which bypassed the prefix check; the
        # zero-byte-separated listing cannot be quoted away. A double
        # quote in the file name triggers the same git quoting while
        # staying plain ASCII in this source.
        repository = self.root / "quoted"
        make_repository(directory=repository, gitignore=".witnesses/\n")
        witness_file = repository / ".witnesses" / 'quoted"name.py'
        witness_file.parent.mkdir(parents=True)
        witness_file.write_text("third-party source\n", encoding="utf-8")
        run_git(arguments=["add", "-f", '.witnesses/quoted"name.py'], cwd=repository)
        run_git(arguments=["commit", "-m", "smuggled source"], cwd=repository)
        self.assertEqual(main(arguments=["--repository", str(repository)]), 1)


if __name__ == "__main__":
    unittest.main()
