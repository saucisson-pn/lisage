"""Add complete declared-interface records to the pinned official review.

The pinned driver supplies one commit diff at a time. Issue #1 also
requires judging declared interfaces against their complete versioned
record, including unchanged invariants and records edited in another
commit. This instance-local wrapper keeps the pinned driver unchanged and
appends the records read from each reviewed commit's own Git tree.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

import gabarit.__main__ as driver_cli
from gabarit import review as driver

REPOSITORY_ROOT = Path(__file__).resolve().parents[3]
INTERFACE_DIRECTORY = "docs/interfaces"
ORIGINAL_BUILD_COMMIT_BUNDLE = driver.build_commit_bundle
ORIGINAL_BUILD_BATCH_BUNDLE = driver.build_batch_bundle
ORIGINAL_BUILD_COMPOSITION_BUNDLE = driver.build_composition_bundle

__all__ = [
    "OfficialReviewError",
    "build_batch_bundle",
    "build_commit_bundle",
    "build_composition_bundle",
    "driver",
    "driver_cli",
    "interface_records_section",
    "main",
]


class OfficialReviewError(Exception):
    """The official review wrapper could not read its frozen Git inputs."""


def deterministic_git_environment() -> dict[str, str]:
    """Strip caller Git repository, index, worktree, and config overrides."""
    environment = {
        key: value
        for key, value in os.environ.items()
        if not key.startswith("GIT_") and key not in {"LC_ALL", "LANG"}
    }
    environment.update(
        {
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_ATTR_NOSYSTEM": "1",
            "GIT_NO_REPLACE_OBJECTS": "1",
            "LC_ALL": "C",
        }
    )
    return environment


def run_git_bytes(*, arguments: list[str]) -> bytes:
    """Read one frozen Git input or raise a typed wrapper error."""
    completed = subprocess.run(
        ["git", *arguments],
        cwd=REPOSITORY_ROOT,
        env=deterministic_git_environment(),
        capture_output=True,
        check=False,
    )
    if completed.returncode != 0:
        raise OfficialReviewError(
            f"git {' '.join(arguments)} failed: "
            f"{completed.stderr.decode(errors='replace').strip()}"
        )
    return completed.stdout


def interface_records_section(*, commit_sha: str) -> str:
    """Return every declared-interface record at one exact commit tree."""
    listing = run_git_bytes(
        arguments=[
            "ls-tree",
            "-r",
            "-z",
            commit_sha,
            "--",
            INTERFACE_DIRECTORY,
        ]
    )
    paths: list[str] = []
    for record in listing.split(b"\0"):
        if not record:
            continue
        metadata, raw_path = record.split(b"\t", 1)
        mode, kind, _ = metadata.split(b" ", 2)
        path = os.fsdecode(raw_path)
        if mode not in {b"100644", b"100755"} or kind != b"blob":
            raise OfficialReviewError(
                f"declared interface record {path} is not a regular blob"
            )
        paths.append(path)
    if not paths:
        return ""
    sections = [
        "## DECLARED INTERFACE RECORDS AT THE REVIEWED COMMIT TREE",
        "",
        f"Commit: {commit_sha}",
    ]
    for path in paths:
        content = run_git_bytes(arguments=["show", f"{commit_sha}:{path}"])
        try:
            text = content.decode("utf-8")
        except UnicodeDecodeError as error:
            raise OfficialReviewError(
                f"declared interface record {path} is not UTF-8"
            ) from error
        sections.extend(["", f"### {path}", "", text])
    return "\n".join(sections) + "\n\n"


def build_commit_bundle(
    *,
    goal_text: str,
    commit_sha: str,
    commit_message_text: str,
    commit_diff_text: str,
    decisions: Sequence[tuple[str, str]],
    slot_memory_text: str | None = None,
    gate_record_text: str | None = None,
) -> str:
    """Build the pinned commit bundle plus its complete commit-tree records."""
    bundle = ORIGINAL_BUILD_COMMIT_BUNDLE(
        goal_text=goal_text,
        commit_sha=commit_sha,
        commit_message_text=commit_message_text,
        commit_diff_text=commit_diff_text,
        decisions=decisions,
        slot_memory_text=slot_memory_text,
        gate_record_text=gate_record_text,
    )
    return bundle + interface_records_section(commit_sha=commit_sha)


def build_batch_bundle(
    *,
    goal_text: str,
    commit_shas: Sequence[str],
    commit_messages: Sequence[str],
    commit_diffs: Sequence[str],
    decisions: Sequence[tuple[str, str]],
    slot_memory_texts: Sequence[str | None],
    gate_record_text: str | None = None,
) -> str:
    """Build the pinned batch bundle plus records at every member tree."""
    bundle = ORIGINAL_BUILD_BATCH_BUNDLE(
        goal_text=goal_text,
        commit_shas=commit_shas,
        commit_messages=commit_messages,
        commit_diffs=commit_diffs,
        decisions=decisions,
        slot_memory_texts=slot_memory_texts,
        gate_record_text=gate_record_text,
    )
    return bundle + "".join(
        interface_records_section(commit_sha=commit_sha) for commit_sha in commit_shas
    )


def build_composition_bundle(
    *,
    goal_text: str,
    walk: Sequence[driver.CommitWalkEntry],
    commit_reviews: Sequence[driver.CommitReview],
    full_diff_text: str,
    decisions: Sequence[tuple[str, str]],
) -> str:
    """Build the pinned composition bundle plus complete head records."""
    bundle = ORIGINAL_BUILD_COMPOSITION_BUNDLE(
        goal_text=goal_text,
        walk=walk,
        commit_reviews=commit_reviews,
        full_diff_text=full_diff_text,
        decisions=decisions,
    )
    if not walk:
        raise OfficialReviewError("composition review has no reviewed head in its walk")
    head_sha = walk[-1].sha
    return bundle + interface_records_section(commit_sha=head_sha)


def main(*, arguments: list[str] | None = None) -> int:
    """Run the pinned review CLI with record-enriched bundle builders."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("review", "review-commit"))
    parser.add_argument("--pr-number", type=int, required=True)
    parsed = parser.parse_args(arguments)
    driver.build_commit_bundle = build_commit_bundle
    driver.build_batch_bundle = build_batch_bundle
    driver.build_composition_bundle = build_composition_bundle
    try:
        return driver_cli.main(
            command_line_arguments=[
                parsed.command,
                "--pr-number",
                str(parsed.pr_number),
            ]
        )
    finally:
        driver.build_commit_bundle = ORIGINAL_BUILD_COMMIT_BUNDLE
        driver.build_batch_bundle = ORIGINAL_BUILD_BATCH_BUNDLE
        driver.build_composition_bundle = ORIGINAL_BUILD_COMPOSITION_BUNDLE


if __name__ == "__main__":
    sys.exit(main())
