# Task D: the interleaved attributed lane, benched on philosophers

- Date: 2026-12-19
- Type: direct commit (branch feat/interleaved-lane, off feat/saturation-engine e5165fa; no PR per owner)
- Scope: `crates/bench/src/interleaved_lane.rs` (new), `crates/bench/src/bin/interleaved_lane_bench.rs` (new), `crates/bench/src/lib.rs`, `bench/results/interleaved-lane/` (traces.jsonl + table.md), correspondence note `2026-12-19-interleaved-lane-correspondence.md` (committed before coding)
- Motive: the interleaved counterpart of the cell-encoding residual
  automaton (cycle.rs): one variable per pc and one per fork, word
  pc₀ f₀ pc₁ f₁ …, the cyclic machine with the channel (line, window,
  counter) on the entry edge. Lane-local intern, blind pool untouched (C6).
- Evidence (oracle-gated tests, all green):
  - |R_n| = 20/56/152/416/1136/3104/8480/23168/63296 for n=3..11:
    BFS enumeration == machine (ℕ,+,×) DP fold, both pinned.
  - |R₂₀| = 536754176 via the machine DP fold (BFS infeasible there).
  - Acceptance equivalence: for n=3..6, all 3^(2n) words, machine
    accept ⟺ BFS-reachable, zero mismatches both directions (the
    over-approximation certificate).
  - Node law: flat interleaved DD = 10n−14 internal nodes for
    n=3..8, measured exactly (16/26/36/46/56/66).
  - Form law: shift forms = 8n−11 total = 8n−15 line-free + the
    4-entry anchor table (bord verdicts). The upstream "n=3 all-bord:
    11" does not reproduce as a total (measured 13 at n=3) - it reads
    as the line-free part only; discrepancy documented here, not
    tuned around.
  - The upstream signature-convergence profile [6,4,0,…,+1 couture]
    is the prototype's machine-state counting; this lane measures
    DD-form profiles instead (reported in the bench), the couture
    pinned at cell 0. Marked as measured-differently, not as established.
- Bench (release, bench/results/interleaved-lane/): per-class sharing
  claim holds for the count - the machine DP is flat in n
  (0.003→0.03 ms from n=4 to n=12). Storage linear: 10n−14 DD nodes
  (106 at n=12) vs 197 flat-lane nodes, 117354 hsdd_lane nodes, ~4n
  for libsdd-hsdd, 6 for the tower lane. DD build wall-clock is
  dominated by BFS enumeration of the language, not by the DD.
- Known limits: one-hot place-per-variable variant measured upstream
  at 24n−35 nodes (same couture, same convergence) - robustness note,
  not re-measured here. libsdd prime normalization and the MCC corpus
  out of scope. No kernel/pool changes.
- Gates: `cargo test -p lisage-bench --lib interleaved`: 5/5 green;
  full nextest green (see commit gate below).
