# Configuration: repository settings, branch protections, labels and first CI runs

- Date: 2027-01-01
- Type: docs-only
- Scope: GitHub repository settings of `saucisson-pn/lisage`, branch
  protections on `main` and `daily`, protocol labels, this card
- Motive: complete the owner directive of 2027-01-01 (chat) -
  configure the freshly seeded instance per `docs/protocol.md`
  (branch protections) and ADR-0016, and record the evidence on the
  repository's own audit trail instead of only in the session chat.
- Evidence:
  - Repository settings patched and read back: `allow_merge_commit`
    true, `allow_rebase_merge` false, `allow_squash_merge` false,
    `delete_branch_on_merge` true (merge commits are the only merge
    method, ADR-0016).
  - Branch protections put on `main` and `daily` (classic API,
    replicating `saucisson-pn/lisage.back`): required status checks
    strict with the contexts `quality gate` and `security gates`,
    required linear history off (protections option A, ADR-0016),
    force pushes off, deletions off.
  - `uv run gabarit labels`: 4 labels created (`needs-human`,
    `blocked`, `night-claimed`, `loop-control`), every protocol label
    present.
  - `uv run gabarit protection`: "repository settings and branch
    protections match the protocol (ADR-0016)", exit 0.
  - First CI runs green on both branches: continuous-integration run
    53212501843 on the `main` push (success) and run 53212502880 on
    the `daily` push (success), each with the `quality gate` and
    `security gates` jobs.
  - Dependabot is active through `.github/dependabot.yml` (ADR-0013):
    its initial updater runs were triggered by the repository
    creation.
- Known limits: `daily` is one commit ahead of `main` (this card);
  the human merges `daily` into `main` at the day boundary. Dependabot
  may open update pull requests (bot class, ADR-0005 amendment of
  2026-12-11); they are left for the loop or the human, not merged
  here. The morning `day-start` tag is not created: no working day has
  started.
- Alternative: recording the configuration only in the session chat
  was rejected - the worklog is the repository's audit trail
  (ADR-0005). Opening a pull request for this docs-only record was
  rejected as overhead: `docs/protocol.md` allows a direct commit on
  `daily` with its card in the same commit.
