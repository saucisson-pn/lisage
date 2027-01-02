# Interface records

Every important interface of this project is declared by a versioned
record in this directory, following `docs/protocol.md` "Versioned
interface records" (owner directive of 2027-01-01, roadmap amendment
2.2.1, ADR-0101). One file per interface: `<name>.md`, named after the
interface, lowercase hyphenated.

## Record format

Each record carries, in this order:

1. **Purpose** - what the interface is for.
2. **Types and signatures**.
3. **Semantic invariants**.
4. **Reads/writes and effects**.
5. **Errors**.
6. **Usage example**.
7. **Conformance tests**.
8. **Reductions concerned** - rows of
   `docs/coverage/reduction-matrix.md` when they exist.
9. **Performance impact** - the per-notion performance matrix row when
   it exists.
10. **Rejected alternatives**.
11. **Cost of reverting**.

Plus a header: record version, date, and status (`declared`,
`evolving`, `retired`).

## Changelog

Every change to a declared interface appends an entry to
`CHANGELOG.md` in the same pull request as the change: date,
interface, record version from -> to, summary, pull request link, and
revert cost.

## After-the-fact presentation

Changes within a declared interface need no prior approval
(`docs/protocol.md` "Versioned interface records"): they land on green
CI and applicable reviews and are presented in the next human package
with the before/after diff, motivation, semantic and performance
impacts, tests, compatibility or migration notes, and the cost of a
revert. The human may request a correction or a revert. Structural
changes still carry a draft ADR inside the pull request.
