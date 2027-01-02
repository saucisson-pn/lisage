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

import json
import sys
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from review_passes import (
    ClosingIssue,
    PullRequest,
    applicable_passes,
    bot_pull_request_reason,
    build_prompt,
    evaluate_records,
    parse_verdict,
    specification_json,
    specification_sha256,
    write_record,
)


def make_pull_request(*, head_sha: str = "a" * 40) -> PullRequest:
    """Build a fixture pull request identity."""
    return PullRequest(
        number=7,
        title="Fixture pull request",
        body="## Summary\n\nFixture body with acceptance criteria.\n",
        author_login="developer",
        head_ref="feat/fixture",
        head_sha=head_sha,
        base_sha="b" * 40,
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

    def test_inconclusive_when_one_block_is_malformed(self) -> None:
        output = verdict_block(verdict="green", findings=[])
        output += "```json\n{not json}\n```\n"
        verdict, _ = parse_verdict(output_text=output)
        self.assertEqual(verdict, "inconclusive")

    def test_agreeing_findings_blocks_combine(self) -> None:
        first = {"file": "a", "line": 1}
        second = {"file": "b", "line": 2}
        output = verdict_block(verdict="findings", findings=[first])
        output += verdict_block(verdict="findings", findings=[second])
        verdict, findings = parse_verdict(output_text=output)
        self.assertEqual(verdict, "findings")
        self.assertEqual(findings, [first, second])

    def test_agreeing_green_blocks_stay_green(self) -> None:
        output = verdict_block(verdict="green", findings=[])
        output += verdict_block(verdict="green", findings=[])
        verdict, findings = parse_verdict(output_text=output)
        self.assertEqual(verdict, "green")
        self.assertEqual(findings, [])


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
            "tools/witnesses/src/fetch_witnesses.py",
            "tools/memory_runner/src/memory_runner.py",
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
    """Only the driver's mechanical classes keep the review-free merge."""

    def test_detects_dependabot_authorship(self) -> None:
        reason = bot_pull_request_reason(
            author_login="dependabot[bot]", head_ref="dependabot/uv/daily/deps"
        )
        self.assertIsNotNone(reason)
        self.assertIn("Dependabot", reason or "")

    def test_detects_every_gabarit_update_branch_prefix(self) -> None:
        for head_ref in ("gabarit/sync", "gabarit-sync/update", "sync/gabarit/v2"):
            with self.subTest(head_ref=head_ref):
                reason = bot_pull_request_reason(
                    author_login="saucisson", head_ref=head_ref
                )
                self.assertIsNotNone(reason)
                self.assertIn("template update", reason or "")

    def test_rejects_unsanctioned_bots_humans_and_unreadable_identities(self) -> None:
        for author_login, head_ref in (
            ("github-actions[bot]", "feat/ci"),
            ("notdependabot", "feat/product"),
            ("saucisson", "feat/product"),
            ("", ""),
        ):
            with self.subTest(author_login=author_login, head_ref=head_ref):
                self.assertIsNone(
                    bot_pull_request_reason(
                        author_login=author_login, head_ref=head_ref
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
        )
        self.assertTrue(prompt.startswith("# Semantic review pass\n"))
        self.assertIn("#7", prompt)
        self.assertIn("a" * 40, prompt)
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


class EvaluateRecordsTest(unittest.TestCase):
    """The merge gate: every applicable pass green on the current head."""

    def setUp(self) -> None:
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary_directory.cleanup)
        self.records = Path(self.temporary_directory.name)
        self.head_sha = "a" * 40

    def write_fixture_record(
        self,
        *,
        pass_name: str,
        verdict: str,
        head_sha: str | None = None,
        pr_number: int = 7,
        record_pass: str | None = None,
        with_evidence: bool = True,
    ) -> None:
        pull_request = make_pull_request(head_sha=head_sha or self.head_sha)
        if pr_number != pull_request.number:
            pull_request = PullRequest(
                number=pr_number,
                title=pull_request.title,
                body=pull_request.body,
                author_login=pull_request.author_login,
                head_ref=pull_request.head_ref,
                head_sha=pull_request.head_sha,
                base_sha=pull_request.base_sha,
                commit_messages=pull_request.commit_messages,
                closing_issues=pull_request.closing_issues,
            )
        bundle = self.records / f"bundle-{pass_name}-{pr_number}"
        if verdict == "green" and with_evidence:
            # A green record must bind to a session output: stdout with
            # the same verdict and an export with exit code 0.
            bundle.mkdir(parents=True, exist_ok=True)
            (bundle / "PROMPT.md").write_text(
                build_prompt(
                    prompt_text="# Fixture review\n",
                    pull_request=pull_request,
                    pass_name=pass_name,
                ),
                encoding="utf-8",
            )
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
        )

    def errors(
        self, *, file_names: list[str], pull_request: PullRequest | None = None
    ) -> list[str]:
        current = pull_request or make_pull_request(head_sha=self.head_sha)
        return evaluate_records(
            records_directory=self.records,
            pull_request_number=7,
            head_sha=self.head_sha,
            file_names=file_names,
            expected_specification_sha256=specification_sha256(pull_request=current),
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
        self.write_fixture_record(
            pass_name="semantic", verdict="green", head_sha="c" * 40
        )
        stale = self.records / f"7-semantic-{'c' * 40}.json"
        expected = self.records / f"7-semantic-{self.head_sha}.json"
        stale.rename(expected)
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("another head", errors[0])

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

    def test_refuses_a_green_record_from_another_session_manifest(self) -> None:
        self.write_fixture_record(pass_name="semantic", verdict="green")
        prompt_path = self.records / "bundle-semantic-7" / "PROMPT.md"
        original = prompt_path.read_text(encoding="utf-8")
        replacements = (
            ("#7 -", "#8 -"),
            (self.head_sha, "c" * 40),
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
            make_pull_request(head_sha=self.head_sha),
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


if __name__ == "__main__":
    unittest.main()
