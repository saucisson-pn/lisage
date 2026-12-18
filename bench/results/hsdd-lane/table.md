# HSDD lane (lisage, faithful libsdd semantics) vs libsdd-hsdd witness — philosophers

lisage lane: `hsdd_lane_bench` (release), hom-fixpoint reachability, count_combinations fold,
oracle cross-check on every n with a PNML model (all ok). libsdd-hsdd: cmp-3 traces
(median of 3, 10 s cap, 1 GiB container, best order per model).

| n | lisage hsdd-lane (ms) | nodes | états (oracle ok) | libsdd-hsdd cmp-3 (ms) | nodes hsdd | états |
|---|---|---|---|---|---|---|
| 3 | 1.8 | 637 | 20 | — | — | — |
| 4 | 6.6 | 2001 | 56 ✓ | — | — | — |
| 5 | 15.5 | 4580 | 152 | — | — | — |
| 6 | 35.9 | 9336 | 416 ✓ | 4.9 (min 0.58) | 32 | 416 |
| 7 | 72.3 | 16571 | 1136 | — | — | — |
| 8 | 136.7 | 27398 | 3104 ✓ | — | — | — |
| 12 | 868.6 | 117354 | 172928 ✓ | 1.08 | 56 | 172928 |
| 16 | > 280 000 (timeout) | — | — | — | — | — |
| 63 | > 280 000 (timeout) | — | — | 7.76 | 260 | 3.15e33 |
| 1024 | — | — | — | ~2400 (cmp-2) | 4114 | 9.2e617 |

Verdict: counts exact everywhere the lane completes (oracle green), but the
storage/time profile is superlinear (no prime normalization): libsdd-hsdd keeps
~4n nodes (32/56/260/4114) and finishes n=63 in 7.8 ms where this lane does
not finish n=16 within 280 s. The gap is the SDD compression, not the
semantics - documented as a known limit in docs/worklog/2026-12-18-taskC-hsdd-lane.md.
