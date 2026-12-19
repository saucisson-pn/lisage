# ADR 0114: Optional typed controller lowering

- Status: draft
- Date opened: 2026-12-19
- Date decided: pending human acceptance
- Reversal cost: high once execution caches and persisted controller plans depend on the lowering contract; the first implementation therefore keeps the identity path unchanged and the feature disabled by default.

## Context

A business controller and its decision-diagram controller are different
representations of the same semantics. The current lanes encode some of
that relationship directly in their kernels, including absolute variable
numbers and modulo folds. Repeating those encodings in each kernel makes
sharing optimizations local, difficult to compare, and easy to change
without updating reads, writes, terminals, and caches together.

The lowering must not become a second semantics. A transformed controller
has to retain its source, its forward transforms, and their inverses. An
operation is compiled before execution, and the identity path remains the
existing path.

## Options considered

1. Put ad hoc renaming in each execution kernel. This is small initially,
   but duplicates the semantic contract and makes cache keys ambiguous.
2. Use dynamically typed value maps and a global variable inverse. This is
   rejected: equal low-level forms can have different meanings on different
   paths, and a non-injective map has no semantic inverse.
3. Add an optional typed lowering layer with path-aware origins, explicit
   bijective transforms, compiled operations, and an injectable sharing
   metric. This is the chosen option.

## Decision

Add a lowering layer in `lisage-algebra`, re-exported by `lisage-core` for
clients that already depend on core. It does not add a crate dependency or
reverse the existing dependency direction.

The layer distinguishes model domains, values, and terminals from their
low-level counterparts. Reference low-level domains include Booleans,
bounded naturals, bounded relative integers, intervals, finite sets, and
recursive HSDD set valuations. An HSDD handle remains opaque outside its
owning controller; only the deepest finite set level uses a flat value set.

A controller path is ordered from a terminal toward the root. A variable
reference is `(path, low_variable)`, and inverse variable lookup is exactly
that pair to a model variable. The same low variable may therefore occur on
different paths without a global one-to-one map. Path segments retain the
model origin and the low variable.

`LoweredController` retains the source controller, target controller,
origin map, and codec. The codec transforms domains, values, and terminal
payloads in both directions. Every accepted transform satisfies:

```text
decode(encode(value)) = value
lowered_operation(encode(state)) = encode(operation(state))
```

These laws are semantic obligations for caller-provided transforms. The
operation compiler's contract tests check them on useful finite samples;
they do not prove arbitrary user-defined closures. Non-injective quotients
and terminal merging without observational congruence are outside this
ADR's first implementation. They need a separate quotient type and proof,
not a silent loss of information.

`ControllerPlan` has an identity variant and a lowered variant. Identity
is the default. `LoweringMode::Disabled` is also the default. Enabled mode
permits a client to compile a lowered plan; it does not itself discover
candidates or run a global search. Where candidate selection is used,
candidates are explicit and include the canonical candidate when supplied
by the caller. A sharing metric is injected by the caller, with live nodes
or unique-table hits as examples. Ties are resolved by a stable candidate
rank. The selector does not claim a global optimum.

Operations, initial marking, observers, terminal results, support, and
`top_cell` are compiled before the execution kernel receives them. Cache
keys include path or origin context whenever identical low-level forms
could have different interpretations. The identity path preserves existing
node identifiers, table contents, counters, and benchmark output.

## Consequences

The first series adds types and contracts, then migrates the HSDD bench
lane behind an opt-in mode. This adds upfront code and requires callers to
declare transforms that were previously implicit. It also makes invalid or
non-injective transformations rejectable instead of silently changing the
reachable set.

The optimizer can compare only the candidates and metric supplied to it.
A good local score is not evidence of global optimality. Automatic candidate
discovery and non-injective terminal merging remain separate decisions.

The HSDD lane migration preserves the current four-binary-place
representation and its measured pins. The existing modulo fold is not
replaced by a claimed copy of libsdd's general bottom-up numbering
algorithm; the two numberings are not generally identical.

Generic `lisage-core` execution kernels are not migrated by the first
implementation. Core only re-exports the algebra contracts. The first
execution adapter is lane-local in `lisage-bench`, which keeps pool storage
and the generic saturation kernels unchanged.

## Implementation evidence

Code validation on `ae241dffdc5be7306807311452560f2fe8a72a40` includes
rustfmt, targeted Clippy for algebra and core, the full workspace test
suite, structural HSDD differential tests, and separate identity and
lowered release benches. All non-timing bench fields match. The lowered
path is slower in the recorded single-run timings, so no performance
improvement is claimed.

Workspace Clippy and three mutation-diff shards remain red on that head.
The commands, measurements, pins, and unexamined gate failures are recorded
in `docs/worklog/2026-12-19-pr-193.md`. These results support semantic
equivalence for the canonical HSDD lowering, not global optimality or a
generic core-kernel migration.

## Review anchors

- `crates/algebra/src/domain.rs`: distinct domain, value, and terminal
  types; bijective finite transforms; recursive reference domains.
- `crates/algebra/src/lowering.rs`: terminal-to-root paths, path-aware
  origins, and inverse variable lookup.
- `crates/algebra/src/lowering/plan.rs`: source-retaining lowered
  controllers, codecs, controller plans, and the identity default.
- `crates/algebra/src/lowering/operation.rs` and `computation.rs`:
  compiled operations, markings, terminals, computations, and observers.
- `crates/algebra/src/lowering/optimize.rs`: explicit candidates, an
  injected metric, and deterministic candidate selection.
- `crates/core/src/lib.rs`: re-export only, with no change to pool storage
  or generic execution kernels.
- `crates/bench/src/hsdd_lowering.rs`: the HSDD controller adapter and
  compiled operation boundaries.
- `crates/bench/src/hsdd_vtree.rs`: opt-in execution, path-aware memo keys,
  and identity-versus-lowering differential tests.
- `crates/bench/src/bin/hsdd_vtree_bench.rs`: the `--lowered` bench flag,
  disabled by default.
- `docs/worklog/2026-12-19-pr-193.md`: commands, measurements, and limits.
