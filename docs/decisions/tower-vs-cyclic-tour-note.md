# Design note (iteration 3, issue #167): cyclic tour vs tower instance pattern

Comparison of the two constructions reaching O(1) in n for the
philosophers ring, before the porting decision. Validated with the code
delivered on `feat/saturation-engine`.

| criterion | A: self-referential cyclic tour | B: tower instance pattern (ported) |
| --- | --- | --- |
| stored object | the reachable set as a constant-size structure, markings are paths looping n times | the module (4 nodes) + the instantiation arc (mask) + saturation node: 6 constant nodes; the set is counted by folds |
| set operations | native (structural union, intersection, membership) | absent (design #386): counting by circular trace of u128 matrices |
| ring closure cost | blocking point: no lowest level, a breaking point is required | circular trace of the coupling matrix, exponentiation in O(log n) over 5 cells |
| soundness risk | bottom-up saturation scheduling on a cycle | folds to write per network shape, caught by position-by-position oracles (tests: bijection versus flat oracle at n4..n12) |
| O(n) working data | path length | u64 mask of positions (63 limit) |
| generality | regular topologies with closure | same topologies via the instantiation mask |
| integration with iteration 1-2 engines | native in theory, not demonstrated | the bottom-up driver assumes an acyclic order: saturation on a cycle has no lowest level - open point, escalated |

## Chosen option

B (tower) is ported first: demonstrated on `daily` (HSDD spike,
`crates/bench/src/hsdd.rs`), green oracles, fixpoint in 2 sweeps. Delivered
measurements (`bench/traces/tower-scalability.jsonl`): 6 constant nodes
from n=4 to n=16 (flat: 53 → 269, linear), `residual_diversity` = 5
constant, marking counts strictly equal to the flat oracle
(56 … 9 634 304), computation time independent of n (~0.05 ms).

A remains the implementation of design #386 (stored closed-image
hierarchy) when a set operation or an engine requires it. Its open point
remains entirely open: the iteration 1 bottom-up driver assumes an acyclic
level order; a cyclic controller has no lowest level, so saturation
requires a breaking point or an equivalent strategy. Unresolved here and
escalated to the maintainer.

## Documented gaps

- oxidd "grouped" and hierarchical libsdd (tree SDD, expected
  O(log n)): not delivered in this iteration - the external witnesses
  take the PNML order; a grouped mode requires modifying the C/Rust
  witnesses. The bench matrix is read on the lisage side
  (flat vs hierarchical); the `representation` field is set in the
  trace v2 for all tools (`flat` populated, `grouped`/
  `hierarchical` when the witness produces them).
- The tower marking count grows with n (this is expected: the
  representation is constant, not the count); computation `time_ms` and
  count are separate in the trace.
