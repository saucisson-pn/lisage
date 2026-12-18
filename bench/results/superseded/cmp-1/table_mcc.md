# Comparative campaign - MCC models (medians of 3, 1 GiB cap on witnesses)

| model | tool | time ms | nodes | peak RSS KiB | satisfactions |
|-------|------|--------:|------:|-------------:|---:|
| mcc-angiogenesis-01.doc | lisage | 3.122 | 302 | 4056 | 110 |
| mcc-angiogenesis-01.doc | libsdd-ddd | 9.101 | 301 | 9800 | 110 |
| mcc-angiogenesis-01.doc | libsdd-sdd | 5.841 | 301 | 9708 | 110 |
| mcc-angiogenesis-01.doc | libsdd-hsdd | 10.998 | 115 | 9588 | 110 |
| mcc-circadian-000001.doc | lisage | 1.076 | 118 | 3704 | 128 |
| mcc-circadian-000001.doc | libsdd-ddd | 1.341 | 117 | 9444 | 128 |
| mcc-circadian-000001.doc | libsdd-sdd | 2.336 | 117 | 9404 | 128 |
| mcc-circadian-000001.doc | libsdd-hsdd | 4.179 | 50 | 9380 | 128 |
| mcc-csrepetitions-2.doc | lisage | 59.656 | 1732 | 8024 | 7424 |
| mcc-csrepetitions-2.doc | libsdd-ddd | 652.497 | 1731 | 11564 | 7424 |
| mcc-csrepetitions-2.doc | libsdd-sdd | 649.838 | 1731 | 11536 | 7424 |
| mcc-csrepetitions-2.doc | libsdd-hsdd | FAILED: timeout > 280s (re-run also exceeded 8 min, killed) | | | |
| mcc-databasewithmutex-2.doc | lisage | 10.884 | 750 | 4228 | 153 |
| mcc-databasewithmutex-2.doc | libsdd-ddd | 22.352 | 749 | 10132 | 153 |
| mcc-databasewithmutex-2.doc | libsdd-sdd | 23.449 | 749 | 10156 | 153 |
| mcc-databasewithmutex-2.doc | libsdd-hsdd | 8.689 | 221 | 9764 | 153 |
| mcc-dekker-10.doc | lisage | 569.179 | 11736 | 29360 | 6144 |
| mcc-dekker-10.doc | libsdd-ddd | 7009.546 | 11735 | 14120 | 6144 |
| mcc-dekker-10.doc | libsdd-sdd | 8423.391 | 11735 | 14056 | 6144 |
| mcc-dekker-10.doc | libsdd-hsdd | 1143.764 | 3025 | 14072 | 6144 |
| mcc-egfr-020.doc | lisage | 16.447 | 772 | 5112 | 4200 |
| mcc-egfr-020.doc | libsdd-ddd | 72.425 | 771 | 11060 | 4200 |
| mcc-egfr-020.doc | libsdd-sdd | 52.910 | 771 | 10972 | 4200 |
| mcc-egfr-020.doc | libsdd-hsdd | 23.468 | 203 | 10304 | 4200 |
| mcc-kanban-5.doc | lisage | 97.529 | 317 | 4440 | 2546432 |
| mcc-kanban-5.doc | libsdd-ddd | 49.321 | 316 | 10676 | 2546432 |
| mcc-kanban-5.doc | libsdd-sdd | 40.522 | 316 | 10688 | 2546432 |
| mcc-kanban-5.doc | libsdd-hsdd | 5.695 | 70 | 9472 | 2546432 |
| mcc-peterson-2.doc | lisage | 1357.925 | 8411 | 68640 | 20754 |
| mcc-peterson-2.doc | libsdd-ddd | 249912.035 | 8410 | 13600 | 20754 |
| mcc-peterson-2.doc | libsdd-sdd | 376683.240 | 8410 | 13088 | 20754 |
| mcc-peterson-2.doc | libsdd-hsdd | 46430.794 | 2161 | 12276 | 20754 |
| mcc-rwmutex-r10w10.doc | lisage | 79.120 | 8336 | 9772 | 1034 |
| mcc-rwmutex-r10w10.doc | libsdd-ddd | 486.055 | 8335 | 11548 | 1034 |
| mcc-rwmutex-r10w10.doc | libsdd-sdd | 702.888 | 8335 | 11540 | 1034 |
| mcc-rwmutex-r10w10.doc | libsdd-hsdd | 92.682 | 2037 | 10644 | 1034 |
| mcc-sharedmemory-5.doc | lisage | 5.532 | 589 | 4840 | 1863 |
| mcc-sharedmemory-5.doc | libsdd-ddd | 8.413 | 588 | 9872 | 1863 |
| mcc-sharedmemory-5.doc | libsdd-sdd | 8.138 | 588 | 9876 | 1863 |
| mcc-sharedmemory-5.doc | libsdd-hsdd | 10.268 | 184 | 9676 | 1863 |
| mcc-simpleloadbal-2.doc | lisage | 11.822 | 492 | 4196 | 832 |
| mcc-simpleloadbal-2.doc | libsdd-ddd | 19.691 | 491 | 10364 | 832 |
| mcc-simpleloadbal-2.doc | libsdd-sdd | 22.453 | 491 | 10316 | 832 |
| mcc-simpleloadbal-2.doc | libsdd-hsdd | 28.354 | 166 | 10096 | 832 |
