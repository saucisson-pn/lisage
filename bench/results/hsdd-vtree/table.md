# hsdd_vtree vs libsdd-hsdd - philosophers (reachability)

hsdd_vtree is WIP: `count_ok=false` everywhere (documented defect: order-dependent
normalization), so its row is reported as measured, not as a valid result.
libsdd-hsdd: real tool (ahamez/libsdd, hierarchical), counts match the oracle.

| n | oracle | hsdd-vtree count (ok?) | hsdd-vtree nodes | hsdd-vtree sat ms | libsdd-hsdd count | libsdd-hsdd nodes (4n+8) | libsdd-hsdd ms | libsdd-hsdd RSS KiB |
|---|--------|----------------------|-----------------|-------------------|------------------|--------------------------|----------------|--------------------|
| 3 | 20 | 32 (False) | 559 | 132.5 | - | - | - | - |
| 4 | 56 | 32 (False) | 405 | 58.0 | 56 | 24 | 0.68 | 9352 |
| 5 | 152 | 16 (False) | 602 | 198.4 | - | - | - | - |
| 6 | 416 | 8 (False) | 519 | 111.8 | 416 | 32 | 0.40 | 9388 |
| 7 | 1136 | 232 (False) | 1595 | 1094.8 | - | - | - | - |
| 8 | 3104 | 4904 (False) | 5370 | 14822.1 | 3104 | 40 | 0.50 | 9416 |
| 10 | 23168 | - | - | - | 23168 | 48 | 0.61 | 9440 |
| 12 | 172928 | - | - | - | 172928 | 56 | 0.78 | 9472 |
| 14 | 1290752 | - | - | - | 1290752 | 64 | 1.07 | 9460 |
| 16 | 9634304 | - | - | - | 9634304 | 72 | 1.04 | 9560 |
