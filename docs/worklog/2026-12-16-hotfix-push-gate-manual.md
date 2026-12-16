# hotfix: pre-push fast gate moved to the manual stage (human order)

- Date: 2026-12-16
- Type: hotfix
- Scope: .pre-commit-config.yaml (push-gate hook), docs/worklog card
- Motive: explicit human order during the 2026-12-16 night session - the
  pre-push `make check-fast` run (clippy + nextest + cov + web gates,
  several minutes per push on a warm cache) only slowed the pipeline
  rework cycles, because CI runs the full gate one-to-one and the
  merge driver blocks on CI anyway. The hook is disabled, not deleted:
  `stages: [pre-push]` -> `stages: [manual]`, re-enable by reverting the
  one line.
- Evidence: observed ~4-6 min per push in the pre-push hook during the
  #171/#172 pipelines; CI job `quality gate` replays `make check`
  one-to-one (ci.yml), mutants-diff shards and security gates run only
  in CI. No check was weakened or removed: the gate still runs in CI and
  at merge time.
- Known limits: local pushes no longer get fast local feedback; a red
  gate is now discovered at CI time, which is the authoritative gate.
- Alternative: keep the pre-push gate (the option not taken) - kept
  available by reverting the stage change; no ADR warranted for a
  reversible, human-ordered local hook change.
