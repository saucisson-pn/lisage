# ADR-0104: Memory observability (trace v1 events)

- Status: **draft** (drafted by the agent in the M2-9 pull request, issue #21;
  only the human owner accepts it - ADR-0011)
- Date opened: 2026-12-07

> Re-carried from the original repository (the memory observability draft
> behind PR #399 and #400), adapted to this workspace: the level memory of
> M2-8 (new, no original counterpart) replaces the original memo table, and
> the trace vocabulary is English here - the original French v0-v7 lines are
> rejected by the wire gate by name.

## Context

M2-9 (issue #21) makes the kernels observable: the runner, the saturation
kernels and the level memory of M2-8 narrate into an Observer, and
lisage-reader carries the wire (English v1), the replay kernel and the
deterministic SVG. The questions: where the observability of the level
memory sits, what a traced value carries, and what the wire promises.

## Options considered

1. Hooks inside `MemoryLevel`: the memory would know the observer, every
   read and write narrated from the inside.
2. A probe around the memory (a `MemoryProbe` handed through
   `PhiOutContext`): the memory stays inert, the reads of `phi_out`
   narrate through the probe when an observer listens.
3. No memory observability in v1.

## Decision

1. **The probe, not the hooks**: `MemoryProbe` wraps a borrowed
   `MemoryLevel` and an optional observer; `phi_out` reads through it
   (`MemoryRead`, the miss elided), the kernel-side emission stays
   observer-gated. The memory keeps no observer field: the vocabulary pool
   (M2-5) stays frozen, and a memory borrowed without an observer narrates
   nothing.
2. **The S channel**: one `Synthesized` per completed visit - full visits
   and memo hits alike, the invariant `count(Synthesized) ==
   count(VisitExit)` replayed and enforced. A parent never aggregates an
   entry it has not shown.
3. **The memory state**: one `MemoryState` per operation, emitted just
   before `OpEnd`; the `(0, 0)` witness of a nil memory reads as
   itself.
4. **`TraceVal` bounded, no Fragment**: integers, texts (256-character
   cap), sets and maps (64-token cap, the sentinel `Elided`); the values
   format eagerly on the observed path only, the emission being
   observer-gated, default off.
5. **Spans thread-local** (a stack of identifiers, a `SpanGuard` closing
   on drop): the error paths close their spans, nested kernels share one
   timeline per thread; the span identifiers are unique per process and
   never compared across processes.
6. **The wire is English v1** (lisage-reader): one JSON object per line, a
   pinned field order, a hand-written JSON subset, no serde. The gate keys
   on "version" and rejects the foreign French family by name - a line
   keyed on "v" errors as `ForeignVersion` whatever the number (the v0-v7
   format of the original repository); any other version errors as
   `UnsupportedVersion`. The memory state renames to memory_version on
   the wire because the schema key "version" is taken by the gate.
7. **The replay kernel enforces the invariants** (the span discipline and
   the S channel break the replay by name), and the SVG renders
   deterministically from the replay: the layout computes once, the front
   embeds the SVG and never redoes it.

## Consequences

- The type of `PhiOutContext.memory` changes to the probe; `read` keeps
  its signature, the callers of M2-8 compile unchanged.
- The Observer port grows one default method (`on_trace`); the pool-side
  `CoreEvent` vocabulary stays frozen, the no-op observers stay no-op.
- The wire, the replay and the SVG carry no new dependency (no serde): the
  gate, the parser and the renderer are pinned by tests, including one
  exact line and the rejection of the foreign family v0 to v7.
- Costs: eager formatting on the observed path (bounded by the caps), span
  identifiers not comparable across processes (they never leave the
  process paired with a timeline), and the trace stays sequential (lane 0)
  until the parallel milestones.

## Rejected alternatives

- Hooks inside `MemoryLevel`: the memory would hold an observer it never
  uses alone, and the pool-side vocabulary would creep into the kernel
  memory; the probe keeps the boundary.
- Lazy fragments (the original vocabulary): the values would carry thunks
  across the Observer port; the eager formatting stays on the observed
  path, bounded by the caps.
- No memory observability in v1: the falsification workflows of the level
  memory (the token of M2-8) would read blind.
