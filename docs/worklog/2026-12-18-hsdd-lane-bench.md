# Bench: the faithful HSDD lane vs libsdd-hsdd on philosophers

- Date: 2026-12-18
- Type: direct commit (branch feat/saturation-engine)
- Scope: `crates/bench/src/bin/hsdd_lane_bench.rs` (new),
  `crates/bench/src/hsdd_lane.rs` (philosophers helpers made pub),
  `bench/results/hsdd-lane/` (traces.jsonl + table.md)
- Motive: re-run the benches for lisage with the faithful HSDD lane,
  corresponding to what libsdd-hsdd does (pnmc-style hom fixpoint +
  count fold), same corpus (philosophers).
- Protocol: release binary, one JSON line per n, count_combinations
  fold, enumeration-oracle cross-check on every n with a PNML model
  (all green: 56/416/3104/172928 at n=4/6/8/12). libsdd-hsdd column
  from the cmp-3 traces (best order, median of 3, 1 GiB container).
- Evidence (release, this machine):
  - lisage hsdd-lane: n=3 1.9 ms/637 nodes; n=4 7.4/2001; n=5 16.9/4580;
    n=6 35.9/9336; n=7 72/16571; n=8 137/27398; n=12 869/117354
    (all counts exact, oracle ok). n=16 and n=63 do NOT finish within
    280 s.
  - libsdd-hsdd (cmp-3): n=6 4.9 ms/32 nodes (min 0.58); n=12 1.08/56;
    n=63 7.76/260; n=1024 ~2.4 s/4114 (cmp-2).
- Verdict: the lane's counts are exact everywhere it completes, but its
  storage/time profile is superlinear (measured 637..117354 nodes,
  n=3..12) against libsdd-hsdd's ~4n (32..4114). The gap is the missing
  prime normalization (compressed SDDs), not the semantics - same known
  limit as the task-C worklog, now quantified on the bench. The wrap hom
  spanning top/bottom of the order is asserted in the tests.
- Known limits: n>=16 infeasible for this lane at 280 s (superlinear
  profile); no prime normalization; hom::rewrite not re-carried.
- Alternative: none taken - the divergence is reported as measured, per
  the brief (no silent approximation).
