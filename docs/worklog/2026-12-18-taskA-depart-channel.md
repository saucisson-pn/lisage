# Task A: the channel contract for the depart

- Date: 2026-12-18
- Type: direct commit (branch feat/saturation-engine)
- Scope: `crates/algebra/src/relative.rs`, `docs/nomenclature-of-reduction-rules-the-minimal-core.md`
- Motive: the cyclic representation of a regular ring reads a
  constant-size skeleton with a channel state of two components - the
  base (position) and the depart (the wrap-partner context recorded at
  the first cell, consumed by the closing check). The position channel
  existed; the depart existed nowhere in the contract.
- Evidence:
  - `Fragment::depart()` / `DEPART_FRAGMENT` ("depart") added to
    `CompositeAnchor` alongside the named fragments: `with_depart`,
    `depart()`, and the laws encoded in the algebra itself:
    `shifted()` never touches the depart (no shift applies - it is
    not positional), `compose()` carries it unchanged (left wins when
    set, never accumulates), `position_fixing(value)` resets the
    positional fragments but keeps the depart (independent channels).
  - The closing coordinate n stays the argument of the (form,
    argument) pair - never a node, never an anchor field.
  - New test `composite_anchor_carries_the_depart` pins the full
    interaction table (composition, shift, fixing) and the
    sliding-window instance {base, horizon} unchanged (no depart
    unless asked).
  - Nomenclature document: one paragraph in section 7 placing the
    depart in the channel x algebra matrix, stating it is wrap
    context, not position, and that the canonicity of the extended
    reading is an open point pinned empirically.
  - Gates: `cargo nextest run -p lisage-algebra -p lisage-bench`:
    284 passed, 4 skipped (pre-existing), 0 failed.
- Known limits: the depart is anchor algebra only - nothing consumes
  it yet (the closing check lands with task B); canonicity of the
  extended reading unproven, marked as such in the document.
- Alternative: a dedicated `Depart` field on the handle instead of a
  named fragment was rejected: the handle's channel is the composite
  anchor by design (C1), and a named fragment keeps one algebra for
  all channels.
