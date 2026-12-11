# Lisage - task runner. `make help` lists every target.
# The protocol drivers are the pinned `saucisson-gabarit` package (ADR-0018):
# every protocol target below is thin sugar over one `gabarit` subcommand,
# and no copy of the drivers lives in this repository.
# The verification chain targets implement M1-3; day-start implements
# docs/protocol.md.

UV := uv
GABARIT := $(UV) run gabarit
DAY_TAG := daily-$(shell date +%F)

.DEFAULT_GOAL := help
.PHONY: help install fmt clippy nextest cov deny bench-smoke mutants-gate web-lint web-test web-build web-i18n \
        english-only adr-sequence audit-cards labels check check-fast day-start \
        review merge-pr sync-main verify-protection probe-merge night day clean

help: ## List available targets with their description.
	@grep --extended-regexp '^[a-z-]+:.*?## ' $(MAKEFILE_LIST) \
		| awk 'BEGIN {FS = ":.*?## "}; {printf "  %-18s %s\n", $$1, $$2}'

install: ## Install the environment and the pre-commit hooks.
	$(UV) sync --locked
	$(UV) run pre-commit install --hook-type pre-commit --hook-type commit-msg \
		--hook-type pre-push

# --- Verification chain (M1-3); one CI job replays it one-to-one. ---

fmt: ## rustfmt check (M1-3).
	cargo fmt --all --check

clippy: ## clippy with warnings denied (M1-3).
	cargo clippy --workspace --all-targets -- -D warnings

nextest: ## nextest run over the workspace (M1-3).
	cargo nextest run --workspace

cov: ## llvm-cov with the line-coverage floor (M1-3).
	cargo llvm-cov --workspace --lcov --output-path lcov.info --fail-under-lines 80

deny: ## cargo-deny + cargo-audit over the locked graph (M1-3).
	cargo deny check
	cargo audit

bench-smoke: ## criterion smoke bench (M1-3).
	cargo bench -p lisage-bench -- --test

mutants: ## cargo-mutants run on the core kernel (M1-4).
	cargo mutants -p lisage-core --no-times

mutants-gate: ## Fail when the viable-mutant mutation score drops below mutants-baseline.txt (M1-4).
	@cargo mutants -p lisage-core --no-times > mutants-run.log 2>&1 || { tail -5 mutants-run.log; exit 1; }
	@run=$$(grep -oE '[0-9]+ mutants tested: [0-9]+ caught(, [0-9]+ unviable)?' mutants-run.log | tail -1); \
	base=$$(grep -oE '[0-9]+ mutants tested: [0-9]+ caught(, [0-9]+ unviable)?' mutants-baseline.txt | tail -1); \
	awk -v run="$$run" -v base="$$base" 'BEGIN { \
	  n = split(run, r, /[^0-9]+/); m = split(base, b, /[^0-9]+/); \
	  tested = r[1]; caught = r[2]; unviable = (n > 2 ? r[3] : 0); \
	  btested = b[1]; bcaught = b[2]; bunviable = (m > 2 ? b[3] : 0); \
	  viable = tested - unviable; bviable = btested - bunviable; \
	  if (viable == 0 || caught/viable < bcaught/bviable) { \
	    printf "mutants-gate: %s is below the baseline %s\n", run, base > "/dev/stderr"; exit 1; \
	  } \
	  printf "mutants-gate: %s meets the baseline %s\n", run, base; }'

web-lint: ## eslint over the web/ front (M1-3).
	npm run lint --prefix web

web-test: ## vitest over the web/ front (M1-3).
	npm test --prefix web

web-build: ## tsc --noEmit + vite build (M1-3).
	npm run build --prefix web

web-i18n: ## i18n completeness gate over the locale dictionaries (M1-7).
	npm run i18n:check --prefix web

# --- Protocol gates ---

english-only: ## Fail on French artifacts over the repository (ADR-0008 G4/N4).
	$(GABARIT) english-only

adr-sequence: ## Fail on a broken ADR series: duplicates, gaps, misnamed files (ADR-0017 gate).
	$(GABARIT) adr-sequence

audit-cards: ## List the card-less changes on daily since the morning restore point (ADR-0005).
	$(GABARIT) audit-cards

labels: ## Create the protocol labels on GitHub when missing (gh).
	$(GABARIT) labels

check: check-fast mutants-gate ## Full quality gate: run before reporting work (M1-3 chain).

check-fast: english-only adr-sequence fmt clippy nextest cov deny bench-smoke web-lint web-test web-build web-i18n ## Fast gate for the pre-push hook: everything except the mutation run, which CI owns.

day-start: ## Tag the morning restore point on `daily` (docs/protocol.md).
	git tag "$(DAY_TAG)"

review: ## Run the per-commit review of pull request PR=N (ADR-0006).
	$(GABARIT) review --pr-number $(PR)

merge-pr: ## Merge pull request PR=N into daily after review and CI (ADR-0005).
	$(GABARIT) merge-pr --pr-number $(PR)

sync-main: ## Prove the daily-to-main range, post the record; MERGE=1 only on human order (ADR-0016).
	$(GABARIT) sync-main --pr-number $(PR) $(if $(MERGE),--merge)

verify-protection: ## Verify the GitHub merge settings and branch protections (ADR-0016).
	$(GABARIT) protection

probe-merge: ## Replay this branch onto BASE=origin/daily, probe each commit (ADR-0008 N5/H5).
	$(GABARIT) probe-merge --base-ref "$(BASE)"

night: ## Run the unattended loop: ISSUES="12,13,14", MILESTONES="3,4", or auto-discovery when empty (ADR-0007).
	$(GABARIT) night --issues "$(ISSUES)" --milestones "$(MILESTONES)"

day: ## Run the attended day loop: poll the day-control issue, one session per reference (ADR-0015).
	$(GABARIT) day

clean: ## Remove caches and build outputs.
	rm -rf .pytest_cache .mypy_cache .ruff_cache .coverage htmlcov lcov.info \
		build dist .review .night .day target web/dist
	find . -name __pycache__ -type d -prune -exec rm -rf {} +
