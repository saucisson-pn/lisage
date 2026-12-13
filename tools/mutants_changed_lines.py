#!/usr/bin/env python3
"""Changed-line scoping for the tier-1 mutation gate (ADR-0112).

Reads `cargo mutants --list` output on stdin (lines of
"path:line:col: description") and prints one --exclude-re pattern per
mutant whose line is NOT inside a changed hunk of `git diff -U0
<base>...<head>` restricted to crates/*.rs. Used to narrow the scope to
the changed lines when the wall-clock budget is exceeded (ADR-0112:
narrow the scope rather than raise the budget).
"""

import re
import subprocess
import sys

# cargo-mutants colorizes --list output when it detects a CI terminal;
# strip the escape sequences so the patterns match the plain mutant names.
ANSI = re.compile(r"\x1b\[[0-9;]*m")

FILE_HEADER = "+++ b/"
HUNK_HEADER = "@@"


def changed_hunks(*, base: str, head: str) -> dict[str, list[tuple[int, int]]]:
    """Map each changed file to its changed new-side line ranges."""
    out = subprocess.run(
        [
            "git",
            "diff",
            "-U0",
            "--diff-filter=ACMR",
            f"{base}...{head}",
            "--",
            "crates/*.rs",
        ],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    hunks: dict[str, list[tuple[int, int]]] = {}
    current = None
    for line in out.splitlines():
        if line.startswith(FILE_HEADER):
            current = line[len(FILE_HEADER) :]
        elif line.startswith(HUNK_HEADER) and current:
            match = re.search(r"\+(\d+)(?:,(\d+))? ", line)
            if match:
                start = int(match.group(1))
                count = int(match.group(2)) if match.group(2) else 1
                hunks.setdefault(current, []).append((start, start + count - 1))
    return hunks


def main() -> None:
    """Filter stdin mutants down to the exclusion patterns for untouched lines."""
    base, head = sys.argv[1], sys.argv[2]
    hunks = changed_hunks(base=base, head=head)
    for line in sys.stdin:
        line = ANSI.sub("", line.rstrip("\n"))
        match = re.match(r"(\S+):(\d+):(\d+): (.*)", line)
        if not match:
            continue
        path, lineno = match.group(1), int(match.group(2))
        if not any(start <= lineno <= end for start, end in hunks.get(path, [])):
            print(re.escape(line.rstrip("\n")))


if __name__ == "__main__":
    main()
