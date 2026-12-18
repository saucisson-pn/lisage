# Task C: a faithful HSDD lane, the ahamez/libsdd semantics, in lisage

- Date: 2026-12-18
- Type: direct commit (branch feat/saturation-engine)
- Scope: `crates/bench/src/hsdd_lane.rs` (new), `crates/bench/src/lib.rs`, `crates/bench/tests/hsdd_lane.rs` (new); correspondence table committed before coding in `2026-12-18-taskC-hsdd-lane-correspondence.md`
- Motive: compare the cyclic lane with libsdd-hsdd inside one engine,
  same measures, libsdd's own semantics.
- Reference files relied on (ahamez/libsdd @ 5c3deb43): `sdd/dd/definition.hh` + `sdd/dd/node.hh` (node = vtree position + alpha of (valuation, successor); flat valuation = value set, hierarchical = sub-SDD), `sdd/dd/count_combinations.hh` (the count fold), `sdd/hom/fixpoint.hh` (least fixpoint by iteration), `sdd/hom/sum.hh`, `sdd/hom/composition.hh`, `sdd/hom/local.hh`, `sdd/order/order.hh` (nested orders; crates/plan order.rs/vtree.rs reused, not forked).
- What landed:
  - `HsddTable`: lane-local intern (blind pool untouched, C6), terminals + flat/hierarchical nodes, normalized arcs (sorted/dedup, zero arcs dropped; NO all-arcs-to-one collapse - the count fold keeps path multiplicity, which is what makes libsdd/pnmc counts exact).
  - `count_combinations`: libsdd's fold (flat arc = size(valuation) * count(successor); hierarchical = count(valuation) * count(successor)).
  - Hom subset: Identity, Constant, Sum (union), Compose, Fix (least fixpoint), Local (P/T transition image via conjoin/relabel, memoized apply).
  - Philosophers encoding, module-major variable order, shared forks at the enclosing level: take_forks_0/release_0 touch fork_0 and fork_{n-1} at once - the wrap hom, asserted to span the top and the bottom of the order.
- Evidence (acceptance):
  - Counts by hom fixpoint == enumeration oracle == pinned values 20/56/152/416/1136/3104 for n=3..=8 (`hsdd_lane_philosophers_matches_the_oracle`).
  - Wrap hom spans top and bottom variable of the order (`wrap_hom_spans_top_and_bottom_of_the_order`).
  - `cargo nextest run -p lisage-bench`: 174 passed, 4 skipped (pre-existing), 0 failed. Oracle gates untouched and green.
- Known limits (documented, not silently approximated):
  - Storage profile is NOT the reference Theta(n) (~4n nodes, 4104 at n1024): measured 637/2001/4580/9336/16571/27398 nodes for n=3..8 - superlinear (~n^2.7), because this lane keeps plain hash-consed flat nodes and does not implement libsdd's prime normalization (compressed SDDs) nor a full pair-variable apply. The counts are exact; the storage divergence is reported as measured.
  - `hom::rewrite` not re-carried.
- Alternative: porting libsdd's full SDD normalization was rejected for this lane (scope); the divergence is pinned in the test output and here.
