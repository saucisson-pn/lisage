# Tower lane, step 1: the classification gate, loud and early

- Date: 2026-12-18
- Type: hotfix
- Scope: `crates/bench/src/tower_reach.rs`, `crates/bench/src/bin/confrontation.rs`, `crates/bench/tests/tower.rs`
- Motive: the tower lane trusted a structural detection without classifying
  the net's transitions; a non-local footprint would have been counted
  silently outside the bench oracle. Step 1 of the tower-hardening track
  (classification confirmed with the owner before implementation).
- Evidence:
  - `classify_transitions(net) -> Result<TransitionClassification, DecompositionError>`
    classifies every transition in O(|T|) in module coordinates: support
    within {k-1, k, k+1} -> `Local`; an arc across the 0/n-1 seam ->
    `Closure`; any other footprint -> `DecompositionError::NonLocalFootprint`
    (immediate explicit error, never a silent count). Empty closure =>
    `chain = true`, reported in the result.
  - confrontation gate: `NonLocalFootprint` => loud refusal (exit FAILURE);
    chain or non-ring => announced flat-lane fallback, visible both on
    stderr and in the result JSON as `tower_gate`.
  - `cargo nextest run -p lisage-bench`: 178 passed, 4 skipped (pre-existing), 0 failed.
  - Oracle gate (debug binary, tower corpus): philosophers-n6 tower-sweep
    416 states / 6 nodes; philosophers-n12 172928 / 6 nodes. egfr-020 and
    simpleloadbal-2 under tower-sweep: `tower_gate = "not module-partitionable,
    announced flat-lane fallback"`, counts 4200 / 832 correct via the flat
    lane - decided by structure, not by a name list.
  - New tests: ring classification (closure = take_forks_0, release_0),
    egfr structural refusal, synthetic 3-module chain reported as chain.
- Known limits: the release binary was NOT rebuilt (cmp-3 is running on
  it); the bench v2 traces for this step are deferred until cmp-3
  completes. The certificate refactor (step 2, `decompose`) is not done.
- Alternative: keeping the silent flat fallback for non-rings was
  rejected: every fallback must be visible in the trace and the result.
