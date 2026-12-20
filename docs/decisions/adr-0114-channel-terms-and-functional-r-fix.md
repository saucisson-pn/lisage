# ADR-0114: channel terms and a functional R-fix (draft)

- Status: draft (only the human owner accepts it - ADR-0011 doctrine)
- Date opened: 2026-12-19
- Branch: feat/socle-full-reductions (no pull request opened by the author)
- Author: agent session, unverified (no Rust toolchain available)

## Context

R-fix is the only rule of the minimal core that cannot be activated.
[reduction.rs](../crates/algebra/src/reduction.rs) serves FixingPolicy::Off
alone and asserts on any other policy: the fixed term is carried by no
contract type yet. [ADR-0103](adr-0103-core-interface.md) decision 10 lists
the clauses to carry into the contract (position resynchronization, key
resynchronization, the delta clause of coverage transported by the constant,
the term in the controller fingerprint). The fingerprint already has the
slot (Fingerprint::compose takes fixing_term), the FixingPolicy enum already
declares PositionFixing, KeyFixing and PositionAndKeyFixing, and
CycleGroup::invert already states the R-fix barrier: renormalization between
two fixing seams requires the inverse.

The nomenclature correction on this branch (commit b4bb9dc) establishes that
the keys face of R-section is wired and consulted by the pool; R-fix is the
remaining unwired rule, and with it the position channel that the philosophers
seams and the sliding window need.

## Decision (items 1-3, 5 and the pinned grid of 6 implemented on this branch;
item 4 partially: the Shift reading is the existing section_arcs, the Fixing
reading pins the base to its constant. Status stays draft: acceptance is the
owner's, ADR-0011)

1. A channel term type in lisage-algebra (interface.rs):
   `ChannelTerm<Argument> { Shift(Argument), Fixing(Argument) }`.
   The incoming edge carries a term; the stored form never does (blind pool).
2. The composition law: Shift after Shift composes through the group;
   Fixing after Shift = Fixing (the constant erases the accumulation); the
   section base composes only onto Shift terms, a Fixing term pins the
   reading base to its constant.
3. Creation migration: `create_term(&ChannelTerm<C::Argument>)` becomes the
   full entry of the arena; the existing `create(&C::Argument)` stays as the
   Shift shim so that existing controllers compile unchanged. Under Off, a
   Fixing term reaching the seam becomes a typed rejection instead of the
   current policy assertion.
4. Reading: section_arcs applies to Shift terms; a Fixing term pins the base
   (position face) or the key (key face). Renormalization between two fixing
   seams requires the group inverse (existing barrier, decision 8).
5. Observation: ReductionRule::Fix, emitted at the seam when a Fixing term
   erases a non-neutral accumulation. ReductionRule::Section lands on this
   branch (commit 6b2940d).
6. Validation: the PBT grid extended to (form, history x fixing constant),
   pinned as constants, never sweeps; the chain-function property (C9)
   extended to terms; mutation baseline updated; differential triptych
   verdicts unchanged.

## The full-reduction family (proposed profile)

A controller profile in the style of the bench ZDD/MTBDD profiles
(crates/bench/src/zdd.rs): collapse_active, default_active and
generalized_absorption on, a designated group per model, a fixing policy per
model, the default payload per model. The fingerprint covers every axis, so
per-model configurations coexist and memoize safely. Until section 2 lands,
the family exercises four rules of five; R-fix stays Off and the assertion
prevents accidental activation.

## Cyclic charges and MCC candidates (proposed)

Encoding condition: R-section (keys face) only fires when the keys of one
level carry a group action. The current reach encoding (one level per place,
keys = token counts) cannot exercise it. The charge must encode ring cells as
keys of one level, as crates/bench/src/cycle.rs sketches on the original
line. Candidate models of the Model Checking Contest, names checked against
the 2018-2023 analysis (Behind the Scene of the Model Checking Contest):

- CircularTrains: ring of track segments, rotation-equivariant dynamics; the
  reachable state space is rotation-closed, so orbit sharing is maximal.
  Neighbor-segment accesses give the seams where R-fix fires.
- Kanban: loop of production stations, cards circulating; keys = station
  positions under a cyclic group.
- Philosophers (already in the corpus) under the cyclic cell encoding: cells
  as keys under Z_n, and the only candidate combining R-section with R-fix
  (take_forks writes the neighbor cell absolutely, at the seam).
- TokenRing: deferred, colored net, requires the unfolding front first.

The ring symmetry of CircularTrains and Kanban is a reading of the models,
not a verified property of the PNML instances; confirm on the instances
before encoding.

## Measurement protocol (proposed)

A profile switch on the reach lane, an ablation matrix (one rule off at a
time on the full family), the standing campaign rules (1 GB cap, machine
fingerprint, cross-machine ratios only), the cross-check that satisfactions
stay identical across profiles while node counts are the measurement, deposits
in bench-results, and the per-rule histogram of issues #179/#186 to attribute
any gain. Reopening the deferred MCC and BENCH-MC fronts is a needs-human
decision: the adopted rebuild plan defers them after closeout.

## Needs-human

- Acceptance of this ADR.
- Running make check on this branch (nextest, clippy, mutants): the authoring
  environment had no Rust toolchain and no network.
- The decision to reopen the deferred MCC/BENCH-MC fronts.
