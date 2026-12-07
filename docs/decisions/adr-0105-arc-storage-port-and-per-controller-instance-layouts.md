# ADR-0105: Arc storage port and per-controller-instance layouts

- Status: **draft** (drafted by the agent in the M2-11 pull request, issue #23;
  only the human owner accepts it - ADR-0011)
- Date opened: 2026-12-07

> Re-carried from the original repository (adr-0103, the draft behind the
> MEM-1 pull request, issue #117 there), adapted to this workspace: the
> pool here is already per-controller-instance (`Arena<C>`, M2-5, new
> ADR-0103), the tag arbitration of the original MEM-13 is carried with
> the port as decided, and the layout toggle of the original MEM-19 lands
> as a pool field asserted before any interning.

## Context

M2-11 (issue #23) ports the arc storage behind an `ArcStore` /
`ArcStoreBuilder` port and gives each controller instance its own node
layout, so that layout effects become measurable per class of diagrams
instead of being global. The two findings of the original critical
analysis drive the track:

- **Content addressing vs. usage addressing** (the DD/IR design note,
  sections 4.4 and 4.6): hash-consing assigns identities by content,
  placement wants to arrange by usage; the default creation-order layout
  captures construction affinity, not operational affinity. Measuring
  the difference requires layouts to be switchable *per class*, which a
  single flat arena cannot express (compaction on/off must be controlled
  against density and hashing effects).
- **Order/operations entanglement** (the design note, section 5.3):
  inter-level information must be stored somewhere; co-locating it with
  the node solves the semantic and the locality problem together. The
  arc store is where that co-location lands, so its layout is part of
  the physical plan, not an afterthought.

Current state at M2-10: `lisage-core::arena::Arena<C>` is a
hash-consed pool keyed by the semantic form (M2-5, new ADR-0103) with
the trace narration of M2-9; `NodeId(u32)` is assigned in creation
order; the workspace graph is pinned by the boundary test of
`lisage-bench` (the needles of that test follow the interface).

## Options considered

1. **Keep one flat arena, switch layouts globally.** Rejected: a
   global layout switch conflates the classes (design note, section
   4.6, pitfall 1) and makes the confrontation runner of M2-15 unable
   to attribute an effect to a class of diagrams.
2. **Per-class arenas behind an `ArcStore` port, tripartite `NodeId`
   (chosen).** The class map is frozen at pool creation; the identifier
   carries the class so a handle is self-describing and the store
   routes without a lookup.
3. **Fully dynamic class map (classes created at runtime).** Rejected:
   breaks identifier stability - a class bit pattern assigned twice
   would recycle identifiers - and makes the frozen class map
   unverifiable.

## Decision

The port is governed by **seven invariants**:

1. **Hash-consing key = semantic form.** The unique table is keyed by
   the semantic form at its anchor; two nodes with the same key are
   the same node (statement C1). No layout decision may change the
   key. Equality is decided through the stored entry - the form is
   never cloned into the table.
2. **Frozen class map.** The set of classes and their layouts is fixed
   when the pool is created (`ClassMap::new`, assertion-checked);
   adding a class afterwards is a new pool, never a mutation of the
   live one.
3. **Identifier space never recycled.** `NodeId` is append-only
   between compactions; compaction renumbers and records the remap
   table; a stale identifier is an `UnknownNode` error, never a silent
   reuse.
4. **Verifiable core/algebra boundary preserved.** The `ArcStore` port
   lives in `lisage-algebra` next to `Pool`; `lisage-core` implements
   it; the boundary test keeps pinning the workspace graph. The
   needles of that test follow the interface: the M2-11 port re-anchors
   them (the `controller_id` amendment of M2-5 had left a stale
   needle, red since the #77 line; this is the correction, disclosed
   in the pull request).
5. **The key algebra is runtime data.** Cardinalities, defaults, ranks
   and the sweep width are declared by the `KeyAlgebra` instance and
   read at runtime; nothing about the layout is hard-coded in the
   store. An open domain cannot be derived: it falls back to the low
   default unless the algebra declares an overload
   (`declared_class_bits`).
6. **Tripartite identifier budget.** `NodeId(u32)` = **tag bits
   (highest) + class bits + index bits (low)**, see the sizing below.
7. **Order: interface - tests - implementation.** The port and the
   class bits land first, then the node form carries the run families,
   then the two-plane pool, then the C5 property instantiated (the
   execution model of the rebuild plan).

### Sizing: the tripartite budget of the identifier

`NodeId` is a `u32` split into three fields, tag on top:

| Field | Width (default) | Role |
| ----- | --------------- | ---- |
| tag   | 4 bits          | bit 0 = complement, bits 1..=3 = the shift nibble of M4-2 (see below) |
| class | `b` bits, runtime-derived (8 max) | index into the frozen class map |
| index | `32 - 4 - b` bits | position inside the class arena |

The class width `b` is **not** part of the identifier layout: it is the
smallest integer with `2^b - 2 >= max C(l)`, derived from
`cardinality()` over the declared sweep (`sweep_levels`) at runtime,
with a compile-time window `b_max` (default 8, `CLASS_BITS_MAX`) and a
catch-all class `2^b - 1` beyond the window, without loss of
correctness. Class 0 carries the terminals; class `d` in `1..=2^b - 2`
is the exact class of degree `d`; a degree beyond the window, or a key
that does not narrow, lands in the catch-all. Known sizing figures of
the corpus: the ring axis (five legal cells) derives `b = 3`; an open
domain keeps the low default `b = 1` with every non-terminal degree in
the catch-all, correct but without exact classes.

#### Tag arbitration - carried as decided

The 4-bit tag field is **reserved unconditionally** at the top of the
identifier, not borrowed from the class bits on small domains:

- The class width `b` is runtime data (algebra-dependent), so
  borrowing class bits would make the identifier layout depend on the
  domain size - two pools over different algebras would split the same
  32-bit space differently, and a handle could not be read without its
  pool's `b`. A fixed tag width keeps the layout pool-independent and
  the decoder parameterized by `b` alone.
- Cost: the index field loses 4 bits. At the typical `b = 3` the index
  keeps 25 bits (about 33M nodes per class); at the window maximum
  `b = 8` it keeps 16 bits (about 65k per class) - the same order as
  the negative recorded below, accepted deliberately.
- Split inside the tag: bit 0 is the complement bit (CUDD-style edge
  transformer), bits 1..=3 the per-arc shift nibble of M4-2 (shift
  amount 0..=7). The two uses are disjoint
  (`TAG_COMPLEMENT & TAG_SHIFT_MASK = 0`), so a complemented edge can
  still carry a shift.

## Consequences

- Every pull request of the memory track cites ADR-0105 in its body.
- The reviewer can verify each invariant independently: (1) by the
  unique table's key path, (2) by the assertion in `ClassMap::new`, (3)
  by the gc tests of the arena (a collected id resolves to
  `UnknownNode`, the remap covers every slot), (4) by the boundary
  test, (5) by the corpus algebras of the bench (a no-rank algebra
  stays on the catch-all path), (6) by the decoder round-trip tests of
  the class bits, (7) by the commit order of this pull request.
- Negative: the tripartition shrinks the per-class index space; classes
  needing more must declare a narrower class field - a deliberate
  trade-off, recorded here so it is revisited consciously.
- Negative: freezing the class map means a new diagram class requires a
  new pool; cross-class sharing goes through handles, not through
  merged arenas.
- The node form carries the run families (`ArcRun`: the sorted run or
  the dense ordinal family, chosen in normalization, PERF-3); the
  `BTreeMap` storage of M2-2 remains as the builder side of the port.

## Open questions - gates

- **M2-15 (issue #27)**: the differential confrontation runner (witness
  libraries, caps, fingerprints) - the layout toggle of the pool is the
  instrument it reads; a constant factor attributes to the layout, a
  complexity gap stops and escalates.
- **M4-2**: the shift nibble lands with the rewrite milestones; the
  arbitration above is carried with the port so M4-2 does not open
  without it.

## References

- Original repository: adr-0103 (draft, MEM-1) - the numbering map
  carries the correspondence.
- New ADR-0103 (core interface, M2-2), new ADR-0101 (store contract),
  new ADR-0106 (inline exact-class entries and owned resolve, this
  pull request).
- The DD/IR design note and memory-locality canvas of the original
  repository, sections 4.4, 4.6 and 5.3.
- Issue #23 (M2-11); issue #27 (M2-15, the gate).
