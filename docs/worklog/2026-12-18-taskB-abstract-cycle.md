# Task B: the residence of the cycle (lane-local, kernel untouched)

- Date: 2026-12-18
- Type: direct commit (branch feat/saturation-engine)
- Scope: `crates/bench/src/cycle.rs` (new), `crates/bench/src/lib.rs`
- Motive: the cycle of a regular ring must live beside the blind pool,
  never inside it (C6: the pool stays acyclic and cons-protected). The
  cyclic representation is a constant-size skeleton - the residual
  automaton (context nodes for pc, exit nodes for left) - read with a
  channel state; the strongly connected structure is held as
  abstract nodes whose form carries the seam.
- Evidence:
  - `AbstractIntern`: lane-local intern table for `AbstractNode`
    (pc context + exits (left, SuccessorClass)); the modulo-successor
    shape hash is maintained at intern and only proposes - full-probe
    form equality confirms (canonicity (1): shift-invariance is a
    controller warrant).
  - `SuccessorClass { Cycle, Terminal }`: the seam is part of the
    abstract node's form (canonicity (2)); exactly one designated exit
    carries Cycle.
  - `initial_abstract_cycle(intern, n)`: top-down construction over the
    positions; the abstract creation fires at the completion of the
    second position (A_1), pattern confirmed by the successor-instance
    rule. No concrete scaffolding is published (canonicity (3)).
  - Gates pinned by tests: for n in 3..=8, fired at A_1, cycle
    structurally verified (skeleton strongly connected, exactly one
    Cycle exit on the seam node), abstract word == chain word
    (constant-size: at most 2*5 interned nodes), initial count 1.
    Determinism (canonicity (4)): forward and reverse construction
    orders intern the same abstract id.
  - `cargo nextest run -p lisage-bench`: 170 passed, 4 skipped
    (pre-existing), 0 failed.
- Known limits: the abstract cycle is structural only - nothing reads
  it with the (position, depart) channel yet, and the count fold
  (trace(Adj^n)) still lives in tower_reach; joining them is the
  cyclic-lane integration, not this task. Canonicity of the extended
  reading remains pinned empirically, not proven (marked in the
  nomenclature).
- Alternative: extending the pool with a cycle node was rejected (C6);
  a second global table outside the crate was rejected - the intern
  stays lane-local beside the pool, TowerController pattern.
