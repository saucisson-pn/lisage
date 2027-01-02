"""Integration tests for the instance-local pipeline composition."""

from __future__ import annotations

import argparse
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from gabarit import pipeline as driver
from gabarit._shared import (
    EXIT_CODE_CRITERIA_UNMET,
    EXIT_CODE_PROTOCOL_FAILURE,
    EXIT_CODE_SUCCESS,
)

from tools.review_passes.src import local_pipeline, review_passes


def raw_pull_request() -> dict[str, object]:
    return {
        "head": {"sha": "a" * 40, "ref": "feat/fixture"},
        "base": {"sha": "b" * 40, "ref": "daily"},
        "body": "fixture body",
    }


def clear_size_reason() -> None:
    local_pipeline.SIZE_REWORK_REASON = ""


class LocalReviewDriverTest(unittest.TestCase):
    """The official walk and local passes compose in a fail-closed order."""

    def test_applicable_passes_use_the_frozen_diff(self) -> None:
        with (
            mock.patch.object(review_passes, "load_pull_request"),
            mock.patch.object(
                review_passes,
                "diff_file_names",
                return_value=["tools/memory_runner.py"],
            ),
        ):
            self.assertEqual(
                local_pipeline.applicable_pass_names(number=9),
                ["semantic", "experimental"],
            )

    def test_official_review_runs_before_every_applicable_pass(self) -> None:
        calls: list[str] = []

        def official(*, arguments: list[str]) -> int:
            calls.append("official")
            self.assertEqual(arguments, ["review", "--pr-number", "9"])
            return EXIT_CODE_SUCCESS

        def run_pass(*, number: int, pass_name: str) -> int:
            self.assertEqual(number, 9)
            calls.append(pass_name)
            return review_passes.EXIT_GREEN

        with (
            mock.patch.object(
                local_pipeline.official_review, "main", side_effect=official
            ),
            mock.patch.object(
                local_pipeline,
                "applicable_pass_names",
                return_value=["semantic", "experimental"],
            ),
            mock.patch.object(review_passes, "run_pass", side_effect=run_pass),
        ):
            status = local_pipeline.run_local_review_driver(pr_number=9)
        self.assertEqual(status, EXIT_CODE_SUCCESS)
        self.assertEqual(calls, ["official", "semantic", "experimental"])

    def test_official_findings_skip_local_passes(self) -> None:
        with (
            mock.patch.object(
                local_pipeline.official_review,
                "main",
                return_value=EXIT_CODE_CRITERIA_UNMET,
            ),
            mock.patch.object(review_passes, "run_pass") as run_pass,
        ):
            status = local_pipeline.run_local_review_driver(pr_number=9)
        self.assertEqual(status, EXIT_CODE_CRITERIA_UNMET)
        run_pass.assert_not_called()

    def test_size_precondition_uses_the_shared_rework_prompt(self) -> None:
        self.addCleanup(clear_size_reason)
        with (
            mock.patch.object(
                local_pipeline.official_review,
                "main",
                return_value=local_pipeline.review_driver.EXIT_CODE_PRECONDITIONS_UNMET,
            ),
            mock.patch.object(
                local_pipeline,
                "size_precondition_reason",
                return_value="split the oversized commit",
            ),
        ):
            status = local_pipeline.run_local_review_driver(pr_number=9)
        self.assertEqual(status, EXIT_CODE_CRITERIA_UNMET)
        self.assertEqual(
            local_pipeline.SIZE_REWORK_REASON,
            "split the oversized commit",
        )
        with (
            tempfile.TemporaryDirectory() as temporary_directory,
            mock.patch.object(
                review_passes,
                "RECORDS_DIRECTORY",
                Path(temporary_directory),
            ),
            mock.patch.object(
                local_pipeline,
                "ORIGINAL_BUILD_REWORK_PROMPT",
                return_value="base prompt",
            ),
        ):
            prompt = local_pipeline.build_rework_prompt_with_pass_records(
                template_text="template",
                pull_request={"head": {"sha": "a" * 40}},
                pr_number=9,
            )
        self.assertIn("Instance-local size-precondition rework", prompt)
        self.assertIn("split the oversized commit", prompt)

    def test_other_preconditions_do_not_open_size_rework(self) -> None:
        with (
            mock.patch.object(
                local_pipeline.official_review,
                "main",
                return_value=local_pipeline.review_driver.EXIT_CODE_PRECONDITIONS_UNMET,
            ),
            mock.patch.object(
                local_pipeline,
                "size_precondition_reason",
                return_value=None,
            ),
        ):
            status = local_pipeline.run_local_review_driver(pr_number=9)
        self.assertEqual(
            status,
            local_pipeline.review_driver.EXIT_CODE_PRECONDITIONS_UNMET,
        )
        self.assertEqual(local_pipeline.SIZE_REWORK_REASON, "")

    def test_local_pass_failures_map_to_pipeline_outcomes(self) -> None:
        for pass_status, expected in (
            (review_passes.EXIT_FINDINGS, EXIT_CODE_CRITERIA_UNMET),
            (review_passes.EXIT_INCONCLUSIVE, EXIT_CODE_PROTOCOL_FAILURE),
        ):
            with self.subTest(pass_status=pass_status):
                with (
                    mock.patch.object(
                        local_pipeline.official_review,
                        "main",
                        return_value=EXIT_CODE_SUCCESS,
                    ),
                    mock.patch.object(
                        local_pipeline,
                        "applicable_pass_names",
                        return_value=["semantic"],
                    ),
                    mock.patch.object(
                        review_passes, "run_pass", return_value=pass_status
                    ),
                ):
                    status = local_pipeline.run_local_review_driver(pr_number=9)
                self.assertEqual(status, expected)

    def test_official_system_exit_becomes_a_protocol_failure(self) -> None:
        with (
            mock.patch.object(
                local_pipeline.official_review,
                "main",
                side_effect=SystemExit(7),
            ),
            mock.patch("sys.stderr", new_callable=io.StringIO),
        ):
            status = local_pipeline.run_local_review_driver(pr_number=9)
        self.assertEqual(status, EXIT_CODE_PROTOCOL_FAILURE)


