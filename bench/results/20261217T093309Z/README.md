# Confrontation run 20261217T093309Z

- Charges: pnml-reach-philosophers-n12
- Tools: oxidd, cudd, libddd, sylvan, lisage
- Repetitions per charge and tool: 3
- Memory cap per measurement: campaign class 1g = 1048576 KiB on every lane (docker run --memory 1048576k)
- Measurement bound: Nones per measurement (CONFRONTATION_MEASUREMENT_TIMEOUT_SECONDS; none when unset).
- Witness CPU class: the host CPU set (no --cpus cap) (CONFRONTATION_CPUS); the lisage lane runs on the host without a container cap, at the thread budget disclosed below.
- Witness usage disclosures (M11-1 audit, issue #160): libddd runs as a raw DDD node store without homomorphisms, automatic saturation or the SDD hierarchy - a floor of usage, not its claim; oxidd workers, sylvan Lace workers and CUDD slots come from the axis environment, the values this README lists; the lisage lane runs 1 thread(s) (LISAGE_THREADS).
- Cross-machine comparisons stay ratio-only (issue #27).

## Machine (mandatory header)

- Machine: unregistered machine (hardware hash 134b506d)
- Fingerprint (one normalized JSON line, make machine-fingerprint):

```
{"cpu_model": "Intel(R) Core(TM) i5-3470 CPU @ 3.20GHz", "date_utc": "2026-12-17T09:33:24+00:00", "hardware_hash": "134b506d", "kernel": "6.18.58.1-microsoft-standard-WSL2", "logical_cores": 4, "machine_id": null, "page_size": 4096, "physical_cores": 4, "ram_total_kib": 3979824, "sources": {"cpu_model": "/proc/cpuinfo: model name", "kernel": "uname -r (platform.release())", "logical_cores": "/proc/cpuinfo: count of 'processor' entries", "machine_id": "bench-results/machines.md: no section with hardware hash 134b506d", "page_size": "os.sysconf(SC_PAGE_SIZE)", "physical_cores": "/proc/cpuinfo: unique (physical id, core id) pairs", "ram_total_kib": "/proc/meminfo: MemTotal", "wsl2_config": "no /mnt/c/Users/*/.wslconfig reachable from inside WSL2"}, "wsl2_config": null}
```
