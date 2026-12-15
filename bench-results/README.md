# bench-results - the deposits of the confrontation campaigns (M2-15, issue #27)

Every campaign of the witness confrontation (ADR-0107) deposits its
artifacts here, by pull request like everything else in this
repository: nothing lives only on the measurement machine.

## Layout of one run

One directory per run, ``bench-results/<run-id>/`` (a UTC timestamp by
default, `--run-id` to override), created by
`scripts/bench_confrontation.py`:

- `<charge>-<tool>.jsonl` - the raw measurement lines, one JSON object
  per repetition. Keys (the protocol keys, identical across tools):
  `tool`, `variant`, `charge`, `parameters`, `time_ms`,
  `rss_max_kib`, `nodes`, `satisfactions`.
- `aggregates.json` - one object with `run`, `aggregates` and
  `divergences`: per charge and tool, `repetitions`, then `time_ms`
  and `rss_max_kib` as `median`/`min`/`max`, plus the constant
  cross-check pair `nodes` and `satisfactions`.
- `README.md` - the run README, with the mandatory `Machine` header
  and the full fingerprint JSON (one normalized line,
  `make machine-fingerprint`).

## Rules

- Memory cap: 1 GB per measurement, hard rule
  (`docker run --memory 1g`); a breach is a failed measurement,
  never a silent one.
- Cross-check: for one charge, `nodes` and `satisfactions` must be
  identical across tools; any divergence invalidates the campaign
  (exit 1) and is recorded in `divergences`.
- Cross-machine comparisons stay ratio-only (issue #27): raw
  wall-clock or RSS values from two different machines are never
  compared; a ratio read on one machine against its own witness
  baseline is.
- The lisage measurement lane (M2-16, issue #28): `lisage` in
  `--tools` runs the repository's own classic BDD instance
  (confrontation measure-charge, crates/bench) as a fresh host
  process per measurement - no container; the process reports its
  own peak and the campaign enforces the same 1 GB rule on that
  report (the witnesses stay container-capped).

## The machine register

`machines.md` maps a hardware hash to a short machine identifier:
the run README names the machine, the fingerprint keeps the full
record. Only a human registers a machine; an unregistered machine
deposits with the header `unregistered machine` plus its hardware
hash and stays ratio-only until registered.
