# Worklog: feat/socle-full-reductions (2026-12-19)

Agent session, branch cut from daily (96d3f3e). No pull request opened, at
the owner's instruction. Code unverified: no Rust toolchain and no network in
the authoring environment; make check is owed before any merge.

## Commits

- b4bb9dc docs(nomenclature): the keys face of R-section is wired in the
  rebuild pool. Corrects the overview table, section 4 and the
  state-of-the-code paragraphs; scopes the paragraph that cites the original
  repository's code identifiers.
- 6b2940d feat(core): observe R-section firings in the chain narration.
  ReductionRule::Section, emitted in chain_node for a stored rebased form,
  not for a collapsed one; test observers and the chain-order expectations
  updated. Supports issues #179 and #186.
- this commit docs(adr): ADR-0114 draft (channel terms, functional R-fix,
  full-reduction family, cyclic MCC charges, measurement protocol).

## Not done, deliberately

- The channel-term code itself (arena create migration, reduction::fix law,
  reading path): a core-contract rewrite that cannot be compiled here is
  delivered as an ADR draft instead of pushed code.
- The full-reduction family profile, the cyclic charges, the bench lane and
  the saturation-kernel event translation: specified in ADR-0114, not
  implemented.
- docs/decisions/numbering-map.md not updated for ADR-0114.

## Needs-human

- Run make check on the branch; the updated event vectors in
  the_observer_sees_the_chain_in_order were derived by reading chain_node,
  section and the Z_3 test group, not by running nextest.
- Accept or amend ADR-0114; decide on reopening the deferred MCC/BENCH-MC
  fronts.
