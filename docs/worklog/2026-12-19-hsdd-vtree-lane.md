# Hierarchical SDD lane (hsdd_vtree): real vtree, compression, position-tolerant ops - saturation still defective

- Date: 2026-12-19
- Type: feature (bench lane, work in progress, no PR)
- Scope: `crates/bench/src/hsdd_vtree.rs` (new), `crates/bench/src/lib.rs`
- Motive: close the gap with libsdd-hsdd identified in the previous analysis:
  a real hierarchical vtree (cells (pc_i, fork_i), balanced over cells),
  hierarchical arcs (primes = sub-SDDs), compressed-SDD normalization at
  intern, and position-tolerant meet/union/complement so the wrap event
  fires across levels.

## What is implemented and green

- Real vtree (`Vtree::philosophers`), internal nodes with `Hier` primes,
  leaf nodes with flat value sets.
- Normalization at intern: arcs merged by successor (prime = union) AND
  by prime (successor = union - the rename case), primes made pairwise
  disjoint, cover enforced with a remainder arc to BOT, single-TOP-prime
  collapse, all-BOT collapse. The collapse is applied AFTER the loop so
  the result never depends on arc order.
- Position-tolerant meet/union/complement (a collapsed node may live
  deeper than the position it is threaded through; ops derive positions
  from the nodes). Union by De Morgan (comp/meet/comp), which broke the
  union-complement circular dependency.
- Position-aware count fold (TOP at a position counts that subtree's
  domain).
- 4 unit tests green: literal+complement, meet+union of two literals,
  rename, image of the full cube. Full suite: 186 passed, 6 skipped.

## Known defect (honest, not hidden)

- `saturate` on the hierarchical table does NOT yet reproduce the pinned
  counts: results are wrong AND nondeterministic across runs (HashMap
  iteration order leaks into the result), e.g. n=3 gives 12/22/32 instead
  of 20 depending on the run. The unit ops pass, so the defect is in the
  interaction (likely an order-dependent normalization path in
  meet/complement at deeper positions). No saturation test is committed;
  this is a known limit, not a hidden failure.

## Bench status

- No new comparative bench is claimed from hsdd_vtree (it is not correct
  end-to-end). The verified comparison remains the committed
  interleaved-saturate campaign (10n-14 nodes, 106 ms at n=32) vs the
  in-repo flat hsdd lane (1.2M nodes / 22 s at n=24) and vs libsdd-hsdd
  from the cmp-3 traces (~4n nodes).

## Alternative

Shipping the flat interleaved lane (committed, green) as the lisage
headline was kept; the hierarchical lane stays WIP until the
order-dependence is root-caused.

## Bench vs libsdd-hsdd (2026-12-19, bench/results/hsdd-vtree/)

- hsdd_vtree (WIP): counts WRONG at every n (count_ok=false, e.g. n=8: 4904
  vs oracle 3104), nodes 405..5370 and sat_ms 58..14822 (n=3..8, exploding;
  n=10 killed after minutes). Reported as measured, not as a valid result.
- libsdd-hsdd (real ahamez/libsdd binary, PNML on stdin): nodes = 4n+8
  (24 at n=4, 72 at n=16), time 0.4..1.1 ms, RSS ~9.4 MiB, counts exact
  (56..9634304 match the oracle). This is the reference profile the lane
  must reach.
