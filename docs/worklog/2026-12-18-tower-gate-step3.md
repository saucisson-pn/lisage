# Tower lane, step 3: the closure executed at the bounds, inside the fixpoint

- Date: 2026-12-18
- Type: hotfix
- Scope: `crates/bench/src/tower_reach.rs`, `crates/bench/tests/tower.rs`
- Motive: the wrap-around closure was folded into the modular indexing
  of the sweep; step 3 makes it an explicit phase of the loop, active
  iff the certificate's closure set (the actual arcs crossing the
  0/n-1 seam) is non-empty.
- Evidence:
  - `sweep_open_chain` (positions 0..n-1, bounds unconstrained outward)
    + `apply_closure_at_bounds` (positions 0 and n-1 constrain each
    other through the seam pair) per round; loop until a full round
    changes nothing. `closure_sets_phased(adjacent, n, seam_active)`.
  - `saturate_ring_bottom_up(certificate, variant)` reads
    `seam_active = !certificate.closure_ops.is_empty()`; the `_unchecked`
    raw-n variant assumes a closed ring (seam active).
  - Same fixpoint as the legacy wrap-inside sweep, pinned by the
    differential test at n=6 and n=12 (`legacy_sets == phased_sets`,
    rounds <= 4, legacy sweeps <= 4). Counts pinned to the oracle:
    416 at n=6, 172928 at n=12; confrontation tower-sweep on the
    prepared files reproduces 416 / 172928 with 6 nodes.
  - `cargo nextest run -p lisage-bench`: 180 passed, 4 skipped
    (pre-existing), 0 failed.
- Known limits: the closure phase uses the ring adjacency for the seam
  pair (the philosophers coupling); a net whose seam arcs induce a
  different coupling would be a SemanticMismatch at `decompose`, not a
  silent divergence. Release binary still not rebuilt (cmp-3 running,
  now on philosophers-n12); v2 bench traces deferred with cmp-3.
  Note: the "23168" in the step brief is the egfr-020 wrong count of the
  retired place-count fallback - that path is now structurally refused,
  not re-pinned.
- Alternative: keeping the wrap inside the modular sweep was rejected:
  the closure must be a named, explicit phase derived from the arcs.
