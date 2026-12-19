# hsdd_vtree (harness encoding + module fold) vs libsdd-hsdd - philosophers reachability

hsdd_vtree: count_ok=true at every n. `live` = live DFS nodes = 4n+8, EXACTLY libsdd-hsdd's
count at every shared n (libsdd nodes from libsdd-hsdd.txt). `nodes` = whole unique table.

| n | oracle | count_ok | live (4n+8) | libsdd nodes | nodes | sat ms | libsdd ms | libsdd RSS KiB |
|---|--------|----------|--------------|--------------|-------|--------|-----------|----------------|
| 3 | 20 | True | 20 | - | 96 | 0.36 | - | - |
| 4 | 56 | True | 24 | 24 = | 146 | 0.44 | 0.68 | 9352 |
| 6 | 416 | True | 32 | 32 = | 253 | 0.63 | 0.40 | 9388 |
| 8 | 3104 | True | 40 | 40 = | 361 | 0.90 | 0.50 | 9416 |
| 10 | 23168 | True | 48 | 48 = | 469 | 1.25 | 0.61 | 9440 |
| 12 | 172928 | True | 56 | 56 = | 577 | 1.26 | 0.78 | 9472 |
| 16 | 9634304 | True | 72 | 72 = | 793 | 1.75 | 1.04 | 9560 |
| 20 | 536754176 | True | 88 | - | 1009 | 2.18 | - | - |
| 24 | 29904084992 | True | 104 | - | 1225 | 2.69 | - | - |
| 32 | 92819813433344 | True | 136 | - | 1657 | 3.79 | - | - |
