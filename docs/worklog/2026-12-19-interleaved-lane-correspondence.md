# Task D (pre-coding): correspondence note — the interleaved attributed lane

- Date: 2026-12-19
- Type: direct commit (branch feat/interleaved-lane, off feat/saturation-engine e5165fa)
- Scope: this note only — written before any task-D code, per the task-C pattern.
- Lane: NEW module `crates/bench/src/interleaved_lane.rs`, the
  hsdd_lane.rs / cycle.rs pattern: lane-local intern table, the blind
  pool untouched (C6 discipline).

## Correspondence: the 8 machine states ↔ the repo's cell forms

The interleaved counterpart of the cell-encoding residual automaton
(cycle.rs: context nodes for pc, exit nodes for left) uses one variable
per pc and one per fork, interleaved pc₀ f₀ pc₁ f₁ …:

| machine state | cell form (cycle.rs / hsdd) |
|---|---|
| pc(A,0) | A₀ (line A, window 0) |
| pc(A,1) | A₁ (line A, window 1) |
| pc(B,0) | B₀ |
| pc(B,1) | B₁ (unreachable at cell 1) |
| the couture + root | S (the seam: the only branching fork at cell 0) |
| the bord verdicts | the 4-entry anchor table (line × window at d=0) |

The channel the root carries: the line (1 bit, set by the couture at
cell 0, checked by the verdict at d=0), the window (rolling bit), the
counter (distance to anchor — n lives here, on the entry edge, in no
node). The depart fragment of the composite anchor (task A) is the
same wrap context as the couture's line bit.

## Spec implemented exactly (verified by exhaustive simulation upstream)

Model C_philo, ring of n: pc_i ∈ {e,h,t}, fork f_i ∈ {f,m,p} between
i−1 and i; events t→h always, h→e atomically iff f_i=f and f_{i+1}=f
(then f_i:=m, f_{i+1}:=p), e→t clears both; seam invariant f₀=p ⟺
pc_{n−1}=e. Word order pc₀ f₀ pc₁ f₁ …; value orders e<h<t, f<m<p.

Reduction pipeline measured: (1) flat interleaved DD, suffix-set
hash-consing, collapse "all three arcs to ⊤ ⇒ ⊤" — expected 10n−14
internal nodes; (2) the shift, per node δ = min(present labels) −
base, arcs relabeled by −δ, δ an attribute NOT in the hash key —
expected 8n−15 forms for n≥4 (n=3 all-bord: 11); (3) signature
convergence per distance from the anchor: new signatures per level
[6, 4, 0, 0, …, +1 couture at cell 0] at n=8 — invariant in n.

## Oracles pinned (oracle-gated, no hard-coded bypass)

|R_n| = 20, 56, 152, 416, 1136, 3104, 8480, 23168, 63296 for n=3..11;
|R₂₀| = 536754176 via the machine's (ℕ,+,×) DP fold. Acceptance
equivalence: for n=3..6, all 3^(2n) words, machine accept ⟺
BFS-reachable, zero mismatches both directions. Node/form laws asserted
for n=3..8 (n=9..12 where cheap).

## Known limits declared upfront (task-C pattern)

- one-hot place-per-variable variant: measured 24n−35 nodes, same
  couture, same convergence — recorded as a robustness note, not the
  headline.
- libsdd prime normalization and the MCC corpus are out of scope;
  no kernel/pool changes (C6).
