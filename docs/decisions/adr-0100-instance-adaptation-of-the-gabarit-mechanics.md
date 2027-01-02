# ADR-0100: Instance adaptation of the gabarit mechanics at the seed

- Status: draft (date-opened: 2027-01-01; acceptance per ADR-0011)
- Date: 2027-01-01
- Drafted at: the seed commit, on the owner directive of 2027-01-01 (chat).

## Context

`saucisson-pn/lisage` is instantiated from `saucisson-pn/gabarit` at
v0.15.0 (the template's `main`), with fresh repository history: no
template commit, ADR or worklog card is carried over (owner directive
of 2027-01-01). The previous instance of this project was renamed to
`saucisson-pn/lisage.back` and stays available as the behavioral
reference; nothing is harvested from it.

The template ships its agent-facing machinery in Python: the `gabarit`
drivers, published as the `saucisson-gabarit` package (ADR-0018) and
consumed here as a pinned dependency through the single `gabarit` CLI
surface (`uv run gabarit ...`, thin-sugar Makefile targets). On top of
that sit the uv environment, the pre-commit hooks, the python-flavored
gates and the `.vibe` runtime profile.

The product of this instance is not yet implemented: the product
toolchain and the first product issues are undefined at the seed. The
open question: which of the template's mechanics stay active at the
seed, which are inert until the product lands, and which the instance
will replace. Recording it once here instead of rediscovering it per
issue.

## Options considered

1. Copy the template repository with its history. Rejected: the owner
   directive of 2027-01-01 requires fresh history; a fork would also
   carry the template's own ADRs and worklog cards, which an instance
   must not hold (docs/rules.md numbering rule).
2. Vendor the drivers into the instance. Rejected: ADR-0018 makes the
   published package the single update path; a copy has no update path
   by construction.
3. Consume the pinned package, keep the protocol-level mechanics
   active, and hold the product-flavored mechanics inert until the
   product lands. Chosen.

## Decision

- **Active at the seed**: everything protocol-level, unchanged - the
  `gabarit` CLI drivers as the pinned `saucisson-gabarit==0.15.0`
  package, the uv environment that pins them, the pre-commit hook
  wiring (ruff, gitleaks, english subject, push gate), the `.vibe`
  runtime profile copied as scaffold, the agnostic gates
  (english-only, adr-sequence, ruff lint/format over the tooling
  environment, root inventory, conflict markers), the security gates
  (gitleaks, pip-audit, license gate over the locked graph), the
  worklog and ADR process, branch protections and their verification
  (`make verify-protection`), labels, Dependabot (ADR-0013).
- **Inert at the seed, activating with the first product issue**: the
  product-flavored gates (mypy strict, import-linter onion, pytest
  coverage floor) - disabled with reasons in `gates.yaml`; the mypy
  and import-linter pre-commit hooks - not wired (they target the
  template's `tools/gabarit` paths); the mutation workflow - not
  copied (nothing to mutate); the react license flavor - disabled (no
  react front).
- **Template-only, never copied**: the template's `tools/` tree
  (ADR-0018) - no copy of the drivers ever lives here; original
  instance tooling under `tools/` is a separate decision
  (ADR-0102, draft), the publish workflow (ADR-0018 instance clause:
  an instance runs no release machinery), the template's ADRs
  0001-0028 and worklog cards, the template's git history.
- **Pending adaptation**: the `.vibe` routing vocabulary (label lists,
  path patterns, model presets) is copied as scaffold; the instance
  adapts it in a later decision record when the product shape is known
  (ADR-0014).

## Consequences

- The seed's CI is the protocol-only subset and goes green from day
  one; the product chain extends it with the first product issue,
  before any product code lands. ADR-0104 refines this for the generic
  tooling: mypy strict and import-linter-tooling activate for `tools`,
  while the product-flavored gates remain inert until that issue.
- No copy of the drivers ever lives in this repository (ADR-0018); a
  driver fix is a Dependabot version bump of the pinned package.
- The product toolchain choice (language, linter, type checker, test
  runner) is an ADR-worthy decision that claims the next free number
  from 0101 when it is drafted.
