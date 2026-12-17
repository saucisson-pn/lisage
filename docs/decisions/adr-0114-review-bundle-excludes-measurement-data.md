# ADR-0114: Measurement data excluded from the review bundle (like tests)

- Status: **draft** (drafted by the agent in the issue #167 pull request #187;
  only the human owner accepts it - ADR-0011)
- Date opened: 2026-12-17
- Reversal cost: low while draft - the change is confined to the gabarit
  template's bundle pathspecs (`TEST_PATH_EXCLUDE` and siblings in
  `gabarit/_shared.py`, `gabarit/review.py`, `gabarit/probe.py`); accepting it
  later means template sync plus a rules.md edit, no code migration.

## Context

R8 excludes `**/tests/**` from the per-commit review bundles
(`TEST_PATH_EXCLUDE` in the gabarit driver, hardcoded in the template
package). Measurement deposits are committed by convention (ADR-0107:
`bench/results/`, and the v2 trace matrices under `bench/traces/`) so that
every published number is auditable from the repository. Those JSON files are
data, not reviewable logic, but today they are **inside** the bundle the
reviewer sessions read and they **count** toward the R8 size budgets
(additions + deletions, tests excluded). On PR #187 the ablation commit
alone carries ~16k lines of traces, which trips the over-budget warning and
would trip the over-2x refusal: the review pipeline pays reviewer turns on
JSON it cannot judge.

## Decision (proposed)

Extend the review-bundle exclusion to the measurement-data paths, exactly
like tests:

```
:(exclude)**/tests/**
:(exclude)bench/traces/**
:(exclude)bench/results/**
```

implemented in the gabarit template behind a flag, **default off** until the
human accepts this ADR (engineering-rules N1): `GABARIT_REVIEW_DATA_EXCLUDE=1`.
The R8 budgets then count code and documents only, matching what the
reviewer session actually reads. The deposits stay in the pull request as
the audit trail (ADR-0107 unchanged); they are simply not bundled.

## Options considered

- Keep the status quo and declare the split per PR (`## PR-level size`
  section, the current R8 escape): works, but every measurement-heavy PR
  re-declares it and the reviewer sessions still page over data.
- Move deposits out of the code PRs into data-only PRs: contradicts
  ADR-0107 ("by pull request like everything else"), and data-only PRs would
  hit the same budget.
- Exclude by file extension (`*.json` under bench/): too broad - the
  manifests and registries are documents worth reviewing; path-scoped
  exclusion is precise.

## Consequences

- Reviewer bundles shrink to reviewable content; R8 budgets measure what the
  session reads.
- The merge driver and the posted report keep counting tests-excluded lines;
  with the flag on, data-excluded too, and the report states the exclusion
  set explicitly so the counts stay interpretable.
- The backing issue (#167) carries `needs-human` until the owner accepts or
  rejects this draft.
