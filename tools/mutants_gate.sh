#!/usr/bin/env bash
# Mutation gate driver (ADR-0112, draft).
#
#   tools/mutants_gate.sh diff  --base REF --head REF [--shard N] [--shards M] [--list-files] [--print-command]
#   tools/mutants_gate.sh audit [--report PATH]
#
# diff: tier 1, blocking per PR. Mutates only the Rust files changed
# between the merge base of --base and --head (the PR diff), sharded
# round-robin across --shards runners. Zero surviving mutants is the
# gate; any MISSED line fails the shard. --print-command prints the
# cargo command the shard would run, without running it.
#
# audit: tier 2, periodic full-workspace run on daily. Appends one
# line per run to the append-only report (docs/mutants-audit.log);
# the workspace floor lives in mutants-baseline.txt and is enforced
# only at milestone closeout, not per PR.
#
# Local-run policy (ADR-0112, 2026-12-13 amendment): mutation
# verification runs in CI. Outside CI (CI is not "true"), audit mode
# is refused outright - a full-workspace run replays one cargo build
# and test run per mutant on a single host - and diff runs are
# capped to one shard with --jobs 2: shards are CI jobs, one runner
# each, and replaying the shard matrix on one workstation
# asphyxiated it (the WSL incident: parallel local shard runs
# exhausted the VM's memory and killed it mid-run).
set -euo pipefail

# In-job parallelism of a tier-1 shard: matches the 4-vCPU CI runners
# and keeps local runs within memory (a full nproc run OOMs a
# developer box).
readonly SHARD_JOBS=4
# Local-run concurrency cap (ADR-0112 local-run policy): a workstation runs
# one shard at two jobs, never the CI matrix.
readonly LOCAL_SHARD_JOBS=2

# Per-mutant timeout in seconds: hanging mutants are killed, not
# survived, so they cannot eat the shard budget.
readonly PER_MUTANT_TIMEOUT_SECONDS=60

# cargo-mutants exit code meaning 'timeouts present' (a run can exit 3
# alongside MISSED mutants; the verdict is read off the MISSED list).
readonly CARGO_MUTANTS_TIMEOUT_EXIT=3

cd "$(git rev-parse --show-toplevel)"

changed_rust_files() {
    # Merge-base diff: exactly the PR's own changes, new code included.
    git diff --name-only --diff-filter=ACMR "$1...$2" -- 'crates/*.rs'
}

