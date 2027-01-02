"""Tests of the witness fetch tool (stdlib unittest, no network).

The "remote" witnesses are local one-commit git repositories created in
temporary directories: `git clone` accepts a plain path as its URL, so
every fetch path is exercised without any network access.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from tools.fetch_witnesses import (
    REQUIRED_WITNESS_NAMES,
    WitnessError,
    fetch_witness,
    fetch_witnesses,
    load_manifest,
    redact_url,
    verify_clone,
)
from tools.fetch_witnesses import run_git as tool_run_git


def run_git(*, arguments: list[str], cwd: Path) -> str:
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
    return completed.stdout.strip()


def commit_file(*, repository: Path, name: str, content: str, message: str) -> str:
    """Commit one file in the fixture repository; return the commit."""
    (repository / name).write_text(content, encoding="utf-8")
    run_git(arguments=["add", name], cwd=repository)
    run_git(arguments=["commit", "-m", message], cwd=repository)
    return run_git(arguments=["rev-parse", "HEAD"], cwd=repository)


def make_origin(*, directory: Path) -> str:
    """Create a one-commit git repository; return its HEAD commit."""
    directory.mkdir(parents=True)
    run_git(arguments=["init", "-b", "main"], cwd=directory)
    run_git(arguments=["config", "user.email", "tests@example.invalid"], cwd=directory)
    run_git(arguments=["config", "user.name", "Tests"], cwd=directory)
    return commit_file(
        repository=directory,
        name="witness.txt",
        content="witness fixture\n",
        message="fixture",
    )


class LoadManifestTest(unittest.TestCase):
    """Manifest parsing accepts valid entries and rejects malformed ones."""

    def setUp(self) -> None:
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary_directory.cleanup)
        self.root = Path(self.temporary_directory.name)
        self.manifest = self.root / "manifest.txt"

    def write_manifest(self, *, content: str) -> None:
        self.manifest.write_text(content, encoding="utf-8")

    def test_parses_entries_and_skips_comments(self) -> None:
        first = "a" * 40
        second = "b" * 40
        self.write_manifest(
            content=(
                "# comment line\n"
                "\n"
                f"libsdd https://example.invalid/libsdd {first}\n"
                f"sylvan https://example.invalid/sylvan {second}\n"
            )
        )
        witnesses = load_manifest(
            manifest_path=self.manifest, required_names=frozenset()
        )
        self.assertEqual([witness.name for witness in witnesses], ["libsdd", "sylvan"])
        self.assertEqual(witnesses[0].commit, first)
        self.assertEqual(witnesses[1].url, "https://example.invalid/sylvan")

    def test_rejects_duplicate_witness_names(self) -> None:
        commit = "a" * 40
        self.write_manifest(
            content=(
                f"libsdd https://example.invalid/first {commit}\n"
                f"libsdd https://example.invalid/second {commit}\n"
            )
        )
        with self.assertRaisesRegex(WitnessError, "duplicate witness name"):
            load_manifest(manifest_path=self.manifest, required_names=frozenset())

    def test_rejects_a_line_with_wrong_field_count(self) -> None:
        self.write_manifest(content="libsdd https://example.invalid/libsdd\n")
        with self.assertRaises(WitnessError):
            load_manifest(manifest_path=self.manifest, required_names=frozenset())

    def test_manifest_errors_redact_url_credentials(self) -> None:
        self.write_manifest(
            content=(
                "libsdd https://user:DUMMY_SECRET@example.invalid/repo?access_token=DUMMY_SECRET extra field\n"
            )
        )
        with self.assertRaises(WitnessError) as context:
            load_manifest(manifest_path=self.manifest, required_names=frozenset())
        message = str(context.exception)
        self.assertNotIn("DUMMY_SECRET", message)
        self.assertIn("<redacted>", message)

    def test_rejects_a_malformed_commit(self) -> None:
        self.write_manifest(content="libsdd https://example.invalid/libsdd abc123\n")
        with self.assertRaises(WitnessError):
            load_manifest(manifest_path=self.manifest, required_names=frozenset())

    def test_rejects_an_empty_manifest(self) -> None:
        self.write_manifest(content="# only a comment\n\n")
        with self.assertRaises(WitnessError):
            load_manifest(manifest_path=self.manifest, required_names=frozenset())

    def test_default_manifest_validation_requires_every_pinned_witness(self) -> None:
        commit = "a" * 40
        self.write_manifest(
            content=(
                f"libsdd https://example.invalid/libsdd {commit}\n"
                f"sylvan https://example.invalid/sylvan {commit}\n"
                f"oxidd https://example.invalid/oxidd {commit}\n"
            )
        )
        with self.assertRaisesRegex(WitnessError, "pnmc"):
            load_manifest(manifest_path=self.manifest)

    def test_real_manifest_contains_all_four_required_pins(self) -> None:
        manifest = Path(__file__).resolve().parents[2] / "witnesses-manifest.txt"
        witnesses = load_manifest(manifest_path=manifest)
        self.assertEqual(
            {witness.name for witness in witnesses}, REQUIRED_WITNESS_NAMES
        )


class FetchWitnessesTest(unittest.TestCase):
    """Fetching clones, checks out the pin, and re-verifies existing clones."""

    def setUp(self) -> None:
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary_directory.cleanup)
        self.root = Path(self.temporary_directory.name)
        self.origin = self.root / "origin"
        self.first_commit = make_origin(directory=self.origin)
        self.target = self.root / ".witnesses"
        self.manifest = self.root / "manifest.txt"

    def write_manifest(self, *, commit: str) -> None:
        self.manifest.write_text(f"fixture {self.origin} {commit}\n", encoding="utf-8")

    def test_clones_and_checks_out_the_pinned_commit(self) -> None:
        second_commit = commit_file(
            repository=self.origin,
            name="witness.txt",
            content="second revision\n",
            message="second",
        )
        self.assertNotEqual(self.first_commit, second_commit)
        self.write_manifest(commit=self.first_commit)
        with mock.patch(
            "tools.fetch_witnesses.verify_clone", wraps=verify_clone
        ) as verified:
            paths = fetch_witnesses(
                manifest_path=self.manifest,
                target_directory=self.target,
                required_names=frozenset({"fixture"}),
            )
        verified.assert_called_once()
        self.assertEqual(
            verified.call_args.kwargs["repository"], self.target / "fixture"
        )
        clone = paths[0]
        self.assertEqual(clone, self.target / "fixture")
        head = run_git(arguments=["rev-parse", "HEAD"], cwd=clone)
        self.assertEqual(head, self.first_commit)

    def test_reverifies_an_existing_clone_without_recloning(self) -> None:
        self.write_manifest(commit=self.first_commit)
        fetch_witnesses(
            manifest_path=self.manifest,
            target_directory=self.target,
            required_names=frozenset({"fixture"}),
        )
        marker = self.target / "fixture" / "local-marker.txt"
        marker.write_text("local build artifact\n", encoding="utf-8")
        paths = fetch_witnesses(
            manifest_path=self.manifest,
            target_directory=self.target,
            required_names=frozenset({"fixture"}),
        )
        self.assertEqual(paths[0], self.target / "fixture")
        self.assertTrue(marker.exists())

    def test_rejects_a_plain_directory_inside_a_parent_repository(self) -> None:
        outer_commit = make_origin(directory=self.target)
        (self.target / "fixture").mkdir()
        self.write_manifest(commit=outer_commit)
        with self.assertRaisesRegex(WitnessError, "not the root of its own clone"):
            fetch_witnesses(
                manifest_path=self.manifest,
                target_directory=self.target,
                required_names=frozenset({"fixture"}),
            )

    def test_rejects_a_linked_worktree_as_a_witness_clone(self) -> None:
        self.target.mkdir()
        clone = self.target / "fixture"
        run_git(
            arguments=[
                "worktree",
                "add",
                "--detach",
                str(clone),
                self.first_commit,
            ],
            cwd=self.origin,
        )
        self.write_manifest(commit=self.first_commit)
        witness = load_manifest(
            manifest_path=self.manifest, required_names=frozenset({"fixture"})
        )[0]
        with self.assertRaisesRegex(WitnessError, "self-contained clone"):
            verify_clone(witness=witness, repository=clone)

    def test_rejects_a_symlinked_clone_root(self) -> None:
        self.write_manifest(commit=self.first_commit)
        outside_target = self.root / "outside"
        paths = fetch_witnesses(
            manifest_path=self.manifest,
            target_directory=outside_target,
            required_names=frozenset({"fixture"}),
        )
        self.target.mkdir()
        (self.target / "fixture").symlink_to(paths[0], target_is_directory=True)
        with self.assertRaisesRegex(WitnessError, "must not be a symlink"):
            fetch_witnesses(
                manifest_path=self.manifest,
                target_directory=self.target,
                required_names=frozenset({"fixture"}),
            )

    def test_rejects_a_symlinked_target_before_cloning(self) -> None:
        self.write_manifest(commit=self.first_commit)
        outside = self.root / "outside"
        outside.mkdir()
        self.target.symlink_to(outside, target_is_directory=True)
        with self.assertRaisesRegex(WitnessError, "must not contain symlinks"):
            fetch_witnesses(
                manifest_path=self.manifest,
                target_directory=self.target,
                required_names=frozenset({"fixture"}),
            )
        self.assertFalse((outside / "fixture").exists())

    def test_rejects_a_direct_parent_symlink_without_parent_traversal(self) -> None:
        self.write_manifest(commit=self.first_commit)
        outside = self.root / "outside"
        outside.mkdir()
        (self.root / "link").symlink_to(outside, target_is_directory=True)
        target = self.root / "link" / ".witnesses"
        with self.assertRaisesRegex(WitnessError, "must not contain symlinks"):
            fetch_witnesses(
                manifest_path=self.manifest,
                target_directory=target,
                required_names=frozenset({"fixture"}),
            )
        self.assertFalse((outside / ".witnesses" / "fixture").exists())

    def test_rejects_parent_traversal_through_a_symlink_before_cloning(self) -> None:
        self.write_manifest(commit=self.first_commit)
        outside = self.root / "outside"
        (outside / "child").mkdir(parents=True)
        (self.root / "link").symlink_to(outside / "child", target_is_directory=True)
        target = self.root / "link" / ".." / ".witnesses"
        with self.assertRaisesRegex(WitnessError, "must not contain"):
            fetch_witnesses(
                manifest_path=self.manifest,
                target_directory=target,
                required_names=frozenset({"fixture"}),
            )
        self.assertFalse((outside / ".witnesses").exists())

    def test_rejects_an_existing_clone_with_the_wrong_origin_url(self) -> None:
        self.write_manifest(commit=self.first_commit)
        fetch_witnesses(
            manifest_path=self.manifest,
            target_directory=self.target,
            required_names=frozenset({"fixture"}),
        )
        self.manifest.write_text(
            f"fixture https://example.invalid/wrong {self.first_commit}\n",
            encoding="utf-8",
        )
        with self.assertRaisesRegex(WitnessError, "origin URL"):
            fetch_witnesses(
                manifest_path=self.manifest,
                target_directory=self.target,
                required_names=frozenset({"fixture"}),
            )

    def test_verify_clone_ignores_an_inherited_git_directory(self) -> None:
        self.write_manifest(commit=self.first_commit)
        fetch_witnesses(
            manifest_path=self.manifest,
            target_directory=self.target,
            required_names=frozenset({"fixture"}),
        )
        witness = load_manifest(
            manifest_path=self.manifest, required_names=frozenset({"fixture"})
        )[0]
        empty = self.root / "empty"
        empty.mkdir()
        with (
            mock.patch.dict(
                os.environ, {"GIT_DIR": str(self.target / "fixture" / ".git")}
            ),
            self.assertRaises(WitnessError),
        ):
            verify_clone(witness=witness, repository=empty)

    def test_rejects_an_existing_clone_on_the_wrong_commit(self) -> None:
        second_commit = commit_file(
            repository=self.origin,
            name="witness.txt",
            content="second revision\n",
            message="second",
        )
        self.write_manifest(commit=self.first_commit)
        fetch_witnesses(
            manifest_path=self.manifest,
            target_directory=self.target,
            required_names=frozenset({"fixture"}),
        )
        self.write_manifest(commit=second_commit)
        with self.assertRaises(WitnessError):
            fetch_witnesses(
                manifest_path=self.manifest,
                target_directory=self.target,
                required_names=frozenset({"fixture"}),
            )

    def test_rejects_a_pinned_commit_whose_object_is_missing(self) -> None:
        self.write_manifest(commit=self.first_commit)
        fetch_witnesses(
            manifest_path=self.manifest,
            target_directory=self.target,
            required_names=frozenset({"fixture"}),
        )
        clone = self.target / "fixture"
        objects = clone / ".git" / "objects"
        objects.rename(self.root / "moved-objects")
        objects.mkdir()
        self.assertEqual(
            run_git(arguments=["rev-parse", "HEAD"], cwd=clone), self.first_commit
        )
        witness = load_manifest(
            manifest_path=self.manifest, required_names=frozenset({"fixture"})
        )[0]
        with self.assertRaises(WitnessError) as context:
            verify_clone(witness=witness, repository=clone)
        self.assertIn("rev-parse", str(context.exception))

    def test_rejects_a_shared_clone_with_external_alternates(self) -> None:
        self.target.mkdir()
        clone = self.target / "fixture"
        run_git(
            arguments=["clone", "--shared", str(self.origin), str(clone)],
            cwd=self.root,
        )
        self.write_manifest(commit=self.first_commit)
        self.assertTrue((clone / ".git" / "objects" / "info" / "alternates").is_file())
        witness = load_manifest(
            manifest_path=self.manifest, required_names=frozenset({"fixture"})
        )[0]
        with self.assertRaises(WitnessError) as context:
            verify_clone(witness=witness, repository=clone)
        self.assertIn("external object store", str(context.exception))

    def test_rejects_a_symlinked_object_directory(self) -> None:
        self.write_manifest(commit=self.first_commit)
        fetch_witnesses(
            manifest_path=self.manifest,
            target_directory=self.target,
            required_names=frozenset({"fixture"}),
        )
        clone = self.target / "fixture"
        objects = clone / ".git" / "objects"
        external = self.root / "external-objects"
        objects.rename(external)
        objects.symlink_to(external, target_is_directory=True)
        witness = load_manifest(
            manifest_path=self.manifest, required_names=frozenset({"fixture"})
        )[0]
        with self.assertRaises(WitnessError) as context:
            verify_clone(witness=witness, repository=clone)
        self.assertIn("self-contained", str(context.exception))

    def test_rejects_a_pin_the_origin_does_not_have(self) -> None:
        self.write_manifest(commit="0" * 40)
        with self.assertRaises(WitnessError):
            fetch_witness(
                witness=load_manifest(
                    manifest_path=self.manifest, required_names=frozenset()
                )[0],
                target_directory=self.target,
            )

    def test_rejects_names_that_escape_the_target_directory(self) -> None:
        for name in ("../outside", "/absolute", "a/b", "..", "Upper"):
            self.manifest.write_text(
                f"{name} {self.origin} {'a' * 40}\n", encoding="utf-8"
            )
            with self.assertRaises(WitnessError, msg=name):
                load_manifest(manifest_path=self.manifest, required_names=frozenset())


class RedactionTest(unittest.TestCase):
    """Credential-bearing URLs never appear in errors or logs."""

    def test_redact_url_strips_userinfo(self) -> None:
        self.assertEqual(
            redact_url(url="https://user:DUMMY_SECRET@example.invalid/repo"),
            "https://<redacted>@example.invalid/repo",
        )
        self.assertEqual(
            redact_url(url="https://example.invalid/repo"),
            "https://example.invalid/repo",
        )

    def test_redact_url_strips_multi_at_userinfo(self) -> None:
        redacted = redact_url(
            url="https://user@example:DUMMY_SECRET@example.invalid/repo"
        )
        self.assertEqual(redacted, "https://<redacted>@example.invalid/repo")
        self.assertNotIn("DUMMY_SECRET", redacted)

    def test_redact_url_strips_query_and_fragment_credentials(self) -> None:
        for url in (
            "https://example.invalid/repo?access_token=DUMMY_SECRET",
            "https://example.invalid/repo?plain=1&token=DUMMY_SECRET",
            "https://example.invalid/repo#private-key=DUMMY_SECRET",
            "https://account.blob.core.windows.net/c?sv=2024-01-01&sig=DUMMY_SECRET",
            "https://example.invalid/repo?access%5Ftoken=DUMMY_SECRET",
            "https://example.invalid/repo?access%255Ftoken=DUMMY_SECRET",
            "https://example.invalid/repo?api.key=DUMMY_SECRET",
            "https://example.invalid/repo?root.password=DUMMY_SECRET",
        ):
            with self.subTest(url=url):
                redacted = redact_url(url=url)
                self.assertNotIn("DUMMY_SECRET", redacted)
                self.assertIn("<redacted>", redacted)

    def test_clone_errors_redact_credentials(self) -> None:
        # Port 1 on loopback refuses the connection immediately: the
        # clone fails fast, and the error must not carry the secret.
        with self.assertRaises(WitnessError) as context:
            tool_run_git(
                arguments=[
                    "clone",
                    "https://user:DUMMY_SECRET@127.0.0.1:1/repo",
                    "/nonexistent-target-dir-probe",
                ]
            )
        message = str(context.exception)
        self.assertNotIn("DUMMY_SECRET", message)
        self.assertIn("<redacted>", message)


if __name__ == "__main__":
    unittest.main()
