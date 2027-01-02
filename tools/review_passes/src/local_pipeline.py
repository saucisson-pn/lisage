"""Compose the pinned pipeline with this instance's review wrappers.

The shared driver keeps ownership of checkpoints, rework sessions, and the
merge mechanics. This wrapper only composes its call boundaries: official
review bundles carry declared-interface records, applicable local passes run
after a clean official walk, their frozen records feed rework, and the local
merge guard rechecks every gate before delegating to the pinned merge driver.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

# Direct execution through the literal Make entry point also needs the
# repository root for these package-qualified imports.
sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from gabarit import pipeline as driver
from gabarit import sessions
from gabarit._shared import (
    EXIT_CODE_CRITERIA_UNMET,
    EXIT_CODE_PROTOCOL_FAILURE,
    EXIT_CODE_SUCCESS,
)

from tools.review_passes.src import official_review, review_passes

__all__ = [
    "applicable_pass_names",
    "build_rework_prompt_with_pass_records",
    "main",
    "official_review",
    "review_passes",
    "run_local_merge_driver",
    "run_local_review_driver",
]

ORIGINAL_BUILD_REWORK_PROMPT = driver.build_rework_prompt


def applicable_pass_names(*, number: int) -> list[str]:
    """Return the local passes applicable to the current frozen diff."""
    pull_request = review_passes.load_pull_request(number=number)
    return review_passes.applicable_passes(
        file_names=review_passes.diff_file_names(pull_request=pull_request)
    )


def run_local_review_driver(*, pr_number: int) -> int:
    """Run the official walk, then applicable passes only after it is clean."""
    try:
        status = official_review.main(
            arguments=["review", "--pr-number", str(pr_number)]
        )
    except SystemExit as error:
        print(f"Review driver failed: exit {error.code}.", file=sys.stderr)
        return EXIT_CODE_PROTOCOL_FAILURE
    if status != EXIT_CODE_SUCCESS:
        return status
    for pass_name in applicable_pass_names(number=pr_number):
        status = review_passes.run_pass(number=pr_number, pass_name=pass_name)
        if status == review_passes.EXIT_GREEN:
            continue
        if status == review_passes.EXIT_FINDINGS:
            return EXIT_CODE_CRITERIA_UNMET
        return EXIT_CODE_PROTOCOL_FAILURE
    return EXIT_CODE_SUCCESS


def run_local_merge_driver(*, pr_number: int) -> int:
    """Run the local specification and pass guards before the pinned merge."""
    try:
        return review_passes.merge_pull_request(number=pr_number)
    except SystemExit as error:
        print(f"Merge driver failed: exit {error.code}.", file=sys.stderr)
        return EXIT_CODE_PROTOCOL_FAILURE


def build_rework_prompt_with_pass_records(
    *, template_text: str, pull_request: dict[str, object], pr_number: int
) -> str:
    """Append non-green local pass records for the exact head to rework."""
    prompt = ORIGINAL_BUILD_REWORK_PROMPT(
        template_text=template_text,
        pull_request=pull_request,
        pr_number=pr_number,
    )
    head = pull_request.get("head")
    head_sha = head.get("sha") if isinstance(head, dict) else None
    if not isinstance(head_sha, str) or not head_sha:
        raise review_passes.RunnerError("rework pull request has no frozen head SHA")
    sections: list[str] = []
    for pass_name in review_passes.PASS_NAMES:
        path = review_passes.RECORDS_DIRECTORY / (
            f"{pr_number}-{pass_name}-{head_sha}.json"
        )
        if not path.is_file():
            continue
        try:
            record = review_passes.parse_json_object(
                text=path.read_text(encoding="utf-8")
            )
        except (OSError, ValueError, TypeError) as error:
            raise review_passes.RunnerError(
                f"could not read local pass record {path}: {error}"
            ) from error
        if (
            record.get("pr") != pr_number
            or record.get("pass") != pass_name
            or record.get("head_sha") != head_sha
        ):
            raise review_passes.RunnerError(
                f"local pass record {path} does not match the rework head"
            )
        if record.get("verdict") == "green":
            continue
        rendered = json.dumps(record, ensure_ascii=False, sort_keys=True, indent=2)
        sections.append(f"### {pass_name}\n\n```json\n{rendered}\n```")
    if not sections:
        return prompt
    return (
        prompt
        + "\n\n## Instance-local pass findings\n\n"
        + "These frozen records belong to the exact rework head. Address every "
        + "finding in the reworked commits; never edit the records themselves.\n\n"
        + "\n\n".join(sections)
        + "\n"
    )


def main(*, arguments: list[str] | None = None) -> int:
    """Run the shared pipeline with all instance-local call boundaries wrapped."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pr-number", type=int, required=True)
    parser.add_argument(
        "--heartbeat",
        type=int,
        default=sessions.read_integer_setting(
            variable_name=sessions.HEARTBEAT_VARIABLE,
            default_value=sessions.DEFAULT_SESSION_HEARTBEAT_SECONDS,
        ),
    )
    parsed = parser.parse_args(arguments)
    original_review = driver.run_review_driver
    original_merge = driver.run_merge_driver
    original_prompt = driver.build_rework_prompt
    driver.run_review_driver = run_local_review_driver
    driver.run_merge_driver = run_local_merge_driver
    driver.build_rework_prompt = build_rework_prompt_with_pass_records
    try:
        try:
            return driver.run(
                arguments=argparse.Namespace(
                    pr_number=parsed.pr_number,
                    heartbeat=parsed.heartbeat,
                    on_stage=None,
                )
            )
        finally:
            driver.run_review_driver = original_review
            driver.run_merge_driver = original_merge
            driver.build_rework_prompt = original_prompt
    except (official_review.OfficialReviewError, review_passes.RunnerError) as error:
        print(f"error: {error}", file=sys.stderr)
        return EXIT_CODE_PROTOCOL_FAILURE


if __name__ == "__main__":
    sys.exit(main())
