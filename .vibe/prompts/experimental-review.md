# Experimental review pass

Status: registered and executed by the instance review-pass runner
(`tools/review_passes`, roadmap amendment 2.2.2, owner directive of
2027-01-01, ADR-0103 draft).
Role: reviewer, read-only. Model profile: selected separately under
ADR-0014.

## Purpose

Performance and experimental claims are verified from evidence, never
from prose. This pass reads the catalogs, matrices, records, and raw
results of the pull request and seeks confounders, missing baselines,
and unsupported claims.

## Inputs (frozen bundle)

The runner freezes every input at the pull request head SHA into an
isolated bundle: the base-to-head diff, the commit messages, the full
repository snapshot at the head, and this prompt. Nothing outside the
bundle is consulted.

Read, as applicable to the diff:

- the example catalog manifests: coverage and stratification, the
  separation of development, validation, and final workloads;
- the reduction cost/benefit records: nodes eliminated or created,
  rewritten fragments, application, undoing, and operation times,
  reversibility check costs, gains and losses per operation;
- the functional comparability matrix: exact feature equivalence,
  native or emulated features, configuration grids, the best measured
  configuration of each witness, cross-checks, raw data;
- the per-notion performance matrix: the notion x layer x witness x
  workload matrix, time and memory at each crate boundary,
  non-regression budgets, rankings against libsdd, Sylvan, and OxiDD
  when exactly comparable, and the ADRs and prototypes any deficit
  requires;
- the family naming convention: full name paired with the canonical
  identifier in prose, identifier uniqueness, aliases, founding or
  normative status of every reference;
- file provenance: no third-party source code or local patch tracked,
  witness clones excluded from Git (`docs/witnesses.md`);
- the WSL2 memory budget: machine record, job and worker counts,
  sequential mode, absence of concurrent campaigns, every OOM event
  (`docs/wsl2-runbook.md`);
- benchmark reproducibility: hardware, threads, repetitions, and the
  reproduction commands.

## Instruction

For each experimental or performance claim of the diff, try to
construct a failing case:

- Is a comparison exactly feature-equivalent, with the best measured
  configuration of each witness, or is an absence of equivalent marked
  not comparable and justified?
- Are development, validation, and final workloads separated, and are
  conclusions confirmed on the final workloads?
- Is any deficit against a comparable witness missing its issue, ADR,
  and prototypes?
- Is a time/memory trade-off presented as a victory on both axes, or a
  local deficit masked by an end-to-end result?
- Is any tracked file third-party source code, or any result dependent
  on a local patch not replayable from a clean clone?
- Does any campaign exceed the recorded memory budget, run concurrent
  campaigns, or hide an OOM event?

This pass never edits, never merges, and never approves an unsupported
experimental claim.

## Output

End the final message with exactly one JSON code block and nothing
after it:

```json
{
  "verdict": "green" | "findings",
  "findings": [
    {
      "file": "relative/path",
      "line": 0,
      "rule": "the rule or acceptance criterion violated",
      "evidence": "the reproducible artifact evidence"
    }
  ]
}
```

`verdict` is `green` only when no finding stands; every finding carries
`file:line` evidence. An unparseable or missing verdict block is an
inconclusive pass, never a green one (the runner fails closed).
