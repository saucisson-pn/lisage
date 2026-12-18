# Hierarchy comparison - philosophers ring: lisage tower lanes vs libsdd-hsdd (medians of 3)

lisage hierarchy = the tower representation (sweep count-only lane, materialized queryable form: 6-7 nodes, constant in n).
libsdd-hsdd = hierarchical SDD, 1 GiB container, blind 4-place modules.

| n | lane | time ms | nodes | peak RSS KiB | |R| |
|--:|------|--------:|------:|-------------:|---:|
| 6 | lisage sweep (tower, count-only) | 0.138 | 6 | 3344 | 416 |
| 6 | lisage materialized (tower) | build 0.141 | 7 | 3408 | - |
| 6 | libsdd-hsdd | 0.435 | 32 | 9304 | 416 |
| 12 | lisage sweep (tower, count-only) | 0.120 | 6 | 3408 | 172928 |
| 12 | lisage materialized (tower) | build 0.110 | 7 | 3408 | - |
| 12 | libsdd-hsdd | 3.447 | 56 | 9392 | 172928 |
| 63 | lisage sweep (tower, count-only) | 0.127 | 6 | 3628 | 3153498369039237875058606080 |
| 63 | lisage materialized (tower) | build 0.111 | 7 | 3672 | - |
| 63 | libsdd-hsdd | 14.558 | 260 | 9928 | 31534983690392378750 |
| 256 | lisage sweep (tower, count-only) | 0.327 | 6 | 4756 | 5.509669e+111 |
| 256 | lisage materialized (tower) | build 0.220 | 7 | 4832 | - |
| 256 | libsdd-hsdd | 172.407 | 1032 | 12944 | 55096692586533797531 |
| 1024 | lisage sweep (tower, count-only) | 0.975 | 6 | 9448 | None |
| 1024 | lisage materialized (tower) | build 4.684 | 7 | 9460 | - |
| 1024 | libsdd-hsdd | 3810.411 | 4104 | 45036 | 92151438079424134193 |
