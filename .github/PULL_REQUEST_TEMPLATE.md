## Summary

What changed and why, in plain sentences. One paragraph maximum - the
diff carries the rest.

## Issue closure

If this pull request resolves an issue, write `Closes #n` in the body
(e.g. `Closes #12`) so GitHub closes the issue automatically when the
pull request merges.

## Acceptance criteria mapping

| Criterion | Where it is satisfied | Evidence |
| ---------- | --------------------- | -------- |

## Testing evidence

The commands run and their actual results. Honesty rule: evidence you
did not run is stated as such, never implied.

- `make check` - result:

## Proposed daily tests

A pull request may propose tests to add to the daily gate; list each
proposed test here, one line per test. The review verdict - accepted
or refused - is recorded through the store (`Store::record_verdict`),
durable, and read back through `Store::list_verdicts`. A refused test
must carry a reason: the store rejects a refusal without one
(`StoreError::InvalidData`). A refused test also opens a correction
issue before the next `daily`->`main` merge. The panel that surfaces
these verdicts lands in M3, behind authentication.

## Judgement calls

Every decision where two reasonable options existed, and which ADR or
issue comment decided it.

## Known limitations

What remains unhandled, and why that is acceptable.

## Checklist

- [ ] No constitutional file touched (or an ADR draft is included and
      labeled `needs-human`).
- [ ] No new dependency added.
- [ ] `Closes #n` present in the body when the pull request resolves an
      issue.
- [ ] Full `make check` run on this branch.
