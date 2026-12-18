# Phase 3 — witness validation vs the real pnmc

Reference: official static pnmc binary (yanntm/pnmc gh-pages, built 2023-02-27,
libsdd main @ 5c3deb43 — the same pin the witness vendors). Calibration set:
circadian-000001 (shallow), kanban-5, peterson-2 (deep). 3 reps, medians;
witness in 1 GiB containers, pnmc on the host. Same prepared input files
(bench/orders/prepared/). Raw traces: cmp-2-calibration.jsonl.

| model | pnmc state-space ms | pnmc total ms | witness ms | witness / pnmc core | states match |
|-------|--------------------:|--------------:|-----------:|--------------------:|:---:|
| mcc-circadian-000001 | 1.06 | 17.90 | 1.12 | 1.05x | yes (128) |
| mcc-kanban-5 | 6.94 | 24.17 | 19.32 | 2.78x | yes (2 546 432) |
| mcc-peterson-2 | 139.70 | 175.89 | 410.63 | 2.94x | yes (20 754) |

Documented factor: within ~3x of pnmc's core state-space computation on all
calibration models, and within pnmc's total wall time on the shallow
model. Investigation of the >2x cases found a real defect and fixed it:
the witness's library tables were pre-shrunk to 1<<16/1<<14 for the old
campaign cap and cost 4-14x (dekker-10: 9.1 s -> 0.63 s after sizing them
to pnmc's own defaults). Residual 2-3x on the core apply is scoped
differently (pnmc's "state space" line excludes hom construction and
counting, which the witness timer includes; pnmc total includes PNML
parsing and file IO). Counts match exactly on all three models.
