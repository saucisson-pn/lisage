# Worklog: feat/socle-full-reductions (2026-12-19)

Agent session, branch cut from daily (96d3f3e). No pull request opened, at
the owner's instruction. Code unverified: no Rust toolchain and no network in
the authoring environment; make check is owed before any merge.

## Commits

- b4bb9dc docs(nomenclature): the keys face of R-section is wired in the
  rebuild pool. Corrects the overview table, section 4 and the
  state-of-the-code paragraphs; scopes the paragraph that cites the original
  repository's code identifiers.
- 6b2940d feat(core): observe R-section firings in the chain narration.
  ReductionRule::Section, emitted in chain_node for a stored rebased form,
  not for a collapsed one; test observers and the chain-order expectations
  updated. Supports issues #179 and #186.
- this commit docs(adr): ADR-0114 draft (channel terms, functional R-fix,
  full-reduction family, cyclic MCC charges, measurement protocol).

## Step 0 verification (observed, this session)

- `cargo fmt --all --check`: clean (one rustfmt fix applied to the
  arena.rs test, commit ac8de2b6).
- `make check` (CARGO_BUILD_JOBS=2): fmt, clippy -D warnings and the
  workspace nextest run all observed green post-change (520/520 PASS in
  the run log); the llvm-cov workspace phase completed (lcov.info
  written). A later phase's instrumented compile was OOM-killed by the
  kernel (rustc, ~3 GB anon-rss on a 3.8 GB host) - an environment limit,
  not a code failure; cov-pure/deny/bench-smoke are re-run separately
  with CARGO_BUILD_JOBS=1.
- `cargo nextest run -p lisage-core the_observer_sees_the_chain_in_order`:
  PASS - the derived event vectors were correct.

## Step 1 implemented (channel terms and functional R-fix)

- lisage-algebra interface.rs: `ChannelTerm<Argument> { Shift, Fixing }`
  and the typed `FixingRejection { FixingUnderOff, PolicyUnservable }`;
  `CycleGroup::is_neutral` added (arguments stay opaque to the pool, no
  PartialEq bound) with the six impls updated.
- lisage-algebra reduction.rs: `fix` now consumes a `&ChannelTerm` and
  returns `Result<_, FixingRejection>` (Off+Shift passes, Off+Fixing is
  the typed rejection replacing the former assertion, non-Off is
  unservable); `compose_term` states the composition law (Shift after
  Shift composes through the group, the incoming Fixing re-pins and
  wins over any accumulated term).
- lisage-core: `Arena::create_term` is the full entry, `create` stays as
  the Shift shim; the Fixing branch pins the reading to its constant
  and emits `ReductionRule::Fix` when it erases a non-neutral base.
  `ReductionRule::Fix` added to the observer vocabulary.
- Tests: composition-law unit tests, both rejection paths, the
  shim/term pinned grid over (form, history x fixing constant) as
  constants; `cargo nextest run -p lisage-core -p lisage-algebra`:
  238/238 PASS (observed).

## Step 2 implemented (full-reduction family profile)

- crates/bench/src/family.rs: ProfileFullReduction, in the style of the
  zdd.rs profiles - collapse_active, default_active and
  generalized_absorption on, a designated group per model
  (with_group / with_shift_group), a fixing policy and constant per
  model (with_fixing), the default payload per model (with_default_payload).
  The fingerprint covers every compose axis including the fixing term
  (hashed with its constant when a policy is designated); a test pins
  that default_payload is NOT hashed by Fingerprint::compose, so the
  coverage claim stays honest. R-fix stays Off: the family exercises
  four rules of five.
- Tests: 3/3 family tests PASS (nextest -p lisage-bench family, observed);
  fmt clean, clippy -p lisage-bench --all-targets -D warnings clean
  (observed).

## Step 3 implemented (cyclic charges, philosophers)

- crates/bench/src/cyclic.rs: CyclicRotation, the group (Z_n, +) acting
  by rotation on the instantiation-level keys (flag bit INSTANCE_FLAG
  selects them - the group action lives on the keys of ONE level, the
  module levels stay their own section), and CyclicTowerController
  designating it. The hsdd builders (build_module/build_ring/read_ring/
  read_cells) are generalized over any Controller<Key=u64, Payload=bool>.
- Ring symmetry verified on the instance where the instance exists in
  the repository: philosophers, rotation-equivariance pinned over the
  enumerated reachable space (n=3..5). CircularTrains and Kanban have
  NO PNML instance in this repository, so their ring symmetry remains an
  unverified reading and is NOT encoded - recorded here as a known
  limit, not silently skipped.
