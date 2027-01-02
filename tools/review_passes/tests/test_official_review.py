"""Tests for complete interface records in official review bundles."""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from tools.review_passes.src import official_review


class InterfaceRecordsTest(unittest.TestCase):
    """Records come from the reviewed tree, including unchanged content."""

    def test_code_only_commit_still_carries_its_complete_older_record(self) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            repository = Path(temporary_directory)

            def run_git(*, arguments: list[str]) -> str:
                completed = subprocess.run(
                    ["git", *arguments],
                    cwd=repository,
                    capture_output=True,
                    text=True,
                    check=True,
                )
                return completed.stdout.strip()

            run_git(arguments=["init", "-b", "main"])
            run_git(arguments=["config", "user.email", "tests@example.invalid"])
            run_git(arguments=["config", "user.name", "Tests"])
            records = repository / "docs" / "interfaces"
            records.mkdir(parents=True)
            (records / "record.md").write_text(
                "Unchanged invariant\n", encoding="utf-8"
            )
            (records / "CHANGELOG.md").write_text("Initial record\n", encoding="utf-8")
            (repository / "code.txt").write_text("base\n", encoding="utf-8")
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "base"])
            (repository / "code.txt").write_text("changed\n", encoding="utf-8")
            run_git(arguments=["add", "code.txt"])
            run_git(arguments=["commit", "-m", "code only"])
            code_commit = run_git(arguments=["rev-parse", "HEAD"])
            (records / "record.md").write_text("Newer invariant\n", encoding="utf-8")
            run_git(arguments=["add", "docs/interfaces/record.md"])
            run_git(arguments=["commit", "-m", "record later"])

            with mock.patch.object(official_review, "REPOSITORY_ROOT", repository):
                section = official_review.interface_records_section(
                    commit_sha=code_commit
                )
            self.assertIn("Unchanged invariant", section)
            self.assertIn("Initial record", section)
            self.assertNotIn("Newer invariant", section)
            self.assertIn("record.md", section)
            self.assertIn("CHANGELOG.md", section)

    def test_interface_records_reject_a_symlinked_record(self) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            repository = Path(temporary_directory)

            def run_git(*, arguments: list[str]) -> str:
                completed = subprocess.run(
                    ["git", *arguments],
                    cwd=repository,
                    capture_output=True,
                    text=True,
                    check=True,
                )
                return completed.stdout.strip()

            run_git(arguments=["init", "-b", "main"])
            run_git(arguments=["config", "user.email", "tests@example.invalid"])
            run_git(arguments=["config", "user.name", "Tests"])
            records = repository / "docs" / "interfaces"
            records.mkdir(parents=True)
            (repository / "docs" / "sdd-record.md").write_text(
                "External invariant\n", encoding="utf-8"
            )
            (records / "sdd.md").symlink_to("../sdd-record.md")
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "symlinked record"])
            head_sha = run_git(arguments=["rev-parse", "HEAD"])
            with (
                mock.patch.object(official_review, "REPOSITORY_ROOT", repository),
                self.assertRaisesRegex(
                    official_review.OfficialReviewError, "regular blob"
                ),
            ):
                official_review.interface_records_section(commit_sha=head_sha)

    def test_commit_batch_and_composition_builders_append_records(self) -> None:
        reviewed_head = official_review.driver.CommitWalkEntry(
            sha="reviewed-head", subject="head", message="head"
        )
        with (
            mock.patch.object(
                official_review, "ORIGINAL_BUILD_COMMIT_BUNDLE", return_value="commit"
            ),
            mock.patch.object(
                official_review, "ORIGINAL_BUILD_BATCH_BUNDLE", return_value="batch"
            ),
            mock.patch.object(
                official_review,
                "ORIGINAL_BUILD_COMPOSITION_BUNDLE",
                return_value="composition",
            ),
            mock.patch.object(
                official_review,
                "interface_records_section",
                side_effect=lambda *, commit_sha: f"<{commit_sha}>",
            ),
            mock.patch.object(
                official_review,
                "run_git_bytes",
                side_effect=AssertionError("checkout Git state must not be read"),
            ),
        ):
            commit = official_review.build_commit_bundle(
                goal_text="goal",
                commit_sha="one",
                commit_message_text="message",
                commit_diff_text="diff",
                decisions=[],
            )
            batch = official_review.build_batch_bundle(
                goal_text="goal",
                commit_shas=["one", "two"],
                commit_messages=["first", "second"],
                commit_diffs=["diff one", "diff two"],
                decisions=[],
                slot_memory_texts=[None, None],
            )
            composition = official_review.build_composition_bundle(
                goal_text="goal",
                walk=[reviewed_head],
                commit_reviews=[],
                full_diff_text="full diff",
                decisions=[],
            )
        self.assertEqual(commit, "commit<one>")
        self.assertEqual(batch, "batch<one><two>")
        self.assertEqual(composition, "composition<reviewed-head>")

    def test_composition_rejects_a_walk_without_a_reviewed_head(self) -> None:
        with (
            mock.patch.object(
                official_review,
                "ORIGINAL_BUILD_COMPOSITION_BUNDLE",
                return_value="composition",
            ),
            self.assertRaises(official_review.OfficialReviewError),
        ):
            official_review.build_composition_bundle(
                goal_text="goal",
                walk=[],
                commit_reviews=[],
                full_diff_text="full diff",
                decisions=[],
            )

    def test_main_enriches_then_restores_the_pinned_builders(self) -> None:
        original = official_review.ORIGINAL_BUILD_COMMIT_BUNDLE

        def assert_enriched(*, command_line_arguments: list[str]) -> int:
            self.assertEqual(command_line_arguments, ["review", "--pr-number", "7"])
            self.assertIs(
                official_review.driver.build_commit_bundle,
                official_review.build_commit_bundle,
            )
            self.assertIs(
                official_review.driver.build_batch_bundle,
                official_review.build_batch_bundle,
            )
            self.assertIs(
                official_review.driver.build_composition_bundle,
                official_review.build_composition_bundle,
            )
            return 0

        with mock.patch.object(
            official_review.driver_cli, "main", side_effect=assert_enriched
        ) as run:
            self.assertEqual(
                official_review.main(arguments=["review", "--pr-number", "7"]),
                0,
            )
        run.assert_called_once_with(
            command_line_arguments=["review", "--pr-number", "7"]
        )
        self.assertIs(official_review.driver.build_commit_bundle, original)
        self.assertIs(
            official_review.driver.build_batch_bundle,
            official_review.ORIGINAL_BUILD_BATCH_BUNDLE,
        )
        self.assertIs(
            official_review.driver.build_composition_bundle,
            official_review.ORIGINAL_BUILD_COMPOSITION_BUNDLE,
        )


if __name__ == "__main__":
    unittest.main()