class SizePreconditionTest(unittest.TestCase):
    """Only size-only refusals become shared rework input."""

    def test_reason_contains_exact_refusals_and_rework_guidance(self) -> None:
        with (
            mock.patch.object(
                local_pipeline,
                "resolve_repository_slug",
                return_value="owner/repository",
            ),
            mock.patch.object(
                local_pipeline,
                "fetch_check_runs",
                return_value=[],
            ),
            mock.patch.object(
                local_pipeline,
                "run_git",
                side_effect=["a" * 40, ""],
            ),
            mock.patch.object(
                local_pipeline.review_driver,
                "review_preconditions_refusal",
                return_value=None,
            ),
            mock.patch.object(
                local_pipeline.probe,
                "list_commits",
                return_value=["a" * 40],
            ),
            mock.patch.object(
                local_pipeline.review_driver,
                "commit_size_refusal",
                return_value="commit too large",
            ),
            mock.patch.object(
                local_pipeline.review_driver,
                "walk_size_refusal",
                return_value="walk too large",
            ),
        ):
            reason = local_pipeline.size_precondition_reason(
                pr_number=9,
                pull_request=raw_pull_request(),
            )
        self.assertIsNotNone(reason)
        assert reason is not None
        self.assertIn("commit too large", reason)
        self.assertIn("walk too large", reason)
        self.assertIn("re-carve from the merge-base", reason)
        self.assertIn("--force-with-lease", reason)

    def test_another_precondition_precludes_size_rework(self) -> None:
        with (
            mock.patch.object(
                local_pipeline,
                "resolve_repository_slug",
                return_value="owner/repository",
            ),
            mock.patch.object(
                local_pipeline,
                "fetch_check_runs",
                return_value=[],
            ),
            mock.patch.object(
                local_pipeline,
                "run_git",
                side_effect=["a" * 40, ""],
            ),
            mock.patch.object(
                local_pipeline.review_driver,
                "review_preconditions_refusal",
                return_value="head mismatch",
            ),
            mock.patch.object(local_pipeline.probe, "list_commits") as list_commits,
        ):
            reason = local_pipeline.size_precondition_reason(
                pr_number=9,
                pull_request=raw_pull_request(),
            )
        self.assertIsNone(reason)
        list_commits.assert_not_called()

    def test_no_size_refusal_returns_none(self) -> None:
        with (
            mock.patch.object(
                local_pipeline,
                "resolve_repository_slug",
                return_value="owner/repository",
            ),
            mock.patch.object(
                local_pipeline,
                "fetch_check_runs",
                return_value=[],
            ),
            mock.patch.object(
                local_pipeline,
                "run_git",
                side_effect=["a" * 40, ""],
            ),
            mock.patch.object(
                local_pipeline.review_driver,
                "review_preconditions_refusal",
                return_value=None,
            ),
            mock.patch.object(
                local_pipeline.probe,
                "list_commits",
                return_value=[],
            ),
            mock.patch.object(
                local_pipeline.review_driver,
                "commit_size_refusal",
                return_value=None,
            ),
            mock.patch.object(
                local_pipeline.review_driver,
                "walk_size_refusal",
                return_value=None,
            ),
        ):
            reason = local_pipeline.size_precondition_reason(
                pr_number=9,
                pull_request=raw_pull_request(),
            )
        self.assertIsNone(reason)


