# ADR-0104: Python tooling gates and Rust product gates

- Status: draft (date-opened: 2027-01-02; owner clarification recorded
  2027-01-02 (chat); acceptance per ADR-0011 pending)
- Date: 2027-01-02
- Drafted at: the constitution-amendments pull request, after the owner
  approved the Python development dependencies and the memory-runner
  test-layout exception.

## Context

The repository has two distinct surfaces. The generic gabarit tooling is
Python: the pinned drivers, the instance-local review passes, the matrix
and witness controls, and the bounded-memory runner. The lisage product
is Rust, as the owner confirmed in ADR-0101 option 4. The previous
instance, `saucisson-pn/lisage.back`, is only a behavioral reference;
its TypeScript targets, Makefile, history, and build artifacts are not
inputs to this clean-room rebuild.

`make probe-merge` expects `lint`, `typecheck`, and `imports` targets in
every replayed tree. At the seed those targets were absent, while mypy
and import-linter were disabled for a product that did not yet exist.
The generic tooling now needs real per-commit checks. Its modules also
use literal entry points frozen by issues #7 and #8. In particular,
`tools/memory_runner.py` must contain the runner implementation, while
`tools/memory_runner/tests/` has the same import name and makes Python,
mypy, and import-linter resolve different module shapes.

## Options considered

1. Port the previous instance's TypeScript and Rust targets. Rejected:
   ADR-0100 forbids harvesting the old instance, the product is Rust,
   and those targets do not describe the generic Python tooling in this
   pull request.
2. Keep every target Python, including the future product targets.
   Rejected: it contradicts the owner's Rust ruling for lisage in
   ADR-0101 option 4.
3. Keep the existing test layout and suppress the conflicting modules
   from mypy or import-linter. Rejected: exclusion would hide the very
   imports and type errors the new gates exist to check.
4. Separate generic Python tooling gates from Rust product gates, and
   record a narrow test-layout exception for the memory runner. Chosen.

## Decision

- Generic tooling keeps Python targets. `make lint` runs Ruff, `make
  typecheck` runs mypy in strict mode over `tools`, and `make imports`
  runs import-linter over the actual `tools.*` import graph.
- mypy and import-linter are development dependencies, approved by the
  owner on 2027-01-02 and locked in `uv.lock`. Their admission evidence
  and real executions are recorded in the pull request under N2; the
  runtime tools themselves remain stdlib-only as issues #7 and #8
  require.
- `import-linter-tooling` is a fast gate. Its contracts keep the core
  tool families independent and keep `tools.fetch_witnesses` outside
  the other families while allowing it to belong to `witnesses`.
  `import-linter-onion` remains disabled until product sources exist;
  independence between generic tools is not mislabeled as an onion
  contract.
- The memory-runner implementation stays in `tools/memory_runner.py`.
  Only its tests move to `tools/memory_runner_tests/tests/`, and `make
  tools-test` collects that directory. The nested `tests` component
  preserves the driver's `**/tests/**` R8 exclusion. This refines
  ADR-0102's general `tools/<tool>/tests/` convention to remove the
  file/directory import collision without changing any issue-frozen
  implementation path.
- Product targets are Rust targets, activated with the first product
  issue: rustfmt and clippy for lint, the Rust compiler for type
  checking, and the product's Rust layering and test controls. No
  TypeScript target is carried over from `lisage.back`. Before product
  activation, the generic Python target names must be disambiguated
  from the product target names rather than silently running one
  surface's tools against the other.
- `gates.yaml` declares only the Python environment in this pull
  request. The Rust environment and its gates are added with the
  product issue and its own implementation evidence.

## Consequences

- Every replayed commit can run real, surface-appropriate fast fronts
  instead of fake aliases or a waiver hidden in prose.
- The locked development graph grows by mypy, import-linter, and their
  transitive dependencies; license and vulnerability gates must cover
  them. Strict typing also requires explicit annotations at dynamic
  boundaries in the existing tooling.
- The memory-runner test directory is a documented exception to the
  layout convention. Future tools must avoid file/directory name
  collisions instead of relying on this exception.
- Revert cost is low while this ADR is draft and before product
  activation. After product gates and per-commit history depend on the
  split, reversing it requires a new ADR and a coordinated gate
  migration.
