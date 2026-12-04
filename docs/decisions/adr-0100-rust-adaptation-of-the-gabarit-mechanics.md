# ADR-0100: Rust adaptation of the gabarit mechanics

- Status: draft (date-opened: 2026-12-04; acceptance per ADR-0011)
- Date: 2026-12-04
- Drafted at: M1-2 (issue #2), reserved by the rebuild plan v3 numbering map.

## Context

`saucisson-pn/lisage` is instantiated from `saucisson-pn/gabarit`. The
template ships its agent-facing machinery in Python: the `gabarit` drivers
(review, merge-pr, probe-merge, sync-main, verify-protection, night, day,
english-only, adr-sequence, audit-cards, labels, license-gate), published
as the `saucisson-gabarit` package (ADR-0018) and consumed here as a pinned
dependency through the single `gabarit` CLI surface (`uv run gabarit ...`,
thin-sugar Makefile targets). On top of that sit the uv environment, the
pre-commit hooks, the python-flavored gates (ruff, mypy, pytest coverage,
import-linter, pip-audit, license gate) and the `.vibe` runtime profile.

The product of this instance is Rust: a cargo workspace of eight crates
(`crates/lang`, `crates/algebra`, `crates/plan`, `crates/core`,
`crates/backend`, `crates/bench`, `crates/reader`, `crates/web`) plus the
`web/` React + Vite + TypeScript front, deliberately outside the workspace
with its own committed lockfile.

The open question: which of the template's Python-specific mechanics stay
active, which are inert, and which the instance replaces. Recording it once
here instead of rediscovering it per issue.

## Options considered

1. Port the drivers to Rust and drop the package. Rejected: ADR-0018 makes
   the package the single update path for every instance; a local port
   forks the protocol and drifts from it.
2. Strip the Python tooling entirely. Rejected: the protocol drivers must
   run somewhere, and deleting them removes the merge-criteria enforcement
   (review report, fast-forward refusal, protection gate) the constitution
   relies on.
3. Keep the protocol drivers as the pinned package, replace only the
   product-side quality chain. Chosen.

## Decision

- **Adapted (kept, active)**: everything protocol-level, unchanged — the
  `gabarit` CLI drivers, the uv environment that pins them, the pre-commit
  hook wiring, the `.vibe` runtime profile, the agnostic gates
  (english-only, adr-sequence, root inventory, gitleaks secret scan), the
  worklog and ADR process, branch protections and their verification
  (`make verify-protection`), labels, Dependabot (ADR-0013).
- **Inert at the seed, replaced at M1-3**: the python-flavored product
  gates (ruff, mypy strict, pytest coverage floor, import-linter onion,
  mutmut, pip-audit/license gate over the product graph). M1-3 re-founds
  the verification chain on the Rust toolchain — rustfmt, clippy
  `-D warnings`, nextest, llvm-cov threshold, cargo-deny/audit, criterion
  smoke, and the web harness (tsc + vitest + eslint) — with one CI job
  replaying the local chain. The uv environment stays for the drivers
  themselves; its product-gate roles end with M1-3.
- **Replaced**: mutation testing moves from mutmut to cargo-mutants on the
  core kernel (M1-4). The notify brick has no Rust equivalent yet; the
  credentials middleware at M3-2 carries the local-validation equivalent.

## Consequences

- The repository keeps two toolchains by design: uv/python for the protocol
  drivers only, cargo/node for the product. CI runs both, and the required
  `quality gate` / `security gates` contexts cover the two.
- No copy of the drivers ever lives in this repository (ADR-0018); a driver
  fix is a Dependabot version bump of the pinned package.
- The seed's CI is the protocol-only subset; it goes fully green from day
  one, and M1-3 extends it with the Rust chain before any product code
  lands.
