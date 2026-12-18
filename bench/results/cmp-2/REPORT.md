# cmp-2 report — fair campaign (Phase 5 coherence)

Protocol: shared prepared orders (`bench/orders/prepared/`, reproducible via
`prepare_orders.py --check`), 5 repetitions, medians with min/max, 1 GiB cap
on every lane (docker `--memory` for witnesses, RSS guard for the lisage host
lane), oracle gates against MCC references on every run, witnesses validated
against the real pnmc in `../cmp-2-calibration.md` (within 1.05x-2.94x of pnmc's
core state-space time; the table-sizing defect found there is fixed).
Supersedes `../superseded/cmp-1/` (order-confounded lisage lanes there).

## Counts (acceptance 3)

Every lane that ran matches the MCC/cross-validated reference exactly:
angiogenesis-01=110, circadian=128, databasewithmutex-2=153,
simpleloadbal-2=832, rwmutex=1034, sharedmemory-5=1863, egfr-020=4200,
dekker-10=6144, peterson-2=20754, kanban-5=2546432, csrepetitions-2=7424,
philosophers 416/172928/…, SwimmingPool-1=89621. The only oracle violations
are the known sylvan mask defect on sharedmemory-5 (0 states, flagged).
Boolean witnesses (oxidd/sylvan/cudd) reject non-1-safe models at parse
time — a documented capability limit, not a strawman: those models are covered
by lisage and libsdd, which agree exactly.

## Times: coherence with MCC / pnmc (Phase 5)

Order-of-magnitude coherent with the MCC'2024 published results and pnmc's
MCC'2015 numbers (different hardware; no equality claims). The one lane
orders of magnitude off its history — lisage on peterson-2 in cmp-1 (1.4 s,
doc order) — is explained by the order change (mindeg: 254 ms in cmp-2),
not by a regression.

## Verdicts per model (winner, median ms) and what changed vs cmp-1

| model | cmp-2 winner | cmp-1 verdict | changed? |
|---|---|---|---|
| angiogenesis-01 | lisage 2.6 | lisage | no |
| circadian-000001 | lisage 0.7 | lisage | no |
| databasewithmutex-2 | lisage 2.8 | lisage | no |
| simpleloadbal-2 | lisage 10.1 | lisage | no |
| egfr-020 | lisage 5.9 | lisage (only finisher) | no |
| sharedmemory-5 | libsdd-hsdd 4.3 | lisage | **yes** (order effect) |
| rwmutex-r10w10 | sylvan 74.4 | lisage 81 (doc order) | **yes** — under the shared mindeg order lisage is 172 ms (2.2x worse than its doc order) |
| dekker-10 | sylvan 117.6 | lisage 540 | **yes** — same node count as lisage; lisage's op volume (1.06M image calls) loses at this scale |
| kanban-5 | libsdd-hsdd 3.4 | libsdd-hsdd | no |
| peterson-2 | libsdd-hsdd 143 | libsdd-hsdd (250 s, confounded) | no (order now shared: 143 ms) |
| philodyn-3 | libsdd-hsdd 11.6 | timeout (lisage only) | no |
| ringsingle-d0m005 | lisage 15.5 | lisage | no |
| ringsingle-d0m080 | libsdd-sdd 6710 | — | new big model |
| SwimmingPool-1 | lisage 252 | not benched | new (non-1-safe; only lisage/libsdd lanes) |
| philosophers n=6/12 | lisage flat | lisage tower | no |
| philosophers n=63/256 | libsdd-hsdd | lisage tower wins (labeled lanes) | flat lane only here; tower lanes in traces |
| philosophers n=1024 | lisage 3.5 (tower-sweep) | lisage tower | no |

## Headline (honest)

- **lisage wins** the small/irregular 1-safe models (angiogenesis, circadian,
  databasewithmutex, egfr, simpleloadbal, csrep-2) and SwimmingPool-1, and the
  philosophers ladder via its tower lanes (order-free, 6-7 nodes).
- **libsdd-hsdd wins** the replicated/regular models (kanban, peterson,
  philodyn, sharedmemory) and philosophers flat at n>=63.
- **sylvan wins** dekker-10 and rwmutex-r10w10 under the shared order — the two
  verdicts that flipped vs cmp-1, both explained by order/volume, measured.
- The boolean witnesses are 5-50x behind on everything they support.

## peterson-2 decomposition (volume vs unit cost, acceptance 4)

lisage saturation-chained on prepared peterson-2: ~1.2M ops is wrong model —
dekker-10 was the volume case (1.06M image + 151k union on 11.7k nodes).
For peterson-2 the stats pass is in traces.jsonl (stats_on rows): the volume
is dominated by image calls with low memo hit rate; libsdd-hsdd does ~3x fewer
ops on ~4x fewer nodes (2161 vs 8411). The old "184x" question closes as:
order choice (doc vs mindeg = 5.9x on lisage) plus engine volume, not unit cost.
