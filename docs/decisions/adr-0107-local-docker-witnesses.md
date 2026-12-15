# ADR-0107: Local Docker witnesses for external BDD libraries

- Status: **draft** (drafted by the agent in the M2-15 pull request, issue #27;
  only the human owner accepts it - ADR-0011)
- Date opened: 2026-12-07

> Re-carried from adr-0102 of the original repository (local Docker
> witnesses, accepted by the human owner on 2026-11-10: the witnesses
> stay local, never in CI, one subdirectory per witness under docker/,
> every upstream pinned by commit SHA). This record also fixes the
> part of the original adr-0108 (bench configuration axis, accepted
> 2026-11-24) that M2-15 executes: the 1 GB memory cap per
> measurement, every tool, a breach recorded, never a silent crash.
> The original adr-0108 has no standalone re-carrier (numbering map).

## Context

Statement C6 asks for a differential measure against a real external
BDD library, and M2-15 (issue #27) names the witnesses: CUDD, Sylvan,
OxiDD, libDDD. A cargo dependency on any of them would compile C or
C++ in CI on every platform, the risk the original repository already
refused in its accepted adr-0102. The confrontation also needs a
machine fingerprint and a deposit layout, so a published number can
be traced to the machine that produced it, and a reading across
machines stays ratio-only. Two new top-level entries land with this
decision: `scripts/` (the local orchestrator and the fingerprint
driver) and `bench-results/` (the deposits), both claimed in
`allowed-root.txt` (ADR-0012, ADR-0001).

## Options considered

1. A cargo dependency per witness, built in CI - rejected: C and C++
   in CI on all platforms, and a witness version drift the repository
   does not control.
2. The witnesses run in CI containers - rejected: the campaign is a
   local act on a registered machine; a CI runner is not a machine the
   register can name, and the original accepted decision keeps the
   witnesses out of CI.
3. One container per witness, local only, pinned by SHA, the charge
   serialized by the repository's own dumper (chosen).

## Decision

1. **Four witness containers under `docker/`, one subdirectory each**
   (`docker/cudd/`, `docker/libddd/`, `docker/oxidd/`, `docker/sylvan/`),
   every upstream pinned by commit SHA in its Dockerfile. They are
   built and run only on the developer machine, never in CI; the CI
   witness stays the internal mini-BDD
   (`crates/bench/src/witness_bdd.rs`), the degraded mode the original
   decision already named.
2. **One fresh container per measurement**, the charge on stdin,
   serialized by the repository's own dumper (`confrontation
   dump-charge`, `crates/bench`): same input, same object built, and
   the protocol keys anglicized (tool, variant, charge, parameters,
   time_ms, rss_max_kib, nodes, satisfactions).
3. **Memory cap, campaign class, hard rule** (absorbed from the
   original adr-0108, rule 7; parametrized at M11-4, issue #163):
   `docker run --rm -i --memory <KiB>k`, the class read from
   `CONFRONTATION_MEMORY_LIMIT` (default `1g`) and parsed once to KiB
   - the same value the host lane enforces, passed to docker in that
   same KiB form so every lane caps identically for any class
   spelling (a bare number is MiB, never docker's bytes);
   `rss_max_kib` always reported; a breach is a failed measurement,
   never a silent one.
4. **The machine fingerprint is part of the publication**:
   `scripts/machine_fingerprint.py` emits one normalized JSON line;
   a run README without its Machine header is incomplete; the
   register `bench-results/machines.md` maps a hardware hash to a
   short identifier and only a human edits it.
5. **Cross-machine reading stays ratio-only** (issue #27): raw
   wall-clock and RSS values from two machines are never compared; a
   ratio read on one machine against its own witness baseline is.
6. **The lisage lane runs on the host**: the orchestrator accepts
   lisage in --tools and runs the repository's own classic BDD
   instance (`confrontation measure-charge`, `crates/bench`) as one
   fresh host process per measurement, outside Docker (M2-16, issue
   #28); the process reports its own peak RSS and the campaign
   enforces the same campaign-class cap on that report. The asymmetry with
   the container-capped witnesses is the disclosed price of keeping
   the lane in-tree.
7. **The deposits live in the repository**: `bench-results/<run-id>/`
   carries the raw JSONL lines, `aggregates.json` and the run README,
   arriving by pull request like everything else; a divergence in
   the cross-check pair (nodes, satisfactions) across tools
   invalidates the campaign - it is recorded, never repaired.
8. **The measurement bound (M11-4, issue #163)**:
   `CONFRONTATION_MEASUREMENT_TIMEOUT_SECONDS` bounds each measurement
   on every lane; a timeout is a failed measurement - the named
   container is killed, the host process terminated by the runtime -
   never a silent one. The bound is what keeps a bounded suite
   bounded (M11-6, issue #165).

## Consequences

- CI stays pure Rust: no C or C++, no container build, no Docker
  dependency on the runners.
- The campaign is reproducible only on a machine with Docker and the
  four images built locally; the pinned SHAs make the images
  themselves reproducible.
- The external confrontation is a local act with committed evidence;
  the internal mini-BDD stays the in-CI witness (degraded mode).
- The lisage lane is a host measurement with a self-reported peak
  RSS, capped after the fact by the campaign; the results directory
  documents the asymmetry.
- A new witness follows the same pattern: one subdirectory under
  `docker/`, pinned by SHA, local only.