class ReworkPromptTest(unittest.TestCase):
    """Rework receives non-green local records bound to its exact head."""

    def test_prompt_appends_only_non_green_records_for_the_head(self) -> None:
        head_sha = "a" * 40
        with tempfile.TemporaryDirectory() as temporary_directory:
            records = Path(temporary_directory)
            semantic = {
                "pr": 9,
                "pass": "semantic",
                "head_sha": head_sha,
                "verdict": "findings",
                "findings": [
                    {
                        "file": "tools/fixture.py",
                        "line": 1,
                        "rule": "fixture rule",
                        "evidence": "counterexample",
                    }
                ],
            }
            experimental = {
                "pr": 9,
                "pass": "experimental",
                "head_sha": head_sha,
                "verdict": "green",
                "findings": [],
            }
            (records / f"9-semantic-{head_sha}.json").write_text(
                json.dumps(semantic), encoding="utf-8"
            )
            (records / f"9-experimental-{head_sha}.json").write_text(
                json.dumps(experimental), encoding="utf-8"
            )
            with (
                mock.patch.object(review_passes, "RECORDS_DIRECTORY", records),
                mock.patch.object(
                    local_pipeline,
                    "ORIGINAL_BUILD_REWORK_PROMPT",
                    return_value="base prompt",
                ),
            ):
                prompt = local_pipeline.build_rework_prompt_with_pass_records(
                    template_text="template",
                    pull_request={"head": {"sha": head_sha}},
                    pr_number=9,
                )
        self.assertIn("base prompt", prompt)
        self.assertIn("Instance-local pass findings", prompt)
        self.assertIn("semantic", prompt)
        self.assertIn("counterexample", prompt)
        self.assertNotIn("experimental", prompt)

    def test_prompt_refuses_a_record_for_another_head(self) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            records = Path(temporary_directory)
            head_sha = "a" * 40
            record = {
                "pr": 9,
                "pass": "semantic",
                "head_sha": "b" * 40,
                "verdict": "findings",
                "findings": [],
            }
            (records / f"9-semantic-{head_sha}.json").write_text(
                json.dumps(record), encoding="utf-8"
            )
            with (
                mock.patch.object(review_passes, "RECORDS_DIRECTORY", records),
                mock.patch.object(
                    local_pipeline,
                    "ORIGINAL_BUILD_REWORK_PROMPT",
                    return_value="base prompt",
                ),
                self.assertRaises(review_passes.RunnerError),
            ):
                local_pipeline.build_rework_prompt_with_pass_records(
                    template_text="template",
                    pull_request={"head": {"sha": head_sha}},
                    pr_number=9,
                )


