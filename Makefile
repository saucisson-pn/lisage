# Lisage - task runner. `make help` lists every target.
# The protocol drivers are the pinned `saucisson-gabarit` package (ADR-0018):
# every protocol target below is thin sugar over one `gabarit` subcommand,
# and no copy of the drivers lives in this repository.
# The day cycle target (day-start) implements docs/protocol.md.

UV := uv
GABARIT := $(UV) run gabarit
LISAGE_CAP_MIB := $(value CAP_MIB)
LISAGE_CMD := $(value CMD)
export LISAGE_CAP_MIB LISAGE_CMD
unexport CMD CAP_MIB
DAY_TAG := daily-$(shell date +%F)
PARENT ?= ..

.DEFAULT_GOAL := help
.PHONY: help install lint typecheck imports english-only adr-sequence audit-cards \
        labels gates check-fast check security day-start review review-commit pipeline \
        merge-pr sync-main verify-protection probe-merge loop loop-pool fetch-witnesses \
        tools-test run-bounded matrices-check witnesses-check review-semantic \
        review-experimental clean

help: ## List available targets with their description.
	@grep --extended-regexp '^[a-z-]+:.*?## ' $(MAKEFILE_LIST) \
		| awk 'BEGIN {FS = ":.*?## "}; {printf "  %-18s %s\n", $$1, $$2}'

install: ## Install the environment and the pre-commit hooks.
	$(UV) sync --locked
	$(UV) run pre-commit install --hook-type pre-commit --hook-type commit-msg \
		--hook-type pre-push

lint: ## Lint the generic Python tooling (Ruff).
	$(UV) run ruff check .

typecheck: ## Strict-type the generic Python tooling (mypy).
	$(UV) run mypy

imports: ## Check generic Python tool independence (import-linter).
	$(UV) run lint-imports

english-only: ## Fail on French artifacts over the repository (ADR-0008 G4/N4).
	$(GABARIT) english-only

adr-sequence: ## Fail on a broken ADR series: duplicates, gaps, misnamed files (ADR-0017 gate).
	$(GABARIT) adr-sequence

audit-cards: ## List the card-less changes on daily since the morning restore point (ADR-0005).
	$(GABARIT) audit-cards

labels: ## Create the protocol labels on GitHub when missing (gh).
	$(GABARIT) labels

gates: ## Run every activated gate through the local runner (issue #191).
	$(GABARIT) gates

check-fast: ## Run the fast tier of the local machine gate (issue #191).
	$(GABARIT) gates --tier fast

check: english-only adr-sequence matrices-check witnesses-check tools-test check-fast ## Fast local quality gate: fast-tier gates plus the instance controls; the full tier (gitleaks, pip-audit, license) runs via make gates and make security.

security: ## Secret scan of the whole history (gitleaks, ADR-0004).
	gitleaks git --no-banner --redact .

day-start: ## Tag the morning restore point on `daily` (docs/protocol.md).
	git tag "$(DAY_TAG)"

review: ## Run the per-commit review of pull request PR=N with complete interface records (ADR-0006, issue #1).
	$(UV) run python tools/review_passes/src/official_review.py review --pr-number $(PR)

review-commit: ## Post the birth verdict of local HEAD with complete interface records on PR=N (ADR-0026, issue #1).
	$(UV) run python tools/review_passes/src/official_review.py review-commit --pr-number $(PR)

pipeline: ## Run pull request PR=N to landed with local review passes and guards (ADR-0025).
	$(UV) run python tools/review_passes/src/local_pipeline.py --pr-number $(PR)

merge-pr: ## Merge pull request PR=N into daily after review, applicable passes, and CI (ADR-0005, amendment 2.2.2).
	$(UV) run python tools/review_passes/src/review_passes.py merge --pr-number $(PR)

review-semantic: ## Run the semantic review pass on PR=N over a frozen bundle (amendment 2.2.2, ADR-0103 draft).
	$(UV) run python tools/review_passes/src/review_passes.py run --pass semantic --pr-number $(PR)

review-experimental: ## Run the experimental review pass on PR=N over a frozen bundle (amendment 2.2.2, ADR-0103 draft).
	$(UV) run python tools/review_passes/src/review_passes.py run --pass experimental --pr-number $(PR)

sync-main: ## Prove the daily-to-main range, post the record; MERGE=1 only on human order (ADR-0016).
	$(GABARIT) sync-main --pr-number $(PR) $(if $(MERGE),--merge)

verify-protection: ## Verify the GitHub merge settings and branch protections (ADR-0016).
	$(GABARIT) protection

probe-merge: ## Replay this branch onto BASE=origin/daily, probe each commit (ADR-0008 N5/H5).
	$(GABARIT) probe-merge --base-ref "$(BASE)"

loop: ## Run the unattended loop: poll the loop-control issue (ADR-0015, ADR-0025).
	$(GABARIT) loop

loop-pool: ## Run ONE loop agent across the sibling instances under PARENT (rotation, once mode).
	$(GABARIT) loop-pool --parent "$(PARENT)"

fetch-witnesses: ## Clone and pin-verify the local witnesses into .witnesses/ (docs/witnesses.md).
	$(UV) run python tools/fetch_witnesses.py

tools-test: ## Run the stdlib unittest suites of the instance tools (ADR-0102).
	$(UV) run python -m unittest discover -s tools/witnesses/tests
	$(UV) run python -m unittest discover -s tools/memory_runner_tests/tests
	$(UV) run python -m unittest discover -s tools/matrices/tests
	$(UV) run python -m unittest discover -s tools/review_passes/tests

matrices-check: ## Validate the normative coverage matrices (docs/coverage/, amendment 2.2.3).
	$(UV) run python tools/matrices/src/check_matrices.py

witnesses-check: ## Refuse any tracked path under .witnesses/ (docs/witnesses.md, amendment 2.2.7).
	$(UV) run python tools/witnesses/src/check_witness_tracking.py

run-bounded: ## Run CMD under the bounded-memory runner: make run-bounded CAP_MIB=768 CMD="..." (docs/wsl2-runbook.md).
	@$(UV) run python tools/memory_runner.py --cap-mib "$$LISAGE_CAP_MIB" --command-string "$$LISAGE_CMD"

clean: ## Remove caches, build outputs and gate run records.
	rm -rf .pytest_cache .mypy_cache .ruff_cache .mutmut-cache htmlcov \
		build dist .coverage coverage.xml .review .gates .loop .pipeline
	find . -name __pycache__ -type d -prune -exec rm -rf {} +
