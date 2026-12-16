# hotfix: type-safe crate-name match in tools/check_imports.py

- Date: 2026-12-16
- Type: hotfix
- Scope: tools/check_imports.py (line 66), docs/worklog card
- Motive: the remote pre-receive hook runs mypy over the pushed tree and
  failed on `tools/check_imports.py:66` (`Item "None" of
  "Match[str] | None" has no attribute "group"`), a pre-existing error
  inherited by every branch from daily, which deterministically refused
  every fast-forward push of `daily` (merge driver exit 2) - PR #171
  parked on it with a clean review and green CI.
- Evidence: `uv run pre-commit run mypy --all-files` -> Passed after the
  fix (Failed before); `uv run python tools/check_imports.py` ->
  `imports: layering ok` (check behavior unchanged: an unmatched crate
  name was an AttributeError crash before, an explicit FAIL now).
- Known limits: none - the fix is semantics-preserving (both the crash
  and the explicit FAIL exit non-zero).
- Alternative: skip the mypy leg on pushes (rejected: that would weaken
  a gate; the escalation list forbids touching lint/type configuration
  without a human decision, and the human ordered the code fix).
