# hsdd_vtree (rewritten, declarative ops) vs libsdd-hsdd - philosophers reachability

hsdd_vtree: count_ok=true at every n (oracle-gated). nodes = 51n+2 (pinned by test).
libsdd-hsdd: real ahamez/libsdd binary, PNML on stdin; nodes = 4n+8; counts exact.

| n | oracle | hsdd-vtree count_ok | hsdd-vtree nodes | hsdd-vtree sat ms | libsdd-hsdd nodes | libsdd-hsdd ms | libsdd-hsdd RSS KiB | node ratio lib/vtree | ms ratio lib/vtree |
|---|--------|--------------------|-----------------|-------------------|------------------|----------------|--------------------|---------------------|--------------------|
| 3 | 20 | True | 94 | 0.27 | - | - | - | - | - |
| 4 | 56 | True | 142 | 0.35 | 24 | 0.68 | 9352 | 5.9x | 0.5x |
| 5 | 152 | True | 193 | 0.49 | - | - | - | - | - |
| 6 | 416 | True | 244 | 0.58 | 32 | 0.40 | 9388 | 7.6x | 1.4x |
| 7 | 1136 | True | 295 | 0.74 | - | - | - | - | - |
| 8 | 3104 | True | 346 | 0.91 | 40 | 0.50 | 9416 | 8.7x | 1.8x |
| 10 | 23168 | True | 448 | 1.88 | 48 | 0.61 | 9440 | 9.3x | 3.1x |
| 12 | 172928 | True | 550 | 3.01 | 56 | 0.78 | 9472 | 9.8x | 3.9x |
| 14 | 1290752 | True | 652 | 6.29 | 64 | 1.07 | 9460 | 10.2x | 5.9x |
| 16 | 9634304 | True | 754 | 14.96 | 72 | 1.04 | 9560 | 10.5x | 14.3x |
| 20 | 536754176 | True | 958 | 96.02 | - | - | - | - | - |
| 24 | 29904084992 | True | 1162 | 646.90 | - | - | - | - | - |
| 32 | 92819813433344 | True | 1570 | 30207.03 | - | - | - | - | - |
