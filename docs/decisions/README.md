# Architecture Decision Records

An ADR records **why** a choice was made, so it can be revisited later
with the original reasoning in hand - not to freeze it.

## Process (MADR-lite)

Each ADR is one file, `adr-NNNN-short-name.md`, containing:

- **Status**: `accepted` (or `superseded by adr-NNNN`).
- **Date**: the decision date.
- **Context**: the forces at play.
- **Options considered**: with explicit trade-offs, including the
  rejected ones and why.
- **Decision**: the chosen option.
- **Consequences**: including the negatives - every decision has some.

## Rules

- In an instantiated repository, accepted ADRs are **never edited**:
  a reversal is a new ADR that references and supersedes the old
  one. The template is the exception: it may edit its own ADRs,
  accepted ones included, so they follow the code and projects
  instantiated from the template never inherit dead paths. The
  authorization is the template's alone - every instantiation
  freezes its ADRs (owner's arbitration of 2026-11-27).
- Superseded ADRs flip their status to `superseded by adr-NNNN` and
  stay in the repository; ADR numbers are never reused. A removal
  would open a series gap the adr-sequence gate fails on (issue
  #21): the gate is the newer rule, it wins.
- **Numbering** (docs/rules.md, by repository role): the template's own
  decisions number `0001`-`0099`. A project
  instantiated from this template commits only its own,
  project-specific decisions, numbered from `0100` upward, so a
  template update can add new template decisions without ever
  colliding with the project's.
- ADRs are constitutional files: agents may **draft** a new ADR inside
  a pull request, but only the human owner accepts it. Draft status is
  explicit at the top of the file.
- "ADR-worthy" changes are on the strict escalation list
  (`docs/protocol.md`).
- The ADRs are **language- and tool-agnostic**: they record the ideas.
  The concrete tools of an instance (its language, linter, type
  checker, test runner) apply the ideas; the template's own Python
  tools are the worked example.

## Index

The instance's own decision series starts at 0100 (docs/rules.md); the
template's decisions (0001-0099) live in the template repository and
are not copied here. Reservations are recorded in `numbering-map.md`.

| ADR      | Decision                                                      |
| -------- | ------------------------------------------------------------- |
| [0100](adr-0100-instance-adaptation-of-the-gabarit-mechanics.md) | Instance adaptation of the gabarit mechanics at the seed (draft) |
| [0101](adr-0101-g0-scoping-decisions.md) | G0 scoping decisions for the lisage rebuild (draft, owner rulings recorded 2027-01-01, acceptance pending) |
| [0102](adr-0102-local-witness-clones-and-instance-tooling.md) | Local witness clones under an ignored directory, and original instance tooling under `tools/` (draft) |
| [0103](adr-0103-instance-local-review-passes.md) | Instance-local semantic and experimental review passes (draft) |
| [0104](adr-0104-python-tooling-and-rust-product-gates.md) | Python tooling gates, Rust product gates, and the memory-runner test-layout exception (draft) |
