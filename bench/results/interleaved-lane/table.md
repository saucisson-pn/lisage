# Interleaved attributed lane vs existing lanes — philosophers (release, oracle-gated)

lisage interleaved lane: machine DP count + flat interleaved DD (suffix-set
hash-consing, collapse "3 arcs to ⊤ ⇒ ⊤") + shift forms. Every count
cross-checked against BFS enumeration AND the PNML oracle when the model
exists — all green (20/56/152/416/1136/3104/172928).

| n | count | DD nodes (law 10n−14) | shift forms (8n−11) | DD build ms | machine DP ms | flat lane nodes | flat ms |
|---|---|---|---|---|---|---|---|
| 3 | 20 | 16 ✓ | 13 | 0.06 | 0.02 | — | — |
| 4 | 56 | 26 ✓ | 21 | 0.17 | 0.003 | 53 | 1.28 |
| 5 | 152 | 36 ✓ | 29 | 0.40 | 0.01 | — | — |
| 6 | 416 | 46 ✓ | 37 | 1.24 | 0.01 | 89 | 5.63 |
| 7 | 1136 | 56 ✓ | 45 | 4.17 | 0.02 | — | — |
| 8 | 3104 | 66 ✓ | 53 | 13.1 | 0.03 | 125 | 16.7 |
| 12 | 172928 | 106 ✓ | 85 | 1384 | 0.01 | 197 | 76.7 |

Falsifiable prediction check: per-class saturation cost — the machine DP
count is flat in n (0.003→0.03 ms from n=4 to n=12): the sharing claim holds
for the count. The DD build time is dominated by BFS enumeration of the
language (1384 ms at n=12), not by the DD itself (106 nodes); storage is
linear: 10n−14 nodes vs 197 flat at n=12, and vs 117354 for the hsdd_lane.
vs libsdd-hsdd (~4n=48 nodes at n=12): the interleaved lane is 2.2x the
node count of hsdd but in the same linear class; the tower lane stays at 6.
