# ADR-0113: Independent pools and the merge of their reachable forms

- Status: **draft** (drafted by the agent in the M2-17 pull request, issue #29;
  only the human owner accepts it - ADR-0011)
- Date opened: 2026-12-15

## Context

M2-17 (issue #29) lands the parallelism on what exists on daily:
the pool is single-threaded, one arena per controller instance,
and the P0-P4 parallel-inside-one-pool sequel stays in the
backlog. The statement to protect is C1: the unique table keys on
the reduced form, so identical constructions under identical
configurations land identical forms. The questions are how
independent threads combine their results without a shared pool
and without breaking C1, and how the regressions of the kernel
stay measured (the PERF-1 lesson: memory traffic once regressed
silently).

## Decision

1. Independence is per pool: one `Arena` per thread, no shared
   mutable storage, no lock in the kernel. Independent diagrams
   are built concurrently on separate pools and combined
   afterwards; the parallelism lands at the construction grain.
2. The combination point is the merge, `lisage_core::merge`: the
   forms reachable from given roots of a source pool are interned
   into the target bottom-up (children first), through the
   reduction chain. The landed forms are the canonic reduced
   forms whatever the construction history of the source (C1);
   the source-to-target identifier remap is the contract returned
   to the caller, which rebuilds its handles through it.
3. The merge walk is iterative (an explicit stack, no
   recursion-depth limit) and acyclic by construction: the
   intern-only arena cannot close a cycle (disclosed at M2-12).
   The merge is idempotent: a subdiagram the target already holds
   lands once, nothing new.
4. The counting allocator (`lisage_core::counting`) is a library
   type, never installed by the library: the binary owns the
   global allocator. The gate binaries install it through
   `#[global_allocator]` and pin their allocation budgets - the
   PERF-1 lesson as deterministic CI thresholds, never flaky
   timings. The budgets are first pins, tightened by the first
   measured local run.
5. The core gates: the pure-layer coverage floor (`make cov-pure`,
   the kernel crates isolated from the I/O layers at 85 lines,
   wired into `check-fast`), the mutation baseline maintained
   (ADR-0112 tiers, unchanged), and the criterion merge lane
   (`crates/bench/benches/merge.rs`, fresh and shared, measured
   by `make bench-smoke`).

## Consequences

- The equivalence is pinned, not assumed: the multi-thread
  harness (`crates/core/tests/parallel_merge.rs`) builds the
  corpus concurrently on separate pools, merges in order, and
  asserts the equality of the landed forms against the
  single-thread reference - counts, sharing, idempotence.
- The remap makes the merge non-free: a future content-addressed
  identifier (the P0-P4 sequel) would turn the remap into the
  identity; until then the caller owns the handle rebuild.
- The pure-layer floor adds one instrumented run to the chain:
  the CI cost is one extra coverage pass over the four kernel
  crates, accepted for the isolation of the kernel measure from
  the I/O layers.
