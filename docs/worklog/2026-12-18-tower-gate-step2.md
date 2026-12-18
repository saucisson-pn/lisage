# Tower lane, step 2: the certificate, n becomes an output

- Date: 2026-12-18
- Type: hotfix
- Scope: `crates/bench/src/tower_reach.rs`, `crates/bench/src/hsdd.rs`, `crates/bench/src/bin/confrontation.rs`, `crates/bench/src/bin/tower_bench.rs`, `crates/bench/src/bin/mat_bench.rs`, `crates/bench/tests/tower.rs`, `crates/bench/tests/materialize.rs`
- Motive: the raw-n tower entry points trusted their `n`; step 2 makes the
  structural analysis produce a certificate that the consumers read `n`
  from. Mechanical refactor, no semantic change.
- Evidence:
  - `decompose(net) -> Result<RingDecomposition, DecompositionError>`:
    partition + transition classification (step 1) + ring checks
    (uniform signatures, module size 4, semantic anchor vs the canonical
    philosophers template). Chains return `Ok` with `chain = true`.
  - `reach_tower(&RingDecomposition)` and
    `saturate_ring_bottom_up(&RingDecomposition, variant)` consume the
    certificate and refuse a chain (`ErrorHsdd::ChainWithoutClosure`).
    Raw-n versions remain as `*_unchecked` (tests/tooling), contract
    documented: `n` must come from `decompose`.
  - Same numbers before/after, verified: philosophers-n6 tower-sweep
    416 states / 6 nodes certified == unchecked; philosophers-n12
    172928 / 6; egfr-020 tower-sweep -> announced flat fallback, 4200.
  - `cargo nextest run -p lisage-bench`: 179 passed, 4 skipped (pre-existing).
  - New test `test_decompose_certificate_feeds_the_tower` pins the
    certified/unchecked equality and the chain refusal.
- Known limits: release binary still not rebuilt (cmp-3 running on it,
  now on ringsingle-d0m080); bench v2 traces deferred with cmp-3.
- Alternative: keeping raw-n entry points as the primary API was rejected:
  the certificate makes the structural proof the only source of `n`.
