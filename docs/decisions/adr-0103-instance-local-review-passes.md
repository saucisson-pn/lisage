# ADR-0103: Instance-local semantic and experimental review passes

- Status: draft (date-opened: 2027-01-01; acceptance per ADR-0011)
- Date: 2027-01-01
- Drafted at: the constitution-amendments pull request, on the owner
  directive of 2027-01-01 (chat) adopting roadmap amendment 2.2.2
  (ADR-0101). The owner ruled this amendment instance-local to lisage;
  the shared template and its pinned driver package are untouched.

## Context

The gabarit code review walk (ADR-0006, engineering rule H5/R8) reads
one commit at a time over a bundle that excludes tests: code and
documents only. The lisage roadmap makes semantic and experimental
claims that this walk cannot judge - reduction coverage, reversibility
contracts, canonicity proofs, benchmark comparability, witness
configurations, memory budgets. Roadmap amendment 2.2.2 (adopted by the
owner on 2027-01-01) adds two specialized passes to the Reviewer role:
a **semantic review** that reads the specification, tests, coverage
matrices, reversibility contracts, and counterexamples, and an
**experimental review** that verifies catalogs, cost/benefit records,
comparability matrices, witness configurations, provenance, naming,
and the WSL2 memory budget. A pull request merges into `daily` only if
CI and all applicable passes are green; the passes are isolated Vibe
Code sessions, not additional human interactions.

The shared review driver lives in the pinned `saucisson-gabarit`
package (ADR-0018) and is developed in the template repository; the
owner ruled this amendment instance-local, so the driver itself is not
modified.

## Options considered

1. Amend the shared template driver to add the passes for every
   instance. Rejected: the owner ruled the amendment instance-local to
   lisage; the template's other instances have no semantic matrices or
   witness campaigns to review.
