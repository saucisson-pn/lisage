"""Tests of the witness tracking control (stdlib unittest).

The end-to-end cases run the control's entry point against temporary
git repositories: one with a tracked file under `.witnesses/` (must
fail), one clean (must pass), one without the gitignore entry (must
fail closed).
"""

from __future__ import annotations

import contextlib
import io
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from tools.witnesses.src.check_witness_tracking import (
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
                "tools/witnesses/.witnesses/libsdd/sdd.c",
                "tools/fetch_witnesses.py",
            ]
        )
        self.assertEqual(
            offenders,
            [
                ".witnesses",
                ".witnesses/libsdd/src/sdd.c",
                "tools/witnesses/.witnesses/libsdd/sdd.c",
            ],
        )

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

    def run_main(self, *, repository: Path) -> tuple[int, str, str]:
        """Run the entry point and capture its exit code and output streams."""
        stdout = io.StringIO()
        stderr = io.StringIO()
        with (
            contextlib.redirect_stdout(stdout),
            contextlib.redirect_stderr(stderr),
        ):
            exit_code = main(arguments=["--repository", str(repository)])
        return exit_code, stdout.getvalue(), stderr.getvalue()

    def test_fails_when_a_witness_path_is_tracked(self) -> None:
        repository = self.root / "offending"
        make_repository(directory=repository, gitignore=".witnesses/\n")
        witness_file = repository / ".witnesses" / "libsdd" / "sdd.c"
        witness_file.parent.mkdir(parents=True)
        witness_file.write_text("third-party source\n", encoding="utf-8")
        run_git(arguments=["add", "-f", ".witnesses/libsdd/sdd.c"], cwd=repository)
        run_git(arguments=["commit", "-m", "smuggled source"], cwd=repository)
        exit_code, _, stderr = self.run_main(repository=repository)
        self.assertEqual(exit_code, 1)
        self.assertIn("tracked paths under .witnesses/", stderr)
        self.assertIn(".witnesses/libsdd/sdd.c", stderr)

    def test_fails_when_a_witness_path_was_added_then_deleted_in_history(self) -> None:
        repository = self.root / "deleted-offender"
        make_repository(directory=repository, gitignore="/.witnesses/\n")
        witness_file = repository / ".witnesses" / "libsdd" / "sdd.c"
        witness_file.parent.mkdir(parents=True)
        witness_file.write_text("third-party source\n", encoding="utf-8")
        run_git(arguments=["add", "-f", ".witnesses/libsdd/sdd.c"], cwd=repository)
        run_git(arguments=["commit", "-m", "smuggled source"], cwd=repository)
        run_git(arguments=["rm", ".witnesses/libsdd/sdd.c"], cwd=repository)
        run_git(arguments=["commit", "-m", "hide the earlier source"], cwd=repository)
        exit_code, _, stderr = self.run_main(repository=repository)
        self.assertEqual(exit_code, 1)
        self.assertIn(".witnesses/libsdd/sdd.c", stderr)

    def test_fails_for_a_detached_linked_worktree_after_branch_deletion(self) -> None:
        repository = self.root / "main-worktree"
        make_repository(directory=repository, gitignore="/.witnesses/\n")
        linked = self.root / "linked-worktree"
        run_git(
            arguments=["worktree", "add", "-b", "temporary", str(linked)],
            cwd=repository,
        )
        witness_file = linked / ".witnesses" / "libsdd" / "sdd.c"
        witness_file.parent.mkdir(parents=True)
        witness_file.write_text("third-party source\n", encoding="utf-8")
        run_git(arguments=["add", "-f", ".witnesses/libsdd/sdd.c"], cwd=linked)
        run_git(arguments=["commit", "-m", "smuggled source"], cwd=linked)
        run_git(arguments=["checkout", "--detach"], cwd=linked)
        run_git(arguments=["branch", "-D", "temporary"], cwd=repository)
        exit_code, _, stderr = self.run_main(repository=repository)
        self.assertEqual(exit_code, 1)
        self.assertIn(".witnesses/libsdd/sdd.c", stderr)

    def test_fails_when_a_nested_witness_directory_is_tracked(self) -> None:
        repository = self.root / "nested-offender"
        make_repository(directory=repository, gitignore="/.witnesses/\n")
        witness_file = repository / "tools/witnesses/.witnesses/libsdd/sdd.c"
        witness_file.parent.mkdir(parents=True)
        witness_file.write_text("third-party source\n", encoding="utf-8")
        run_git(
            arguments=["add", "-f", "tools/witnesses/.witnesses/libsdd/sdd.c"],
            cwd=repository,
        )
        exit_code, _, stderr = self.run_main(repository=repository)
        self.assertEqual(exit_code, 1)
        self.assertIn("tools/witnesses/.witnesses/libsdd/sdd.c", stderr)

    def test_ignores_an_alternate_index_environment_override(self) -> None:
        repository = self.root / "alternate-index"
        make_repository(directory=repository, gitignore="/.witnesses/\n")
        witness_file = repository / ".witnesses" / "libsdd" / "sdd.c"
        witness_file.parent.mkdir(parents=True)
        witness_file.write_text("third-party source\n", encoding="utf-8")
        run_git(arguments=["add", "-f", ".witnesses/libsdd/sdd.c"], cwd=repository)
        run_git(arguments=["commit", "-m", "smuggled source"], cwd=repository)
        alternate = self.root / "alternate-index-file"
        with mock.patch.dict(os.environ, {"GIT_INDEX_FILE": str(alternate)}):
            run_git(arguments=["read-tree", "--empty"], cwd=repository)
            exit_code, _, stderr = self.run_main(repository=repository)
        self.assertEqual(exit_code, 1)
        self.assertIn(".witnesses/libsdd/sdd.c", stderr)

    def test_head_tree_defeats_an_emptied_default_index(self) -> None:
        repository = self.root / "emptied-index"
        make_repository(directory=repository, gitignore="/.witnesses/\n")
        witness_file = repository / ".witnesses" / "libsdd" / "sdd.c"
        witness_file.parent.mkdir(parents=True)
        witness_file.write_text("third-party source\n", encoding="utf-8")
        run_git(arguments=["add", "-f", ".witnesses/libsdd/sdd.c"], cwd=repository)
        run_git(arguments=["commit", "-m", "smuggled source"], cwd=repository)
        run_git(arguments=["read-tree", "--empty"], cwd=repository)
        exit_code, _, stderr = self.run_main(repository=repository)
        self.assertEqual(exit_code, 1)
        self.assertIn(".witnesses/libsdd/sdd.c", stderr)

    def test_passes_on_a_clean_repository(self) -> None:
        repository = self.root / "clean"
        make_repository(directory=repository, gitignore=".witnesses/\n")
        (repository / "notes.md").write_text("original notes\n", encoding="utf-8")
        run_git(arguments=["add", "notes.md"], cwd=repository)
        run_git(arguments=["commit", "-m", "notes"], cwd=repository)
        exit_code, stdout, _ = self.run_main(repository=repository)
        self.assertEqual(exit_code, 0)
        self.assertIn("no tracked path under .witnesses/", stdout)

    def test_fails_closed_when_the_directory_is_not_gitignored(self) -> None:
        repository = self.root / "unignored"
        make_repository(directory=repository, gitignore=None)
        exit_code, _, stderr = self.run_main(repository=repository)
        self.assertEqual(exit_code, 1)
        self.assertIn("not gitignored", stderr)

    def test_fails_closed_when_only_fixed_file_paths_are_ignored(self) -> None:
        repository = self.root / "narrow-ignore"
        make_repository(
            directory=repository,
            gitignore=(
                ".witnesses/.ignore-probe\n"
                ".witnesses/libsdd/sdd.c\n"
                ".witnesses/sylvan/src/lib.rs\n"
            ),
        )
        exit_code, _, stderr = self.run_main(repository=repository)
        self.assertEqual(exit_code, 1)
        self.assertIn("not gitignored", stderr)
        self.assertIn("probe .witnesses/", stderr)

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
        exit_code, _, stderr = self.run_main(repository=repository)
        self.assertEqual(exit_code, 1)
        self.assertIn('.witnesses/quoted"name.py', stderr)

    def test_fails_closed_when_git_ls_files_cannot_run(self) -> None:
        repository = self.root / "broken-git"
        make_repository(directory=repository, gitignore=".witnesses/\n")
        real_run = subprocess.run

        def fail_ls_files(
            arguments: list[str],
            *,
            cwd: Path,
            capture_output: bool,
            check: bool,
            text: bool = False,
            env: dict[str, str] | None = None,
        ) -> subprocess.CompletedProcess[bytes] | subprocess.CompletedProcess[str]:
            if arguments == ["git", "ls-files", "-z"]:
                return subprocess.CompletedProcess(
                    arguments,
                    128,
                    stdout=b"",
                    stderr=b"simulated ls-files failure",
                )
            return real_run(
                arguments,
                cwd=cwd,
                capture_output=capture_output,
                check=check,
                text=text,
                env=env,
            )

        with mock.patch(
            "tools.witnesses.src.check_witness_tracking.subprocess.run",
            side_effect=fail_ls_files,
        ):
            exit_code, _, stderr = self.run_main(repository=repository)
        self.assertEqual(exit_code, 1)
        self.assertIn("git ls-files failed", stderr)
        self.assertIn("simulated ls-files failure", stderr)


if __name__ == "__main__":
    unittest.main()
