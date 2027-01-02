# ADR-0102: Local witness clones under an ignored directory, and original instance tooling under `tools/`

- Status: draft (date-opened: 2027-01-01; acceptance per ADR-0011)
- Date: 2027-01-01
- Drafted at: the constitution-amendments pull request, on the owner
  directive of 2027-01-01 (chat) adopting roadmap amendment 2.2.7
  (ADR-0101).

## Context

The lisage roadmap makes performance a measured claim, not a proclaimed
one: from M0 on, reproducible comparisons against the witness tools
libsdd, Sylvan, OxiDD, and pnmc (roadmap section 3.7). Comparing
requires building and instrumenting those tools locally. The roadmap
amendment 2.2.7 (adopted by the owner on 2027-01-01, ADR-0101) fixes
the policy: no third-party source code is committed to lisage; witnesses
are cloned into a dedicated local directory excluded by `.gitignore`;
only original scripts, adapters, manifests, configurations, raw
results, and measurement notes are versioned.

Two repository-shape decisions follow:

1. The clone directory's exact location - the roadmap leaves it to be
   fixed in M0; this ADR fixes it now so the tooling and the CI
   control have a stable target.
2. A new top-level `tools/` entry for the instance's original tooling
   (the witness fetch and tracking-check scripts, the bounded-memory
   runner of amendment 2.2.8, the matrix controls of amendment 2.2.3).
   The root inventory (allowed-root.txt) declares a new top-level entry
   ADR-worthy, and ADR-0100's seed decision listed the template's
   `tools/` tree as never copied - that clause targeted copies of the
   template drivers (ADR-0018), not original instance scripts, but the
   wording is ambiguous and this ADR resolves it.

## Options considered

1. Clone witnesses into the system temp directory or a home-directory
   path outside the repository. Rejected: the CI control "no path in
   the clone directory is tracked" is simplest and most auditable when
   the directory sits at a fixed, ignored path inside the checkout;
   an outside path escapes `git ls-files` reasoning entirely and makes
   clean-clone replay instructions harder to write.
2. Commit the witness sources as git submodules or vendored copies.
   Rejected: the owner directive and the roadmap forbid third-party
   source code in tracked sources; submodules still track third-party
   content by reference and complicate the provenance review.
3. Put instance tooling inside `docs/` or `.github/`. Rejected:
   executable Python belongs in a top-level `tools/` tree, the layout
   the english-only gate already scans (`tools/*/src/**/*.py`,
   `tools/*/tests/**/*.py`).
4. Fixed ignored clone directory `.witnesses/` at the repository root,
   plus an original instance `tools/` tree, stdlib-only Python, with a
   CI control failing on any tracked path under `.witnesses/`.
   Chosen.

## Decision

- Witness clones live in `.witnesses/` at the repository root, ignored
  by `.gitignore`; `make fetch-witnesses` clones and pin-verifies each
  entry of `tools/witnesses-manifest.txt`.
- The normative policy is `docs/witnesses.md`: versioned artifacts are
  original only; local instrumentation records base commit,
  modification nature, local diff fingerprint, and measurement impact;
  a final claim must replay from a clean clone with versioned
  artifacts only, otherwise it is exploratory.
- CI runs `tools/witnesses/src/check_witness_tracking.py` and fails
  when any tracked path sits under `.witnesses/`.
- Original instance tooling is stdlib-only Python at runtime and tested
  with `unittest`; development-only type and import gates use the locked
  dependencies approved under N2 in ADR-0104. `make tools-test` runs the
  suites under `tools/<tool>/tests/`, except the memory-runner tests
  under `tools/memory_runner_tests/tests/` (layout exception in ADR-0104).
  The issue-frozen public entry points are exactly
  `tools/fetch_witnesses.py`, `tools/witnesses-manifest.txt`, and
  `tools/memory_runner.py`; other tool implementations may remain under
  `tools/<tool>/src/`. This refines ADR-0100's "template-only, never
  copied: the `tools/` tree" clause: that clause forbids copies of the
  template drivers (ADR-0018), never original instance scripts.
- Pins change only through a pull request editing the manifest.

## Consequences

- A new top-level entry `tools` appears in `allowed-root.txt`; the
  root-inventory gate stays green only with it listed.
- The instance now carries executable Python outside the pinned
  `gabarit` package. This is deliberate: the drivers stay external
  (ADR-0018); these scripts are instance product-adjacent tooling, not
  protocol drivers. If a script grows into shared protocol machinery,
  it moves to the template instead of accreting here.
- Witness availability becomes a fetched, pinned, verifiable input of
  every benchmark campaign; a pin mismatch fails loudly.
- Revert cost: low while draft. After acceptance, removing the
  `tools/` tree or moving the clone directory is a new ADR; existing
  measurement records citing `.witnesses/` paths would need migration
  notes.
