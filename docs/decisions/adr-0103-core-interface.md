# ADR-0103: Core interface (Pool, KeyAlgebra, extended controller, Observer, blind pool)

- Status: **draft** (drafted by the agent in the M2-2 pull request, issue #14;
  only the human owner accepts it - ADR-0011)
- Date opened: 2026-12-07

> Re-carried from the original repository adr-0100 (accepted 2026-11-11,
> issue #6), adapted to this workspace, with the substance of the original
> adr-0105 (blind routing) folded in per the numbering map, and the contract
> seams the original issues assigned to this interface: #410 (the designated
> section group), #412 (the controller fingerprint, a verified hazard) and
> #416 (the R-fix seams).

## Context

M2-2 (issue #14) freezes the core interface before any pool code (M2-5
implements the arena): traits `Pool`, `KeyAlgebra`, `Controller`, `Observer`,
types `NodeId`, `Handle`, the `Send`/`Sync` bounds, the error policy, the
R-fix seams, the blind-pool doctrine and the controller fingerprint. This
workspace differs from the original repository: `lisage-plan` sits between
`lisage-lang` and `lisage-core`, the crates live under `crates/` with short
directory names, and the boundary test lives in `lisage-bench` over
`cargo metadata`.

## Options considered

1. Contracts in `lisage-core`: would invert the workspace graph (architecture
   change, escalation list).
2. Arc-shared nodes between pool and transductions: rejected in the original
   M1 and still rejected (see Rejected alternatives).
3. Per-level or per-variable sharded unique tables: rejected (blind routing).
4. Fingerprint as a `const` on the controller: rejected (the hazard of #412
   is runtime configuration a const cannot see).

## Decision

1. **Contract placement**: identifiers and traits live in `lisage-algebra`
   (`crates/algebra/src/interface.rs`); `lisage-core` implements the `Pool`
   port (arena at M2-5) and re-exports the contract types. The workspace
   graph stays unidirectional: `algebra` depends on `lang` only, never on
   `core`.
2. **`NodeId` in creation order, never moved** (proposal section 6); the
   arena that owns the nodes lands at M2-5.
3. **`Form::Node` with `BTreeMap<Key, NodeId>` arcs**: the default edge
   stored like the others (R-absorb makes it implicit later); no shared
   pointer in the contract.
4. **The pool stays blind** (INV1 of the original adr-0105): routing on the
   full semantic key `(ControllerId, Anchor, Form)`, full equality at the
   probe, and **no edge term ever enters the pool**: the channel term (a
   shift or a fixing constant) lives on the incoming edge, carried by the
   caller (`InputArc`).
5. **`Send`/`Sync` frozen now** on the four traits: single-threaded
   execution first; the parallel milestones beyond M5 implement against the
   same signatures.
6. **Error policy**: internal invariants of `core` and `algebra` are
   `assert!`; the pool port boundary returns the typed `PoolError`; the
   core boundary wraps it in `CoreError`, cause preserved; the lang side
   returns `Result` (its typed `LangError` lands with the schema work,
   M2-6).
7. **Observer**: structured narration events on the `Observer` port in
   `lisage-core`, no-op by default; no logging dependency while the
   escalation list owns that decision; the trace v1 vocabulary lands at
   M2-9 (ADR 0104, reserved).
8. **Extended controller**: the three reduction flags (`collapse_active`,
   `default_active`, `generalized_absorption`), the designated
   key-transformation group (`CycleGroup`, licensed, none by default), the
   default payload designation (D_delta = D^def, statement A8) and the
   fixing policy (`FixingPolicy`, off by default).
9. **Controller fingerprint** (verified hazard, original issue #412):
   `Controller::fingerprint` is computed, never a const: it must cover the
   three reduction flags, the identity of the designated group and the
   default designation; it stays cheap and stable per controller instance
   (structural, never creation ids) and enters every computed-cache key.
   The R-fix term joins the fingerprint when the term is specified (out of
   scope per #412).
10. **R-fix seams in the contract** (original issue #416, nomenclature
    section 5), the four keys-face conditions verbatim: (i) a
    relative/absolute precedence designated by the controller; (ii) an
    absolute edge to a sectioned child designates its absolute base, the
    resynchronization of the keys channel; (iii) the delta clause of the
    coverage transported by the constant; (iv) the term in the controller
    fingerprint, same work site as the wiring of the faces. Barrier clause:
    renormalization t_B after t_A^-1 requires the inverse; conversions
    happen at the seam or do not happen. The algebra (idempotent,
    right-absorbing, not invertible, no kernel, no orbit section) puts the
    overridden paths on the `(form, argument)` memo tier.

## Consequences

- The boundary test extends to the signatures: `Send`/`Sync` bounds checked
  in the sources (`lisage-bench`) and at compile time (`lisage-algebra`,
  `lisage-core`); the workspace graph checked over `cargo metadata`.
- C1 migrates from the node to the handle (controller, anchor, form); its
  property tests land with the M2-4 suite over the M2-5 pool.
- The fingerprint composition ships unit-tested at the trait level; the
  memo-poisoning property test lands with the M2-4 suite.

## Rejected alternatives

- Contracts in `core`: architecture change on the escalation list, and the
  pool port must stay visible to `algebra` alone.
- Arc-shared nodes: `NodeId` is enough at this grain and keeps every
  signature free of ownership noise.
- Sharded unique tables (per level, per variable): leaks structure into
  routing, breaks cross-level sharing, coordinates every probe across
  shards (original adr-0105).
- Const fingerprint: the hazard of #412 is precisely the runtime flags.
