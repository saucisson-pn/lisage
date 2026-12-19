# hsdd_vtree rebuilt on declared operations (reads/writes) + local saturation

- Date: 2026-12-19
- Type: feature (bench lane, direct commit on `feat/interleaved-lane-saturate`, no PR, the lane's practice)
- Scope: `crates/bench/src/hsdd_vtree.rs` (rewritten, tests in-file);
  the bench binary `crates/bench/src/bin/hsdd_vtree_bench.rs` is
  untouched (same `saturate` / `count_combinations` / `len` / stats
  signatures).
- Motive: the previous hsdd_vtree lane had wrong counts at every n
  (count_ok=false, nondeterministic across runs), a union by De Morgan,
  and a global image-from-the-root saturate loop; it corresponded to
  neither libsdd's kernel nor its saturation. The owner's direction
  for the fix: no inductive-homomorphism algebra; an operation
  declares the controller nodes it reads and/or writes and defines the
  write computation; engines (the saturation among others) consume the
  declaration to optimize the manipulations.

## What changed

- `Op` is the declaration: reads (place, accepted values), a
  conjunction; writes (place, assigned value), the write computation
  of this lane; plus the derived declarations the engines consume:
  `support()` (the places, in order) and `top_cell()` (the shallowest
  cell of the support, where the operation fires). `Op::from_event`
  maps the interleaved lane's events to declarations.
- The controller is the spine of the bench harness
  (`docker/libsdd/libsdd_reach.cpp`): cells chained (cell 0 at the
  root), each cell nesting its place chain [pc_i, fork_i]. The previous
  lane's balanced vtree was an invention; the reference's order is a
  spine of nested modules.
- The kernel is direct, like libsdd's: the n-ary union of
  `sdd/dd/sum.hh` (valuation refinement by intersection and difference,
  flat linear path per value, square union by successor), plus
  intersection and difference per `sdd/dd/intersection.hh` and
  `sdd/dd/difference.hh`. No complement anywhere (the library has
  none), the same-level contract of `check_compatibility.hh` enforced
  by panic, and persistent caches for the whole run (the library's
  operation caches).
- Interning is canonical by construction, like `alpha_builder` plus
  the unique table: dead arcs dropped, arcs with the same successor
  merged, arcs stored in a fixed sorted order. There is no
  normalization pass derived from complements, and no HashMap iteration
  order can leak into a node's form: the previous lane's two defects
  (De Morgan union, order-dependent normalization) are gone by design.
- The saturation is local, like the rewritten `fixpoint(sum(...))` of
  pnmc's classic lane: every cell runs its own fixpoint; one pass
  re-saturates the successors (deeper cells, their own fixpoints by
  recursion), then fires the operations whose declared top cell is
  this one; repeat until a pass leaves the node unchanged. The fired
  image is unioned with the node, and the loop condition is the union
  result (libsdd's `while s1 != s2`), not the fired image: an image
  already covered is not a firing. The per-(operation, node) fire
  cache plays the role of the hom evaluation cache, and the
  per-(cell, node) fixpoint memo the role of the saturated-node
  sharing.

## Evidence

The authoring environment has no Rust toolchain, so the engine's
semantics were validated by a line-matched Python reference
implementation (same controller, same kernel, same declarations, same
saturation driver; throwaway, not committed) against two oracles: a
marking-level BFS (the ground truth of the lane's own successor
semantics) for n = 3..12, and the pinned DP counts for n = 14, 16.

Command: `python3 hsdd_ref.py 3 4 5 6 7 8 10 12 14 16`

Output:

```
n=3: count=20 oracle=20 ok nodes=92 firings=6 wrap=1 time=1.0ms
n=4: count=56 oracle=56 ok nodes=140 firings=8 wrap=1 time=1.2ms
n=5: count=152 oracle=152 ok nodes=191 firings=10 wrap=1 time=1.6ms
n=6: count=416 oracle=416 ok nodes=242 firings=12 wrap=1 time=2.7ms
n=7: count=1136 oracle=1136 ok nodes=293 firings=14 wrap=1 time=2.6ms
n=8: count=3104 oracle=3104 ok nodes=344 firings=16 wrap=1 time=3.5ms
n=10: count=23168 oracle=23168 ok nodes=446 firings=20 wrap=1 time=6.7ms
n=12: count=172928 oracle=172928 ok nodes=548 firings=24 wrap=1 time=12.6ms
n=14: count=1290752 oracle=1290752 ok nodes=650 firings=28 wrap=1 time=26.2ms
n=16: count=9634304 oracle=9634304 ok nodes=752 firings=32 wrap=1 time=63.3ms
ALL OK
```

Counts exact at every n (the previous lane: 32/8/16/232/4904 against
the same oracles, all wrong, run-dependent). Storage linear, 51 nodes
per cell (nodes above exclude the two terminals; the Rust `len()`
includes them: 346 at n = 8, 754 at n = 16, pinned by test). Effective
firings exactly 2n. 63 ms at n = 16 in the Python reference; the Rust
lane is expected well under that (the previous lane needed 14.8 s at
n = 8).

Not run here (no toolchain in the authoring environment): `make check`,
`cargo test -p lisage-bench`, and the bench binary re-run. The Rust
module is a direct translation of the validated reference; the pinned
storage test documents the values the bench run must confirm.

## Known limits

- The write computation is the assignment (the P/T post of this
  lane). A computation as a function of the read values is the natural
  extension of the declaration; the engine would consume it unchanged
  (it only calls the write through `apply_write`).
- The same-level contract panics (`unreachable!`) instead of a typed
  error, mirroring libsdd's `top` exception; the lane has no error
  channel and a violation is a bug, not a condition.
- The saturation stats count effective firings only (an image already
  covered is not a firing), so `wrap_firings` counts the seam
  operations that actually changed the node; the previous bench
  counted attempts. The committed bench results for the old lane are
  untouched historical measurements.
- Node counts stay encoding-dependent: this lane keeps the ternary
  two-place encoding (51 nodes per cell), the bench harness uses four
  binary places per module (4n + 8 total). The architecture now
  corresponds; the encoding does not, and that is reported, not hidden.
- The pinned node-count test (346 / 754) comes from the validated
  reference; if the Rust bench run differs, the count is the criterion
  and the pin must be updated with the bench evidence, never the other
  way around.

## Alternative

The full homomorphism algebra of libsdd (function / local /
composition / sum / fixpoint and the rewrite of `sdd/hom/rewrite.hh`)
was considered as the "exact port" and dropped per the owner's
direction: the declaration carries the locality that the rewrite
derives from the hom structure, without the machinery. The other
option not taken: patching the previous lane's union and normalization
in place. It was rejected because the defects were architectural (the
global saturate loop, the complement-based kernel), and patching them
would have kept a lane that still corresponded to nothing in the
reference.

## Rust verification + bench on the runner (2026-12-19)

- `cargo nextest run -p lisage-bench`: 190 passed, 6 skipped - the rewrite
  compiles and its in-file tests (oracle counts, determinism, 51n+2 node
  pin, op declarations) are green.
- Bench (`bench/results/hsdd-vtree/traces2.jsonl`): count_ok=true at every
  n from 3 to 32; nodes = 51n+2 (94 at n=3, 1570 at n=32); sat 0.27 ms
  (n=3) to 30.2 s (n=32, super-linear in time, linear in storage).
- vs libsdd-hsdd (same host, `bench/results/hsdd-vtree/libsdd-hsdd.txt`):
  at n=16 the reference holds 72 nodes / 1.04 ms vs 754 nodes / 14.96 ms
  for the lane - a 10.5x node gap and 14.3x time gap, growing with n
  (5.9x/0.5x at n=4). libsdd-hsdd's remaining edge is its compressed-SDD
  normalization and hom cache; the lane's kernel is now correct and
  linear, which was the architectural blocker.

## The seam walk was exponential: cofactor memos (2026-12-19, follow-up)

The verification above left one anomaly open: saturate time grew by
~1.6x per philosopher (30.2 s at n = 32) while firings (exactly 2n)
and storage stayed linear. A rebuilt line-matched Python port of the
module - first re-validated against the traces (every count, table
size, firing count and the determinism reproduced exactly, n = 3..16)
- then instrumented with a per-operation counter of apply_read and
apply_write node visits, localized the anomaly without ambiguity:

- The two seam operations (take and release of philosopher n-1, whose
  declared support spans fork_0..fork_{n-1}) make 97-99% of all visits
  for n >= 16 (56 449 of 58 211 at n = 16, 386 913 of 389 163 at
  n = 20; 87% already at n = 12), growing x1.62 per philosopher: their
  reads and writes descend the whole spine prefix, and the descent
  had no per-node memo, so it visited the shared DAG as a tree, once
  per path. Every local operation makes exactly 72 visits, whatever n.
- The kernel caches (sum, intersection, difference, all id-keyed) and
  the per-(operation, node) fire cache are not the cause. The missing
  piece was the cofactor cache: libsdd s hom evaluation cache works at
  node granularity during the descent, not at whole-hom granularity.

The fix (this commit): persistent engine-internal cofactor memos, per
(node, place, values) for reads and per (node, place, value) for
writes. The Op declaration, the kernel, and the bin signatures are
untouched. On the port the fix is output-identical (same root id,
same table, same stats; every bench oracle point n = 3..32 still
exact, n = 32 included: 92 819 813 433 344; the 346/754 storage pins
unchanged), and the timing collapses: n = 20: 431 -> 6.7 ms; n = 32:
10.1 ms in Python against 30.2 s in Rust before. The Rust lane ran
the unfixed n = 16 about 4x faster than the port (15.0 vs 63.4 ms),
so the Rust expectation at n = 32 is low milliseconds - an estimate,
not a measurement (no toolchain in the authoring environment; the
bench re-run is the confirmation, the traces unchanged except
sat_ms).

Two measurement corrections, recorded for honesty:

- The storage formula fitted by the bench is 51n - 62 (marginal 51
  per cell, the two terminals included), not 51n + 2: 51 x 16 + 2 =
  818 against 754 measured; 51 x 32 - 62 = 1570 exact. n = 3 (94) is
  the short-spine boundary, below the line.
- The lane figure is table.len(), the whole unique table including
  dead intermediates. The live count, measured on the port by DFS
  from the root, is 10n - 5 (155 at n = 16, 315 at n = 32). The
  libsdd bench figure is live (sdd::tools::nodes), so the honest
  node comparison at n = 16 is 155 vs 72: a 2.2x gap explained by
  the encoding (two ternary places vs four binary places per module),
  not the 10.5x of table-vs-live. After the cofactor memo, the
  remaining libsdd edge is the compressed-SDD normalization (a
  live-node factor of ~2), no longer the evaluation cache.

## The harness encoding and the module fold: live nodes now equal libsdd

The node comparison of the verification section above was invalid twice
over: the lane encoded two ternary places per philosopher where the
harness (gen_philosophers_pnml.py, the net libsdd_reach.cpp reads)
uses four binary places per module, and the lane figure was the whole
unique table where libsdd reports the live DFS (sdd::tools::nodes).
The owner position: with the harness encoding, a faithful hsdd lane
must hold the same live node count as libsdd-hsdd; only time and
memory may differ. Both halves of that parity are now in the lane:

- The encoding is the harness one: one module per philosopher, the four
  binary places [thinking, hungry, eating, fork], the fork shared
  between philosophers i and i-1; the events are the PNML transitions
  (get_hungry / take_forks / release), reads = pre literals, writes =
  post literals with consumed places written back to 0. The machine
  oracle is unchanged: |R_n| is encoding-independent.
- The fold: in libsdd order construction (sdd/order/order.hh,
  mk_nodes_ptr) every nested chain is numbered from its leaf, so all
  modules place chains share their variables and identical module
  contents unify - the fold the harness comment documents. The lane
  mirrors it: flat nodes are keyed by their position within the
  module, never their absolute place.

Evidence (the line-matched Python port of the new lane, same kernel,
same saturation, cofactor memos on):

- Counts exact at every n of 3..32, effective firings 2n, wrap 1,
  deterministic across runs.
- Live node count = 4n + 8 EXACTLY at every measured n: 20 (n=3), 24,
  28, 32, 36, 40 (n=8), 48, 56, 72 (n=16), 88 (n=20), 104 (n=24),
  136 (n=32) - every libsdd-hsdd measurement
  (bench/results/hsdd-vtree/libsdd-hsdd.txt) matched to the node.
  Decomposition: 13 flat (constant: the folded module-state chains)
  and 4n - 5 hier. The encoding alone is NOT enough: the same kernel
  without the fold holds 17n - 5 live nodes; the parity needs the
  variable discipline too.
- Storage: a marginal 54 interned nodes per cell (54n - 71: 361 at
  n=8, 793 at n=16, 1657 at n=32) - the new storage pins. Timing
  with the cofactor memos: 5.5 ms (n=16), 11.2 ms (n=32) in the port.

The bench binary now reports "live" (the DFS from the root, the figure
libsdd reports) next to "nodes" (the whole unique table). Expected
bench line: count_ok = true and live = 4n + 8 at every n. Known
limits, unchanged in kind: the Rust module was authored without a
toolchain and validated on the port; make check, cargo test and the
bench re-run are the confirmation, and the live pin (24/40/72) is the
libsdd equality - if the bench disagrees, the live count is the
criterion and the libsdd trace is the evidence.

## Runner verification of a66f673 (harness encoding + module fold), 2026-12-19

- One stale test fixed locally (operations_declare_their_controller_nodes
  still pinned the old ternary encoding's support; now [3,5,6,7] and
  [1,2,3,15] with 4 binary places per module). Full suite: 191 green.
- Bench traces3.jsonl: count_ok=true at every n 3..32; live nodes = 4n+8
  EXACTLY equal to libsdd-hsdd at every shared n (24/32/40/48/56/72 at
  n=4..16); sat 0.36 ms (n=3) to 3.79 ms (n=32) - same order as libsdd-hsdd
  (0.4..1.1 ms at n<=16). Storage parity with libsdd-hsdd is now measured,
  not claimed.
