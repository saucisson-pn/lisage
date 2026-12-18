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
  - Overhead measured, release binary (single runs): n=6 tower
    0.64 ms, verify adds 5.46 ms (flat 6.3 ms); n=12 tower 0.60 ms,
    verify adds 68.1 ms (flat 79.0 ms); n=63 tower 2.7 ms, verify
    exceeds 60 s (the verify round runs the frontier engine, slower
    than the saturation-chained flat lane's 28.4 s at n=63). So the
    verify costs about 0.9x one flat-lane round, as designed; the
    ~1/16-of-flat expectation of the brief is not met - reported as
    measured. (Debug numbers: n=6 verify +106.7 ms, n=12 +1041 ms.)
  - `cargo nextest run -p lisage-bench`: 181 passed, 4 skipped
    (pre-existing), 0 failed. New test pins verified 416 == flat 416.
  - cmp-3 completed (CMP3_EXIT=0) and its results are committed
    (bench/results/cmp-3/, commit e7b562d); the release binary was
    rebuilt with steps 1-4 and used for the measurements above.
- Known limits: verify overhead measured in debug, single runs, not
  medians; release numbers pending the rebuild. Step 5 (tower by
  variable shift) is NOT started - still under reflection per the owner.
- Alternative: reusing the bench explicit-enumeration oracle as the
  verify mode was rejected: the verify mode must live in the library and
  stay independent of the bench gate.