cmd_diff() {
    local base=origin/daily head=HEAD shard=0 shards=1 list_only=0 print_only=0 budget_seconds=1200 changed_lines=0
    local started_at
    started_at=$(date +%s)
    while [ $# -gt 0 ]; do
        case "$1" in
            --base) base=$2; shift 2 ;;
            --head) head=$2; shift 2 ;;
            --shard) shard=$2; shift 2 ;;
            --shards) shards=$2; shift 2 ;;
            --list-files) list_only=1; shift ;;
            --print-command) print_only=1; shift ;;
            --changed-lines) changed_lines=1; shift ;;
            *) echo "unknown argument: $1" >&2; exit 64 ;;
        esac
    done
    local files index=0
    files=$(changed_rust_files "$base" "$head")
    local selected=()
    while IFS= read -r file; do
        [ -n "$file" ] || continue
        if [ $((index % shards)) -eq "$shard" ]; then
            selected+=("$file")
        fi
        index=$((index + 1))
    done <<< "$files"
    if [ "$list_only" -eq 1 ]; then
        printf '%s\n' "${selected[@]+"${selected[@]}"}"
        return 0
    fi
    if [ "${#selected[@]}" -eq 0 ]; then
        echo "mutants-diff: no changed Rust files in ${base}...${head} for shard ${shard}/${shards}; nothing to mutate"
        return 0
    fi
    # ADR-0112: the run is parallelized two ways - sharded across CI
    # jobs (--shard/--shards) and with in-job cargo parallelism, so a
    # shard is never a single-core run. Four jobs matches the 4-vCPU
    # CI runners and keeps local runs within memory (a full nproc run
    # OOMs a developer box). The per-mutant timeout is capped at 60s
    # so hanging mutants (killed, not survived) cannot eat the budget.
    local args=(mutants --no-times --jobs "$SHARD_JOBS" -t "$PER_MUTANT_TIMEOUT_SECONDS")
    local file
    for file in "${selected[@]}"; do
        args+=(-f "$file")
    done
    # ADR-0112 local-run policy: outside CI, one shard and capped
    # concurrency - the CI shard matrix is one runner per shard, and a
    # local replay of it killed the workstation (see the ADR).
    if [ "${CI:-}" != "true" ]; then
        args+=(--jobs "$LOCAL_SHARD_JOBS")
    fi
    if [ "$print_only" -eq 1 ]; then
        if [ "${CI:-}" != "true" ] && [ "$shards" -gt 1 ]; then
            echo "mutants-diff: note: local multi-shard runs are refused (ADR-0112 local-run policy); printing the CI shard command anyway" >&2
        fi
        printf 'cargo'
        printf ' %q' "${args[@]}"
        printf '\n'
        return 0
    fi
    if [ "${CI:-}" != "true" ] && [ "$shards" -gt 1 ]; then
        echo "mutants-diff: FAIL, refusing a local ${shards}-way shard run: shards are CI jobs, one runner each; locally run SHARD=0 SHARDS=1 (ADR-0112 local-run policy)" >&2
        return 1
    fi
    # Documented equivalent mutants (tools/mutants-diff-exclusions.txt,
    # one regex per line with its evidence reason as a comment): a mutant
    # whose replacement is observationally identical to the original
    # cannot be caught by any test; it is excluded by name, not by score.
    if [ -f tools/mutants-diff-exclusions.txt ]; then
        while IFS= read -r pattern; do
            case "$pattern" in ''|\#*) continue ;; esac
            args+=(--exclude-re "$pattern")
        done < tools/mutants-diff-exclusions.txt
    fi
    # ADR-0112: shard at the mutant level, not the file level, so one
    # large changed file cannot unbalance the CI jobs; the survivor
    # lists of the shards merge by concatenation.
    local list_file="mutants-diff-shard-${shard}.list"
    if [ "$shards" -gt 1 ]; then
        if ! NO_COLOR=1 cargo "${args[@]}" --list > "$list_file" 2>/dev/null; then
            echo "mutants-diff: FAIL, cargo-mutants --list exited nonzero in shard ${shard}/${shards}" >&2
            return 1
        fi
        shard_patterns=$(mktemp)
        trap 'rm -f "$shard_patterns"' RETURN
        python3 tools/mutants_shard_list.py "$shard" "$shards" < "$list_file" > "$shard_patterns"
        while IFS= read -r pattern; do
            [ -n "$pattern" ] || continue
            args+=(--exclude-re "$pattern")
        done < "$shard_patterns"
        echo "mutants-diff: shard ${shard}/${shards} holds its share of $(wc -l < "$list_file") diff mutants"
    fi
    # ADR-0112 budget rule: with --changed-lines, narrow the scope to the
    # changed hunks of the diff (mutants in untouched lines are excluded).
    if [ "$changed_lines" -eq 1 ]; then
        if [ ! -s "$list_file" ]; then
            NO_COLOR=1 cargo "${args[@]}" --list > "$list_file" 2>/dev/null || {
                echo "mutants-diff: FAIL, cargo-mutants --list exited nonzero in shard ${shard}/${shards}" >&2
                return 1
            }
        fi
        changed_patterns=$(mktemp)
        trap 'rm -f "$changed_patterns"' RETURN
        python3 tools/mutants_changed_lines.py "$base" "$head" < "$list_file" > "$changed_patterns"
        while IFS= read -r pattern; do
            [ -n "$pattern" ] || continue
            args+=(--exclude-re "$pattern")
        done < "$changed_patterns"
        echo "mutants-diff: shard ${shard}/${shards} narrowed to changed lines of ${base}...${head}"
    fi
    echo "mutants-diff: shard ${shard}/${shards} mutates ${#selected[@]} file(s) of ${base}...${head}"
    local log="mutants-diff-shard-${shard}.log"
    local return_code=0
    cargo "${args[@]}" > "$log" 2>&1 || return_code=$?
    local elapsed=$(( $(date +%s) - started_at ))
    # ADR-0112 budget rule: a shard over the budget narrows the scope to
    # the changed lines and re-runs, rather than raising the budget.
    if [ "$elapsed" -gt "$budget_seconds" ] && [ "$changed_lines" -eq 0 ]; then
        echo "mutants-diff: shard ${shard}/${shards} exceeded the ${budget_seconds}s budget (${elapsed}s); narrowing to changed lines and re-running"
        cmd_diff --base "$base" --head "$head" --shard "$shard" --shards "$shards" --changed-lines
        return $?
    fi
    if [ "$elapsed" -gt "$budget_seconds" ]; then
        echo "mutants-diff: FAIL, shard ${shard}/${shards} exceeded the ${budget_seconds}s budget even narrowed (${elapsed}s) (see $log):" >&2
        return 1
    fi
    # The verdict is the MISSED list, never the exit code alone:
    # cargo-mutants exits 3 when any mutant TIMED OUT, even alongside
    # missed ones (mutants.rs/exit-codes.html), and a timeout is a
    # killed mutant - the suite hung under it, so it is not a survivor.
    # Fail closed on any MISSED line and on any other nonzero exit
    # (build failure, killed process): never a green shard.
    if grep -q '^MISSED' "$log"; then
        echo "mutants-diff: FAIL, surviving mutants in shard ${shard}/${shards} (see $log):" >&2
        grep '^MISSED' "$log" >&2
        return 1
    fi
    if [ "$return_code" -ne 0 ] && [ "$return_code" -ne "$CARGO_MUTANTS_TIMEOUT_EXIT" ]; then
        echo "mutants-diff: FAIL, cargo-mutants exited ${return_code} in shard ${shard}/${shards} (see $log):" >&2
        tail -20 "$log" >&2
        return 1
    fi
    # awk always exits 0 on a readable log, so a grep failure can no
    # longer hide behind an `|| true` (D5): only a real read error fails.
    local timeouts
    timeouts=$(awk '/^TIMEOUT/ { count += 1 } END { print count + 0 }' "$log")
    echo "mutants-diff: OK, zero surviving mutants in shard ${shard}/${shards} (${timeouts} timed-out/killed, see $log)"
}

