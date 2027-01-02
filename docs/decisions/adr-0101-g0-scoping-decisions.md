# ADR-0101: G0 scoping decisions for the lisage rebuild

- Status: draft (date-opened: 2027-01-01; owner rulings recorded 2027-01-01 (chat); formal acceptance per ADR-0011 - seven-day draft window and respected-in-code reviewer verdict - pending)
- Date: 2027-01-01
- Drafted at: the G0 preparation commit, on the owner directive of 2027-01-01 (chat). Source document: `docs/roadmap.md` (owner-provided scoping document, deposited in the same commit).

## Context

The owner deposited the project scoping document (`docs/roadmap.md`). It states that only G0 requires an initial human scoping decision and that choices marked proposed must be confirmed at milestone M0. This ADR records each proposed choice with its options, the drafter's recommendation, and the revert cost, so the G0 review arbitrates them one by one. Nothing here is decided yet: until the owner arbitrates, no product code is written and no constitutional file is modified.

Availability checks performed on 2027-01-01 for the name lisage (the roadmap requires checking the registries, not inferring availability from the GitHub repository name):

- crates.io: available (API 404, "crate lisage does not exist").
- PyPI: available (404).
- npm: available (404).
- lisage.fr: registered (RDAP record exists) - not available.
- lisage.dev, lisage.io, lisage.app: available (RDAP 404).
- lisage.linard.fr: a subdomain of the owner's own domain; no registry check applies, the choice is the owner's (the previous instance used it).

## Options considered

Each choice below lists the proposed option (from `docs/roadmap.md`), the alternatives, and the revert cost. The recommendation is the drafter's, not a decision.

