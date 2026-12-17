# Lisage - task runner. `make help` lists every target.
# The protocol drivers are the pinned `saucisson-gabarit` package (ADR-0018):
# every protocol target below is thin sugar over one `gabarit` subcommand,
# and no copy of the drivers lives in this repository.
# The verification chain targets implement M1-3; day-start implements
# docs/protocol.md.

UV := uv
GABARIT := $(UV) run gabarit
PARENT ?= ..
DAY_TAG := daily-$(shell date +%F)

.DEFAULT_GOAL := help
.PHONY: help install fmt clippy nextest cov cov-pure deny bench-smoke web-lint web-test web-build web-i18n \
        english-only adr-sequence audit-cards labels check check-fast tools-test day-start \
        review pipeline merge-pr sync-main verify-protection probe-merge loop loop-pool bench-confrontation bench-positioning machine-fingerprint clean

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

cov-pure: ## Pure-layer coverage floor: the kernel crates isolated (M2-17, issue #29).
	cargo llvm-cov -p lisage-core -p lisage-algebra -p lisage-lang -p lisage-plan --fail-under-lines 85

deny: ## cargo-deny + cargo-audit over the locked graph (M1-3).
	cargo deny check
	cargo audit

bench-smoke: ## criterion smoke bench (M1-3).
	cargo bench -p lisage-bench -- --test

mutants: ## cargo-mutants run on the core kernel (M1-4).
	cargo mutants -p lisage-core --no-times

mutants-diff: ## Tier-1 mutation gate on the PR diff (ADR-0112): BASE=origin/daily HEAD=HEAD SHARD=0 SHARDS=1.
	tools/mutants_gate.sh diff --base "$(BASE)" --head "$(HEAD)" --shard "$(SHARD)" --shards "$(SHARDS)"

mutants-audit: ## Tier-2 full-workspace mutation audit on daily (ADR-0112); appends to docs/mutants-audit.log.
	tools/mutants_gate.sh audit

tools-test: ## Run the tools/ script tests.
	tools/test_mutants_gate.sh
	tools/test_relation_constants.sh

web-lint: ## eslint over the web/ front (M1-3).
	npm run lint --prefix web

web-test: ## vitest over the web/ front (M1-3).
	npm test --prefix web

web-build: ## tsc --noEmit + vite build (M1-3).
	npm run build --prefix web

web-i18n: ## i18n completeness gate over the locale dictionaries (M1-7).
	npm run i18n:check --prefix web

# --- Confrontation harness (M2-15, issue #27; local only, never in CI - ADR-0107) ---

bench-confrontation: ## Run the local witness confrontation campaign (M2-15, issue #27).
	$(UV) run python -m scripts bench-confrontation

# Positioning suite (M11-6, issue #165): one instance per workload family
# (the crossover set: alea-lcg 20/22/24, cnf-uf20-01, pnml-swimmingpool-1),
# every tool including the lisage host lane, 3 repetitions. Worst case by
# construction: 5 charges x 5 tools x 3 repetitions x 40s bound = 50
# minutes plus container overhead - under the one-hour budget of the
# issue. The bound is CONFRONTATION_MEASUREMENT_TIMEOUT_SECONDS of the
# orchestrator; the exhaustive campaign is bench-confrontation above, a
# separate human act on a registered machine, never in CI (ADR-0107).
bench-positioning: ## Run the positioning suite (M11-6, issue #165): bounded, worst case under one hour.
	CONFRONTATION_MEASUREMENT_TIMEOUT_SECONDS=40 \
	$(UV) run python -m scripts bench-confrontation --crossover \
	  --tools oxidd,cudd,libddd,sylvan,lisage --repetitions 3 \
	  --run-id positioning-$(shell date +%Y%m%dT%H%M%SZ)

machine-fingerprint: ## Emit one JSON line fingerprinting this machine (M2-15, issue #27).
	$(UV) run python -m scripts machine-fingerprint

# --- Protocol gates ---

english-only: ## Fail on French artifacts over the repository (ADR-0008 G4/N4).
	$(GABARIT) english-only

adr-sequence: ## Fail on a broken ADR series: duplicates, gaps, misnamed files (ADR-0017 gate).
	$(GABARIT) adr-sequence

audit-cards: ## List the card-less changes on daily since the morning restore point (ADR-0005).
	$(GABARIT) audit-cards

labels: ## Create the protocol labels on GitHub when missing (gh).
	$(GABARIT) labels

lint: ## Fast front for probe-merge: fmt + clippy (H5).
	cargo fmt --all --check
	rustup run stable cargo clippy --workspace --all-targets

typecheck: ## Fast front for probe-merge: cargo check (H5).
	cargo check --workspace --all-targets

imports: ## Fast front for probe-merge: onion layering check (H5, B1).
	python3 tools/check_imports.py

check: check-fast ## Full quality gate: run before reporting work (M1-3 chain; mutation testing is tiered per ADR-0112).

check-fast: english-only adr-sequence fmt clippy nextest cov cov-pure deny bench-smoke web-lint web-test web-build web-i18n ## Fast gate for the pre-push hook: everything except the mutation run, which CI owns.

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

loop: ## Run the unattended loop: poll the loop-control issue (ADR-0015, ADR-0025).
	$(GABARIT) loop

loop-pool: ## Run ONE loop agent across the sibling instances under PARENT (rotation, once mode).
	$(GABARIT) loop-pool --parent "$(PARENT)"

pipeline: ## Run pull request PR=N to landed: review, rework on findings, merge (ADR-0025).
	$(GABARIT) pipeline --pr-number $(PR)

clean: ## Remove caches and build outputs.
	rm -rf .pytest_cache .mypy_cache .ruff_cache .coverage htmlcov lcov.info \
		build dist .review .loop target web/dist
	find . -name __pycache__ -type d -prune -exec rm -rf {} +