cmd_audit() {
    # ADR-0112 local-run policy: tier 2 is CI-owned (gates.yaml:
    # schedule=weekly on daily, report=CI artifact). A full-workspace
    # mutation run is never a local command.
    if [ "${CI:-}" != "true" ]; then
        echo "mutants-audit: FAIL, the audit is CI-owned (ADR-0112 local-run policy); read docs/mutants-audit.log and the CI artifacts instead of re-running the full workspace locally" >&2
        return 1
    fi
    local report=docs/mutants-audit.log
    while [ $# -gt 0 ]; do
        case "$1" in
            --report) report=$2; shift 2 ;;
            *) echo "unknown argument: $1" >&2; exit 64 ;;
        esac
    done
    local log=mutants-audit-run.log
    local return_code=0
    cargo mutants --workspace --no-times > "$log" 2>&1 || return_code=$?
    local summary survivors
    summary=$(grep -oE '[0-9]+ mutants tested: [0-9]+ caught(, [0-9]+ unviable)?' "$log" | tail -1)
    survivors=$(awk '/^MISSED/ { count += 1 } END { print count + 0 }' "$log")
    if [ "$return_code" -ne 0 ]; then
        # Never record a false zero-survivor line: a crashed audit is
        # an observable error in the append-only report.
        {
            echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) head=$(git rev-parse --short HEAD) run=ERROR exit=${return_code} (see ${log})"
        } >> "$report"
        echo "mutants-audit: ERROR, cargo-mutants exited ${return_code} (see $log); recorded as ERROR in ${report}" >&2
        return 1
    fi
    {
        echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) head=$(git rev-parse --short HEAD) ${summary:-no summary} surviving=${survivors}"
    } >> "$report"
    echo "mutants-audit: ${summary:-no summary}, surviving=${survivors}; appended to ${report}"
    grep '^MISSED' "$log" || true
}

case "${1:-}" in
    diff) shift; cmd_diff "$@" ;;
    audit) shift; cmd_audit "$@" ;;
    *) echo "usage: $0 diff| audit ..." >&2; exit 64 ;;
esac
