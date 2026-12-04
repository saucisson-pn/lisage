# ADR-0100: Rust adaptation of the gabarit mechanics

- Status: draft (date-opened: 2026-12-04; acceptance per ADR-0011)
- Date: 2026-12-04
- Reserved by: rebuild plan v3, ADR numbering map (`numbering-map.md`);
  drafted in full at milestone item M1-2 together with the workspace
  skeleton.

## Context

`saucisson-pn/lisage` is instantiated from `saucisson-pn/gabarit` (rebuild
plan v3). The template ships its agent-facing machinery in Python: the
`gabarit` drivers, published as the `saucisson-gabarit` package (ADR-0018)
and consumed here as a pinned dependency through the single `gabarit` CLI
surface, plus the uv environment, the pre-commit hooks and the python
gate flavors. The product of this instance is Rust: eight workspace
crates (lang, algebra, plan, core, backend, bench, reader, web) plus a
`web/` front outside the workspace, landing with M1-2.

The open question this ADR records once, at M1-2: which of the
template's Python-specific mechanics stay active in a Rust product,
which are inert, and which the instance replaces (for example the
python-flavored quality gates that M1-3 re-founds on the Rust
verification chain: rustfmt, clippy, nextest, llvm-cov).
