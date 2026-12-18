# Fair campaign (cmp-2) — medians of 5, 1 GiB cap on all lanes, shared prepared orders

| model | tool | time ms (med) | min | max | nodes | RSS KiB | states | oracle |
|-------|------|-------------:|----:|----:|------:|--------:|-------:|:------:|
| SwimmingPool-1 | lisage | 252.068 | 250.020 | 259.228 | 7805 | 19280 | 89621 | ok |
| SwimmingPool-1 | libsdd-ddd | 436.582 | 430.255 | 474.628 | 7804 | 661392 | 89621 | ok |
| SwimmingPool-1 | libsdd-sdd | 436.175 | 433.204 | 490.544 | 7804 | 661368 | 89621 | ok |
| SwimmingPool-1 | libsdd-hsdd | FAILED: exit 137:  | | | | | | |
| SwimmingPool-1 | oxidd | FAILED: exit 1: oxidd_reach: model is not 1-safe (place Out has 20 t | | | | | | |
| SwimmingPool-1 | sylvan | FAILED: exit 1: pnml_mini: model is not 1-safe (place Out has 20 tok | | | | | | |
| SwimmingPool-1 | cudd | FAILED: exit 1: pnml_mini: model is not 1-safe (place Out has 20 tok | | | | | | |
| mcc-angiogenesis-01 | lisage | 2.614 | 2.551 | 2.647 | 292 | 4156 | 110 | ok |
| mcc-angiogenesis-01 | libsdd-ddd | 3.885 | 3.437 | 4.380 | 291 | 639836 | 110 | ok |
| mcc-angiogenesis-01 | libsdd-sdd | 3.313 | 2.968 | 7.288 | 291 | 639792 | 110 | ok |
| mcc-angiogenesis-01 | libsdd-hsdd | 3.476 | 2.545 | 9.034 | 104 | 639624 | 110 | ok |
| mcc-angiogenesis-01 | oxidd | 26.053 | 24.805 | 28.155 | 293 | 29380 | 110 | ok |
| mcc-angiogenesis-01 | sylvan | 57.945 | 56.212 | 60.759 | 291 | 22468 | 110 | ok |
| mcc-angiogenesis-01 | cudd | 31.475 | 29.249 | 34.535 | 293 | 19640 | 110 | ok |
| mcc-circadian-000001 | lisage | 0.746 | 0.651 | 0.771 | 49 | 3652 | 128 | ok |
| mcc-circadian-000001 | libsdd-ddd | 1.240 | 1.018 | 5.105 | 48 | 639548 | 128 | ok |
| mcc-circadian-000001 | libsdd-sdd | 1.128 | 0.897 | 3.128 | 48 | 639444 | 128 | ok |
| mcc-circadian-000001 | libsdd-hsdd | 1.445 | 1.246 | 13.534 | 29 | 639444 | 128 | ok |
| mcc-circadian-000001 | oxidd | 1.743 | 1.677 | 2.632 | 50 | 25196 | 128 | ok |
| mcc-circadian-000001 | sylvan | 21.204 | 20.347 | 23.667 | 48 | 19292 | 128 | ok |
| mcc-circadian-000001 | cudd | 1.267 | 1.192 | 1.551 | 50 | 15036 | 128 | ok |
| mcc-csrepetitions-2 | lisage | 6.914 | 6.713 | 7.015 | 534 | 4016 | 7424 | ok |
| mcc-csrepetitions-2 | libsdd-ddd | 7.408 | 7.362 | 9.031 | 533 | 640108 | 7424 | ok |
| mcc-csrepetitions-2 | libsdd-sdd | 7.333 | 6.873 | 9.425 | 533 | 640100 | 7424 | ok |
| mcc-csrepetitions-2 | libsdd-hsdd | FAILED: timeout > 60s at 1 GiB | | | | | | |
| mcc-csrepetitions-2 | oxidd | FAILED: exit 1: oxidd_reach: model is not 1-safe (place RequestBuffe | | | | | | |
| mcc-csrepetitions-2 | sylvan | FAILED: exit 1: pnml_mini: model is not 1-safe (place RequestBufferS | | | | | | |
| mcc-csrepetitions-2 | cudd | FAILED: exit 1: pnml_mini: model is not 1-safe (place RequestBufferS | | | | | | |
| mcc-csrepetitions-5 | lisage | FAILED: killed by the 1 GiB guard / no output | | | | | | |
| mcc-csrepetitions-5 | libsdd-ddd | FAILED: timeout > 60s at 1 GiB | | | | | | |
| mcc-csrepetitions-5 | libsdd-sdd | FAILED: timeout > 60s at 1 GiB | | | | | | |
| mcc-csrepetitions-5 | libsdd-hsdd | FAILED: timeout > 60s at 1 GiB | | | | | | |
| mcc-csrepetitions-5 | oxidd | FAILED: exit 1: oxidd_reach: model is not 1-safe (place RequestBuffe | | | | | | |
| mcc-csrepetitions-5 | sylvan | FAILED: exit 1: pnml_mini: model is not 1-safe (place RequestBufferS | | | | | | |
| mcc-csrepetitions-5 | cudd | FAILED: exit 1: pnml_mini: model is not 1-safe (place RequestBufferS | | | | | | |
| mcc-databasewithmutex-2 | lisage | 2.816 | 2.669 | 3.361 | 456 | 3896 | 153 | ok |
| mcc-databasewithmutex-2 | libsdd-ddd | 3.614 | 3.156 | 6.927 | 455 | 639780 | 153 | ok |
| mcc-databasewithmutex-2 | libsdd-sdd | 3.539 | 3.191 | 6.804 | 455 | 639752 | 153 | ok |
| mcc-databasewithmutex-2 | libsdd-hsdd | 3.388 | 2.528 | 4.651 | 146 | 639568 | 153 | ok |
| mcc-databasewithmutex-2 | oxidd | 12.456 | 11.422 | 15.237 | 457 | 26160 | 153 | ok |
| mcc-databasewithmutex-2 | sylvan | 40.233 | 38.156 | 42.216 | 455 | 21256 | 153 | ok |
| mcc-databasewithmutex-2 | cudd | 13.180 | 12.098 | 16.899 | 457 | 17128 | 153 | ok |
| mcc-dekker-10 | lisage | 539.382 | 519.577 | 546.871 | 11736 | 29376 | 6144 | ok |
| mcc-dekker-10 | libsdd-ddd | 674.681 | 596.869 | 720.747 | 11735 | 685812 | 6144 | ok |
| mcc-dekker-10 | libsdd-sdd | 775.160 | 709.651 | 783.649 | 11735 | 690996 | 6144 | ok |
| mcc-dekker-10 | libsdd-hsdd | 250.765 | 238.768 | 277.132 | 3025 | 656676 | 6144 | ok |
| mcc-dekker-10 | oxidd | 138.888 | 134.097 | 156.730 | 11737 | 35432 | 6144 | ok |
| mcc-dekker-10 | sylvan | 117.646 | 111.820 | 161.843 | 11735 | 26136 | 6144 | ok |
| mcc-dekker-10 | cudd | 230.886 | 203.575 | 240.895 | 11737 | 29352 | 6144 | ok |
| mcc-egfr-020 | lisage | 5.949 | 5.867 | 6.100 | 369 | 4320 | 4200 | ok |
| mcc-egfr-020 | libsdd-ddd | 7.440 | 6.916 | 9.005 | 368 | 640284 | 4200 | ok |
| mcc-egfr-020 | libsdd-sdd | 7.399 | 6.991 | 7.837 | 368 | 640224 | 4200 | ok |
| mcc-egfr-020 | libsdd-hsdd | 7.140 | 5.991 | 7.211 | 133 | 640016 | 4200 | ok |
| mcc-egfr-020 | oxidd | 30.791 | 28.832 | 34.732 | 370 | 29584 | 4200 | ok |
| mcc-egfr-020 | sylvan | 64.973 | 62.929 | 68.199 | 368 | 23080 | 4200 | ok |
| mcc-egfr-020 | cudd | 48.723 | 42.180 | 50.623 | 370 | 20676 | 4200 | ok |
| mcc-kanban-5 | lisage | 90.217 | 86.632 | 96.597 | 317 | 4568 | 2546432 | ok |
| mcc-kanban-5 | libsdd-ddd | 19.994 | 16.944 | 21.021 | 316 | 640748 | 2546432 | ok |
| mcc-kanban-5 | libsdd-sdd | 19.600 | 18.732 | 23.295 | 316 | 640728 | 2546432 | ok |
| mcc-kanban-5 | libsdd-hsdd | 3.444 | 2.713 | 4.632 | 70 | 639592 | 2546432 | ok |
| mcc-kanban-5 | oxidd | FAILED: exit 1: oxidd_reach: model is not 1-safe (place P3 has 5 tok | | | | | | |
| mcc-kanban-5 | sylvan | FAILED: exit 1: pnml_mini: model is not 1-safe (place P3 has 5 token | | | | | | |
| mcc-kanban-5 | cudd | FAILED: exit 1: pnml_mini: model is not 1-safe (place P3 has 5 token | | | | | | |
| mcc-kanban-500 | lisage | FAILED: timeout > 60s at 1 GiB guard | | | | | | |
| mcc-kanban-500 | libsdd-ddd | FAILED: exit 137:  | | | | | | |
| mcc-kanban-500 | libsdd-sdd | FAILED: exit 137:  | | | | | | |
| mcc-kanban-500 | libsdd-hsdd | FAILED: timeout > 60s at 1 GiB | | | | | | |
| mcc-kanban-500 | oxidd | FAILED: exit 1: oxidd_reach: model is not 1-safe (place P3 has 500 t | | | | | | |
| mcc-kanban-500 | sylvan | FAILED: exit 1: pnml_mini: model is not 1-safe (place P3 has 500 tok | | | | | | |
| mcc-kanban-500 | cudd | FAILED: exit 1: pnml_mini: model is not 1-safe (place P3 has 500 tok | | | | | | |
| mcc-peterson-2 | lisage | 254.179 | 244.797 | 274.261 | 5085 | 16684 | 20754 | ok |
| mcc-peterson-2 | libsdd-ddd | 276.809 | 246.522 | 303.778 | 5084 | 659636 | 20754 | ok |
| mcc-peterson-2 | libsdd-sdd | 271.060 | 252.361 | 308.183 | 5084 | 659528 | 20754 | ok |
| mcc-peterson-2 | libsdd-hsdd | 143.313 | 138.091 | 150.164 | 1315 | 647716 | 20754 | ok |
| mcc-peterson-2 | oxidd | FAILED: exit 1: Error: OutOfMemory | | | | | | |
| mcc-peterson-2 | sylvan | FAILED: exit 1: sylvan_reach: u64 place masks support at most 64 pla | | | | | | |
| mcc-peterson-2 | cudd | FAILED: exit 1: cudd_reach: u64 place masks support at most 64 place | | | | | | |
| mcc-peterson-5 | lisage | FAILED: killed by the 1 GiB guard / no output | | | | | | |
| mcc-peterson-5 | libsdd-ddd | FAILED: timeout > 60s at 1 GiB | | | | | | |
| mcc-peterson-5 | libsdd-sdd | FAILED: timeout > 60s at 1 GiB | | | | | | |
| mcc-peterson-5 | libsdd-hsdd | FAILED: timeout > 60s at 1 GiB | | | | | | |
| mcc-peterson-5 | oxidd | FAILED: exit 1: oxidd_reach: unsupported place count 834 | | | | | | |
| mcc-peterson-5 | sylvan | FAILED: exit 1: sylvan_reach: u64 place masks support at most 64 pla | | | | | | |
| mcc-peterson-5 | cudd | FAILED: exit 1: cudd_reach: u64 place masks support at most 64 place | | | | | | |
| mcc-philodyn-3 | lisage | FAILED: killed by the 1 GiB guard / no output | | | | | | |
| mcc-philodyn-3 | libsdd-ddd | 12.125 | 11.501 | 12.744 | 889 | 640836 | 325 | ok |
| mcc-philodyn-3 | libsdd-sdd | 11.724 | 11.262 | 12.098 | 889 | 640776 | 325 | ok |
| mcc-philodyn-3 | libsdd-hsdd | 11.641 | 11.527 | 15.471 | 291 | 640612 | 325 | ok |
| mcc-philodyn-3 | oxidd | 365.596 | 356.568 | 373.622 | 5321 | 39564 | 57305 | ok |
| mcc-philodyn-3 | sylvan | 142.967 | 136.177 | 162.137 | 5319 | 26196 | 57305 | ok |
| mcc-philodyn-3 | cudd | 484.232 | 477.298 | 504.942 | 5321 | 45716 | 57305 | ok |
| mcc-ringsingle-d0m005 | lisage | 15.506 | 14.457 | 16.969 | 2083 | 5664 | 2662 | ok |
| mcc-ringsingle-d0m005 | libsdd-ddd | 23.105 | 22.668 | 24.204 | 2082 | 641540 | 2662 | ok |
| mcc-ringsingle-d0m005 | libsdd-sdd | 22.319 | 21.448 | 22.716 | 2082 | 641532 | 2662 | ok |
| mcc-ringsingle-d0m005 | libsdd-hsdd | 15.898 | 14.800 | 16.106 | 615 | 640724 | 2662 | ok |
| mcc-ringsingle-d0m005 | oxidd | FAILED: exit 1: oxidd_reach: model is not 1-safe (place l0 has 5 tok | | | | | | |
| mcc-ringsingle-d0m005 | sylvan | FAILED: exit 1: pnml_mini: model is not 1-safe (place l0 has 5 token | | | | | | |
| mcc-ringsingle-d0m005 | cudd | FAILED: exit 1: pnml_mini: model is not 1-safe (place l0 has 5 token | | | | | | |
| mcc-ringsingle-d0m080 | lisage | 54305.249 | 54059.782 | 59753.064 | 37933 | 153620 | 350014562 | ok |
| mcc-ringsingle-d0m080 | libsdd-ddd | 6710.556 | 6579.753 | 6896.267 | 37932 | 885092 | 350014562 | ok |
| mcc-ringsingle-d0m080 | libsdd-sdd | 6705.912 | 6674.106 | 6975.040 | 37932 | 885036 | 350014562 | ok |
| mcc-ringsingle-d0m080 | libsdd-hsdd | FAILED: exit 137:  | | | | | | |
| mcc-ringsingle-d0m080 | oxidd | FAILED: exit 1: oxidd_reach: model is not 1-safe (place l0 has 80 to | | | | | | |
| mcc-ringsingle-d0m080 | sylvan | FAILED: exit 1: pnml_mini: model is not 1-safe (place l0 has 80 toke | | | | | | |
| mcc-ringsingle-d0m080 | cudd | FAILED: exit 1: pnml_mini: model is not 1-safe (place l0 has 80 toke | | | | | | |
| mcc-rwmutex-r10w10 | lisage | 171.716 | 166.486 | 221.167 | 24593 | 13532 | 1034 | ok |
| mcc-rwmutex-r10w10 | libsdd-ddd | 223.045 | 218.694 | 231.679 | 24592 | 656216 | 1034 | ok |
| mcc-rwmutex-r10w10 | libsdd-sdd | 219.457 | 208.110 | 221.940 | 24592 | 656120 | 1034 | ok |
| mcc-rwmutex-r10w10 | libsdd-hsdd | 95.414 | 91.216 | 112.789 | 6042 | 647688 | 1034 | ok |
| mcc-rwmutex-r10w10 | oxidd | 120.923 | 115.598 | 141.372 | 24594 | 30728 | 1034 | ok |
| mcc-rwmutex-r10w10 | sylvan | 74.430 | 69.899 | 76.982 | 24592 | 23148 | 1034 | ok |
| mcc-rwmutex-r10w10 | cudd | 142.704 | 139.334 | 161.641 | 24594 | 22448 | 1034 | ok |
| mcc-sharedmemory-5 | lisage | 5.374 | 5.168 | 5.668 | 589 | 4892 | 1863 | ok |
| mcc-sharedmemory-5 | libsdd-ddd | 5.773 | 5.190 | 8.160 | 588 | 640048 | 1863 | ok |
| mcc-sharedmemory-5 | libsdd-sdd | 5.907 | 5.113 | 6.196 | 588 | 640016 | 1863 | ok |
| mcc-sharedmemory-5 | libsdd-hsdd | 4.315 | 4.037 | 4.769 | 184 | 639772 | 1863 | ok |
| mcc-sharedmemory-5 | oxidd | FAILED: exit 1: Error: OutOfMemory | | | | | | |
| mcc-sharedmemory-5 | sylvan | 239.084 | 186.078 | 293.056 | 1 | 56452 | 0 | VIOLATION |
| mcc-sharedmemory-5 | cudd | FAILED: timeout > 60s at 1 GiB | | | | | | |
| mcc-simpleloadbal-2 | lisage | 10.095 | 9.797 | 10.461 | 552 | 4420 | 832 | ok |
| mcc-simpleloadbal-2 | libsdd-ddd | 14.059 | 13.004 | 15.895 | 551 | 640692 | 832 | ok |
| mcc-simpleloadbal-2 | libsdd-sdd | 14.843 | 13.887 | 15.120 | 551 | 640696 | 832 | ok |
| mcc-simpleloadbal-2 | libsdd-hsdd | 15.832 | 14.543 | 20.889 | 177 | 640408 | 832 | ok |
| mcc-simpleloadbal-2 | oxidd | 18.287 | 17.213 | 19.776 | 553 | 26556 | 832 | ok |
| mcc-simpleloadbal-2 | sylvan | 46.109 | 43.790 | 47.623 | 551 | 21592 | 832 | ok |
| mcc-simpleloadbal-2 | cudd | 21.273 | 20.881 | 23.032 | 553 | 17744 | 832 | ok |
| philosophers-n1024 | lisage | FAILED: confrontation: invalid input: too many places for the lane ( | | | | | | |
| philosophers-n1024 | libsdd-ddd | 1900.481 | 1890.917 | 1916.509 | 18411 | 749028 | 921514380794241341936506264510895176701820913261954399816484068948668578316522283596271761775616966782299101942524499550794700624766382215960809760275212256414555694920949588295514425124370951574348677897522869776735466829122268429660091085019763817339432985697498436663720186730804456247278970730517360415209925667630245680145404370643061864469884019187258918370986416174911336140164586243881912489456071627927906628128096543856277150097991532544 | ok |
| philosophers-n1024 | libsdd-sdd | 1735.477 | 1714.800 | 1825.584 | 18411 | 748552 | 921514380794241341936506264510895176701820913261954399816484068948668578316522283596271761775616966782299101942524499550794700624766382215960809760275212256414555694920949588295514425124370951574348677897522869776735466829122268429660091085019763817339432985697498436663720186730804456247278970730517360415209925667630245680145404370643061864469884019187258918370986416174911336140164586243881912489456071627927906628128096543856277150097991532544 | ok |
| philosophers-n1024 | libsdd-hsdd | 2408.985 | 2373.245 | 2475.096 | 4114 | 678596 | 921514380794241341936506264510895176701820913261954399816484068948668578316522283596271761775616966782299101942524499550794700624766382215960809760275212256414555694920949588295514425124370951574348677897522869776735466829122268429660091085019763817339432985697498436663720186730804456247278970730517360415209925667630245680145404370643061864469884019187258918370986416174911336140164586243881912489456071627927906628128096543856277150097991532544 | ok |
| philosophers-n1024 | oxidd | FAILED: exit 1: oxidd_reach: unsupported place count 4096 | | | | | | |
| philosophers-n1024 | sylvan | FAILED: exit 1: sylvan_reach: u64 place masks support at most 64 pla | | | | | | |
| philosophers-n1024 | cudd | FAILED: exit 1: cudd_reach: u64 place masks support at most 64 place | | | | | | |
| philosophers-n12 | lisage | 1.026 | 0.152 | 1.997 | 101 | 63802 | 172928 | ok |
| philosophers-n12 | libsdd-ddd | 1.614 | 1.531 | 2.221 | 195 | 639656 | 172928 | ok |
| philosophers-n12 | libsdd-sdd | 1.579 | 1.463 | 1.858 | 195 | 639624 | 172928 | ok |
| philosophers-n12 | libsdd-hsdd | 1.105 | 1.049 | 1.296 | 66 | 639564 | 172928 | ok |
| philosophers-n12 | oxidd | 17.640 | 16.880 | 18.502 | 197 | 26872 | 172928 | ok |
| philosophers-n12 | sylvan | 47.340 | 46.392 | 75.898 | 195 | 21948 | 172928 | ok |
| philosophers-n12 | cudd | 20.873 | 19.973 | 21.242 | 197 | 18588 | 172928 | ok |
| philosophers-n256 | lisage | 383.452 | 0.711 | 798.565 | 2297 | 30264 | 0 | ok |
| philosophers-n256 | libsdd-ddd | 122.698 | 121.660 | 126.872 | 4587 | 650056 | 5509669258653379753191480584151148866350714144952955413370835277675950702888917353642072101261995817640346517504 | ok |
| philosophers-n256 | libsdd-sdd | 116.789 | 114.280 | 131.460 | 4587 | 649900 | 5509669258653379753191480584151148866350714144952955413370835277675950702888917353642072101261995817640346517504 | ok |
| philosophers-n256 | libsdd-hsdd | 82.968 | 82.264 | 86.678 | 1042 | 643984 | 5509669258653379753191480584151148866350714144952955413370835277675950702888917353642072101261995817640346517504 | ok |
| philosophers-n256 | oxidd | FAILED: exit 1: oxidd_reach: unsupported place count 1024 | | | | | | |
| philosophers-n256 | sylvan | FAILED: exit 1: sylvan_reach: u64 place masks support at most 64 pla | | | | | | |
| philosophers-n256 | cudd | FAILED: exit 1: cudd_reach: u64 place masks support at most 64 place | | | | | | |
| philosophers-n6 | lisage | 0.522 | 0.203 | 0.701 | 47 | 3718 | 416 | ok |
| philosophers-n6 | libsdd-ddd | 0.795 | 0.729 | 0.894 | 87 | 639520 | 416 | ok |
| philosophers-n6 | libsdd-sdd | 0.729 | 0.664 | 8.088 | 87 | 639492 | 416 | ok |
| philosophers-n6 | libsdd-hsdd | 0.666 | 0.639 | 1.001 | 42 | 639480 | 416 | ok |
| philosophers-n6 | oxidd | 3.989 | 3.256 | 4.115 | 89 | 25380 | 416 | ok |
| philosophers-n6 | sylvan | 25.461 | 24.016 | 27.048 | 87 | 20456 | 416 | ok |
| philosophers-n6 | cudd | 2.575 | 2.475 | 2.930 | 89 | 15448 | 416 | ok |
| philosophers-n63 | lisage | 23.141 | 0.170 | 51.768 | 560 | 5834 | 2436664272781049856 | ok |
| philosophers-n63 | libsdd-ddd | 12.399 | 11.999 | 13.583 | 1113 | 640932 | 3153498369039237875058606080 | ok |
| philosophers-n63 | libsdd-sdd | 11.714 | 11.469 | 12.224 | 1113 | 640952 | 3153498369039237875058606080 | ok |
| philosophers-n63 | libsdd-hsdd | 7.008 | 6.896 | 7.508 | 270 | 640256 | 3153498369039237875058606080 | ok |
| philosophers-n63 | oxidd | FAILED: exit 1: oxidd_reach: unsupported place count 252 | | | | | | |
| philosophers-n63 | sylvan | FAILED: exit 1: sylvan_reach: u64 place masks support at most 64 pla | | | | | | |
| philosophers-n63 | cudd | FAILED: exit 1: cudd_reach: u64 place masks support at most 64 place | | | | | | |