class PipelineWiringTest(unittest.TestCase):
    """The Make target and shared driver use the local call boundaries."""

    def test_make_target_invokes_the_local_pipeline(self) -> None:
        makefile = (Path(__file__).resolve().parents[3] / "Makefile").read_text(
            encoding="utf-8"
        )
        self.assertIn(
            "pipeline: ## Run pull request PR=N to landed with local review passes "
            "and guards (ADR-0025).\n"
            "\t$(UV) run python tools/review_passes/src/local_pipeline.py "
            "--pr-number $(PR)",
            makefile,
        )

    def test_merge_boundary_uses_the_local_guard(self) -> None:
        with mock.patch.object(
            review_passes, "merge_pull_request", return_value=0
        ) as merge:
            status = local_pipeline.run_local_merge_driver(pr_number=9)
        self.assertEqual(status, 0)
        merge.assert_called_once_with(number=9)

    def test_merge_system_exit_becomes_a_protocol_failure(self) -> None:
        with (
            mock.patch.object(
                review_passes,
                "merge_pull_request",
                side_effect=SystemExit(7),
            ),
            mock.patch("sys.stderr", new_callable=io.StringIO),
        ):
            status = local_pipeline.run_local_merge_driver(pr_number=9)
        self.assertEqual(status, EXIT_CODE_PROTOCOL_FAILURE)

    def test_main_installs_and_restores_every_wrapper(self) -> None:
        original_review = driver.run_review_driver
        original_merge = driver.run_merge_driver
        original_prompt = driver.build_rework_prompt

        def fake_run(*, arguments: argparse.Namespace) -> int:
            self.assertEqual(arguments.pr_number, 9)
            self.assertEqual(arguments.heartbeat, 0)
            self.assertIs(
                driver.run_review_driver, local_pipeline.run_local_review_driver
            )
            self.assertIs(
                driver.run_merge_driver, local_pipeline.run_local_merge_driver
            )
            self.assertIs(
                driver.build_rework_prompt,
                local_pipeline.build_rework_prompt_with_pass_records,
            )
            return 0

        with mock.patch.object(driver, "run", side_effect=fake_run):
            status = local_pipeline.main(
                arguments=["--pr-number", "9", "--heartbeat", "0"]
            )
        self.assertEqual(status, 0)
        self.assertIs(driver.run_review_driver, original_review)
        self.assertIs(driver.run_merge_driver, original_merge)
        self.assertIs(driver.build_rework_prompt, original_prompt)
        self.assertEqual(local_pipeline.SIZE_REWORK_REASON, "")

    def test_main_restores_wrappers_after_a_local_error(self) -> None:
        original_review = driver.run_review_driver
        original_merge = driver.run_merge_driver
        original_prompt = driver.build_rework_prompt
        with (
            mock.patch.object(
                driver,
                "run",
                side_effect=review_passes.RunnerError("fixture failure"),
            ),
            mock.patch("sys.stderr", new_callable=io.StringIO),
        ):
            status = local_pipeline.main(
                arguments=["--pr-number", "9", "--heartbeat", "0"]
            )
        self.assertEqual(status, EXIT_CODE_PROTOCOL_FAILURE)
        self.assertIs(driver.run_review_driver, original_review)
        self.assertIs(driver.run_merge_driver, original_merge)
        self.assertIs(driver.build_rework_prompt, original_prompt)
        self.assertEqual(local_pipeline.SIZE_REWORK_REASON, "")


if __name__ == "__main__":
    unittest.main()