2. Run the passes as manual agent sessions on demand, with no record
   and no merge gate. Rejected: the roadmap requires the passes to
   gate the merge ("merges into `daily` only if CI and all applicable
   passes are green"); an unrecorded pass is unverifiable.
3. Instance-local runner: frozen bundle at the pull request head,
   headless `vibe` session per pass, JSON verdict parsed fail-closed,
   records under the ignored `.review/passes/`, and a wrapper that
   refuses `make merge-pr` before delegating to the pinned driver
   unless every applicable pass record is green on the current head,
   base, diff, and acceptance specification. Chosen.

## Decision

- Two registered prompts: `.vibe/prompts/semantic-review.md` and
  `.vibe/prompts/experimental-review.md`, reviewer role, read-only,
  each ending in a JSON verdict block (`green` or `findings` with
  `file:line` evidence).
- `tools/review_passes/src/review_passes.py` (stdlib only) builds a
  frozen bundle per pass - the complete repository snapshot at the
  head SHA (raw `ls-tree`/`cat-file` blobs, with path, mode, symlink
  target, and blob-hash verification so `export-ignore` and filters
  cannot omit or alter tests), the base-to-head diff and its SHA-256,
  computed with renames/external diff/textconv disabled, command-scoped
  algorithm/quoting/order overrides that also defeat repository-local
  Git config, a sanitized Git environment, and NUL-delimited path names,
  the commit
  headlines, the PR body and every issue named by a GitHub closing
  directive in full, the prompt plus a session manifest, and a
  canonical specification artifact with its SHA-256 - and launches one
  isolated headless
  `vibe` session over it
  (`make review-semantic PR=N`, `make review-experimental PR=N`).
- Verdicts are parsed fail-closed: a missing, malformed, or
  contradictory verdict block is an **inconclusive** pass (exit 3),
  never a green one; a green verdict requires an empty findings list;
  a nonzero session exit is inconclusive regardless of its output; a
  missing, malformed, non-integer, or nonzero session export is also
  inconclusive immediately, before any green record can be written.
  Exactly one final backtick or tilde JSON fence is accepted, with only
  whitespace after it; multiple fences, trailing content, malformed
  non-object or unclosed fences, duplicate keys, unknown verdict keys,
  and NaN/infinity are inconclusive.
  Records land in `.review/passes/<PR>-<pass>-<head-sha>.json` (ignored
  directory) and count only when their content matches the expected PR,
  pass, head, base, diff hash, and current specification hash.
- Applicability: the semantic pass applies to every pull request; the
  experimental pass applies when the diff touches experimental claims
  (benchmarks, witnesses, catalogs, matrices, memory budgets).
- `make merge-pr` runs `review_passes.py merge` in one process: every
  applicable pass must hold a green record for the current head and base
  SHAs, diff hash, and specification hash. The instance-local wrapper
  invokes the pinned driver without modifying it, rewrapping its fetch
  and fast-forward functions to recheck identity and the complete pass
  gate at both boundaries. Bot pull requests keep their review-free
  merge class (ADR-0005 amendment, owner directive of 2026-12-11) only
  with both a sanctioned identity and an explicit mechanical payload:
  exact `dependabot[bot]` authorship on a `dependabot/` branch for
  lockfiles/pins only, or the owner-authorized `saucisson` identity on
  a gabarit prefix for pin/lock artifacts only. Dependency manifests,
  quality policy (`gates.yaml`), build configuration, source, empty payloads,
  near-miss identities, and unknown paths receive the full review.
- `make pipeline` composes those wrappers instead of bypassing them:
  the official walk runs first with complete interface records, local
  passes run only after it is clean, non-green pass records feed the
  shared rework prompt, and the local merge guard runs before the
  pinned merge driver. The shared driver still owns checkpoints,
  rework sessions, and merge mechanics. A size-only exit 3 is
  re-evaluated with the pinned precondition functions: only when no
  other refusal remains do the exact size reasons feed the shared
  rework prompt through the criteria-unmet path. Other preconditions
  keep their original status, and the size gates run again after rework.
- The R8 bundle exclusion (engineering rules) binds the per-commit code
  review walk only; the semantic pass reads tests by design - a
  separate pass with its own frozen bundle, not an enlargement of the
  walk.

## Consequences

- A pull request now needs up to three green review artifacts before
  `make merge-pr` proceeds: the per-commit walk report, the semantic
  pass record, and (when applicable) the experimental pass record -
  plus green CI. The human merge button remains available for the
  sanctioned exceptions (constitutional files under an approved
  escalation), where the human merges on the record.
- Pass sessions consume model tokens; they are isolated sessions with
  frozen inputs, not interactive human reviews.
- Isolation is by frozen bundle and read-only prompt, not by an
  operating-system sandbox: a pass session could in principle write
  outside its bundle through the shell tool. The session journal
  (`.review/bundles/.../out/`) is retained for audit; a stronger
  sandbox is a candidate future hardening, not a claim made here.
- The experimental pass applicability list is a heuristic over diff
  paths; a performance claim in an unexpected path could escape it.
  The semantic pass and the code review walk remain the backstop, and
  the applicability list is versioned in the runner.
- Pass records live in the gitignored `.review/` directory, which is
  local trusted state: the gate verifies that a green record binds to
  the frozen session manifest (PR, pass, head, base, diff hash, and
  specification hash), the specification, diff, PR-body, commit-message,
  prompt, and raw-snapshot artifacts, the stdout verdict, the strict
  integer export exit code, and an empty findings list, but a determined
  local actor can fabricate a whole bundle. CI cannot verify local
  records; the gate stops accidental and casual forgery, not
  adversarial local fabrication.
- GitHub offers no compare-and-swap primitive for a mutable PR body.
  The merge wrapper rechecks head, base, specification, and all pass
  records at driver fetch and immediately before the fast-forward, but
  an external body mutation in the small interval between the final
  check and the Git push remains possible. Head/base binding and the
  fast-forward prevent code drift; this residual specification race is
  explicit, not claimed away.
- Revert cost: low while draft. After acceptance, removing the passes
  is a new ADR; existing pass records stay as history under
  `.review/`.
