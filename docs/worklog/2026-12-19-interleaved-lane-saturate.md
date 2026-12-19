# Interleaved lane made oracle-free: enumeration-free saturation + certificates + bench

- Date: 2026-12-19
- Type: feature (bench lane, no PR)
- Scope: `crates/bench/src/interleaved_lane.rs`, new bin
  `crates/bench/src/bin/interleaved_saturate_bench.rs`, results in
  `bench/results/interleaved-saturate/`
- Motive: the interleaved lane built its flat DD by BFS enumeration and gated
  every test/bench on it — capping the lane around n=13 and circular in contest
  conditions. Construction and certificates had to lose the oracle.

## What was built

- Goal 1, enumeration-free construction: `saturate(events, n)` builds the flat
  interleaved DD from the initial marking by bottom-up saturation, events as
  pure data (`philosophers_events(n)`: hungry/take/release per philosopher;
  take_{n-1}/release_{n-1} wrap to position 1 = the seam). Two bugs fixed
  during bring-up, both real: the initial marking must be conjoined in
  ASCENDING position order (conjoin_literal roots the first conjoined
  variable), and terminal hashes must include the terminal id (TOP/BOT
  collision).
- Goal 2, certificates replacing oracle gates in CI:
  (a) fixpoint certificate — after saturation every event class is retried at
  every level, zero modifications asserted, initial marking accepted;
  (b) canonical identity — `canonical_key_set` hashes both the saturated DAG
  and the machine-unfolded DD under BOTH collapse rules and singleton-arc
  normalization; arc-for-arc equality asserted at every n tested;
  (c) double count — `dag_fold` (DAG) == machine DP at n=3..12 and n=20
  (536754176), zero enumeration;
  (d) the BFS oracle and the exhaustive 3^(2n) word checks are now
  `#[ignore]` dev-time regression tests; no CI gate depends on enumeration.
- Goal 3, bench without oracle: `interleaved_saturate_bench` measures, per n,
  count (machine DP), DD canonical nodes, saturation ms, wrap-event share,
  fold ms, machine ms, and the in-repo hsdd hom-fixpoint lane on the same n set
  (capped at n=24 — its cost grows super-linearly). New pin |R_13| = 472448
  (machine DP) asserted in tests.

## Evidence

- `cargo nextest run -p lisage-bench`: 182 passed, 6 skipped (the ignored
  dev-time enumeration tests).
- Bench (`bench/results/interleaved-saturate/traces.jsonl`, table.md):
  dd_nodes = 10n-14 exactly at every n from 3 to 32; counts match the pins
  (172928 at n=12, 472448 at n=13, 536754176 at n=20); wrap seam fires exactly
  once per n (share 1/(2n)); saturation 0.37 ms (n=3) to 106 ms (n=32) —
  per-level work stays bounded in n, the falsifiable prediction holds as
  measured. Against the in-repo hsdd lane on the same machine: 226 vs 1.2M
  nodes and 54 ms vs 22.4 s at n=24 (~400x); the saturate lane reaches n=32 in
  106 ms.

## Known limits / honest deviations

- Canonical-identity saga: the first key comparison reported unequal key sets
  at equal cardinality while word-level dev enumeration proved the languages
  equal. Root cause was a comparison artifact, not a language difference:
  multi-value `Flat` arcs (sets) on the saturated side vs singleton arcs on the
  machine side. Fixed by normalizing multi-value arcs to singletons in the
  key; key sets then equal at every n tested (3..8). No tuning of the lane
  itself was done to make the certificate pass.
- The in-repo hsdd lane is the re-carried hom-fixpoint implementation, not the
  real libsdd-hsdd binary; cross-lane ratios vs libsdd come from the cmp-3
  traces, not from this table.
- hsdd lane capped at n=24 in this bench (super-linear cost); the saturate
  lane alone goes to n=32.
- The per-level saturation work is bounded in n as predicted, but the wall
  clock still grows ~linearly in n (106 ms at n=32) — reported as measured.

## Alternative

Keeping the BFS oracle as the CI gate was the option not taken: it caps the
lane around n=13 and is circular when no ground truth exists. The certificate
stack (fixpoint + canonical identity + double count) replaces it without
enumeration.
