# Task C (pre-coding): correspondence table hom <-> lisage mechanism

- Date: 2026-12-18
- Type: direct commit (branch feat/saturation-engine)
- Scope: this worklog entry only - written before any task-C code,
  per the brief.
- Reference library studied: ahamez/libsdd clone at
  `target/order-exp/libsdd-main` (pin 5c3deb43). Files relied on:
  - `sdd/dd/definition.hh`, `sdd/dd/node.hh`: the node = (vtree
    position, alpha of arcs (valuation, successor)); the SDD content
    is a variant of zero/one terminal, flat node (valuation = set of
    values, `Values`), hierarchical node (valuation = sub-SDD).
  - `sdd/dd/count_combinations.hh`: the structural count fold - flat
    node: sum over arcs of `size(valuation) * count(successor)`;
    hierarchical node: `count(valuation) * count(successor)`; one
    terminal: 1; memoized by node address (nodes unified/immutable).
  - `sdd/hom/fixpoint.hh`: least fixpoint by evaluation until stable
    (do/while x1 != x2).
  - `sdd/hom/sum.hh`, `sdd/hom/composition.hh`, `sdd/hom/definition.hh`:
    the homomorphism algebra (fix, sum, composition/apply, rewrite).
  - `sdd/order/order.hh`, vtree: nested orders (crates/plan re-carries
    them: order.rs, vtree.rs - reused, not forked).

## Correspondence table

| libsdd (ahamez) | lisage mechanism | lands in task C |
|---|---|---|
| `dd::node` flat, valuation = value set (`Values`) | pool `Form::Node` arcs with set keys (TowerKeys precedent) | `hsdd_lane::Valuation::Flat(BTreeSet<u64>)`, lane-local intern |
| `dd::node` hierarchical, valuation = sub-SDD | tower instance arc (one arc, valuation = diagram) | `hsdd_lane::Valuation::Hier(HsddId)` |
| `dd::count_combinations` fold | `lisage_core::transduction::count` / `count_markings` fold | `hsdd_lane::count_combinations` (same recursion, memo by node id) |
| `hom::fixpoint` (fixpoint.hh) | saturation fixpoint loop (saturation.rs) | `hsdd_lane::hom_fixpoint` |
| `hom::sum` (sum.hh) | diagram union via intern (ArcRun merge) | `hsdd_lane::hom_sum` |
| `hom::composition` / apply (composition.hh) | lisage transductions (`lisage_core::transduction`) | `hsdd_lane::hom_compose` |
| cross-level homomorphism (valuation touching a high and a low level at once - libsdd's wrap across the hierarchy) | the position-shift channel / instantiation arc (AnchorRelative, tower ring arc) | `hsdd_lane::hom_compose_cross_level` at the vtree root; asserted to touch top and bottom variables |
| `hom::rewrite` | saturation rewrite | NOT re-carried (known limit, below) |
| `sdd::order` / vtree | `crates/plan` order.rs + vtree.rs | reused as-is, no fork |

## Where each piece lands

- New module `crates/bench/src/hsdd_lane.rs`: the HSDD table
  (terminals, flat/hierarchical nodes, intern = hash-consing, C6: the
  blind pool untouched), the hom subset (fix, sum, compose,
  cross-level compose), `count_combinations`, the philosophers
  encoding with the shared forks at the enclosing level.
- Tests `crates/bench/tests/hsdd_lane.rs`: counts 20/56/152/416/
  1136/3104 for n=3..=8 against the enumeration oracle, storage profile
  Theta(n), wrap hom spans levels, oracle gate green.
- Known limits: prime normalization / full SDD canonicity of libsdd
  (compressed SDDs) is NOT re-implemented - the lane keeps the
  libsdd semantics of valuations and count fold with plain hash-consed
  nodes; `hom::rewrite` not re-carried. Any divergence from the real
  libsdd that could not be reproduced is documented here, not silently
  approximated.
