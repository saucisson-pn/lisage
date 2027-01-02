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
from gabarit import probe, sessions
from gabarit import review as review_driver
from gabarit._shared import (
    EXIT_CODE_CRITERIA_UNMET,
    EXIT_CODE_PROTOCOL_FAILURE,
    EXIT_CODE_SUCCESS,
    fetch_check_runs,
    fetch_pull_request,
    resolve_repository_slug,
    run_git,
)

from tools.review_passes.src import official_review, review_passes

__all__ = [
    "applicable_pass_names",
    "build_rework_prompt_with_pass_records",
    "main",
    "official_review",
    "probe",
    "review_driver",
    "review_passes",
    "run_local_merge_driver",
    "run_local_review_driver",
    "size_precondition_reason",
]

ORIGINAL_BUILD_REWORK_PROMPT = driver.build_rework_prompt
SIZE_REWORK_REASON = ""
SIZE_REWORK_GUIDANCE = """These are size preconditions, not permission to bypass them. The owner
authorized this dedicated rework on 2027-01-02. Preserve the uncommitted gate
work described in the pull request and assemble it so every replayed tree has
real lint, typecheck, and imports targets before make probe-merge. If earlier
commits lack those targets, re-carve from the merge-base instead of amending
only the tip. Split every over-budget commit into self-contained commits,
preserve all other content, run make probe-merge and make review-commit after
every assembled commit, post the Rework session state, push only with
--force-with-lease, then stop. Never edit checkpoints or review records."""


def _required_mapping(*, payload: dict[str, object], key: str) -> dict[str, object]:
    value = payload.get(key)
    if not isinstance(value, dict):
        raise review_passes.RunnerError(f"pull request has no object field {key}")
    return value


def _required_string(*, payload: dict[str, object], key: str) -> str:
    value = payload.get(key)
    if not isinstance(value, str) or not value:
        raise review_passes.RunnerError(f"pull request has no string field {key}")
    return value


def size_precondition_reason(
    *, pr_number: int, pull_request: dict[str, object] | None = None
) -> str | None:
    """Return size-only refusal details, or None when rework is inadmissible."""
    repository_slug = resolve_repository_slug()
    current = pull_request or fetch_pull_request(
        repository_slug=repository_slug,
        pull_request_number=pr_number,
    )
    head = _required_mapping(payload=current, key="head")
    base = _required_mapping(payload=current, key="base")
    head_sha = _required_string(payload=head, key="sha")
    base_sha = _required_string(payload=base, key="sha")
    base_ref = _required_string(payload=base, key="ref")
    body = current.get("body")
    other_refusal = review_driver.review_preconditions_refusal(
        head_sha=head_sha,
        local_head=run_git(arguments=["rev-parse", "HEAD"]).strip(),
        pending_changes=run_git(arguments=["status", "--porcelain"]).strip(),
        check_runs=fetch_check_runs(
            repository_slug=repository_slug,
            head_sha=head_sha,
        ),
        base_ref=base_ref,
    )
    if other_refusal is not None:
        return None
    commit_shas = probe.list_commits(base_commit=base_sha, head_commit=head_sha)
    reasons = [
        reason
        for reason in (
            review_driver.commit_size_refusal(commit_shas=commit_shas),
            review_driver.walk_size_refusal(
                commit_shas=commit_shas,
                pull_request_body=body,
            ),
        )
        if reason is not None
    ]
    if not reasons:
        return None
    return "\n\n".join([*reasons, SIZE_REWORK_GUIDANCE])


def applicable_pass_names(*, number: int) -> list[str]:
    """Return the local passes applicable to the current frozen diff."""
    pull_request = review_passes.load_pull_request(number=number)
    return review_passes.applicable_passes(
        file_names=review_passes.diff_file_names(pull_request=pull_request)
    )


def run_local_review_driver(*, pr_number: int) -> int:
    """Run the official walk, then applicable passes only after it is clean."""
    global SIZE_REWORK_REASON
    SIZE_REWORK_REASON = ""
    try:
        status = official_review.main(
            arguments=["review", "--pr-number", str(pr_number)]
        )
        if status == review_driver.EXIT_CODE_PRECONDITIONS_UNMET:
            reason = size_precondition_reason(pr_number=pr_number)
            if reason is not None:
                SIZE_REWORK_REASON = reason
                print(reason)
                return EXIT_CODE_CRITERIA_UNMET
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
    suffix = ""
    if SIZE_REWORK_REASON:
        suffix += (
            "\n\n## Instance-local size-precondition rework\n\n"
            + SIZE_REWORK_REASON
            + "\n"
        )
    if sections:
        suffix += (
            "\n\n## Instance-local pass findings\n\n"
            + "These frozen records belong to the exact rework head. Address every "
            + "finding in the reworked commits; never edit the records themselves.\n\n"
            + "\n\n".join(sections)
            + "\n"
        )
    return prompt + suffix


def main(*, arguments: list[str] | None = None) -> int:
    """Run the shared pipeline with all instance-local call boundaries wrapped."""
    global SIZE_REWORK_REASON
    SIZE_REWORK_REASON = ""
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
            SIZE_REWORK_REASON = ""
    except (official_review.OfficialReviewError, review_passes.RunnerError) as error:
        print(f"error: {error}", file=sys.stderr)
        return EXIT_CODE_PROTOCOL_FAILURE


if __name__ == "__main__":
    sys.exit(main())
