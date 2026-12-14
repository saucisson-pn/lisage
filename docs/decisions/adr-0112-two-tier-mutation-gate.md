# ADR-0112: Two-tier mutation gate - diff-scoped per PR, full audit periodic

- Status: draft (date-opened: 2026-12-12; acceptance per ADR-0011 - seven-day
  draft window and a respected-in-code reviewer verdict required)
- Date opened: 2026-12-12
- Drafted at: the PR #91 follow-up (the two-plane pool exposed the
  miscalibrated cost of the per-PR full mutation run).
- Reversal cost: the split is wiring, not structure - Makefile targets,
  one CI job, one `tools/` script, two `gates.yaml` rows. Reverting
  restores the sequential full run in `check` with no code change; the
  recorded floor in `mutants-baseline.txt` is untouched.

## Context

E6 prescribes mutation testing as a periodic audit of the suite, not a
per-commit gate. This instance ran `cargo mutants -p lisage-core` on
every PR head, sequentially after the rest of the quality chain. PR
#91 showed the cost, not a wrong idea: the per-PR run took ~2.5h of CI
wall-clock and failed late, on 12 surviving mutants in the new pool
observability methods. The gate itself is worth keeping per PR:
agent-written test suites need a non-gameable oracle on changed code -
coverage is gameable at will and the reviewer agent cannot reliably
detect weak assertions (P6). What is wrong is the scope, the
sequencing, and the single unsharded run.

The pinned cargo-mutants (v27.1.0, installed in CI via
taiki-e/install-action) supports repeated `-f <glob>` file filters and
`-p <package>`; `--in-diff` does not express a PR range against a base
branch in this setup (verified: `--in-diff origin/daily` against a
checked-out head lists zero mutants), so the scope is computed by
`tools/mutants_gate.sh` with `git diff <base>...<head>` and driven
through repeated `-f` flags.

## Decision

Split the mutation gate into two tiers (declared in `gates.yaml`,
catalogued in `docs/gates.md`):

1. **Tier 1, `mutants-diff`, blocking per PR.** Scope: the Rust files
   changed between the merge base of the PR head and `daily`, new code
   included. The run is sharded round-robin across 8 CI jobs (widened
   from 4 by PR #153 after shard 0 of PR #91 exceeded the job timeout)
   running in parallel with the rest of the quality gate (never
   sequential, never dependent on the E2E or web gates). Gate
   criterion: **zero surviving mutants in changed code** - no per-PR
   baseline arithmetic. Wall-clock budget: under 20 minutes for a
   mid-size PR; if exceeded, narrow the scope to new functions rather
   than raise the budget. Driver: `tools/mutants_gate.sh diff` (tested
   by `tools/test_mutants_gate.sh`, run via `make tools-test`).
2. **Tier 2, `mutants-audit`, periodic full audit.** Full-workspace
   `cargo mutants` on `daily`, weekly, non-blocking per PR. Each run
   archives its report (score, survivor list) as a CI artifact; the
   committed append-only `docs/mutants-audit.log` accumulates one line
   per run (date, head, score, survivor count) and is updated from
   those artifacts at milestone closeout - the CI bot cannot push to
   the protected `daily` branch. The workspace score floor stays recorded in `mutants-baseline.txt` and is
   enforced only at milestone closeout gates and around `daily` ->
   `main` merges (human merges).

`make check-fast` (pre-push) stays without mutants, as established by
PR #114; `make check` replays `check-fast` only. The sequential
`mutants-gate` Makefile target and its CI step are removed; the verdict
of tier 1 on changed code stays binding (A6 - no oracle is weakened).

## Equivalent mutants

A mutant whose replacement is observationally identical to the original
cannot be caught by any test. Tier 1 does not hide them behind score
arithmetic: they are excluded by name in the committed
`tools/mutants-diff-exclusions.txt`, each with its equivalence evidence
(the first entry: `Controller::fixing_policy`'s default body is
`FixingPolicy::Off`, and the derived `Default` of the enum is the same
value). The list is reviewable and append-only in spirit; adding an
entry without equivalence evidence is a review finding.

## Validation on PR #91's head

Tier 1 run against `origin/feat/23` (head 2b92709), `BASE=origin/daily`,
4 shards over the 18 changed Rust files, measured locally:
shard wall-clock 1747s / 729s / 340s / 116s (shard 0 carries the two
largest files, arena.rs and classes.rs; on separate CI runners the
parallel wall-clock is the max, still above the 20-minute budget for
this PR, so per the budget rule the scope would narrow to new
functions). Survivor lists: 51 / 43 / 0 / 8. The 12 observability
mutants of issue #23 (layout_inline, unique_bytes, arenas_bytes,
class_metrics, bytes_per_node) and the 3 counter mutants (creations,
compactions) are **caught** by the pinning tests landed on the PR head
- none of them appears in the survivor lists; the one remaining
equivalent mutant (fixing_policy default) is excluded by name. The
gate therefore correctly reports PR #91's head as red until the
remaining survivors in merge/filter/lookup/hasher internals are pinned
or scoped out - the verdict stays binding, no score arithmetic.

## Local-run policy (2026-12-13 amendment)

Mutation verification runs in CI; locally, the only mutation command
anyone needs is one capped shard. The policy is mechanical, not
disciplinary (P6: an agent under a passing constraint adjusts the
oracle, not its behavior):

- `mutants-audit` (tier 2) is CI-owned: `tools/mutants_gate.sh audit`
  refuses to run outside CI (the weekly schedule and the artifact
  upload live in CI; the committed log is updated at closeout). A
  local full-workspace run replays one cargo build and test run per
  mutant on a single host, for a verdict CI produces anyway.
- `mutants-diff` (tier 1) outside CI is capped to one shard
  (`SHARD=0 SHARDS=1`, the Makefile default) with `--jobs 2` passed to
  cargo-mutants; a local multi-shard run is refused. Each shard is a
  CI job on its own runner; replaying the matrix locally is what
  asphyxiates the workstation.
- `--print-command` prints the cargo command a shard would run,
  without running it; it is the sanctioned way to inspect a shard
  locally.
- The incident that motivated the amendment: a local attempt to
  reproduce the CI shard matrix ran parallel cargo-mutants builds
  until the WSL2 VM exhausted its memory and died mid-run
  (2026-12-13). The oracle was not wrong; reproducing it locally was.
  Reproducing CI is what the re-push and `make probe-merge` are for.

## Options considered

1. Keep the full run per PR but raise the budget. Rejected: the cost
   scales with the workspace, not the PR; a 2.5h+ sequential tail per PR
   is the miscalibration itself.
2. Per-PR baseline score arithmetic on the full run. Rejected: ratio
   gates pass while new code ships unmutated; the baseline rots as the
   kernel grows (see mutants-baseline.txt history).
3. Diff-scoped per-PR gate plus periodic full audit. Chosen.
