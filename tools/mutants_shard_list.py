#!/usr/bin/env python3
"""Mutant-level sharding for the tier-1 mutation gate (ADR-0112).

Reads `cargo mutants --list` output on stdin (lines of
"path:line:col: description") and prints one --exclude-re pattern per
mutant that does NOT belong to shard `shard` of `shards`: the shard
keeps exactly its round-robin share of the mutant list, so a single large
changed file cannot unbalance the CI jobs. The union of the shards is
the whole list and the survivor lists merge by concatenation.
"""
import re
import sys

# cargo-mutants colorizes --list output when it detects a CI terminal;
# strip the escape sequences so the patterns match the plain mutant names.
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def main() -> None:
    """Emit exclusion patterns for every mutant outside this shard."""
    shard, shards = int(sys.argv[1]), int(sys.argv[2])
    for index, line in enumerate(sys.stdin):
        line = ANSI.sub("", line.rstrip("\n"))
        if not line or index % shards == shard:
            continue
        print(re.escape(line))


if __name__ == "__main__":
    main()