- Gates observed: cyclic tests 4/4 PASS (group laws incl. rebase
  read-back, ring symmetry, golden counts 20/56/152/416/1136/3104 by
  the structural fold, one canonical node per rotation orbit), full
  lisage-bench suite 154/154 PASS, clippy -D warnings clean, fmt clean.

## Step 4 implemented (ablation lane and measurement protocol)

- crates/bench/src/ablation.rs: the ablation matrix over the family
  profile (Full / NoCollapse / NoDefault / NoAbsorption) measured on
  the philosophers charge (n=3..6), satisfactions cross-checked against
  the explicit oracle on every row, node counts as the measurement, and
  the per-rule histogram (issues #179/#186) via a counting observer on
  the narration port. The group axis is off on every row of this
  matrix by the encoding condition (flat per-position encoding: no
  level keys carry a group action); it is measured on the cyclic lane
  of step 3. Report driver: crates/bench/src/bin/ablation.rs.
- Deposit: bench-results/ablation-adr0114/report.json, generated by
  the bin with the hardware hash 134b506d (make machine-fingerprint,
  observed), n = 3..8, with per-row wall-clock (time_ms) added to the
  report. Measured result, reported without spin: node counts,
  satisfactions, histograms AND times are IDENTICAL (within noise)
  across the four axes at every n (nodes 39/111/303/831/2271/6207) -
  on single-arc state paths no reduction rule fires beyond
  share/intern, so the ablation matrix is flat on this charge. That is
  the measured negative result of the iteration on the flat lane: the
  rules only bite on forms with real branching (see the cyclic lane,
  step 3, where R-section fires on the instantiation keys).
- Gates observed: bench suite 157/157 PASS, clippy -D warnings clean,
  fmt clean.

## Step 5 implemented (saturation kernels, group-translated event keys)

- crates/core/src/saturate.rs: GroupTranslated<T, G>, a step wrapper in
  the RestrictedToLevels style (no branch in the kernels - saturate and
  saturate_in_place compose it like any step): the event keys of
  phi_disp and phi_out are translated through the designated group
  before the inner step fires, and the wrapper carries the counters of
  the degraded rematerialization in the image operations (fires,
  degraded = firings whose image is the input node). Fingerprint salted
  so it never shares a memo table with the bare step.
- Tests observed: neutral translation keeps the fixpoint node identical
  to the unwrapped kernel; counters fire and degraded <= fires.
  Workspace gates observed post-change: fmt clean, clippy --workspace
  --all-targets -D warnings clean, nextest --workspace 532/532 PASS.

## Not done, deliberately

- CircularTrains/Kanban cyclic encodings: blocked on the missing PNML
  instances (needs-human to supply or to reopen the MCC front).

## Cumulative prefix bench on a branching charge (uf20-01.cnf)

- crates/bench/src/prefix.rs: the five R-* rules activated one by one
  in chain order (R-fix is Off-served at this grain; R-share is the
  pool table and never switches off), on the CNF model uf20-01
  (20 variables, 8 satisfactions) built by Shannon expansion under
  each prefix profile. ProfileFullReduction gains bare()/enable_*.
  Deposit: bench-results/prefix-adr0114/report.json (hw 134b506d,
  release build, observed).
- Measured ladder (nodes / time_ms / rules fired):
  P0 share-only 76/336; P1 +section 60/623 (section x1048575);
  P2 +absorb 60/624 (absorb x524280); P3 +gen-absorption 60/617
  (absorb x524288); P4 +transparent 41/474 (absorb x1048568,
  transparent x1048493, section x82). Satisfactions constant at 8 on
  every prefix (cross-checked against the CNF table). So on a real
  branching charge the rules DO bite: 76 -> 41 nodes, and each rule's
  firings are counted, not claimed.
- Tests observed: prefix 3/3 PASS (satisfactions constant, node count
  non-increasing along the ladder and strictly smaller at full,
  absorb/transparent/section actually fire); bench suite 160/160,
  clippy -D warnings and fmt clean.
- Bigger charges (prefix bin --charge lcg:<n>, release, deposits
  bench-results/prefix-adr0114/lcg-{20,21,22,23}.json, hw 134b506d,
  observed). LCG pseudo-random functions, DD sizes beyond cache:
  - lcg-20: P0 107267 nodes/351ms -> P1+ 42991/639-765ms
  - lcg-21: P0 188096/759ms -> P1+ 78846/1272-1471ms
  - lcg-22: P0 326826/1461ms -> P1+ 147202/2640-3026ms
  - lcg-23: P0 590069/2884ms -> P1+ 280422/5224-5869ms (RSS 66 Mo)
  Satisfactions constant per charge (cross-checked). R-section halves
  the node count on a random function (Z_2 flip canonicalization),
  absorb/transparent shave a few more nodes, but the wall-clock still
  GROWS with each rule even at ~590k nodes (pool beyond L2): the
  per-intern rule bookkeeping (rebase map rebuilds, ~2^24 firings at
  n=23) dominates the cache-locality gain of the halved pool. Measured
  negative result for the cache hypothesis at this scale, reported as
  such.
- PERF pass (semantics unchanged, asserted: node counts and
  satisfactions identical before/after on every charge): absorb scans
  before collecting (no rebuild when nothing is absorbed), Arena::
  section skips the invert+section_arcs rebuild when the base is
  neutral, chain_node interns directly when collapse is off (skips the
  transparent clone). Gates observed post-change: workspace nextest
  535/535 PASS, clippy --workspace --all-targets -D warnings clean,
  fmt clean. Re-measured ladder (release, deposits regenerated):
  lcg-23 P0 2884->2717ms, P1 5224->4611, P2 5628->4923, P3 5838->5082,
  P4 5869->5606; uf20-01 P0 336->288, P4 474->368. Gain 5-25% per row;
  the rules still cost more wall-clock than the bare pool even with
  half the nodes - the remaining cost is the rebase candidate walk and
  the per-intern hashing, not avoidable map rebuilds.
- PERF pass 2 (streaming section_base): CycleGroup gains
  section_base (default rebase().0); FlipGroup decides the Boolean
  orbit winner by comparing targets at key 0 without building the
  flipped map; CyclicRotation scans the orbit as sorted Vecs, never
  collecting BTreeMaps per candidate (returns invert(winner), the
  rebase_over convention - a first version missed the invert and was
  caught by rotated_masks_share_one_canonical_node, fixed). Arena::
  section uses section_base. Gates: bench+core+algebra 400/400 PASS,
  clippy workspace -D warnings clean, fmt clean; node counts and
  satisfactions asserted identical to the previous deposits.
  Re-measured (release): lcg-23 P1 4758->3864ms, P4 5682->4647ms
  (vs 5224/5869 before both passes); lcg-22 P4 3030->2323ms. Deposits
  regenerated with the optimized binary.
- Richer per-row metrics (deposits regenerated): each prefix row now
  reports final nodes, PEAK allocated nodes (high-water sampled during
  the build), live nodes, total work (creations+shares), allocation
  count and bytes through the CountingAllocator (installed by the
  prefix bin), plus process-wide RSS high-water (VmHWM). The final
  size stays reported but is NOT used as a proxy for the peak.
  Observed (release, lcg-23): peak == final == live here because the
  build never collects (nothing dies mid-build) - stated as such;
  the memory-pressure signal is the ALLOCATION TRAFFIC, not the node
  count: P0 34.1M allocs / 3.04 Go for 590069 final nodes, P4 70.2M
  allocs / 5.11 Go - the rules roughly double the allocation traffic,
  which matches the wall-clock gap. RSS high-water stays tiny
  (10.6 Mo) because the allocator reuses freed blocks: peak RSS and
  peak nodes are both poor proxies for the churn. prefix tests 3/3,
  clippy and fmt clean.
- Repetition check (5 release runs of the prefix bin, medians, uf20-01):
  P0 318 ms, P1 555 ms, P2 625 ms, P3 605 ms, P4 450 ms - the ordering
  is stable, not noise. On a 41-76 node diagram the whole pool fits in
  L1, so the cache-locality gain of fewer nodes does not materialize;
  the wall-clock is dominated by the per-intern bookkeeping of the
  rules themselves (R-section rebase rebuilds the arc maps per firing,
  ~1M firings here). The cache argument is expected to matter only at
  models whose pool no longer fits in cache - not measured here.

## Status of the five issues

Steps 1-5 of ADR-0114 are implemented and pushed on this branch; the
ADR itself stays draft (acceptance is the owner's, ADR-0011).
- docs/decisions/numbering-map.md not updated for ADR-0114.

## Needs-human

- Accept or amend ADR-0114 (still draft); decide on reopening the
  deferred MCC/BENCH-MC fronts.
