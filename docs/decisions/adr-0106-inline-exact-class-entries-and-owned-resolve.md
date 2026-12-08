# ADR-0106: Inline exact-class entries and owned resolve

- Status: **draft** (drafted by the agent in the M2-11 pull request, issue #23;
  only the human owner accepts it - ADR-0011)
- Date opened: 2026-12-07

> Re-carried from the original repository (adr-0104, the draft behind
> the MEM-16 pull request, issue #132 there), adapted to this
> workspace: the owned `Pool::resolve` was already acquired at M2-5
> (the arena landed with `resolve -> Result<Form, _>` and no ~100 call
> sites to migrate), so what M2-11 adds is the inline storage itself,
> the narrowed keys, and the compaction corrections the original left
> open.

## Context

MEM-16 declares a key width per level and requires the stride of the
exact classes to drop to `8·d + header` - one `(u32, NodeId)` per arc
instead of a boxed run - verified by a static test, with no loss on
open domains (the key run path unchanged).

In the original repository the stride criterion clashed with a frozen
`resolve -> &Form` API; the owner delegated to the architecture-change
path. Here the contract of M2-2 already returns an owned form, so the
criterion is implementable directly; the open questions become the
narrowing contract and what the stored entry owes the compaction.

## Decision

1. **Exact classes store arcs inline.** The entry of an exact class
   `d` is `InlineEntry<d> { plan, live, level, arcs:
   [(u32, NodeId); d] }`, slot stride exactly `8 + 8·d` bytes (header:
   `plan` + `live` + `level`, padded to 8, asserted by the static
   stride test). The key is stored in its narrowed 32-bit form (the
   ordinal rank of the key in its level, `KeyAlgebra::rank`), lossless
   on bounded domains. The terminal class 0 and the catch-all class
   keep the `NodeEntry` with the full form - the key run path is
   unchanged on open domains (no rank: the entry is not
   representable, the node routes to the catch-all).
2. **`Pool::resolve` returns an owned `Form`** (acquired at M2-5, no
   migration here): an exact-class entry holds no `Form`, so
   resolution rebuilds it, widening the narrowed keys back
   (`KeyAlgebra::unrank`, bounded by the cardinality). The hot paths
   inside the pool (unique-table `same_form`, GC marking, compaction
   rewrite) use borrowed accessors on the arena entry contract and
   never rebuild a form.
3. **The rebuild does not reapply the dense-family choice.** An exact
   entry resolves to the sorted run family, whatever family the
   submitted form carried: an exact-class form is never dense
   (PERF-3 routes the dense family to the catch-all), the chain of
   M2-5 hashes the submitted form, and a resolve that re-densified
   would desynchronize the unique-table probe from the stored entry.
   The inline storage is a memory layout, not a second normalization.
4. **The unique table is unchanged semantically** (ADR-0105 invariant
   1, statement C1): the hash-consing key remains the full-width
   semantic form; equality is decided through the stored entry,
   widening the narrowed keys - the form is never cloned into the
   table. The compaction **rebuilds** the table (records re-hashed
   under the new identifiers): a remapped entry kept under its old
   hash would break C1 silently.
5. **The compaction rewrites the stored targets.** The entries learn to
   remap their arc targets (`remap_targets`): the compaction of the
   pool rewrites every stored target through the remap, then rebuilds
   the unique table. The original left the stored targets dangling
   after the renumbering; this is the correction, with the bases, the
   index and the terminals remapped on the same pass.

## Consequences

- Memory: an exact-class node of degree `d` costs `8 + 8·d` bytes per
  slot instead of a boxed `NodeEntry` plus a boxed run of `12·d` bytes
  - roughly a 2-3x reduction on small degrees, measured by the
  `bytes_per_node` counter against the 64-byte locality budget of
  statement C5.
- `resolve` allocates a run per call on exact classes; callers that
  only iterate arcs pay one allocation per resolved node. The pool's
  own hot paths do not go through `resolve`.
- The class of a node depends on the narrowability of its keys, not
  only on its degree: a small-degree node on an open-domain level, or
  over an algebra without `rank`, routes to the catch-all class. The
  class map itself (width `b`, frozen window) is unchanged.
- The layout toggle (`layout_inline`) moves every node to the
  catch-all and back: same node counts either way (C1), only the
  container differs - the instrument the M2-15 gate reads.
- The stride test is static (`size_of::<InlineEntry<d>>() ==
  8 + 8·d` for every `d` of the window): a field that grows silently
  fails the build, not a benchmark.

## Alternatives rejected

- Keep the boxed run and narrow only its keys (8 B/arc): the stride
  criterion `8·d + header` would not be met - the port exists for the
  stride, not for the arithmetic.
- A borrowed `NodeView` as the resolve return type: avoids the
  per-call allocation but rewrites the call sites' patterns; the
  owned `Form` keeps the contract of M2-2 untouched, and the hot paths
  use borrowed accessors anyway.
- Rehashing the unique table in place after the compaction instead of
  rebuilding it: keeps the tombstones' slots and their stale hashes
  reachable; the rebuild is one pass over the live records and gives
  the profiler an honest `unique_len`.

## References

- Original repository: adr-0104 (draft, MEM-16) - the numbering map
  carries the correspondence.
- New ADR-0105 (arc storage port, per-controller-instance layouts,
  this pull request); new ADR-0103 (core interface, M2-2).
- Issue #23 (M2-11); issue #27 (M2-15, the gate).
