# Local witness clones - policy (roadmap amendment 2.2.7)

Owner directive of 2027-01-01, roadmap section 2.2 item 7, recorded in
ADR-0101 and drafted as ADR-0102. This document is the normative
policy; the tools that enforce it live in `tools/witnesses/`.

## The rule

**No source code from a third-party tool is committed to lisage or
incorporated into its tracked sources.** The performance witnesses -
libsdd, Sylvan, OxiDD, and pnmc for the common application - are
cloned into `.witnesses/` at the repository root, a directory excluded
by the anchored `/.witnesses/` rule in `.gitignore`. Clones, builds, and local modifications there remain
outside Git tracking, always.

## What lisage versions

Only original artifacts:

- original scripts and adapters written for lisage;
- the URL and commit manifest (`tools/witnesses/witnesses-manifest.txt`);
- configurations and configuration grids;
- raw measurement results;
- measurement notes.

No patch containing third-party code is ever committed.

## Fetching and pinning

`make fetch-witnesses` runs `tools/witnesses/src/fetch_witnesses.py`:
it clones each manifest entry into `.witnesses/<name>`, checks out the
pinned commit, and verifies that the path is the clone's own root, that
its `origin` URL and checked-out commit match the manifest. Re-running
it over an existing clone re-verifies all three instead of re-cloning;
parent-repository discovery, symbolic-link roots or target parents,
`..` target components, and duplicate manifest names are refused. Manifest validation requires all
four identities - libsdd, Sylvan, OxiDD, and pnmc - so deleting a pin is
a hard error.
A mismatch is a hard error, never a silent update: pins change only
through a pull request that edits the manifest.

The pins current at 2027-01-01 (manifest of record):

| Witness | URL | Pinned commit |
| ------- | --- | ------------- |
| libsdd | https://github.com/ahamez/libsdd | `5c3deb43523d062929f169c3d7a301240f0fb811` |
| Sylvan | https://github.com/trolando/sylvan | `bba8c51494e7dac9a349c7095335b80b2c4398d8` |
| OxiDD | https://github.com/oxidd/oxidd | `504f5fe1d405cbf23ea46f720119014b584fb467` |
| pnmc | https://github.com/ahamez/pnmc | `5409057d26d4d2a97cfefdd1bd09ffe6d5a64d57` |

## Local instrumentation

When a witness is instrumented locally, the measurement record states:

- the base commit (the manifest pin);
- the nature of the modification;
- the local diff fingerprint (a hash of the local diff);
- its impact on the measurements.

## Replayability of claims

A final campaign must be replayable from a clean lisage clone using
only versioned artifacts: public APIs, build options, original
scripts, or instrumented upstream versions fetched by the manifest.
Any result that depends on a local patch not replayable that way is
**exploratory** and supports no final performance claim.

## Controls

- CI runs `tools/witnesses/src/check_witness_tracking.py`, which fails
  if any path with a `.witnesses` component at any depth appears in the
  union of `git ls-files` and the `HEAD` tree, ignoring caller Git
  environment overrides, and probes the root `.witnesses/` directory
  itself with `git check-ignore --no-index`;
  file-specific ignore rules cannot satisfy that directory probe
  (fail-closed: the control errors when it cannot run or the directory
  is not ignored).
- The review checklist (docs/rules.md, section 7) judges the
  provenance of every added file.
- The experimental review pass (roadmap amendment 2.2.2) re-checks
  file provenance and Git exclusion of the clone directory on every
  performance pull request.
