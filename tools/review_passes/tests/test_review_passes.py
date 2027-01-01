"""Tests of the review-pass runner (stdlib unittest).

The pure decision functions are tested directly: verdict parsing
(fail-closed on every malformed shape), pass applicability, prompt
assembly, and the merge-gate record evaluation. The external `vibe`
session launch is not exercised here - it is demonstrated live on the
amendments pull request, with its record under `.review/passes/`.
"""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from review_passes import (
    PullRequest,
    applicable_passes,
    build_prompt,
    evaluate_records,
    parse_verdict,
    write_record,
)


def make_pull_request(*, head_sha: str = "a" * 40) -> PullRequest:
    """Build a fixture pull request identity."""
    return PullRequest(
        number=7,
        title="Fixture pull request",
        head_sha=head_sha,
        base_sha="b" * 40,
        commit_messages=("feat: one idea", "fix: another idea"),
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

    def test_inconclusive_when_the_verdict_value_is_unknown(self) -> None:
        verdict, _ = parse_verdict(
            output_text=verdict_block(verdict="approved", findings=[])
        )
        self.assertEqual(verdict, "inconclusive")

    def test_inconclusive_when_findings_is_not_a_list(self) -> None:
        payload = json.dumps({"verdict": "green", "findings": "none"})
        verdict, _ = parse_verdict(output_text=f"```json\n{payload}\n```\n")
        self.assertEqual(verdict, "inconclusive")

    def test_the_last_block_wins(self) -> None:
        output = verdict_block(verdict="findings", findings=[{"file": "a"}])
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
            "benchmarks/run.py",
        ):
            self.assertEqual(
                applicable_passes(file_names=[name]),
                ["semantic", "experimental"],
                name,
            )

    def test_experimental_applies_to_name_substrings(self) -> None:
        self.assertEqual(
            applicable_passes(file_names=["notes/benchmark-plan.md"]),
            ["semantic", "experimental"],
        )

    def test_experimental_skips_plain_diffs(self) -> None:
        self.assertEqual(
            applicable_passes(file_names=["docs/protocol.md", "AGENTS.md"]),
            ["semantic"],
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
        self.assertIn("repo/", prompt)


class EvaluateRecordsTest(unittest.TestCase):
    """The merge gate: every applicable pass green on the current head."""

    def setUp(self) -> None:
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary_directory.cleanup)
        self.records = Path(self.temporary_directory.name)
        self.head_sha = "a" * 40

    def write_fixture_record(
        self, *, pass_name: str, verdict: str, head_sha: str | None = None
    ) -> None:
        write_record(
            records_directory=self.records,
            pull_request=make_pull_request(head_sha=head_sha or self.head_sha),
            pass_name=pass_name,
            verdict=verdict,
            findings=[],
            bundle_directory=self.records / "bundle",
        )

    def errors(self, *, file_names: list[str]) -> list[str]:
        return evaluate_records(
            records_directory=self.records,
            pull_request_number=7,
            head_sha=self.head_sha,
            file_names=file_names,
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

    def test_refuses_an_unreadable_record(self) -> None:
        path = self.records / f"7-semantic-{self.head_sha}.json"
        path.write_text("{not json", encoding="utf-8")
        errors = self.errors(file_names=["src/kernel.rs"])
        self.assertEqual(len(errors), 1)
        self.assertIn("unreadable", errors[0])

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
