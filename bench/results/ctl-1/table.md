# CTL reachability (EF) on the dining-philosophers ring — lisage vs libsdd-hsdd

Properties: EF(eating_0) and EF(eating_0 ∧ eating_1), counted within R.
lisage evaluates the real P/T net by explicit BFS (n = 6, 12 — the
explicit domain ceiling); libsdd-hsdd evaluates it symbolically in a
1 GiB container (n = 6, 12, 63). Medians of 3.

| n | tool | |R| | |EF(eating_0) ∩ R| | |EF(eating_0∧eating_1) ∩ R| | build ms | CTL ms | nodes |
|--:|------|---:|------------------:|--------------------------:|---------:|-------:|------:|
| 6 | lisage (explicit) | 416 | 416 | 0 | ~0.5 | ~0.06 | - |
| 6 | libsdd-hsdd-ctl | 416 | 416 | 0 | 0.30 | 0.28 | 32 |
| 12 | lisage (explicit) | 172928 | 172928 | 0 | ~790 | ~85 | - |
| 12 | libsdd-hsdd-ctl | 172928 | 172928 | 0 | 0.56 | 3.0 | 56 |
| 63 | libsdd-hsdd-ctl | 3153498369039237875058606080 | 3153498369039237875058606080 | 0 | 8.1 | 4.9 | 260 |

Verdicts agree everywhere: EF(eating_0) covers all of R (the net lets
philosopher 0 eat from every reachable marking), EF(eating_0 ∧ eating_1)
is empty (adjacent philosophers share a fork). Independent Python
explicit-BFS arbitration at n=6: |R| = 416, |EF(eating_0) ∩ R| = 416.

Note: the materialized form's EX is the cell-automaton transposition
(spec'd and oracle-tested in its own domain); it is not the net's
transition relation, so net-level CTL here runs on the explicit net.
