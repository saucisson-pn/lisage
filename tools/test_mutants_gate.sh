#!/usr/bin/env bash
# Tests for tools/mutants_gate.sh (ADR-0112). Run: tools/test_mutants_gate.sh
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
script=tools/mutants_gate.sh
failures=0

check() {
    local name=$1 expected=$2 actual=$3
    if [ "$expected" = "$actual" ]; then
        echo "ok   ${name}"
    else
        echo "FAIL ${name}: expected [${expected}] got [${actual}]"
        failures=$((failures + 1))
    fi
}

# 1. The PR-diff file list for PR #91's head holds only changed Rust files.
files=$(bash "$script" diff --base origin/daily --head origin/feat/23 --list-files)
check "pr-91 changed file count" "18" "$(printf '%s\n' "$files" | grep -c .)"
check "all changed files are Rust under crates/" "18" "$(printf '%s\n' "$files" | grep -cE '^crates/.*\.rs$')"

# 2. An empty diff yields an empty list and a green run.
check "empty diff lists nothing" "0" "$(bash "$script" diff --base HEAD --head HEAD --list-files | grep -c . || true)"

# 3. Shards partition the file list: disjoint and complete over 4 shards.
full=$(bash "$script" diff --base origin/daily --head origin/feat/23 --list-files | sort)
union=$(for s in 0 1 2 3; do bash "$script" diff --base origin/daily --head origin/feat/23 --shard "$s" --shards 4 --list-files; done | sort)
check "4 shards cover the full list" "$full" "$union"
overlap=$(for s in 0 1 2 3; do bash "$script" diff --base origin/daily --head origin/feat/23 --shard "$s" --shards 4 --list-files; done | sort | uniq -d | grep -c . || true)
check "shards are disjoint" "0" "$overlap"

# 4. Changed-lines narrowing: the helper excludes every mutant for an
#    empty diff and keeps fewer than the full list for PR #91's range.
all=$(cargo mutants --list --no-times $(for f in $(bash "$script" diff --base origin/daily --head origin/feat/23 --list-files); do printf -- '-f %s ' "$f"; done) 2>/dev/null | wc -l)
narrowed=$(cargo mutants --list --no-times $(for f in $(bash "$script" diff --base origin/daily --head origin/feat/23 --list-files); do printf -- '-f %s ' "$f"; done) 2>/dev/null | python3 tools/mutants_changed_lines.py origin/daily origin/feat/23 | wc -l)
if [ "$all" -gt 0 ] && [ "$narrowed" -gt 0 ] && [ "$narrowed" -lt "$all" ]; then
    check "changed-lines narrowing shrinks the scope" "yes" "yes"
else
    check "changed-lines narrowing shrinks the scope" "yes ($all -> $narrowed)" "no ($all -> $narrowed)"
fi
empty=$(cargo mutants --list --no-times -f crates/core/src/arena.rs 2>/dev/null | python3 tools/mutants_changed_lines.py HEAD HEAD | wc -l)
total=$(cargo mutants --list --no-times -f crates/core/src/arena.rs 2>/dev/null | wc -l)
check "empty diff excludes everything" "$total" "$empty"

# 5. Mutant-level sharding: the shard helper partitions a mutant list
#    into disjoint, complete shares.
synthetic=$(seq 1 10 | sed 's/.*/crates\/core\/src\/arena.rs:1:1: mutant &/')
# Each shard excludes every mutant outside its share: 10 mutants over
# 3 shards keep 4/3/3, so the exclusions sum to 30 - 10 = 20.
kept=$(for s in 0 1 2; do printf '%s\n' "$synthetic" | python3 tools/mutants_shard_list.py "$s" 3 | wc -l; done | paste -sd+ | bc)
check "shard exclusions sum to total*shards - total" "20" "$kept"
s0=$(printf '%s\n' "$synthetic" | python3 tools/mutants_shard_list.py 0 3 | wc -l)
s1=$(printf '%s\n' "$synthetic" | python3 tools/mutants_shard_list.py 1 3 | wc -l)
check "shard shares of a 10-mutant list over 3 shards" "6 7" "$s0 $s1"

# 5b. ANSI-colored --list lines (CI terminals) are stripped before
#     sharding: the pattern must not contain escape sequences.
colored=$(printf '\x1b[38;5;13mcrates/core/src/arena.rs:1:1:\x1b[0m mutant one\ncrates/core/src/arena.rs:2:1: mutant two\n')
# Shard 1 of 2 receives the ANSI-colored line (index 0), so the emitted
# pattern must come from it, stripped of escape sequences.
pat=$(printf '%s\n' "$colored" | python3 tools/mutants_shard_list.py 1 2 | head -1)
check "ansi escapes stripped from shard patterns" "crates/core/src/arena\.rs:1:1:\ mutant\ one" "$pat"

# 6. Unknown arguments are rejected.
if bash "$script" diff --bogus 2>/dev/null; then
    check "unknown argument rejected" "rejected" "accepted"
else
    check "unknown argument rejected" "rejected" "rejected"
fi

if [ "$failures" -gt 0 ]; then
    echo "${failures} test(s) failed"
    exit 1
fi
echo "all tools/mutants_gate.sh tests passed"
