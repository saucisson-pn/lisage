# ADR-0102: SOCLE reduction chain (five rules as a total chain, adjacent guards)

- Status: **draft** (drafted by the agent in the M2-5 pull request, issue #17;
  only the human owner accepts it - ADR-0011)
- Date opened: 2026-12-07

> Re-carried from the nomenclature of the reduction rules of the minimal core
> (docs/nomenclature-of-reduction-rules-the-minimal-core.md, sections 2-6),
> which stays the source of truth for the rule semantics; this record fixes
> the execution discipline this workspace adopts: one total order, adjacent
> guards, no confluence replay.

## Context

M2-5 (issue #17) lands the arena: hash-consed canonical storage keyed on
(anchor, reduced form) - the controller is constant per pool instance
and stays out of the key. A creation must reduce a submitted form
to its canonical representative before the unique table keys on it. The
nomenclature gives five rules - R-fix, R-section, R-absorb, R-transparent,
R-share - and proves confluence through adjacency lemmas over an arbitrary
application order. The original repository applied the rules with
arbitrary-order confluence; statement C9 demands the chain be a function:
one canonical result per form and channel history.

## Options considered

1. Arbitrary-order application with the four adjacency lemmas: the
   nomenclature's proof method, but it leaves the implementation free to
   pick orders, so the function property rests on the lemmas holding at
   every grain.
2. A rewrite system with normalisation by evaluation: no evaluator exists
   at this grain and none is needed.
3. A fixed total order executed once per creation, adjacent guards: the
   order the nomenclature itself states (section 6).

## Decision

1. **The chain is total and runs once per handle creation**:
   R-fix < R-section < R-absorb < R-transparent < R-share, children before
   parents. There is no confluence argument to replay: the validity rests
   on the adjacent guards alone (R-fix at the seam before everything that
   refers to the base it fixes, R-section before R-absorb, R-absorb before
   R-transparent, R-share last).
2. **R-fix runs at the seam** (nomenclature section 5): the fixing faces
   erase the accumulation of the channel on the incoming edge. No contract
   type carries the fixed term at this grain (the fingerprint carries its
   footprint); a non-Off policy reaching the seam is a configuration the
   chain cannot serve and fails the assertion. The faces land with the
   channel terms.
3. **R-section rebases through the designated group, and the skeleton
   resolves the R-section/R-absorb adjacency**: the base argument is
   chosen on the skeleton (the non-default edges), the same translation
   then applied to the whole edge set through the reading `section_arcs`.
   The literal reading - min = 0 over the whole arc set - breaks
   idempotence once R-absorb removes the minimal edge: {0 -> F, 1 -> T}
   stores {1 -> T} (the default edge at 0 disappears), and the re-chain of
   {1 -> T} rebases to {0 -> T}, a second spelling of the same object. The
   skeleton keeps the base a structural datum of the stored form, the
   chain a fixed point over (node, edge argument), and the orbit spellings
   of one form merged at the table.
4. **R-absorb then R-transparent** over the sectioned form, by target
   (generalized) or by value (the designated key only, the R-default
   spelling), the empty or covered-unanimous form collapsing onto its
   target; the guards are the nomenclature's sections 2 and 3.
5. **R-share is the unique table**, keyed on (anchor, reduced form) - the
   controller is constant per pool instance and out of the storage key:
   the pool stays blind, no channel history enters storage, and the
   base argument rises onto the incoming edge - returned by the creation,
   so the reading `section_arcs` restitutes the submitted keys. A chain
   landing through a collapse returns the target's own base (the collapsed
   form was never stored).
6. **Identifiers of the original stay the traceability reference** (D-abs,
   D-trans, R-collapse, R-default: nomenclature section 8): targets of the
   specification, not renames of this workspace.
7. **PBT over pinned enumerations** (the M2-4 suite): the chain being a
   function is pinned over the (form, channel history) grid - every
   single- and two-arc form over the small universe, the pinned three-arc
   and coverage forms, four histories per group encoding - as constants,
   never as sweeps; a counterexample lands as a constant.

## Consequences

- `CycleGroup` gains `rebase`, the writing direction of the section (the
  reading direction `section_arcs` stays); the pool consults the group
  through the writing direction at every creation.
- The section base of each node is remembered by the arena, a per-node
  structural datum like its level, not a channel-history term.
- The mutation gate (`cargo mutants` on `lisage-core`) exercises the chain
  through the arena tests: every guard of every rule is observable.
- The contract amendments of the interface (nominal controller identity
  as data of the pool instance, `rebase` on the group) ride this chain.

## Rejected alternatives

- Arbitrary-order confluence: leaves the execution order free, so the
  function property (C9) rests on lemma replay at every grain; the total
  chain makes the adjacency structural instead.
- The literal section (min = 0 over the whole arc set): not idempotent
  once absorption removes the minimal edge (found by simulation before
  any Rust ran).
- Folding the skeleton into the group contract: the group acts on keys;
  the default terminal is pool data (D^def is interned first), so the
  skeleton belongs to the chain, not to the group.
