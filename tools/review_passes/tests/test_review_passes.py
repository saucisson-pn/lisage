"""Tests of the review-pass runner (stdlib unittest).

The pure decision functions are tested directly: verdict parsing
(fail-closed on every malformed or contradictory shape), pass
applicability, bot-author detection, prompt assembly, and the
merge-gate record evaluation (including record identity checks). The
external `vibe` session launch is not exercised here - it is
demonstrated live on the amendments pull request, with its record
under `.review/passes/`.
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from types import ModuleType
from typing import cast
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from tools.review_passes.src.review_passes import (
    EXIT_GREEN,
    EXIT_INCONCLUSIVE,
    ClosingIssue,
    FetchPullRequest,
    PullRequest,
    RunnerError,
    applicable_passes,
    bot_pull_request_reason,
    build_bundle,
    build_prompt,
    closing_issue_numbers,
    diff_file_names,
    diff_sha256,
    evaluate_records,
    frozen_diff,
    git_output_bytes,
    load_closing_issues,
    merge_pull_request,
    parse_verdict,
    run_command,
    run_pass,
    snapshot_head,
    specification_json,
    specification_sha256,
    verify_merge_identity,
    verify_snapshot,
    write_record,
)


def fetch_from_driver(
    *, driver: ModuleType, repository_slug: str, pull_request_number: int
) -> dict[str, object]:
    """Call the pinned runtime reexport through its typed protocol."""
    fetch = cast(
        FetchPullRequest,
        getattr(driver, "fetch_pull_request"),  # noqa: B009
    )
    return fetch(
        repository_slug=repository_slug,
        pull_request_number=pull_request_number,
    )


FIXTURE_DIFF = "diff --git a/fixture.txt b/fixture.txt\n"
FIXTURE_DIFF_SHA256 = hashlib.sha256(FIXTURE_DIFF.encode("utf-8")).hexdigest()


def one_line_diff(
    *,
    path: str,
    old_line: str,
    new_line: str,
    context_before: tuple[str, ...] = (),
    context_after: tuple[str, ...] = (),
) -> str:
    """Build one valid unified-diff file segment for mechanical-payload tests."""
    old_count = len(context_before) + 1 + len(context_after)
    new_count = old_count
    lines = [
        f"diff --git a/{path} b/{path}",
        f"index {'1' * 40}..{'2' * 40}",
        f"--- a/{path}",
        f"+++ b/{path}",
        f"@@ -1,{old_count} +1,{new_count} @@",
        *(f" {line}" for line in context_before),
        f"-{old_line}",
        f"+{new_line}",
        *(f" {line}" for line in context_after),
    ]
    return "\n".join(lines) + "\n"


def make_pull_request(
    *, head_sha: str = "a" * 40, base_sha: str = "b" * 40
) -> PullRequest:
    """Build a fixture pull request identity."""
    return PullRequest(
        number=7,
        title="Fixture pull request",
        body="## Summary\n\nFixture body with acceptance criteria.\n",
        author_login="developer",
        head_ref="feat/fixture",
        head_sha=head_sha,
        base_sha=base_sha,
        commit_messages=("feat: one idea", "fix: another idea"),
        closing_issues=(
            ClosingIssue(
                number=1,
                title="Fixture issue",
                body="Independent acceptance criterion.",
                state="OPEN",
            ),
        ),
    )


def verdict_block(*, verdict: str, findings: list[dict[str, object]]) -> str:
    """Render one verdict block as a pass session would emit it."""
    payload = json.dumps({"verdict": verdict, "findings": findings})
    return f"Some prose before.\n```json\n{payload}\n```\n"


class ParseVerdictTest(unittest.TestCase):
    """The verdict parser fails closed on every malformed shape."""

    def test_parses_a_green_verdict(self) -> None:
        verdict, findings = parse_verdict(
            output_text=verdict_block(verdict="green", findings=[])
        )
        self.assertEqual(verdict, "green")
        self.assertEqual(findings, [])

    def test_parses_a_findings_verdict(self) -> None:
        finding = {"file": "docs/x.md", "line": 3, "rule": "R8", "evidence": "..."}
        verdict, findings = parse_verdict(
            output_text=verdict_block(verdict="findings", findings=[finding])
        )
        self.assertEqual(verdict, "findings")
        self.assertEqual(findings, [finding])

    def test_inconclusive_when_no_block_exists(self) -> None:
        verdict, _ = parse_verdict(output_text="just prose, no block")
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_the_block_is_malformed_json(self) -> None:
        verdict, _ = parse_verdict(output_text="```json\n{not json}\n```\n")
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_any_json_fence_is_malformed(self) -> None:
        output = verdict_block(verdict="green", findings=[])
        output += "```json\nnot json\n```\n"
        verdict, _ = parse_verdict(output_text=output)
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_a_json_fence_is_unclosed(self) -> None:
        output = verdict_block(verdict="green", findings=[])
        output += '```json\n{"verdict": "green", "findings": []}\n'
        verdict, _ = parse_verdict(output_text=output)
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_a_json_fence_is_not_an_object(self) -> None:
        verdict, _ = parse_verdict(output_text="```json\n[]\n```\n")
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_the_verdict_value_is_unknown(self) -> None:
        verdict, _ = parse_verdict(
            output_text=verdict_block(verdict="approved", findings=[])
        )
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_findings_is_not_a_list(self) -> None:
        payload = json.dumps({"verdict": "green", "findings": "none"})
        verdict, _ = parse_verdict(output_text=f"```json\n{payload}\n```\n")
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_green_carries_findings(self) -> None:
        # A green verdict with a non-empty findings list violates the
        # output contract: fail closed, never green.
        verdict, _ = parse_verdict(
            output_text=verdict_block(
                verdict="green", findings=[{"file": "a", "line": 1}]
            )
        )
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_blocks_contradict(self) -> None:
        output = verdict_block(verdict="findings", findings=[{"file": "a"}])
        output += verdict_block(verdict="green", findings=[])
        verdict, _ = parse_verdict(output_text=output)
        self.assertEqual(verdict, "inconclusive")

    def test_json_info_string_fences_count_toward_contradictions(self) -> None:
        finding = {"file": "a", "line": 1, "rule": "R8", "evidence": "earlier"}
        earlier = (
            "```json title='earlier'\n"
            + json.dumps({"verdict": "findings", "findings": [finding]})
            + "\n```\n"
        )
        verdict, _ = parse_verdict(
            output_text=earlier + verdict_block(verdict="green", findings=[])
        )
        self.assertEqual(verdict, "inconclusive")
        green = (
            "```json title='only'\n"
            + json.dumps({"verdict": "green", "findings": []})
            + "\n```\n"
        )
        verdict, findings = parse_verdict(output_text=green)
        self.assertEqual(verdict, "green")
        self.assertEqual(findings, [])

    def test_inconclusive_when_backtick_info_string_contains_a_backtick(self) -> None:
        payload = json.dumps({"verdict": "green", "findings": []})
        malformed = f"```json `\n{payload}\n```\n"
        for output in (
            malformed,
            malformed + verdict_block(verdict="green", findings=[]),
        ):
            with self.subTest(output=output):
                verdict, _ = parse_verdict(output_text=output)
                self.assertEqual(verdict, "inconclusive")

    def test_tilde_info_string_may_contain_a_backtick(self) -> None:
        payload = json.dumps({"verdict": "green", "findings": []})
        output = f"~~~json title=`approved`\n{payload}\n~~~\n"
        verdict, findings = parse_verdict(output_text=output)
        self.assertEqual(verdict, "green")
        self.assertEqual(findings, [])

    def test_inconclusive_when_one_block_is_malformed(self) -> None:
        output = verdict_block(verdict="green", findings=[])
        output += "```json\n{not json}\n```\n"
        verdict, _ = parse_verdict(output_text=output)
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_multiple_findings_blocks_appear(self) -> None:
        first = {"file": "a", "line": 1, "rule": "R8", "evidence": "first"}
        second = {"file": "b", "line": 2, "rule": "R8", "evidence": "second"}
        output = verdict_block(verdict="findings", findings=[first])
        output += verdict_block(verdict="findings", findings=[second])
        verdict, _ = parse_verdict(output_text=output)
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_multiple_green_blocks_appear(self) -> None:
        output = verdict_block(verdict="green", findings=[])
        output += verdict_block(verdict="green", findings=[])
        verdict, _ = parse_verdict(output_text=output)
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_content_follows_the_final_block(self) -> None:
        output = verdict_block(verdict="green", findings=[]) + "trailing prose\n"
        verdict, _ = parse_verdict(output_text=output)
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_json_contains_duplicate_keys(self) -> None:
        output = (
            '```json\n{"verdict":"findings","verdict":"green",'
            '"findings":[{"file":"a"}],"findings":[]}\n```\n'
        )
        verdict, _ = parse_verdict(output_text=output)
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_a_tilde_fence_contradicts_the_backtick_fence(
        self,
    ) -> None:
        finding = {"file": "a", "line": 1, "rule": "R8", "evidence": "tilde"}
        payload = json.dumps({"verdict": "findings", "findings": [finding]})
        output = f"~~~json\n{payload}\n~~~\n"
        output += verdict_block(verdict="green", findings=[])
        verdict, _ = parse_verdict(output_text=output)
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_json_contains_non_finite_numbers(self) -> None:
        for constant in ("NaN", "Infinity", "-Infinity"):
            with self.subTest(constant=constant):
                output = (
                    '```json\n{"verdict":"green","findings":[],'
                    f'"extra":{constant}}}\n```\n'
                )
                verdict, _ = parse_verdict(output_text=output)
                self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_the_verdict_has_unknown_keys(self) -> None:
        output = '```json\n{"verdict":"green","findings":[],"extra":0}\n```\n'
        verdict, _ = parse_verdict(output_text=output)
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_findings_verdict_has_no_findings(self) -> None:
        verdict, _ = parse_verdict(
            output_text=verdict_block(verdict="findings", findings=[])
        )
        self.assertEqual(verdict, "inconclusive")


class ClosingDirectiveTest(unittest.TestCase):
    """Every GitHub closing keyword and multiple directives are loaded."""

    def test_extracts_all_keywords_case_insensitively_without_duplicates(self) -> None:
        body = (
            "Closes #1, closes #2\n"
            "Fixes #3 and FIXED #4\n"
            "Resolves #5; resolved #6\n"
            "Close #7 and closed #8\n"
            "fix #9 and resolve #10\n"
            "Closes #1 again\n"
        )
        self.assertEqual(
            closing_issue_numbers(body=body), (1, 2, 3, 4, 5, 6, 7, 8, 9, 10)
        )

    def test_extracts_comma_and_and_lists_from_one_directive(self) -> None:
        body = "Closes #1, #2 and #3\nFixes #4, #5\nResolves #6 & #7\nSee #8\n"
        self.assertEqual(closing_issue_numbers(body=body), (1, 2, 3, 4, 5, 6, 7))

    def test_extracts_an_oxford_comma_list_from_one_directive(self) -> None:
        self.assertEqual(
            closing_issue_numbers(body="Closes #1, #2, and #3\n"), (1, 2, 3)
        )

    def test_extracts_only_qualified_references_for_this_repository(self) -> None:
        body = "Closes saucisson-pn/lisage#1, other/project#2 and #3\n"
        self.assertEqual(closing_issue_numbers(body=body), (1, 3))

    def test_loads_a_qualified_local_closing_issue(self) -> None:
        payload = json.dumps(
            {"number": 1, "title": "Fixture", "body": "Criterion", "state": "OPEN"}
        )
        with mock.patch(
            "tools.review_passes.src.review_passes.run_command", return_value=payload
        ) as run:
            issues = load_closing_issues(body="Closes saucisson-pn/lisage#1\n")
        self.assertEqual([issue.number for issue in issues], [1])
        self.assertEqual(run.call_args.kwargs["arguments"][3], "1")

    def test_ignores_near_miss_words_and_non_directive_references(self) -> None:
        body = "Encloses #1\nSee #2\nCloses#3\nCloses issue #4\n"
        self.assertEqual(closing_issue_numbers(body=body), ())


class ApplicablePassesTest(unittest.TestCase):
    """Applicability: semantic always, experimental on experimental claims."""

    def test_semantic_applies_to_every_diff(self) -> None:
        self.assertEqual(applicable_passes(file_names=[]), ["semantic"])
        self.assertEqual(applicable_passes(file_names=["src/kernel.rs"]), ["semantic"])

    def test_experimental_applies_to_witness_and_matrix_paths(self) -> None:
        for name in (
            "docs/witnesses.md",
            "docs/wsl2-runbook.md",
            "docs/coverage/reduction-matrix.md",
            "tools/fetch_witnesses.py",
            "tools/memory_runner.py",
            "benchmarks/run.py",
        ):
            self.assertEqual(
                applicable_passes(file_names=[name]),
                ["semantic", "experimental"],
                name,
            )

    def test_experimental_applies_to_name_substrings(self) -> None:
        for name in ("notes/benchmark-plan.md", "docs/memory-budget.md"):
            self.assertEqual(
                applicable_passes(file_names=[name]),
                ["semantic", "experimental"],
                name,
            )

    def test_experimental_skips_plain_diffs(self) -> None:
        self.assertEqual(
            applicable_passes(file_names=["docs/protocol.md", "AGENTS.md"]),
            ["semantic"],
        )


class BotPullRequestTest(unittest.TestCase):
    """Identity and a mechanical lockfile/pin payload are both required."""

    def test_detects_dependabot_with_dependency_only_changes(self) -> None:
        reason = bot_pull_request_reason(
            author_login="dependabot[bot]",
            head_ref="dependabot/uv/daily/deps",
            file_names=["uv.lock"],
            diff_text=one_line_diff(
                path="uv.lock",
                old_line='version = "1.0.0"',
                new_line='version = "1.1.0"',
                context_before=("[[package]]", 'name = "fixture"'),
                context_after=('source = { registry = "https://pypi.org/simple" }',),
            ),
        )
        self.assertIsNotNone(reason)
        self.assertIn("Dependabot", reason or "")

    def test_requires_diff_inspection_for_a_mechanical_identity(self) -> None:
        self.assertIsNone(
            bot_pull_request_reason(
                author_login="dependabot[bot]",
                head_ref="dependabot/uv/daily/deps",
                file_names=["uv.lock"],
            )
        )

    def test_accepts_a_single_python_version_replacement(self) -> None:
        reason = bot_pull_request_reason(
            author_login="dependabot[bot]",
            head_ref="dependabot/uv/daily/python",
            file_names=[".python-version"],
            diff_text=one_line_diff(
                path=".python-version", old_line="3.14", new_line="3.15"
            ),
        )
        self.assertIsNotNone(reason)

    def test_rejects_dependabot_deleting_a_mechanical_path(self) -> None:
        deleted = (
            "diff --git a/.python-version b/.python-version\n"
            "deleted file mode 100644\n"
            f"index {'1' * 40}..{'0' * 40}\n"
            "--- a/.python-version\n"
            "+++ /dev/null\n"
            "@@ -1 +0,0 @@\n"
            "-3.15\n"
        )
        self.assertIsNone(
            bot_pull_request_reason(
                author_login="dependabot[bot]",
                head_ref="dependabot/uv/daily/python",
                file_names=[".python-version"],
                diff_text=deleted,
            )
        )

    def test_rejects_arbitrary_content_inside_a_lockfile(self) -> None:
        self.assertIsNone(
            bot_pull_request_reason(
                author_login="dependabot[bot]",
                head_ref="dependabot/uv/daily/deps",
                file_names=["uv.lock"],
                diff_text=one_line_diff(
                    path="uv.lock",
                    old_line='version = "1.0.0"',
                    new_line='payload = "not mechanical"',
                    context_before=("[[package]]", 'name = "fixture"'),
                ),
            )
        )

    def test_rejects_binary_payloads_and_mode_changes(self) -> None:
        for diff_text in (
            "diff --git a/uv.lock b/uv.lock\nGIT binary patch\n",
            "diff --git a/uv.lock b/uv.lock\nold mode 100644\nnew mode 100755\n",
        ):
            with self.subTest(diff_text=diff_text):
                self.assertIsNone(
                    bot_pull_request_reason(
                        author_login="dependabot[bot]",
                        head_ref="dependabot/uv/daily/deps",
                        file_names=["uv.lock"],
                        diff_text=diff_text,
                    )
                )

    def test_rejects_dependabot_build_configuration_without_diff_inspection(
        self,
    ) -> None:
        self.assertIsNone(
            bot_pull_request_reason(
                author_login="dependabot[bot]",
                head_ref="dependabot/uv/daily/build",
                file_names=["pyproject.toml"],
            )
        )

    def test_rejects_dependabot_with_a_code_payload(self) -> None:
        self.assertIsNone(
            bot_pull_request_reason(
                author_login="dependabot[bot]",
                head_ref="dependabot/uv/daily/deps",
                file_names=["uv.lock", "tools/product.py"],
            )
        )

    def test_detects_every_gabarit_prefix_with_a_mechanical_payload(self) -> None:
        for head_ref in ("gabarit/sync", "gabarit-sync/update", "sync/gabarit/v2"):
            with self.subTest(head_ref=head_ref):
                reason = bot_pull_request_reason(
                    author_login="saucisson",
                    head_ref=head_ref,
                    file_names=[
                        "platform-lock.txt",
                        "tools/witnesses-manifest.txt",
                    ],
                    diff_text=(
                        one_line_diff(
                            path="platform-lock.txt",
                            old_line=f"pin: {'0' * 40}",
                            new_line=f"pin: {'1' * 40}",
                        )
                        + one_line_diff(
                            path="tools/witnesses-manifest.txt",
                            old_line=(
                                "libsdd https://github.com/ahamez/libsdd " + "0" * 40
                            ),
                            new_line=(
                                "libsdd https://github.com/ahamez/libsdd " + "1" * 40
                            ),
                        )
                    ),
                )
                self.assertIsNotNone(reason)
                self.assertIn("pin/lock", reason or "")

    def test_rejects_a_gabarit_prefix_with_a_code_payload(self) -> None:
        self.assertIsNone(
            bot_pull_request_reason(
                author_login="saucisson",
                head_ref="gabarit-sync/update",
                file_names=["gates.yaml", "tools/product.py"],
            )
        )

    def test_rejects_quality_policy_and_unsanctioned_gabarit_authors(self) -> None:
        for author_login, file_names in (
            ("saucisson", ["gates.yaml"]),
            ("saucisson", ["pyproject.toml"]),
            ("github-actions[bot]", ["platform-lock.txt"]),
            ("another-human", ["platform-lock.txt"]),
        ):
            with self.subTest(author_login=author_login, file_names=file_names):
                self.assertIsNone(
                    bot_pull_request_reason(
                        author_login=author_login,
                        head_ref="gabarit-sync/update",
                        file_names=file_names,
                    )
                )

    def test_rejects_dependabot_outside_its_branch_namespace(self) -> None:
        self.assertIsNone(
            bot_pull_request_reason(
                author_login="dependabot[bot]",
                head_ref="feat/not-dependabot",
                file_names=["uv.lock"],
            )
        )

    def test_rejects_unsanctioned_identities_and_empty_payloads(self) -> None:
        for author_login, head_ref, file_names in (
            ("github-actions[bot]", "feat/ci", ["uv.lock"]),
            ("notdependabot", "feat/product", ["uv.lock"]),
            ("saucisson", "feat/product", ["uv.lock"]),
            ("", "", ["uv.lock"]),
            ("dependabot[bot]", "dependabot/uv/daily/deps", []),
            ("saucisson", "gabarit-sync/update", []),
        ):
            with self.subTest(author_login=author_login, head_ref=head_ref):
                self.assertIsNone(
                    bot_pull_request_reason(
                        author_login=author_login,
                        head_ref=head_ref,
                        file_names=file_names,
                    )
                )


class BuildPromptTest(unittest.TestCase):
    """The session prompt carries the frozen manifest."""

    def test_manifest_is_appended_to_the_prompt(self) -> None:
        pull_request = make_pull_request()
        prompt = build_prompt(
            prompt_text="# Semantic review pass\n",
            pull_request=pull_request,
            pass_name="semantic",
            diff_sha256=FIXTURE_DIFF_SHA256,
        )
        self.assertTrue(prompt.startswith("# Semantic review pass\n"))
        self.assertIn("#7", prompt)
        self.assertIn("a" * 40, prompt)
        self.assertIn("b" * 40, prompt)
        self.assertIn(FIXTURE_DIFF_SHA256, prompt)
        self.assertIn("Pass: semantic", prompt)
        self.assertIn(specification_sha256(pull_request=pull_request), prompt)
        self.assertIn("pr-body.md", prompt)
        self.assertIn("specification.json", prompt)
        self.assertIn("repo/", prompt)


class SpecificationTest(unittest.TestCase):
    """The frozen specification includes independent issue criteria."""

    def test_specification_contains_the_full_closing_issue_body(self) -> None:
        payload = specification_json(pull_request=make_pull_request())
        self.assertIn("Independent acceptance criterion.", payload)
        self.assertIn("Fixture body with acceptance criteria.", payload)


class SnapshotTest(unittest.TestCase):
    """The frozen snapshot contains every head path, even export-ignore ones."""

    def test_snapshot_ignores_export_ignore_and_verifies_the_file_set(self) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            root = Path(temporary_directory)
            repository = root / "repository"
            repository.mkdir()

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
            (repository / ".gitattributes").write_text(
                "tools/review_passes/tests/test_review_passes.py export-ignore\n",
                encoding="utf-8",
            )
            test_path = repository / "tools/review_passes/tests/test_review_passes.py"
            test_path.parent.mkdir(parents=True)
            test_path.write_text("required test evidence\n", encoding="utf-8")
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "fixture"])
            head_sha = run_git(arguments=["rev-parse", "HEAD"])
            snapshot = root / "snapshot"
            snapshot_head(
                repository_root=repository,
                head_sha=head_sha,
                snapshot=snapshot,
            )
            self.assertEqual(
                (
                    snapshot / "tools/review_passes/tests/test_review_passes.py"
                ).read_text(encoding="utf-8"),
                "required test evidence\n",
            )
            verify_snapshot(
                repository_root=repository, head_sha=head_sha, snapshot=snapshot
            )
            test_path = snapshot / "tools/review_passes/tests/test_review_passes.py"
            test_path.write_text("tampered\n", encoding="utf-8")
            with self.assertRaises(RunnerError):
                verify_snapshot(
                    repository_root=repository, head_sha=head_sha, snapshot=snapshot
                )

    def test_snapshot_rejects_a_symlinked_prompt_without_reading_its_target(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            root = Path(temporary_directory)
            repository = root / "repository"
            repository.mkdir()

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
            external = root / "external-prompt.md"
            external.write_text("mutable external content\n", encoding="utf-8")
            prompt = repository / ".vibe" / "prompts" / "semantic-review.md"
            prompt.parent.mkdir(parents=True)
            prompt.symlink_to(external)
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "symlinked prompt"])
            head_sha = run_git(arguments=["rev-parse", "HEAD"])
            snapshot = root / "snapshot"
            with self.assertRaisesRegex(RunnerError, "symbolic links"):
                snapshot_head(
                    repository_root=repository,
                    head_sha=head_sha,
                    snapshot=snapshot,
                )
            self.assertFalse(
                (snapshot / ".vibe" / "prompts" / "semantic-review.md").exists()
            )


class FrozenDiffTest(unittest.TestCase):
    """Diff bytes do not depend on caller Git configuration."""

    def test_command_output_preserves_arbitrary_bytes_and_newlines(self) -> None:
        payload = b"first\r\nsecond\rthird\n\xff"
        output = run_command(
            arguments=[
                sys.executable,
                "-c",
                f"import os; os.write(1, {payload!r})",
            ]
        )
        self.assertEqual(git_output_bytes(text=output), payload)

    def test_rename_with_edits_is_identical_under_opposite_configs(self) -> None:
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
            (repository / "old.txt").write_text("one\ntwo\n", encoding="utf-8")
            run_git(arguments=["add", "old.txt"])
            run_git(arguments=["commit", "-m", "base"])
            base_sha = run_git(arguments=["rev-parse", "HEAD"])
            run_git(arguments=["mv", "old.txt", "new.txt"])
            (repository / "new.txt").write_text(
                "one\nchanged\nthree\n", encoding="utf-8"
            )
            run_git(arguments=["add", "new.txt"])
            run_git(arguments=["commit", "-m", "head"])
            head_sha = run_git(arguments=["rev-parse", "HEAD"])
            outputs: list[str] = []
            for renames in ("true", "false"):
                with mock.patch.dict(
                    os.environ,
                    {
                        "GIT_CONFIG_COUNT": "1",
                        "GIT_CONFIG_KEY_0": "diff.renames",
                        "GIT_CONFIG_VALUE_0": renames,
                    },
                ):
                    outputs.append(
                        frozen_diff(
                            repository_root=repository,
                            base_sha=base_sha,
                            head_sha=head_sha,
                        )
                    )
            self.assertEqual(outputs[0], outputs[1])
            self.assertNotIn("rename from", outputs[0])
            self.assertIn("deleted file mode", outputs[0])
            self.assertIn("new file mode", outputs[0])

    def test_local_config_and_non_ascii_names_cannot_change_the_frozen_diff(
        self,
    ) -> None:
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
            non_ascii_name = "docs/coverage/\u00e9.md"
            path = repository / non_ascii_name
            path.parent.mkdir(parents=True)
            path.write_text("one\ntwo\nthree\nfour\n", encoding="utf-8")
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "base"])
            base_sha = run_git(arguments=["rev-parse", "HEAD"])
            path.write_text("one\nchanged\nthree\nfour\nfive\n", encoding="utf-8")
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "head"])
            head_sha = run_git(arguments=["rev-parse", "HEAD"])
            outputs: list[str] = []
            name_outputs: list[str] = []
            for quote_path, algorithm, context in (
                ("true", "patience", "0"),
                ("false", "histogram", "7"),
            ):
                run_git(arguments=["config", "core.quotePath", quote_path])
                run_git(arguments=["config", "diff.algorithm", algorithm])
                run_git(arguments=["config", "diff.context", context])
                outputs.append(
                    frozen_diff(
                        repository_root=repository,
                        base_sha=base_sha,
                        head_sha=head_sha,
                    )
                )
                name_outputs.append(
                    frozen_diff(
                        repository_root=repository,
                        base_sha=base_sha,
                        head_sha=head_sha,
                        name_only=True,
                    )
                )
            self.assertEqual(outputs[0], outputs[1])
            self.assertEqual(name_outputs[0], name_outputs[1])
            self.assertEqual(name_outputs[0], non_ascii_name + "\0")
            with mock.patch(
                "tools.review_passes.src.review_passes.local_diff",
                return_value=name_outputs[0],
            ):
                names = diff_file_names(pull_request=make_pull_request())
            self.assertEqual(names, [non_ascii_name])
            self.assertEqual(
                applicable_passes(file_names=names),
                ["semantic", "experimental"],
            )

    def test_local_inter_hunk_context_cannot_fuse_frozen_hunks(self) -> None:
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
            path = repository / "lines.txt"
            original_lines = [f"line {number}\n" for number in range(80)]
            path.write_text("".join(original_lines), encoding="utf-8")
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "base"])
            base_sha = run_git(arguments=["rev-parse", "HEAD"])
            changed_lines = original_lines.copy()
            changed_lines[5] = "first change\n"
            changed_lines[25] = "second change\n"
            path.write_text("".join(changed_lines), encoding="utf-8")
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "head"])
            head_sha = run_git(arguments=["rev-parse", "HEAD"])
            outputs: list[str] = []
            for inter_hunk_context in ("0", "100"):
                run_git(
                    arguments=[
                        "config",
                        "diff.interHunkContext",
                        inter_hunk_context,
                    ]
                )
                outputs.append(
                    frozen_diff(
                        repository_root=repository,
                        base_sha=base_sha,
                        head_sha=head_sha,
                    )
                )
            self.assertEqual(outputs[0], outputs[1])
            self.assertEqual(outputs[0].count("@@ -"), 2)

    def test_info_and_worktree_attributes_cannot_change_the_frozen_diff(self) -> None:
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
            path = repository / "src" / "kernel.py"
            path.parent.mkdir()
            path.write_text("one\n", encoding="utf-8")
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "base"])
            base_sha = run_git(arguments=["rev-parse", "HEAD"])
            path.write_text("two\n", encoding="utf-8")
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "head"])
            head_sha = run_git(arguments=["rev-parse", "HEAD"])
            info_attributes = repository / ".git" / "info" / "attributes"
            worktree_attributes = repository / ".gitattributes"
            outputs: list[str] = []
            for pattern in ("src/kernel.py -diff\n", "* -diff\n"):
                info_attributes.write_text(pattern, encoding="utf-8")
                worktree_attributes.write_text(pattern, encoding="utf-8")
                outputs.append(
                    frozen_diff(
                        repository_root=repository,
                        base_sha=base_sha,
                        head_sha=head_sha,
                    )
                )
            self.assertEqual(outputs[0], outputs[1])
            self.assertIn("--- a/src/kernel.py", outputs[0])
            self.assertIn("+two", outputs[0])
            self.assertNotIn("Binary files", outputs[0])

    def test_non_utf8_blob_bytes_round_trip_through_diff_hash_and_bundle(self) -> None:
        with tempfile.TemporaryDirectory() as temporary_directory:
            root = Path(temporary_directory)
            repository = root / "repository"
            repository.mkdir()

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
            path = repository / "blob.bin"
            path.write_bytes(b"one\r\ntwo\rthree\n")
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "base"])
            base_sha = run_git(arguments=["rev-parse", "HEAD"])
            path.write_bytes(b"one\r\n\xff\rthree\n")
            run_git(arguments=["add", "."])
            run_git(arguments=["commit", "-m", "head"])
            head_sha = run_git(arguments=["rev-parse", "HEAD"])
            diff_text = frozen_diff(
                repository_root=repository, base_sha=base_sha, head_sha=head_sha
            )
            raw_diff = git_output_bytes(text=diff_text)
            self.assertIn(b"\xff", raw_diff)
            self.assertIn(b"\r\n", raw_diff)
            self.assertIn(b"\xff\rthree", raw_diff)
            pull_request = make_pull_request(head_sha=head_sha, base_sha=base_sha)
            with mock.patch(
                "tools.review_passes.src.review_passes.local_diff",
                return_value=diff_text,
            ):
                self.assertEqual(
                    diff_sha256(pull_request=pull_request),
                    hashlib.sha256(raw_diff).hexdigest(),
                )

            def fake_snapshot(*, snapshot: Path, **kwargs: object) -> None:
                del kwargs
                prompt = snapshot / ".vibe" / "prompts" / "semantic-review.md"
                prompt.parent.mkdir(parents=True)
                prompt.write_text("# Fixture review\n", encoding="utf-8")

            bundle = root / "bundle"
            with (
                mock.patch("tools.review_passes.src.review_passes.fetch_head_sha"),
                mock.patch("tools.review_passes.src.review_passes.ensure_object"),
                mock.patch(
                    "tools.review_passes.src.review_passes.snapshot_head",
                    side_effect=fake_snapshot,
                ),
                mock.patch(
                    "tools.review_passes.src.review_passes.local_diff",
                    return_value=diff_text,
                ),
            ):
                _, digest = build_bundle(
                    pull_request=pull_request,
                    pass_name="semantic",
                    bundle_directory=bundle,
                )
            self.assertEqual((bundle / "pr.diff").read_bytes(), raw_diff)
            self.assertEqual(digest, hashlib.sha256(raw_diff).hexdigest())


class EvaluateRecordsTest(unittest.TestCase):
    """The merge gate: every applicable pass green on the current head."""

    def setUp(self) -> None:
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary_directory.cleanup)
        root = Path(self.temporary_directory.name)
        self.records = root / "records"
        self.records.mkdir()
        self.repository = root / "repository"
        self.repository.mkdir()

        def run_git(*, arguments: list[str]) -> str:
            completed = subprocess.run(
                ["git", *arguments],
                cwd=self.repository,
                capture_output=True,
                text=True,
                check=True,
            )
            return completed.stdout.strip()

        run_git(arguments=["init", "-b", "main"])
        run_git(arguments=["config", "user.email", "tests@example.invalid"])
        run_git(arguments=["config", "user.name", "Tests"])
        prompts = self.repository / ".vibe" / "prompts"
        prompts.mkdir(parents=True)
        for pass_name in ("semantic", "experimental"):
            (prompts / f"{pass_name}-review.md").write_text(
                "# Fixture review\n", encoding="utf-8"
            )
        (self.repository / "fixture.txt").write_text("base\n", encoding="utf-8")
        run_git(arguments=["add", "."])
        run_git(arguments=["commit", "-m", "base"])
        self.base_sha = run_git(arguments=["rev-parse", "HEAD"])
        (self.repository / "fixture.txt").write_text("head\n", encoding="utf-8")
        run_git(arguments=["add", "fixture.txt"])
        run_git(arguments=["commit", "-m", "head"])
        self.head_sha = run_git(arguments=["rev-parse", "HEAD"])
        self.pull_request = replace(
            make_pull_request(head_sha=self.head_sha, base_sha=self.base_sha),
            commit_messages=("base", "head"),
        )

    def write_fixture_record(
        self,
        *,
        pass_name: str,
        verdict: str,
        pr_number: int = 7,
        record_pass: str | None = None,
        with_evidence: bool = True,
    ) -> None:
        pull_request = replace(
            self.pull_request, head_sha=self.head_sha, number=pr_number
        )
        bundle = self.records / f"bundle-{pass_name}-{pr_number}"
        if verdict == "green" and with_evidence:
            # A green record must bind to a session output: stdout with
            # the same verdict and an export with exit code 0.
            bundle.mkdir(parents=True, exist_ok=True)
            snapshot_head(
                repository_root=self.repository,
                head_sha=pull_request.head_sha,
                snapshot=bundle / "repo",
            )
            (bundle / "pr-body.md").write_text(pull_request.body, encoding="utf-8")
            (bundle / "commit-messages.txt").write_text(
                "\n".join(pull_request.commit_messages) + "\n", encoding="utf-8"
            )
            (bundle / "PROMPT.md").write_text(
                build_prompt(
                    prompt_text="# Fixture review\n",
                    pull_request=pull_request,
                    pass_name=pass_name,
                    diff_sha256=FIXTURE_DIFF_SHA256,
                ),
                encoding="utf-8",
            )
            (bundle / "pr.diff").write_text(FIXTURE_DIFF, encoding="utf-8")
            (bundle / "specification.json").write_text(
                specification_json(pull_request=pull_request), encoding="utf-8"
            )
            (bundle / "vibe-stdout.txt").write_text(
                verdict_block(verdict="green", findings=[]), encoding="utf-8"
            )
            (bundle / "out").mkdir(exist_ok=True)
            (bundle / "out" / "export.json").write_text(
                json.dumps({"exit_code": 0}), encoding="utf-8"
            )
        write_record(
            records_directory=self.records,
            pull_request=pull_request,
            pass_name=record_pass or pass_name,
            verdict=verdict,
            findings=[],
            bundle_directory=bundle,
            diff_sha256=FIXTURE_DIFF_SHA256,
        )

    def errors(
        self,
        *,
        file_names: list[str],
        pull_request: PullRequest | None = None,
        expected_diff_sha256: str = FIXTURE_DIFF_SHA256,
    ) -> list[str]:
        current = pull_request or self.pull_request
        return evaluate_records(
            records_directory=self.records,
            pull_request_number=7,
            head_sha=self.head_sha,
            base_sha=current.base_sha,
            file_names=file_names,
            expected_specification_sha256=specification_sha256(pull_request=current),
            expected_diff_sha256=expected_diff_sha256,
            pull_request=current,
            repository_root=self.repository,
        )

    def test_refuses_when_a_record_is_missing(self) -> None:
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("semantic", errors[0])

    def test_accepts_when_every_applicable_pass_is_green(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        self.assertEqual(self.errors(file_names=["src/kernel.rs"]), [])

    def test_refuses_a_findings_verdict(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="findings")
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("findings", errors[0])

    def test_refuses_an_inconclusive_verdict(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="inconclusive")
        self.assertEqual(len(self.errors(file_names=["src/kernel.rs"])), 1)

    def test_refuses_a_record_for_another_head(self) -> None:
        # A record file named for the current head but holding another
        # head inside (renamed or tampered) is refused on the content.
        self.write_fixture_record(pass_name="semantic", verdict="green")
        expected = self.records / f"7-semantic-{self.head_sha}.json"
        record = json.loads(expected.read_text(encoding="utf-8"))
        record["head_sha"] = "c" * 40
        expected.write_text(json.dumps(record), encoding="utf-8")
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("another head", errors[0])

    def test_refuses_a_record_for_another_base(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        changed = replace(self.pull_request, base_sha="c" * 40)
        errors = self.errors(file_names=["src/kernel.rs"], pull_request=changed)
        self.assertEqual(len(errors), 1)
        self.assertIn("another base", errors[0])

    def test_refuses_a_record_for_another_diff(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        errors = self.errors(
            file_names=["src/kernel.rs"], expected_diff_sha256="d" * 64
        )
        self.assertEqual(len(errors), 1)
        self.assertIn("another diff", errors[0])

    def test_refuses_a_green_record_with_a_tampered_bundle_diff(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        diff_path = self.records / "bundle-semantic-7" / "pr.diff"
        diff_path.write_text("tampered diff\n", encoding="utf-8")
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("session diff mismatch", errors[0])

    def test_refuses_a_record_with_mismatched_identity(self) -> None:
        # A file named for this PR and pass but holding another PR
        # number or pass name inside is refused on the content.
        expected = self.records / f"7-semantic-{self.head_sha}.json"
        self.write_fixture_record(pass_name="semantic", verdict="green", pr_number=999)
        forged = self.records / f"999-semantic-{self.head_sha}.json"
        forged.rename(expected)
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("identity mismatch", errors[0])
        self.write_fixture_record(
            pass_name="semantic", verdict="green", record_pass="experimental"
        )
        forged = self.records / f"7-experimental-{self.head_sha}.json"
        forged.rename(expected)
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("identity mismatch", errors[0])

    def test_refuses_an_unreadable_record(self) -> None:
        path = self.records / f"7-semantic-{self.head_sha}.json"
        path.write_text("{not json", encoding="utf-8")
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("unreadable", errors[0])

    def test_refuses_a_green_record_without_session_evidence(self) -> None:
        # A hand-written green record with no run behind it is refused.
        self.write_fixture_record(
            pass_name="semantic", verdict="green", with_evidence=False
        )
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("no session stdout", errors[0])

    def test_refuses_a_green_record_with_missing_frozen_inputs(self) -> None:
        expectations = {
            "repo": "snapshot",
            "pr-body.md": "pull request body",
            "commit-messages.txt": "commit messages",
        }
        for artifact, expected_message in expectations.items():
            with self.subTest(artifact=artifact):
                self.write_fixture_record(pass_name="semantic", verdict="green")
                path = self.records / "bundle-semantic-7" / artifact
                if path.is_dir():
                    shutil.rmtree(path)
                else:
                    path.unlink()
                errors = self.errors(file_names=["src/kernel.rs"])
                self.assertEqual(len(errors), 1)
                self.assertIn(expected_message, errors[0])

    def test_refuses_a_green_record_whose_stdout_disagrees(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        bundle = self.records / "bundle-semantic-7"
        (bundle / "vibe-stdout.txt").write_text(
            verdict_block(verdict="findings", findings=[{"file": "a"}]),
            encoding="utf-8",
        )
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("does not match", errors[0])

    def test_refuses_a_green_record_without_session_export(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        bundle = self.records / "bundle-semantic-7"
        (bundle / "out" / "export.json").unlink()
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("green record without a session export", errors[0])

    def test_refuses_a_green_record_with_an_unreadable_session_export(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        bundle = self.records / "bundle-semantic-7"
        (bundle / "out" / "export.json").write_text("{not json", encoding="utf-8")
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("unreadable session export", errors[0])

    def test_refuses_a_green_record_with_a_failed_session_export(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        bundle = self.records / "bundle-semantic-7"
        (bundle / "out" / "export.json").write_text(
            json.dumps({"exit_code": 1}), encoding="utf-8"
        )
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("session export exit code", errors[0])

    def test_refuses_a_green_record_with_a_malformed_export_exit_code(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        export_path = self.records / "bundle-semantic-7" / "out" / "export.json"
        for value in (False, 0.0, None, "0"):
            with self.subTest(value=value):
                export_path.write_text(
                    json.dumps({"exit_code": value}), encoding="utf-8"
                )
                errors = self.errors(file_names=["src/kernel.rs"])
                self.assertEqual(len(errors), 1)
                self.assertIn("malformed session export exit code", errors[0])

    def test_refuses_a_green_record_with_duplicate_export_keys(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        export_path = self.records / "bundle-semantic-7" / "out" / "export.json"
        export_path.write_text('{"exit_code":1,"exit_code":0}', encoding="utf-8")
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("unreadable session export", errors[0])

    def test_refuses_a_green_record_from_another_session_manifest(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        prompt_path = self.records / "bundle-semantic-7" / "PROMPT.md"
        original = prompt_path.read_text(encoding="utf-8")
        replacements = (
            ("#7 -", "#8 -"),
            (self.head_sha, "c" * 40),
            (self.base_sha, "c" * 40),
            (FIXTURE_DIFF_SHA256, "d" * 64),
            ("Pass: semantic", "Pass: experimental"),
        )
        for old, new in replacements:
            with self.subTest(old=old):
                prompt_path.write_text(original.replace(old, new), encoding="utf-8")
                errors = self.errors(file_names=["src/kernel.rs"])
                self.assertEqual(len(errors), 1)
                self.assertIn("manifest", errors[0])

    def test_refuses_a_green_record_when_the_current_specification_changes(
        self,
    ) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        changed = replace(
            self.pull_request,
            body="Acceptance criterion removed.",
        )
        errors = self.errors(file_names=["src/kernel.rs"], pull_request=changed)
        self.assertEqual(len(errors), 1)
        self.assertIn("another specification", errors[0])

    def test_refuses_a_green_record_from_another_specification_bundle(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        specification_path = self.records / "bundle-semantic-7" / "specification.json"
        specification_path.write_text("{}\n", encoding="utf-8")
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("session specification mismatch", errors[0])

    def test_refuses_a_green_record_with_a_nonempty_findings_list(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        path = self.records / f"7-semantic-{self.head_sha}.json"
        record = json.loads(path.read_text(encoding="utf-8"))
        record["findings"] = [{"file": "a", "line": 1}]
        path.write_text(json.dumps(record), encoding="utf-8")
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("findings list is not empty", errors[0])

    def test_experimental_is_checked_only_when_applicable(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        # No experimental record: fine for a plain diff...
        self.assertEqual(self.errors(file_names=["src/kernel.rs"]), [])
        # ...but refused for a diff touching experimental claims.
        errors = self.errors(file_names=["docs/witnesses.md"])
        self.assertEqual(len(errors), 1)
        self.assertIn("experimental", errors[0])
        self.write_fixture_record(pass_name="experimental", verdict="green")
        self.assertEqual(self.errors(file_names=["docs/witnesses.md"]), [])


class RunPassTest(unittest.TestCase):
    """A session is green only after its own export proves exit zero."""

    def run_with_export(
        self, *, export_text: str | None, process_returncode: int = 0
    ) -> tuple[int, str]:
        with tempfile.TemporaryDirectory() as temporary_directory:
            root = Path(temporary_directory)
            pull_request = make_pull_request()

            def fake_build_bundle(
                *, bundle_directory: Path, **kwargs: object
            ) -> tuple[Path, str]:
                del kwargs
                bundle_directory.mkdir(parents=True)
                return bundle_directory / "PROMPT.md", FIXTURE_DIFF_SHA256

            with (
                mock.patch(
                    "tools.review_passes.src.review_passes.load_pull_request",
                    return_value=pull_request,
                ),
                mock.patch(
                    "tools.review_passes.src.review_passes.BUNDLES_DIRECTORY",
                    root / "bundles",
                ),
                mock.patch(
                    "tools.review_passes.src.review_passes.build_bundle",
                    side_effect=fake_build_bundle,
                ),
                mock.patch(
                    "tools.review_passes.src.review_passes.write_record",
                    return_value=root / "record",
                ) as write,
            ):
                bundle = root / "bundles" / f"7-semantic-{pull_request.head_sha[:12]}"

                def fake_run(
                    *arguments: object, **kwargs: object
                ) -> subprocess.CompletedProcess[str]:
                    del arguments, kwargs
                    if export_text is not None:
                        (bundle / "out").mkdir(exist_ok=True)
                        (bundle / "out" / "export.json").write_text(
                            export_text, encoding="utf-8"
                        )
                    return subprocess.CompletedProcess(
                        args=[],
                        returncode=process_returncode,
                        stdout=verdict_block(verdict="green", findings=[]),
                        stderr="",
                    )

                with mock.patch(
                    "tools.review_passes.src.review_passes.subprocess.run",
                    side_effect=fake_run,
                ):
                    exit_code = run_pass(number=7, pass_name="semantic")
                verdict = write.call_args.kwargs["verdict"]
                return exit_code, verdict

    def test_valid_zero_export_allows_a_green_verdict(self) -> None:
        exit_code, verdict = self.run_with_export(export_text='{"exit_code":0}')
        self.assertEqual(exit_code, EXIT_GREEN)
        self.assertEqual(verdict, "green")

    def test_missing_failed_or_malformed_export_is_immediately_inconclusive(
        self,
    ) -> None:
        for export_text in (None, '{"exit_code":1}', '{"exit_code":true}', "{bad"):
            with self.subTest(export_text=export_text):
                exit_code, verdict = self.run_with_export(export_text=export_text)
                self.assertEqual(exit_code, EXIT_INCONCLUSIVE)
                self.assertEqual(verdict, "inconclusive")

    def test_nonzero_process_is_inconclusive_even_with_a_green_fence(self) -> None:
        exit_code, verdict = self.run_with_export(
            export_text='{"exit_code":0}', process_returncode=1
        )
        self.assertEqual(exit_code, EXIT_INCONCLUSIVE)
        self.assertEqual(verdict, "inconclusive")


class MergeIdentityTest(unittest.TestCase):
    """Head, base, and specification mutations are refused during merge."""

    def test_identity_check_accepts_only_the_frozen_identity(self) -> None:
        current = make_pull_request()
        expected = {
            "expected_head_sha": current.head_sha,
            "expected_base_sha": current.base_sha,
            "expected_specification_sha256": specification_sha256(pull_request=current),
        }
        verify_merge_identity(current=current, **expected)
        for field, changed in (
            ("head_sha", replace(current, head_sha="c" * 40)),
            ("base_sha", replace(current, base_sha="c" * 40)),
            ("body", replace(current, body="changed acceptance criteria")),
        ):
            with self.subTest(field=field), self.assertRaises(RunnerError):
                verify_merge_identity(current=changed, **expected)


class MergeDriverTest(unittest.TestCase):
    """The pinned driver fetch and push both recheck the pass gate."""

    def test_driver_fetch_and_push_are_guarded(self) -> None:
        from gabarit import merge as driver

        current = make_pull_request()
        payload = {
            "head": {"sha": current.head_sha},
            "base": {"sha": current.base_sha},
        }

        def run_driver(*, arguments: object) -> int:
            del arguments
            fetch_from_driver(
                driver=driver,
                repository_slug="owner/repository",
                pull_request_number=7,
            )
            driver.push_head_onto_daily(head_sha=current.head_sha)
            return 0

        with (
            mock.patch(
                "tools.review_passes.src.review_passes.load_pull_request",
                return_value=current,
            ),
            mock.patch(
                "tools.review_passes.src.review_passes.check_passes", return_value=0
            ),
            mock.patch.object(
                driver, "fetch_pull_request", return_value=payload
            ) as fetch,
            mock.patch.object(driver, "push_head_onto_daily") as push,
            mock.patch.object(driver, "run", side_effect=run_driver) as run,
        ):
            self.assertEqual(merge_pull_request(number=7), 0)
        fetch.assert_called_once()
        push.assert_called_once_with(head_sha=current.head_sha)
        run.assert_called_once()

    def test_driver_push_of_an_unreviewed_head_aborts_the_merge(self) -> None:
        from gabarit import merge as driver

        current = make_pull_request()

        def run_driver(*, arguments: object) -> int:
            del arguments
            driver.push_head_onto_daily(head_sha="c" * 40)
            return 0

        with (
            mock.patch(
                "tools.review_passes.src.review_passes.load_pull_request",
                return_value=current,
            ),
            mock.patch(
                "tools.review_passes.src.review_passes.check_passes", return_value=0
            ),
            mock.patch.object(driver, "push_head_onto_daily") as push,
            mock.patch.object(driver, "run", side_effect=run_driver),
            self.assertRaisesRegex(RunnerError, "differs from the reviewed head"),
        ):
            merge_pull_request(number=7)
        push.assert_not_called()

    def test_specification_change_before_push_aborts_the_merge(self) -> None:
        from gabarit import merge as driver

        current = make_pull_request()
        changed = replace(current, body="changed acceptance criteria")
        payload = {
            "head": {"sha": current.head_sha},
            "base": {"sha": current.base_sha},
        }

        def run_driver(*, arguments: object) -> int:
            del arguments
            fetch_from_driver(
                driver=driver,
                repository_slug="owner/repository",
                pull_request_number=7,
            )
            driver.push_head_onto_daily(head_sha=current.head_sha)
            return 0

        with (
            mock.patch(
                "tools.review_passes.src.review_passes.load_pull_request",
                side_effect=[current, current, changed],
            ),
            mock.patch(
                "tools.review_passes.src.review_passes.check_passes", return_value=0
            ),
            mock.patch.object(driver, "fetch_pull_request", return_value=payload),
            mock.patch.object(driver, "push_head_onto_daily") as push,
            mock.patch.object(driver, "run", side_effect=run_driver),
            self.assertRaises(RunnerError),
        ):
            merge_pull_request(number=7)
        push.assert_not_called()


if __name__ == "__main__":
    unittest.main()
