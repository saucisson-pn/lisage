# Tower lane, step 4: the verify mode in the library

- Date: 2026-12-18
- Type: hotfix
- Scope: `crates/bench/src/tower_reach.rs`, `crates/bench/src/hsdd.rs`, `crates/bench/src/bin/confrontation.rs`, `crates/bench/tests/tower.rs`
- Motive: after the fixpoint, re-apply every transition of the net
  through the flat encoder and fail if any new state appears - one flat
  round, behind a flag, independent of the bench oracle gate.
- Evidence:
  - `verify_tower_against_net(certificate, network, variant) ->
    Result<TowerVerification, ErrorHsdd>`: runs the phased sweep, then
    one `reachable_symbolic` flat round over the actual net; mismatch
    => `verified = false` / `ErrorHsdd::VerifyFailed`. f64-approximated
    tower counts never verify exactly.
  - Flag: `REACH_TOWER_VERIFY=1` in confrontation; result carries
    `tower_verify` ("ok (<ms>)" / "off"), a mismatch exits FAILURE
    loudly. The bench oracle gate above is untouched.
  - Overhead measured (debug binary, single runs): n=6 tower 8.1 ms,
    verify adds 106.7 ms (flat alone 74.6 ms); n=12 tower 7.9 ms,
    verify adds 1041 ms (flat alone 1026 ms). So the verify costs about
    one flat-lane round, as designed; the ~1/16-of-flat expectation of
    the brief is not met at this grain - reported as measured. n=63
    verify exceeds 120 s in debug; deferred to the release rebuild.
  - `cargo nextest run -p lisage-bench`: 181 passed, 4 skipped
    (pre-existing), 0 failed. New test pins verified 416 == flat 416.
  - cmp-3 completed meanwhile (CMP3_EXIT=0, table.md + traces.jsonl in
    bench/results/cmp-3/); the release binary is free to rebuild.
- Known limits: verify overhead measured in debug, single runs, not
  medians; release numbers pending the rebuild. Step 5 (tower by
  variable shift) is NOT started - still under reflection per the owner.
- Alternative: reusing the bench explicit-enumeration oracle as the
  verify mode was rejected: the verify mode must live in the library and
  stay independent of the bench gate.