1. Project name: lisage (selected by the owner; not open).
2. Package name: lisage on the kernel's registry (crates.io if Rust is chosen) - available as checked above. Alternative: a prefixed name if the owner prefers to keep the bare name free. Revert cost: low before publication, high after (a published crate name cannot be reused; renaming means a new crate).
3. Domain: candidates lisage.dev, lisage.io, lisage.app (available) or lisage.linard.fr (the owner's subdomain, used by the previous instance). lisage.fr is taken. Revert cost: low before use, medium after (DNS, links, certificates).
4. Kernel language: Rust (proposed by the roadmap, absent a constraint), with an independent and deliberately simple reference interpreter. Alternatives: C++ (witness ecosystem), another language. Recommendation: Rust as proposed. Revert cost: very high after M0 (full rewrite); decide now.
5. Onion-crate decomposition: kernel / families and reductions / operations / compilation and language / adapters and applications (roadmap section 3.7); crate names and final boundaries fixed by a later ADR in M0. Revert cost: medium (boundary moves are refactors).
6. First two families: binary decision diagram (`bdd__reference_to_be_verified`) and hierarchical set decision diagram (`hsdd__reference_to_be_verified`) (proposed). Alternatives: other pairs from the coverage matrix. Revert cost: high after M1/M2 (the conformance kit and catalog are family-specific).
7. Third family: deferred to M7, chosen from algebraic decision diagram (`add__reference_to_be_verified`), multi-terminal binary decision diagram (`mtbdd__reference_to_be_verified`), data decision diagram (`ddd__reference_to_be_verified`), or a constructive family only if its extension is explicitly in scope (proposed). Revert cost: low (deferred choice).
8. Common application: reachability, dead states, and dead transitions with pnmc as the common denominator; CTL later with an appropriate witness (proposed). Alternatives: another application class. Revert cost: medium (M4 work).
9. Performance goal: best measured time and memory per declared workload class, with a competitiveness floor whose tolerance is fixed before the campaign; every confirmed deficit follows the pivot procedure (issue, ADR, at least two prototypes) of roadmap section 3.7. Revert cost: n/a (doctrine).
10. Non-goals (roadmap section 1): no universal representation promise, no fully automatic planner, no learned optimizer, no multicore or NUMA, not every CTL variant, no multi-user web platform. Revert cost: low (scope can be reopened on evidence).
11. Non-universality: conditional coverage family by family; encodings hiding a complete graph in Fix are forbidden as coverage proofs. Revert cost: n/a (doctrine).
12. Provisional identifiers (`reference_to_be_verified`): resolved in M0 before the public API is frozen; every open case gets an issue in M0. Revert cost: high if frozen before resolution (public API breakage).
13. Witnesses: libsdd, Sylvan, OxiDD, and pnmc, pinned by URL and commit, cloned into a local directory excluded by `.gitignore`; no third-party source code or local patch is committed (roadmap section 2.2 item 7). Revert cost: low.
14. WSL2 bounded-memory runbook: sequential mode by default, per-job caps, campaign lock, monitoring, cleanup (roadmap section 2.2 item 8). Revert cost: low.
15. Benchmark harness from M0 (roadmap section 3.6): the operational harness is delivered with the repository skeleton, before optimized algorithms. Revert cost: low.

Constitution amendments (roadmap section 2.2) - these touch `AGENTS.md`, `docs/protocol.md`, `docs/rules.md` and are on the escalation list; each needs an explicit owner ruling (adopt / modify / reject):

16. Versioned and evolving interfaces presented after the fact (item 1): interfaces evolve without prior approval, each change logged with diff, evidence, and revert cost in the next package. Tension: the current escalation list requires human acceptance of ADR-worthy decisions. Revert cost: low (doctrine).
17. Three automated review passes (item 2): a semantic review (reads tests, specifications, matrices - currently excluded from the review batch under R8) and an experimental review (catalogs, benchmarks, provenance, naming, memory budget). Requires amending `docs/rules.md` (R8) and the review driver. Revert cost: medium (driver and rules changes).
18. Dedicated reduction review with normative matrices as CI controls (item 3). Revert cost: medium.
19. Directly actionable escalations format (item 4): each needs-human request carries decision, options, recommendation, evidence, impact, revert cost, and resumption point. Revert cost: low.
20. Prototypes bounded by their question (item 5). Revert cost: low.
21. Grouped merges into `main` at milestones and releases (item 6): `main` merges stay human-only; the grouping changes the audit cadence, not the merge authority. Revert cost: low.
22. Local witness clones with no third-party code committed (item 7): see choice 13; includes a CI control refusing tracked files in the clone directory. Revert cost: low.
23. WSL2 bounded-memory development agent (item 8): see choice 14. Revert cost: low.

## Decision

Owner rulings recorded on 2027-01-01 (chat), referenced by the option numbers of the section above; formal acceptance of this ADR remains pending per ADR-0011:

- 1: confirmed - the project name is lisage.
- 2: the bare name « lisage » on the kernel's registry (crates.io; availability checked 2027-01-01).
- 3: lisage.linard.fr (the owner's subdomain; continuity with the previous instance).
- 4: Rust for the kernel, with an independent and deliberately simple reference interpreter.
- 5: adopted as proposed (onion-crate layers; crate names and final boundaries fixed by a later ADR in M0).
- 6 and 7: superseded by the owner ruling - THREE families enter the initial scope upfront: binary decision diagram (`bdd__reference_to_be_verified`), data decision diagram (`ddd__reference_to_be_verified`, founding reference Couvreur to verify in M0), and hierarchical set decision diagram (`hsdd__reference_to_be_verified`, founding reference Hamez to verify in M0). The milestone order for the three families is re-scoped in M0. Nothing is frozen before the founding references are verified on primary sources (dedicated M0 issues).
- 8: reachability, dead states, and dead transitions with pnmc as the common denominator; CTL later with an appropriate witness.
- 9 to 15: the roadmap doctrine is adopted as a bloc (performance goal with the pivot procedure, non-goals, non-universality, provisional identifier resolution in M0, pinned witnesses with ignored local clones, WSL2 bounded-memory runbook, operational harness from M0).
- 16 to 23: ALL EIGHT constitution amendments of roadmap section 2.2 are adopted. Option 17 is explicitly MODIFIED by the owner ruling recorded in issue #2: its implementation is instance-local to lisage; the shared template and pinned review driver stay unchanged, and the lisage-local wrapper delegates to that unmodified driver. Implementation directive of 2027-01-01 (chat): all eight land in ONE pull request (superseding the per-amendment pull request plan); the R8 size exception is declared in the pull request body with this directive as the reason; the human merges on the record.

## Consequences

- The owner rulings of 2027-01-01 are recorded above; formal acceptance of this ADR still requires the ADR-0011 admission rule (seven-day draft window from 2027-01-01 and a respected-in-code reviewer verdict).
- Three initial families upfront supersede the roadmap's proposed binary decision diagram (`bdd__reference_to_be_verified`) + hierarchical set decision diagram (`hsdd__reference_to_be_verified`) pair and the M7 third-family deferral: the M0/M1/M2 milestone plan is re-scoped in M0 before any family code is written.
- The founding references Couvreur (data decision diagram (`ddd__reference_to_be_verified`)) and Hamez (hierarchical set decision diagram (`hsdd__reference_to_be_verified`)) are verification targets, not established facts: dedicated M0 issues verify them on primary sources before any identifier is frozen in the public API. The binary decision diagram (`bdd__reference_to_be_verified`) founding reference (the Lee, Akers, Bryant 1986 question of the glossary) stays provisional likewise.
- The eight adopted constitution amendments land in one pull request per the owner directive of 2027-01-01, reviewed under the current protocol (agent review plus owner merge on the record); until that pull request lands, the current constitution governs.
- Revert cost of this ADR itself: low while draft; after acceptance, reversing a choice is a new ADR (accepted ADRs are never edited).
