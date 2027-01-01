# lisage roadmap

Working version derived from the previous scoping phase. Choices marked as proposed must be confirmed at milestone M0. The milestone order is normative: a milestone is considered complete only when its evidence has been deposited, including when the result is negative.

## Language policy

All lisage artifacts and agent-facing project instructions must be written in English. This applies to source code, crate and package names, identifiers, comments, documentation, commit messages, issues, pull requests, ADRs, tests, benchmark manifests and reports, human-readable traces, dashboards, review records, and worklogs. Do not introduce French prose, French identifiers, or French metric names into these artifacts.

Exceptions are limited to proper nouns, exact bibliographic titles and quotations, external tool names, URLs, file formats, and stable technical identifiers that cannot be changed without breaking compatibility. When an exact non-English title is cited, any English translation must be explicitly marked as a translation. This canvas itself is written in English so that Vibe Code can process it without language ambiguity.

## Project name

The selected name is lisage. This choice concerns the project name and does not, by itself, decide whether the code or history of the existing repository will be reused.

The package and domain remain to be confirmed in G0. Their availability must be checked in the relevant registries and services; it must not be inferred from the GitHub repository name alone.

## Family naming convention

This convention is normative for lisage. In prose, every mention of a family pairs its full name with its canonical identifier, for example sentential decision diagram (`sdd__darwiche2011`). In code, use the canonical identifier, adapted to the language's conventions without changing the glossary key. An acronym alone is forbidden, including in titles and tables, except in an exact bibliographic citation or the name of an external tool.

The identifier follows the form `<acronym>__<bibliographic_key>`. The key combines the first author's surname and the year, with a title suffix when necessary. By default, it denotes the explicitly verified founding paper. A normative reference is distinguished in the glossary and does not silently replace the founding reference. A family has exactly one canonical identifier; its variants are aliases.

Until the full name or founding reference has been verified, the identifier remains provisional and uses `reference_to_be_verified`, with a descriptive differentiator when necessary. These provisional identifiers must be resolved in M0 before the public API is frozen. They are not presented as bibliographic references.

Article titles, verbatim quotations, and external tool names (`libsdd`, `polyDD`, `OxiDD`, `Sylvan`) remain unchanged. Acronyms that do not denote a diagram family, such as CTL, IR, CI, or WSL2, are not covered by this rule.


| Full name in prose                                    | Canonical identifier                               | Status, reference, and aliases                                                                                                                                                                 |
| ----------------------------------------------------- | -------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| binary decision diagram                               | `bdd__reference_to_be_verified`                    | Provisional. Do not automatically attribute the foundation to Bryant 1986: the paper cites earlier work by Lee and Akers. ([Bryant, 1986](https://www.cs.cmu.edu/~bryant/pubdir/ieeetc86.pdf)) |
| ordered binary decision diagram                       | `obdd__reference_to_be_verified`                   | Provisional: founding reference to be established.                                                                                                                                             |
| reduced ordered binary decision diagram               | `robdc__reference_to_be_verified`                  | Provisional: founding reference to be established.                                                                                                                                             |
| binary decision diagram with complemented edges       | `bdd__complemented_edges_reference_to_be_verified` | Provisional: descriptive differentiator and reference to be verified.                                                                                                                          |
| zero-suppressed binary decision diagram               | `zdd__reference_to_be_verified`                    | Provisional: founding reference to be verified. Provisional alias `zbdd__reference_to_be_verified`, without creating a second family.                                                          |
| multi-valued decision diagram                         | `mdd__reference_to_be_verified`                    | Provisional: founding reference to be verified.                                                                                                                                                |
| algebraic decision diagram                            | `add__reference_to_be_verified`                    | Provisional: founding reference to be verified.                                                                                                                                                |
| multi-terminal binary decision diagram                | `mtbdd__reference_to_be_verified`                  | Provisional: name and founding reference to be reconfirmed in the primary source.                                                                                                              |
| interval decision diagram                             | `idd__reference_to_be_verified`                    | Provisional: founding reference to be verified.                                                                                                                                                |
| data decision diagram                                 | `ddd__reference_to_be_verified`                    | Provisional: founding reference to be verified. Do not confuse it with difference decision diagram (`ddd__difference_reference_to_be_verified`).                                               |
| difference decision diagram                           | `ddd__difference_reference_to_be_verified`         | Homonymous family outside the current matrix. Provisional identifier: name, scope, and founding reference must be verified before any use.                                                     |
| extensible multi-valued decision diagram              | `emdd__reference_to_be_verified`                   | Provisional: expansion and founding reference to be confirmed.                                                                                                                                 |
| edge-valued binary decision diagram                   | `evbdd__reference_to_be_verified`                  | Provisional: founding reference to be verified.                                                                                                                                                |
| edge-valued multi-valued decision diagram             | `evmdd__reference_to_be_verified`                  | Provisional: founding reference to be verified.                                                                                                                                                |
| weighted decision diagram                             | `wdd__reference_to_be_verified`                    | Provisional: name confirmed by Hooker; year and founding reference to be verified. ([Hooker, Decision Diagrams and Dynamic Programming](https://johnhooker.tepper.cmu.edu/DDandDP2.pdf))       |
| quantum multiple-valued decision diagram              | `qmd__miller2006`                                  | Verified founding reference: the paper presents the structure as new. ([Miller and Thornton, ISMVL 2006](https://s2.smu.edu/~mitch/ftp_dir/pubs/ismvl06a.pdf))                                 |
| quantum decision diagram                              | `qdd__reference_to_be_verified`                    | Provisional: exact variant and founding reference to be verified.                                                                                                                              |
| edge-specified reduction binary decision diagram      | `esrbdd__babar2019`                                | Verified founding reference. ([Babar et al., TACAS 2019](https://par.nsf.gov/servlets/purl/10128966))                                                                                          |
| tagged binary decision diagram                        | `tbdd__vandijk2017`                                | Verified founding reference. ([van Dijk et al., FMCAD 2017](https://www.cda.cit.tum.de/files/eda/2017_fmcad_tagged_bdds.pdf))                                                                  |
| chain-reduced ordered binary decision diagram         | `cbdd__bryant2018`                                 | Verified founding reference. ([Bryant, TACAS 2018](https://www.cs.cmu.edu/~bryant/pubdir/tacas18.pdf))                                                                                         |
| chain-reduced zero-suppressed binary decision diagram | `czdd__bryant2018`                                 | Verified founding reference. ([Bryant, TACAS 2018](https://www.cs.cmu.edu/~bryant/pubdir/tacas18.pdf))                                                                                         |
| sentential decision diagram                           | `sdd__darwiche2011`                                | Verified founding reference. ([Darwiche, IJCAI 2011](https://www.ijcai.org/Proceedings/11/Papers/143.pdf))                                                                                    |
| probabilistic sentential decision diagram             | `psdd__kisa2014`                                   | Verified founding reference. ([Kisa et al., 2014](https://cdn.aaai.org/ocs/8005/8005-36908-1-PB.pdf))                                                                                          |
| hierarchical set decision diagram                     | `hsdd__reference_to_be_verified`                   | Provisional: name and founding reference to be confirmed in the full text.                                                                                                                     |
| set decision diagram                                  | `sdd__set_reference_to_be_verified`                | Provisional: descriptive differentiator; attribution and founding reference to be verified. Do not confuse it with sentential decision diagram (`sdd__darwiche2011`).                          |
| sigma decision diagram                                | `sigmadd__reference_to_be_verified`                | Provisional: founding reference to be verified. Typographic alias `ΣDD` to be documented in the glossary.                                                                                      |


The names multi-valued decision diagram (`mdd__reference_to_be_verified`), algebraic decision diagram (`add__reference_to_be_verified`), interval decision diagram (`idd__reference_to_be_verified`), data decision diagram (`ddd__reference_to_be_verified`), edge-valued binary decision diagram (`evbdd__reference_to_be_verified`), and edge-valued multi-valued decision diagram (`evmdd__reference_to_be_verified`) are cross-checked against [Hamez et al., SUMo 2010](https://ceur-ws.org/Vol-827/33_AlexandreHamez_article.pdf). This verification concerns the names, not their founding references.

The glossary CI will reject duplicate identifiers, family acronyms used alone in code, prose mentions lacking both a full name and an identifier, and references without a URL or commit. Bibliographic exceptions and external tool names will be declared in a versioned list.

## 1. Scope and success criteria

The project must demonstrate that a single kernel can support several decision diagram families, compile high-level controllers into low-level controllers, execute operations declared by their reads and writes, and remain competitive in time and memory. Coverage remains conditional and family by family: no structural universality is claimed without a nontrivial representation, expressible reductions, reconstruction, and a proof of canonicity.

Success will not be declared on the basis of a single demonstration. It will rest on seven proofs:

- Correctness: equality with a reference interpreter and with explicit states on finite cases.
- Structural coverage: for each claimed family, nodes, arcs, roots, terminals, descriptors, and contexts are represented without hiding the graph in arbitrary residues. Reductions and reconstruction are demonstrated separately. Canonicity is proved when claimed; otherwise non-canonicity and its limits are explicit.
- Reduction coverage: every reduction in scope has an implementation, positive and negative tests, a mutation test, and a traceable justification, or a formal justification of non-applicability.
- Reduction efficiency: a varied, versioned catalog makes it possible to measure, for each reduction, nodes eliminated or created, rewritten fragments, application and undoing times, the cost of reversibility checks, and the gain or loss of each operation, including operations adapted to the reduced form.
- Genericity: at least two very different families, then a third family, are installed through the public module API without forking the kernel. Any family requiring an ad hoc extension is recorded as a limitation of the framework, not as proof of universality.
- Performance: from M0 onward, an onion-crate architecture and reproducible comparisons against libsdd, Sylvan, and OxiDD for every exactly comparable notion, including node allocation, unique table, handles, caches, memory reclamation, reductions, operations, and complete application. The goal is to be the best measured in time and memory on each declared workload class, not to proclaim universal dominance. Every deficit requires an architecture review and alternative prototypes. Each comparison documents exact feature equivalence, the best measured configuration of each witness, and adapter costs.
- Autonomy: a grouped human presentation of interfaces, their changes, and results, rather than prior human validation of every pull request.

The initial scope does not include: a promise to represent absolutely every existing diagram, a fully automatic planner, a learned optimizer, multicore or NUMA, every CTL variant, and a multi-user web platform. These topics may be reopened on evidence.

## 2. Working with Vibe Code and the gabarit template

### 2.1 Preserved elements

The project preserves the gabarit mechanisms: issues with acceptance criteria written before code, small pull requests, isolated review, green CI, automated merges into `daily`, merges into `main` reserved for humans, `needs-human` escalations, worklogs, and the prohibition against weakening a test to make CI pass. ([gabarit constitution](https://github.com/saucisson-pn/gabarit/blob/62b57ec878be24914942fe36f57eb3eb9e46be2a/AGENTS.md))

### 2.2 Proposed improvements

1. Versioned and evolving interfaces

Each important interface is described in a versioned record containing: purpose, types and signatures, semantic invariants, reads/writes and effects, errors, usage example, conformance tests, reductions concerned, performance impact, rejected alternatives, and cost of reverting.

Vibe Code may evolve these interfaces without waiting for prior approval. Each change is associated with a pull request, a changelog entry, and, when structural, an ADR. The next package presented to the human contains the before/after diff, motivation, semantic and performance impacts, tests, compatibility or migration, and the cost of a revert.

This presentation takes place after the fact and does not freeze the interface. The human may request a correction or a revert. Escalations unrelated to these interfaces, notably security and secrets, remain subject to the gabarit protocol.

2. Three automated review passes

The existing code review remains isolated and looks for counterexamples. Two specialized passes are added to the Reviewer role:

- Semantic review: it reads the specification, tests, structural coverage matrix, reduction matrix, reversibility contracts, and counterexamples. This pass is necessary because the gabarit code review batch excludes tests under R8. ([gabarit review rules](https://github.com/saucisson-pn/gabarit/blob/62b57ec878be24914942fe36f57eb3eb9e46be2a/docs/rules.md))
- Experimental review: it verifies catalog coverage and stratification, the separation of development/validation/final workloads, reduction cost/benefit records, application, undoing, and operation times, the functional comparability matrix, native or emulated features, configuration grids, the best measured configuration of each witness, cross-checks, raw data, hardware, threads, and benchmark reproducibility. It also checks the `notion × layer × witness × workload` matrix, time and memory measurements at each crate boundary, non-regression budgets, rankings against libsdd, Sylvan, and OxiDD when comparable, and the ADRs and prototypes required by any deficit. It also verifies the family naming convention, identifier uniqueness, aliases, and the founding or normative status of references. It also verifies file provenance, Git exclusion of local clones, and the absence of third-party source code or local patches committed to lisage. It also checks the WSL2 memory budget, job and worker counts, the absence of concurrent campaigns, and any OOM events.

A pull request merges into `daily` only if CI and all applicable passes are green. These passes are isolated Vibe Code sessions, not additional human interactions.

3. A dedicated reduction review

The structural coverage matrix and reduction matrix are normative artifacts and CI controls. The initial example catalog, its stratified coverage, family counterexamples, reversibility contracts, non-applicability justifications, canonicity exceptions, and first cost/benefit records are presented to the human in G1 with their evidence. Agents implement, test, and measure without human validation at every pull request. The human may request a correction or additional coverage without blocking other work.

4. Directly actionable escalations

Each `needs-human` request contains: expected decision, options, reasoned recommendation, available evidence, impact, revert cost, and exact resumption point. While waiting, the loop may process independent issues. A response automatically reopens the blocked issue according to the existing protocol. ([gabarit protocol](https://github.com/saucisson-pn/gabarit/blob/62b57ec878be24914942fe36f57eb3eb9e46be2a/docs/protocol.md))

5. Prototypes bounded by their question

Each research prototype has a question, a deliverable, a validation protocol, and a stopping condition. This limitation concerns the scope of the question, not a number of correction attempts.

6. Grouped merges into `main`

Merges into `main` are grouped at milestones and releases, while `daily` advances continuously. The human audits a package of evidence instead of following every daily merge.

7. Local witness clones, with no third-party code committed to lisage

No source code from a third-party tool, notably libsdd, Sylvan, OxiDD, or pnmc, is committed to lisage or incorporated into its tracked sources. Vibe Code may clone these tools into a dedicated local directory excluded by `.gitignore`, build their pinned versions there, and instrument them. The exact path is fixed in M0. Clones, builds, and local modifications remain outside Git tracking.

For witnesses, lisage versions only original scripts and adapters, URL and commit manifests, configurations, raw results, and measurement notes. No patch containing third-party code is committed. CI verifies that no path in the clone directory is tracked, and review checks the provenance of added files.

For local instrumentation, the matrix records the base commit, the nature of the modification, the local diff fingerprint, and its impact on measurements. A final campaign must be replayable from a clean lisage clone using only versioned artifacts, through public APIs, build options, original scripts, or instrumented upstream versions. Clones remain local and ignored. Otherwise, the result is exploratory and supports no final performance claim.

8. A WSL2 development agent with bounded memory

The Vibe Code development agent works in WSL2 with memory limited by the host machine and its configuration. This limit is recorded on each machine before heavy work; no value is assumed in the roadmap. The agent reserves headroom for WSL2, the system, and its own processes, then sets a per-job cap and a global budget from available memory and the measured job peak.

The default mode is sequential: one heavy task at a time, whether compilation, test suite, or campaign; build jobs and test threads limited to one; no background builds or benchmarks; and no multiple consumer agents in parallel. Parallelism is enabled only for an explicit need, with a worker count justified by the budget and a memory cap applied to the process and its children. In case of doubt, the agent remains sequential and reduces the load. The multithread measurements in section 3.7 follow this exception and remain separate from sequential measurements.

To prevent OOM events and stopped processes or WSL2 distributions, the runner monitors the memory of the job and its process group, applies a hard limit when the system permits it, stops cleanly near the cap, cleans up child processes, and records every OOM. A lock prevents two campaigns from consuming the budget together. WSL2 environments and other CI runners are documented separately. For benchmarks, the host machine, WSL2 cap, available memory, swap, threads, and concurrent load are recorded. Final comparisons use the same memory cap or draw no global victory conclusion.

### 2.3 Grouped human presentations


| Marker | Presented content                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | Proposed time                                       |
| ------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------- |
| G0     | Selected lisage name, scope, package and domain choice, non-goals, naming convention and family glossary, initial families, structural coverage matrix and counterexamples, common application, kernel language, onion-crate decomposition, initial example catalog, measurement and reversibility protocol, harness, policy of ignored local clones with no third-party code committed, bounded-memory WSL2 runbook with sequential mode by default, libsdd/Sylvan/OxiDD witnesses, per-notion performance matrix, budgets, and initial matrices | M0                                                  |
| G1     | Pool/controller/operation interfaces, handles and caches, reduction and example catalogs, representation, reconstruction, and canonicity proofs for the binary decision diagram (`bdd__reference_to_be_verified`) family, reversibility contracts, first cost/benefit records, v0 trace, and first clean benchmarks                                                                                                                                                                                    | After M1, without blocking M2                       |
| G2     | Transformation IR, annotations, textual language, compilation contract, node creation, multi-node fragments, paired successors and contexts or explicit non-coverage, reduction × operation matrix, cost model, and impact measurements                                                                                                                                                                                                                                                                              | After M5                                            |
| G3     | Trace schema, application, undoing, and materialization events, debugging views, graphical export, and layered-data adapter                                                                                                                                                                                                                                                                                                                                    | After M6                                            |
| G4     | Per-notion and end-to-end performance results, reduction records on final workloads, functional comparability, measured witness configurations, time/memory rankings against libsdd/Sylvan/OxiDD when comparable, deficits, architecture ADRs and corrective prototypes, target changes, and merges into `main`                                                                                                                                                                                               | From M0 onward, then at every milestone and release |


Only G0 requires an initial scoping decision. Markers G1 through G4 are after-the-fact presentations: they do not block continued work. Vibe Code may merge an interface modification as soon as CI and applicable reviews are green, then present the change in the next package.

Routine pull requests require no human interaction. Steering indicators are the number of presentation packages, time spent in `needs-human`, and the number of semantic divergences, not the number of pull requests reviewed by a human.

## 3. Mandatory cross-cutting validation

### 3.1 Definition of Done for an issue

An issue cannot start without the following elements:

- Identifier of a semantic claim or prototype question.
- For every family mentioned: full name and canonical identifier in prose, canonical identifier in code, glossary row with founding or normative reference, aliases, and provisional status when applicable.
- Observable acceptance criteria and a validation command.
- Positive example, negative case, and property to test.
- Declared impact on the reduction matrix.
- For a family or structural extension: coverage row with representation, reduction, reconstruction, canonicity, contexts, source, and counterexample. An encoding that hides the graph in \(\operatorname{Fix}\) does not satisfy this requirement.
- For a reduction or an operation using it: positive and negative examples linked to the catalog, parameter function properties, reversibility verification mode, planned fallback, and cost/benefit measurement record.
- Declared impact on the trace and replay.
- For any notion or issue touching construction, allocation, handles, unique table, operation, reduction, cache, memory, reclamation, saturation, compilation, or observation: a row in the per-notion performance matrix, a microbenchmark at the relevant layer boundaries, and a comparison with every relevant witness among libsdd, Sylvan, and OxiDD. The absence of an exact equivalent is marked not comparable and justified, never counted as a victory. For other issues, a written justification of benchmark irrelevance is required.
- For any issue using a third-party tool: reference URL and commit, local directory excluded by `.gitignore`, original adapters, and proof that no third-party source code or local patch is added to Git tracking.
- For any issue running compilation, tests, or a benchmark under WSL2: recorded memory cap, reserved headroom, per-job budget, job and thread counts, sequential mode by default, monitoring, and cleanup. Any parallel exception is justified by measurements and remains bounded.
- Rollback strategy and whether the decision is reversible.

Merging additionally requires the applicable reviews, the worklog, the evidence actually executed, provenance control of files and dependencies, and the absence of known semantic divergence. Every measured deficit against a comparable witness has a performance issue and blocks the relevant performance claim, not independent merges. An ADR and alternative prototypes are required before closing the milestone on this scope.

### 3.2 Reduction coverage matrix

Each matrix row contains:


| Field                   | Expected content                                                                                                               |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| Identifier              | Stable name of the reduction in the specification                                                                              |
| Semantic condition      | Precondition and preserved invariant                                                                                           |
| Family or controller    | Applicability scope                                                                                                            |
| Representation          | Nodes, arcs, roots, terminals, sorts, descriptors, and payloads, with no complete graph hidden in residues                     |
| Reconstruction          | Recoverable initial data, promised semantic or structural level, and necessary witnesses                                       |
| Canonicity              | Termination, confluence or normal strategy, uniqueness and sharing in all contexts, or explicit non-canonicity with its limits |
| Context and propagation | Order, vtree, tags, weights, probabilities, incoming arcs, and shared roots                                                    |
| Implementation          | Link to the code or justification of non-applicability                                                                         |
| Positive test           | Case where the reduction must apply                                                                                            |
| Negative test           | Case where it must not apply                                                                                                   |
| Counterexample          | Boundary case or historically found counterexample                                                                             |
| Mutation                | Proof that a test fails when the rule is disabled or altered                                                                   |
| Trace                   | Before/after event, parameter identifiers, and emitted justification                                                           |
| Parameter functions     | Signatures, domains, required properties, inverse or possible witness, and version of each function                            |
| Reversibility           | Static control, dynamic control, or both; structural or semantic round trip; failure behavior and safe fallback                |
| Operations              | Adapted paths, partial or total materialization, generic fallback, and effect on caches                                        |
| Measurements            | Link to the cost/benefit record by example class and workload                                                                  |
| Status                  | To be specified, implemented, tested, traced, measured, validated, or not applicable                                           |


The initial catalog may reuse the candidate reductions from lisage without presuming their adoption in the target version: sharing, collapse, generalized default, absorption, section, fixing, and family-specific rules. ([lisage specification](https://github.com/saucisson/lisage/blob/a5ee36bde82d06b1f1b105cf200ecc8f1129ec3a/docs/specification-computing-attributed-transductions-reference-instance.md))

Five controls are automated:

- Structural representation: terminals, node sorts, descriptors, payloads, and contexts are explicit. A complete graph encoded in \(\operatorname{Fix}\) is rejected as proof of coverage.
- Semantic preservation: the denotation before and after reduction is identical.
- Reconstruction: initial data are recoverable at the promised structural or semantic level. These two levels are not confused, and necessary witnesses are counted in the cost.
- Canonicity or explicit non-canonicity: when a canonical form is claimed, termination, confluence or a normal strategy, uniqueness, and sharing correctness are proved in all contexts. Otherwise, non-canonicity and the absence of a uniqueness promise are documented. Rule pairs are tested on small diagrams. Local determinism of \(A\) and \(B\), key uniqueness, and R-share are not sufficient on their own.
- Declared reversibility: the planned static properties and dynamic controls are executed, with negative and mutation tests. A non-reversible reduction must declare this and forbid paths that require undoing.

A reduction in scope without proof, justification, or a measurement record blocks CI. A family claimed as covered without representation, reduction, and reconstruction properties, or without a documented canonicity status, blocks that claim. A disabled rule that makes no test fail reveals a coverage hole, not a success.

### 3.3 Varied example catalog

The catalog is a versioned harness input, not an informal collection of demonstrations. Each example has a manifest containing its identifier, family and controller, provenance and license, generator and possible seed, semantics or oracle, applicable and non-applicable reductions, parameter functions, and associated operation workloads.

Coverage is stratified along the following dimensions as the corresponding families enter scope:


| Dimension               | Required variations                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Origin                  | Minimal hand-computed cases, seeded random generators, mutants and counterexamples, imported examples, then traces of real applications                                                   |
| Family                  | binary decision diagram (`bdd__reference_to_be_verified`), hierarchical set decision diagram (`hsdd__reference_to_be_verified`), then algebraic decision diagram (`add__reference_to_be_verified`) or multi-terminal binary decision diagram (`mtbdd__reference_to_be_verified`) or data decision diagram (`ddd__reference_to_be_verified`), as well as the Kripke structures of the retained CTL fragment; counterexamples from the edge-specified reduction binary decision diagram (`esrbdd__babar2019`), tagged binary decision diagram (`tbdd__vandijk2017`), chain-reduced ordered binary decision diagram (`cbdd__bryant2018`), chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`), sentential decision diagram (`sdd__darwiche2011`), and probabilistic sentential decision diagram (`psdd__kisa2014`) families for extensions, without automatically promoting them into the initial scope |
| Size and shape          | Exhaustive small cases, medium cases, large cases; chains, wide and deep diagrams, low or high sharing, regular and irregular distributions                                                                    |
| Order and encoding      | Favorable, unfavorable, random, and multiple orders when supported; distinct alignments and encodings                                                    |
| Terminals and codomains | Constant cases, rare or frequent terminals, finite codomains, and numeric values when the family accepts them                                                    |
| Applicability           | Positive, negative, and boundary cases for each reduction, including interactions between several reductions                                                    |
| Parameters              | Accepted and rejected cases: pure and impure functions, total and partial functions, invertible and non-invertible functions according to the properties actually required, with several functions when the reduction accepts them |
| Workloads               | Isolated operations, repeated sequences, cold and warm caches, constructions followed by applicative executions                                                    |
| Contexts and equality   | Orders and vtrees, tags, weights and block labels, incoming arcs and shared roots, prime/sub/weight triples, cases \(\theta_i=0\), exact or approximate equality                                                    |


The counterexamples from the edge-specified reduction binary decision diagram (`esrbdd__babar2019`), tagged binary decision diagram (`tbdd__vandijk2017`), chain-reduced ordered binary decision diagram (`cbdd__bryant2018`), chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`), sentential decision diagram (`sdd__darwiche2011`), and probabilistic sentential decision diagram (`psdd__kisa2014`) families in section 4 are mandatory cases in the coverage catalog. They have a structural oracle and a semantic oracle. They become performance benchmarks only when the corresponding family and extension are implemented.

Small finite cases are used to verify semantics exhaustively. They are not sufficient to draw performance conclusions. Large cases and application traces are used to measure costs and benefits. Examples are split between development, validation, and final evaluation. Final workloads are kept separate from the choice of reductions, their parameters, and witness configurations. Every claim derived from the development catalog must be confirmed on this final evaluation.

### 3.4 Cost/benefit measurements and adapted operations

Each reduction has a measurement record per example class and workload. The following quantities are kept separate:

- Nodes: `N0` and `N1`, the numbers of accessible nodes before and after, `ΔN = N0 - N1`, and the ratio `ΔN / N0` when `N0 > 0`. `ΔN` is signed: a positive value measures net elimination, while a negative value measures net creation. Created, deleted, and rewritten nodes, multi-node fragments, descriptors, arcs, bytes, tables, caches, contexts, and reversibility metadata are also measured. The edge-specified reduction binary decision diagram (`esrbdd__babar2019`), tagged binary decision diagram (`tbdd__vandijk2017`), chain-reduced ordered binary decision diagram (`cbdd__bryant2018`), and chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`) families forbid equating canonicity with simple node deletion.
- Application: `T_app` covers site search, preconditions, dynamic controls, node creation, fragment rewriting, propagation to incoming arcs, and cache invalidation. Compilation or static proof cost is reported separately.
- Undoing: `T_undo` covers the inverse operation, total or partial restoration, and reading the necessary witnesses. Materialization triggered by an operation is allocated to that operation's cost, without double counting in the total.
- Operations: for each operation `o`, `T_o(ref)` measures the reference on the unreduced form and `T_o(adapted)` measures the path on the reduced form. `ΔT_o = T_o(ref) - T_o(adapted)` is positive for a gain and negative for a loss. Generic paths with partial or total materialization are measured separately.
- Total workload: the report gives `T_total = T_construction_excluding_reductions + T_app + ΣT_o + T_undo`, as well as the number of operations needed to amortize `T_app` when this calculation is relevant.

Measurements state repetitions, median, dispersion, and cache states. Raw results are versioned. A decrease in `N` is neither necessary nor sufficient to declare a reduction canonical or efficient. Node creation may be required by the normal form, while deletion may destroy reconstructibility or context.

A complete reduction × operation matrix complements these measurements. For each pair, it states whether the operation has a native path adapted to the reduced form, a partial materialization, a complete undoing followed by the reference operation, or whether the pair is not applicable. The operation descriptor declares reads and writes on the reduced form, required invariants and metadata, elided nodes to reconstruct, and cache policy. Every materialization is traced. The cache key includes the reduction version and the identity and version of every parameter function.

Operations are modified to exploit reductions when a gain is possible. Otherwise, the fallback and its cost are measured. A reduction cannot be presented as beneficial for an operation solely on the basis of its non-adapted version.

### 3.5 Reversibility of parameterized reductions

A reduction taking one or more functions as parameters has an explicit contract. It enumerates the properties actually required of each function and of their composition: purity and determinism, definition over the whole domain, domain and codomain compatibility, injectivity or existence of an inverse only when the rule requires it, termination, and the witness or metadata necessary for reconstruction. Useful properties are not inferred from the function type alone.

Two guarantees are distinguished. A structural round trip restores the same diagram or the same handle when metadata permit it. A semantic round trip guarantees only equality of denotations. The second must never be presented as the first.

The test mechanism combines three modes:

1. Static, at definition or compilation: traits, types, verified contracts, proofs, or a language restricted to verified invertible combinators check the properties and provide the inverse or witness. A function that does not satisfy the contract is rejected. A static proof holds for all inputs only if the checker is sound and its hypotheses are themselves verified.
2. Dynamic, at execution: preconditions are checked on the relevant values, then exhaustive round trips on small finite domains or sampled round trips on larger domains compare structure or semantics according to the promised guarantee. On failure, the reduction is refused or cancelled, the unreduced fallback is used, and the event is traced.
3. Both: static proof covers certified functions, while dynamic controls protect external or opaque functions and functions whose execution hypotheses may be violated.

Enumerated domains, samples, and their seeds are recorded in the test manifest. A dynamic test can detect a violation and refute the contract for the tested implementation; it does not prove reversibility on an infinite domain. In that case, a static proof, an explicit assumed and traced contract, or a prohibition on paths requiring undoing is required. Negative and mutation tests cover notably nondeterministic functions, partial functions, non-injective functions when injectivity is required, false inverses, and interactions between several parameters. Control time and witness memory are included in the measurements and reported separately.

### 3.6 Operational benchmarks from M0

The benchmark harness is delivered with the onion-crate repository skeleton, before the first optimized algorithms. From M0 onward, it measures the naive interpreter, a lisage slice for node creation and search, and the libsdd, Sylvan, and OxiDD witnesses. M1 extends these measurements to operations of the binary decision diagram (`bdd__reference_to_be_verified`) family and to other kernel notions. M3 is used to optimize from these measurements, not to create the harness. On the WSL2 runner, campaigns apply the memory budget and sequential mode of section 2.2: no concurrent campaigns and no parallelism unjustified by measurements.

Two matrices accompany each campaign:

1. Functional comparability matrix

For each witness and operation, it states the version, diagram family, exact feature, whether it is native, emulated, or absent, semantic preconditions, result oracle, and the cost of any adapter. Only exactly comparable features feed the main comparison. An absent feature is marked not comparable. An emulation is isolated in a separate results row with its overhead, never presented as a native operation of the witness.

2. Configuration matrix

For each witness, it records exposed parameters, the explored grid, validation workloads, the selected configuration, and final workloads held out from selection. Under WSL2, it adds the host machine, effective memory cap, available memory, swap, workers, and concurrent load. A configuration exceeding the budget is rejected before measurement or marked over budget, never silently discarded after the fact. The exact wording is “best measured configuration in this grid”, never “best absolute configuration”. The time and resources spent searching configurations are reported separately from final measurements.

Every performance claim cites these two matrices. Versions, options, table and cache sizes, threads, allocators, and GC parameters are pinned. Inputs, semantic outputs, and raw results are versioned.

The cadence is as follows: campaign with the lisage skeleton, naive interpreter, and three witnesses in M0; quick test at every relevant pull request; full campaign at every milestone; and periodic execution on the long corpus. A functional divergence blocks. A time or memory regression blocks a merge only if a stable threshold was defined beforehand; otherwise it is recorded and analyzed without turning measurement noise into an artificial gate. A deficit against a comparable witness always triggers an issue and the architecture review of section 3.7.

### 3.7 Onion-crate architecture and per-notion performance

The onion-crate architecture is retained for lisage. Dependencies point toward the kernel, and external layers remain replaceable. This organization prejudges neither crate names nor final boundaries: they are fixed by ADR in M0 and may evolve with measurements. A boundary that adds a measured cost must offer static specialization without duplicating semantics.


| Layer                     | Responsibilities                                                                                          | Required measurements at its boundary                                                                                                                                       |
| ------------------------- | --------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Kernel                    | Handles, arcs, node and terminal layout, storage, allocation, unique table, roots, and memory reclamation | Bytes per node, arc, and handle; allocations; creation and search; growth and rehash; traversal; reclamation and compaction; resident memory, reserved memory, and peak RSS |
| Families and reductions   | Controllers, keys, contexts, rules, reversibility, and propagation to incoming arcs                       | Generic overhead, key and metadata size, `T_app`, `T_undo`, reversibility checks, witness and context memory                                                                |
| Operations                | Apply, traversals, folds, quantifications, saturation, computed caches, adapted paths, and fallbacks      | Time and memory per operation, hits/misses, invalidation, materialization, cold and warm caches                                                                             |
| Compilation and language  | IR, transformations, specialization, dispatch, and planning                                               | Compilation time and memory, binary size when relevant, generic dispatch overhead, and cost prediction error                                                                |
| Adapters and applications | Traces, visualization, FFI, benchmarks, and applications such as pnmc                                     | Adapter and observation cost separately, then end-to-end time and memory                                                                                                     |


The performance matrix has at least the dimensions `notion`, `layer`, `family`, `operation`, `witness`, `workload`, `execution_mode`, `comparability`, and `measurement_source`. It is opened before implementing each new notion and updated at every change. It covers notably:

- Node allocation: `find-or-insert` with an absent or already present node, mixes of hits and misses, initialization, growth, rehash, and deallocation. Measurements include time per operation, allocation count, bytes per node, table capacity, fill rate, resident memory, reserved memory, and peak RSS.
- Handles, arcs, roots, and terminals: size, dereferencing, traversal, root protection, tags, complemented arcs, and payloads.
- Unique table and sharing: lookup, insertion, deletion, collisions, resize, rehash, capacity, and occupancy.
- Memory reclamation: reference counting, GC, compaction, or arena according to the selected choice, with pauses, high-water mark, and fragmentation when observable.
- Computed caches: lookup, insertion, replacement, invalidation, key size, hits/misses, and cold or warm states.
- Reductions and contexts: application, undoing, reversibility, node creation, fragment rewriting, and propagation to incoming arcs.
- Operations and construction: every exactly comparable native operation, adapted path, generic fallback, construction from the catalog, and saturation when in scope.
- Genericity and compilation: dynamic dispatch versus static specialization, trait and crate boundary overhead, compilation cost, and the gap between predicted and measured cost.
- Observation and application: trace overhead, adapter cost separately, then end-to-end time and memory.

The [libsdd](https://github.com/ahamez/libsdd), [Sylvan](https://github.com/trolando/sylvan), and [OxiDD](https://github.com/oxidd/oxidd) witnesses are integrated from M0 onward. Their use is decided line by line according to exactly common native features in the pinned versions. An absent primitive is not comparable, an emulation is isolated with its adapter cost, and an unobservable primitive is marked as such. The cost of an allocation is not inferred from total time alone. The [Sylvan](https://trolando.github.io/sylvan/) and [OxiDD](https://docs.rs/oxidd/latest/oxidd/) documentations identify available settings and counters without presuming their presence in a future version.

Witness and lisage configurations are selected on validation workloads, then frozen for final workloads. Single-thread and multithread measurements are kept separate. A multithread measurement of a witness cannot be used to declare an equivalent single-thread lisage result. Primitives exposed by a witness are instrumented directly when possible; otherwise, the observability limit is recorded instead of inventing a measurement.

For each comparable row, the report publishes `T_lisage`, `M_lisage`, every witness result, the best result among them, corresponding ratios, and dispersion. Time and each memory metric, notably resident memory, reserved memory, and peak RSS, receive separate rankings. Competitiveness is the floor: the gap must remain within the tolerance fixed before the campaign, and every lisage regression must respect its budget. The target is stricter: `T_lisage <= min(T_witnesses)` and `M_lisage <= min(M_witnesses)` for each declared workload class, with the best lisage configuration selected on validation and then evaluated on final workloads. “Best” requires a difference beyond measurement noise; otherwise the result is a statistical tie. A time gain accompanied by a memory loss is not dominance, and conversely.

This target never means “always the best” without restriction. It applies to the documented versions, hardware, threads, workloads, and grids. The competitiveness tolerance and non-regression budgets are fixed before the campaign and cannot be widened after seeing results. The noise estimation method, minimum number of repetitions, and practical effect threshold are also fixed in M0. An inconclusive difference is never counted as a victory.

Every deficit confirmed beyond noise follows this procedure:

1. Open an issue with raw data, notion, layer, workload, witness, and bottleneck hypothesis. Remove any performance claim on this row.
2. Write an ADR comparing architecture choices likely to resolve the deficit: index or pointer representation, node layout, arenas or pages, unique table and resize policy, GC, reference counting or epoch-based reclamation, cache policy, static specialization, dispatch, operation algorithms, adapted paths, and crate boundaries.
3. Prototype at least two alternatives. Each prototype passes the same semantic tests and workloads, with layer and end-to-end measurements, impacts on other notions, and revert cost.
4. Retain the alternative on evidence, or explicitly reduce the performance promise or scope if no alternative achieves competitiveness. Changing witnesses, excluding unfavorable workloads after the fact, or hiding generic and adapter costs to preserve a claim is forbidden.

The relevant milestone cannot be closed as performant while a mandatory deficit remains. It must be corrected, the pivot's competitiveness on planned workloads must be demonstrated, or the scope and promise must be explicitly reduced. Independent issues continue. If the best choice depends on a time/memory trade-off, the ADR documents priorities by workload and retains both configurations when their benefits are reproducible.
## 4. Structural coverage of diagram families

### 4.1 Verdict and verification method

In this section, R denotes the reduction formalism supplied with the report, not an already validated lisage implementation. As it stands, this framework does not cover every family if “cover” means representing the diagram structure and expressing its reductions without hiding the graph in an arbitrary payload. It covers local reductions based on redundant node deletion, absorption toward a default diagram, channel factorization, and structural sharing. It provides the means to extend polyDD to weights carried on arcs. Several families instead require node constructions, rewrites of multi-node fragments, or decompositions with paired successors that the R-section, R-fix, R-transparent, R-absorb, and R-share rules do not directly express.

The six cases detailed in section 4.4 are edge-specified reduction binary decision diagrams (`esrbdd__babar2019`), tagged binary decision diagrams (`tbdd__vandijk2017`), chain-reduced ordered binary decision diagrams (`cbdd__bryant2018`), chain-reduced zero-suppressed binary decision diagrams (`czdd__bryant2018`), sentential decision diagrams (`sdd__darwiche2011`), and probabilistic sentential decision diagrams (`psdd__kisa2014`). For the probabilistic sentential decision diagram (`psdd__kisa2014`) family, the verdict concerns direct representation and preservation of parameters and contexts, not an asserted impossibility of their canonical compression.

If residue domains allow any encoding, everything can conversely be represented trivially in a \(\operatorname{Fix}\). This universality would be empty: it would demonstrate neither the application of reductions specific to each type, nor the reconstructibility of its canonical form, nor its canonicity. Such encodings are therefore excluded from coverage proofs.

This section integrates the supplied coverage report and its sources. The matrix is a scoping tool, not an exhaustive census of published variants or a proof that lisage already implements these families. Every claimed family must satisfy four distinct properties:

1. Representation: the type's nodes, arcs, roots, and terminals are encoded without hiding their structure in residues.
2. Reduction: every normal-form rule is an instance or composition of the R rules, or an explicit extension is specified and proved.
3. Reconstruction: initial data are recoverable. Semantic reconstruction and restitution of the exact structure are two different requirements.
4. Canonicity or explicit non-canonicity: for a claimed canonical form, termination, confluence or a normal strategy, normal-form uniqueness, and sharing correctness must be proved in all contexts. If uniqueness is not promised, this status and its consequences must be documented instead of being hidden by R-share.

Local determinism of \(A\) and \(B\), key uniqueness, and R-share do not demonstrate the fourth property on their own. The absence of a total application order leaves precisely these proofs or this delimitation to be done.

PolyDD cannot serve as proof of universality. Its article claims coverage of many categories but explicitly excludes edge-valued binary decision diagrams (`evbdd__reference_to_be_verified`), edge-valued multi-valued decision diagrams (`evmdd__reference_to_be_verified`), and weighted decision diagrams (`wdd__reference_to_be_verified`) whose result is computed along paths. It also limits its treatment to Boolean results stored at terminals. ([Linard et al., polyDD, ACSD 2010](https://www.lip6.fr/fabrice.kordon/pdf/2010-acsd-dd.pdf))

The exclusions in the article “Specification of Decision Diagram Operations” concern its operation language. They are not used here as counterexamples to the present reduction formalism. ([Hamez et al., SUMo 2010](https://ceur-ws.org/Vol-827/33_AlexandreHamez_article.pdf))

### 4.2 Solid contributions and gaps of the R framework

The distinction between initial data \(x_{i,\alpha}\) and stored residues \(k_{i,\alpha}\) is essential. It avoids confusing an arc value with its normalized key. The constructors \(\Delta\) and \(\operatorname{Fix}\) make the interruption of composition explicit. The composition laws notably prevent a later delta from undoing an already accumulated \(\operatorname{Fix}\).

The suppressibility condition must be instantiated carefully. A default value is not sufficient to reconstruct arbitrary residues. An equivalent default, a transfer to the parent, or a sufficient witness is required. R-share compares the entire stored content, including constructors and payloads. Two roots from different contexts may nevertheless share the same stored node. This distinction is necessary for normalized weighted diagrams and probabilistic contexts.

Key uniqueness after R-section-v forbids silent merges. This point must be verified for each instantiation, especially when several arcs carry the same zero weight. Block labels, tags, and other semantic information must therefore participate in the key or be carried by an explicitly typed channel.

Two structural gaps must be corrected before any corresponding claim. Terminal node representation is not made explicit: a special variable convention, an empty mapping, or a default diagram is required. Above all, no rule constructs a new node and no rule explicitly rewrites a multi-node fragment. Yet both operations exist in published canonical forms.

### 4.3 Coverage matrix

“Yes, under conventions” means that a plausible instantiation exists, not that canonicity has already been proved in lisage. “Conditional” requires the indicated extensions and proofs. “Not as it stands” identifies an obstruction of the R framework, not an impossibility of the normal form itself.


| Family                                                                                                                                                                                                                                                                     | Verdict                                    | Main condition or obstruction                                                                                                                                                                                                               |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| ordered binary decision diagram (`obdd__reference_to_be_verified`) and reduced ordered binary decision diagram (`robdc__reference_to_be_verified`)                                                                                                                         | Yes, under conventions                     | R-transparent for identical successors and R-share for isomorphic subgraphs. Order, terminals, and strategy remain to be instantiated.                                                                                                      |
| binary decision diagram with complemented edges (`bdd__complemented_edges_reference_to_be_verified`)                                                                                                                                                                       | Yes, under conventions                     | The complement must enter a residue and canonical equality. The normalization convention must be local and deterministic.                                                                            |
| zero-suppressed binary decision diagram (`zdd__reference_to_be_verified`; provisional alias `zbdd__reference_to_be_verified`)                                                                                                                                              | Yes, under conventions                     | Absorption of the high arc toward 0, then elimination of the node by the low child. The context must preserve the semantics of skipped variables.                                                   |
| multi-valued decision diagram (`mdd__reference_to_be_verified`), algebraic decision diagram (`add__reference_to_be_verified`), multi-terminal binary decision diagram (`mtbdd__reference_to_be_verified`), and interval decision diagram (`idd__reference_to_be_verified`) | Conditional                                | Multi-valued or intensional keys, typed terminals, and reversible decompositions remain to be defined.                                                                                               |
| unordered data decision diagram (`ddd__reference_to_be_verified`) and extensible multi-valued decision diagram (`emdd__reference_to_be_verified`, full name to be verified)                                                                                                | Conditional                                | Sharing is direct. Transparent domains and parent/child identity deletion require additional contexts and proofs.                                                                                    |
| edge-valued binary decision diagram (`evbdd__reference_to_be_verified`), edge-valued multi-valued decision diagram (`evmdd__reference_to_be_verified`), and weighted decision diagram (`wdd__reference_to_be_verified`)                                                    | Conditional, often favorable               | A locally reversible algebra, unique keys, and propagation to incoming arcs are required. Non-invertible aggregation requires witnesses.                                                            |
| quantum multiple-valued decision diagram (`qmd__miller2006`) and exact variant of quantum decision diagram (`qdd__reference_to_be_verified`)                                                                                                                               | Conditional, favorable                     | Root weights and multiplicative residues, local normalization, zero treated separately, and block labels preserved in keys.                                                                          |
| edge-specified reduction binary decision diagram (`esrbdd__babar2019`)                                                                                                                                                                                                     | Not as it stands                           | Eliminating \(q\) can create new nodes \(q_{H0}\) and \(q_{L0}\) to preserve incoming arc rules.                                                                                                     |
| tagged binary decision diagram (`tbdd__vandijk2017`)                                                                                                                                                                                                                       | Not as it stands                           | Rule 2b creates a marker with two identical children when the reductions of the binary decision diagram (`bdd__reference_to_be_verified`) and zero-suppressed binary decision diagram (`zdd__reference_to_be_verified`) families alternate. |
| chain-reduced ordered binary decision diagram (`cbdd__bryant2018`)                                                                                                                                                                                                         | Not as it stands                           | A pair of nodes forming an OR chain is replaced by a node carrying a level interval.                                                                                                                 |
| chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`)                                                                                                                                                                                                 | Not as it stands                           | A pair forming a DON’T-CARE chain is replaced by an interval node; deleting a unanimous node does not reconstruct that node.                                                                         |
| sentential decision diagram (`sdd__darwiche2011`)                                                                                                                                                                                                                          | Not as it stands                           | Elements pair prime and sub, and compression constructs a new prime \(p\lor q\).                                                                                                                     |
| probabilistic sentential decision diagram (`psdd__kisa2014`)                                                                                                                                                                                                               | Not as it stands for direct representation | Elements are triples \((p_i,s_i,\theta_i)\), with vtree, normalization, and contexts. Coverage of their canonical compression remains to be analyzed separately.                                   |
| set decision diagram (`sdd__set_reference_to_be_verified`, attribution to Linard to be verified) and hierarchical sigma decision diagram (`sigmadd__reference_to_be_verified`)                                                     | Conditional and unresolved                 | Arcs labeled by nested DAGs require an explicit hierarchy. They must not be confused with sentential decision diagrams (`sdd__darwiche2011`).                                                      |


This matrix is sufficient to refute universality through its counterexamples. It must not be turned into a list of families all promised for M7. A family outside the initial scope carries the mention “not covered” and a reopening issue conditioned on a precise extension.

### 4.4 Decisive counterexamples

#### 4.4.1 edge-specified reduction binary decision diagram (`esrbdd__babar2019`): a reduction that creates nodes

An arc of the edge-specified reduction binary decision diagram (`esrbdd__babar2019`) family is a pair \(\langle \kappa,p\rangle\), with a rule \(\kappa\in\{S,L0,H0,X\}\) and a successor. This rule gives the semantics of skipped levels. Reduced forms forbid duplicated, redundant, high-zero, and low-zero nodes. ([Babar et al., TACAS 2019](https://par.nsf.gov/servlets/purl/10128966))

Take a redundant node \(q\) such that \(q[0]=q[1]=\langle S,p\rangle\), with incoming arcs \(\langle S,q\rangle\), \(\langle X,q\rangle\), \(\langle H0,q\rangle\), and \(\langle L0,q\rangle\). The algorithm sets \(\kappa'=X\) and \(d'=p\). The arcs \(\langle S,q\rangle\) and \(\langle X,q\rangle\) are redirected to \(\langle X,p\rangle\). In contrast, \(\langle H0,q\rangle\) requires the creation of a node \(q_{H0}\) at level \(\operatorname{lvl}(q)+1\), with

$$
q_{H0}[0]=\langle X,p\rangle,\qquad q_{H0}[1]=\langle X,0\rangle.
$$

The arc \(\langle L0,q\rangle\) symmetrically requires the creation of \(q_{L0}\), with

$$
q_{L0}[0]=\langle X,0\rangle,\qquad q_{L0}[1]=\langle X,p\rangle.
$$

These two nodes do not necessarily exist in the initial diagram. The rule \(\kappa\) of the incoming arc is necessary above the level of \(q\), while the rule \(\kappa'\) is necessary below it; a single long arc to \(p\) cannot carry both semantics. ([Babar et al., TACAS 2019, algorithm 1 and figure 3](https://par.nsf.gov/servlets/purl/10128966))

R-transparent deletes or redirects a unanimous fragment, R-section modifies residues, and R-share reuses content already present. None of these rules constructs \(q_{H0}\) or \(q_{L0}\). \(\operatorname{Compat}\) may forbid an incorrect deletion but does not create the missing nodes. The extension must therefore allow rewriting with node creation and incoming arc context, then prove termination, confluence, and canonicity in the new framework. The prototype of the edge-specified reduction binary decision diagram (`esrbdd__babar2019`) family must contain this exact case as a positive creation test and as a negative test against direct deletion of \(q\).

#### 4.4.2 tagged binary decision diagram (`tbdd__vandijk2017`): a redundant node must sometimes be created

Tagged binary decision diagrams (`tbdd__vandijk2017`) combine the reductions of the binary decision diagram (`bdd__reference_to_be_verified`) and zero-suppressed binary decision diagram (`zdd__reference_to_be_verified`; provisional source alias `zbdd__reference_to_be_verified`) families. A label on each arc indicates where the interpretation of skipped variables changes. When the nodes eliminated by the two rules alternate, a marker node must be preserved or created. ([van Dijk et al., FMCAD 2017](https://www.cda.cit.tum.de/files/eda/2017_fmcad_tagged_bdds.pdf))

Let \(x_2=\operatorname{next}(x_1)\) and let \(L\) be a non-complemented, non-zero edge to a reduced subdiagram compatible with the order, with \(\operatorname{tag}(L)=x_3\neq x_2\). Consider \(\operatorname{FoaNode}(x_1,L,0,x_2)\). Lines 2 and 3 do not apply. Since \(H=0\) and \(\operatorname{tag}(L)\neq x_2\), line 6 executes \(\operatorname{find-or-insert}(\{x_2,L,L\})\). If this node is absent, it therefore creates a marker at \(x_2\) whose two children are identical, both equal to \(L\). ([van Dijk et al., FMCAD 2017, algorithm 1](https://www.cda.cit.tum.de/files/eda/2017_fmcad_tagged_bdds.pdf))

This marker is precisely a pattern that R-transparent would seek to delete if it judged it compatible. \(\operatorname{Compat}\) can protect the marker, but no R rule inserts it. R-share only reuses it if it already exists. A bottom-up construction carrying tags and the variable domain is required, followed by a proof that preserved markers are exactly those required by the canonical form. This case also refutes the idea that deleting more nodes would always suffice to obtain the canonical form.

#### 4.4.3 chain-reduced ordered binary decision diagram (`cbdd__bryant2018`): a pair of nodes becomes an interval node

The notation \(\langle t:b\rightarrow g,f\rangle\) denotes a node whose descriptor covers levels \(t\) to \(b\), with a high arc to \(g\) and a low arc to \(f\). Compression of the chain-reduced ordered binary decision diagram (`cbdd__bryant2018`) family replaces a pair forming an OR chain with a single node of this type. ([Bryant, Chain Reduction for Binary and Zero-Suppressed Decision Diagrams](https://www.cs.cmu.edu/~bryant/pubdir/jar20.pdf))

Take \(t=1\), \(m=2\), and \(b=3\), with

$$
u=\langle1:2\rightarrow g,v\rangle,\qquad v=\langle3:3\rightarrow g,f\rangle,
$$

and suppose \(g\neq v\) and \(g\neq f\). The rule of the chain-reduced ordered binary decision diagram (`cbdd__bryant2018`) family replaces these two nodes with

$$
w=\langle1:3\rightarrow g,f\rangle.
$$

Neither \(u\) nor \(v\) has both arcs to the same successor, so R-transparent applies to neither. Above all, \(w\) and its interval descriptor \(1:3\) are absent from the initial fragment. R-share cannot create it, and R-section does not transform a variable descriptor into an interval. An explicitly multi-node rewrite, a descriptor type \(t:b\), and a proof that the reconstructed chain is semantically identical are required. ([Bryant, TACAS 2018, reduction rule](https://www.cs.cmu.edu/~bryant/pubdir/tacas18.pdf))

#### 4.4.4 chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`): local deletion does not reconstruct the chain

The rule of the chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`) family concerns DON’T-CARE chains. With the same levels, take

$$
u=\langle1:2\rightarrow v,v\rangle,\qquad v=\langle3:3\rightarrow g,f\rangle.
$$

It replaces this pair with \(w=\langle1:3\rightarrow g,f\rangle\). ([Bryant, TACAS 2018, reduction rule](https://www.cs.cmu.edu/~bryant/pubdir/tacas18.pdf))

Here, \(u\) does have both arcs to \(v\). But deleting \(u\) alone leaves \(v\) and never produces \(w\). Moreover, in a zero-suppressed binary decision diagram (`zdd__reference_to_be_verified`), skipped levels have zero-chain semantics; \(\operatorname{Compat}\) must therefore preserve this semantics, and successor unanimity is not sufficient to justify deletion. Even if this deletion were allowed, the result would not be the chain-reduced form. The same fragment and interval extension as for chain-reduced ordered binary decision diagrams (`cbdd__bryant2018`) is required, with a rule specific to DON’T-CARE chains and a proof of reconstructibility.

#### 4.4.5 sentential decision diagram (`sdd__darwiche2011`): constructive compression

A sentential decision diagram (`sdd__darwiche2011`) respects a vtree. A decomposition node is a set of elements \((p_i,s_i)\), with a prime \(p_i\) and a sub \(s_i\). Its semantics is

$$
\bigvee_i (p_i\land s_i).
$$

Each element therefore carries two subdiagrams, whereas a framework arc carries only one stored successor \(n_i\). ([Darwiche, IJCAI 2011](https://www.ijcai.org/Proceedings/11/Papers/143.pdf))

Decisive example, with \(A\) and \(B\) ranging over disjoint variables. The decompositions \(\{(\top,B)\}\) and \(\{(A,B),(\neg A,B)\}\) are two partitions of \(f=B\) on \(A\), because

$$
(A\land B)\lor(\neg A\land B)\equiv B.
$$

The first is compressed, while the second is not. Compression replaces the two elements with \((A\lor\neg A,B)=(\top,B)\). Pruning then replaces \(\{(\top,B)\}\) with \(B\). ([Darwiche, definitions 1 and 8](https://www.ijcai.org/Proceedings/11/Papers/143.pdf))

The decisive point is twofold. Paired prime/sub successors must first be represented, then a new prime \(A\lor\neg A\) must be constructed. R-share only merges identical stored contents and does not construct this disjunction. R-section factors terms, not a disjunction of two successors, and R-transparent does not compute \(A\lor\neg A\). A prime/sub or AND/OR structure must be added, the vtree must be carried in the context, and a constructive Apply/compression operation must be added, with proofs of reconstructibility and canonicity.

#### 4.4.6 probabilistic sentential decision diagram (`psdd__kisa2014`): probabilistic structure, contexts, and correction on compression

A decision node of the probabilistic sentential decision diagram (`psdd__kisa2014`) family is written \((p_1,s_1,\theta_1),\ldots,(p_k,s_k,\theta_k)\) and is normalized for a vtree node. The parameters satisfy \(\sum_i\theta_i=1\) and \(\theta_i=0\) if and only if \(s_i=\bot\). For a terminal \(\top\), the parameter satisfies \(0<\theta<1\). For a decision node, the distribution is defined by \(\Pr_n(xy)=\Pr_{p_i}(x)\Pr_{s_i}(y)\theta_i\) when \(x\models p_i\). ([Kisa et al., definitions 1 and 2](https://cdn.aaai.org/ocs/8005/8005-36908-1-PB.pdf))

Example. On a root separating \(X\) and \(Y\), take two elements \((X,s_1,0{,}3)\) and \((\neg X,s_2,0{,}7)\), with \(s_1,s_2\neq\bot\). The structure does not reduce to an arc to a successor: the prime/sub pair and the weight must be preserved. In another two-branch node where \(s_2=\bot\), the constraints impose \(\theta_2=0\) and therefore \(\theta_1=1\). R-absorb, defined as deletion toward \(D^{def}\), is not sufficient to impose this normalization. R-share does not verify probabilistic invariants on its own.

Contexts also make the semantics non-local. In the article's example, three decision nodes normalized for the same vtree node \(v=5\) have contexts \(\neg L\land K\), \(L\), and \(\neg L\land\neg K\). For a realizable context \(\gamma_n\), \(\Pr_n(.)=\Pr_r(.|\gamma_n)\). A rewrite that ignores the path, or sharing that does not preserve the context, can therefore change the root distribution. ([Kisa et al., definition 3 and theorem 4](https://cdn.aaai.org/ocs/8005/8005-36908-1-PB.pdf))

Correction integrated into the framework: an earlier evaluation attributed the constructive obstruction of sentential decision diagrams (`sdd__darwiche2011`) to probabilistic sentential decision diagrams (`psdd__kisa2014`) for their canonical compression. This claim was incorrect. Theorem 10 of Kisa et al. states that a probabilistic XY partition is compressed if and only if its subdistributions are distinct, not only if their logical bases are. The sentential decision diagram (`sdd__darwiche2011`) underlying a compressed probabilistic sentential decision diagram (`psdd__kisa2014`) may therefore be uncompressed. Corollary 4 states the uniqueness of a compressed probabilistic sentential decision diagram (`psdd__kisa2014`) for each distribution and vtree, modulo prime distributions without effect when \(\theta_i=0\). Reading this primary source is what motivates the verdict change on this precise point. ([Kisa et al., theorem 10 and corollary 4](https://cdn.aaai.org/ocs/8005/8005-36908-1-PB.pdf))

Let \(s_1\) and \(s_2\) have the same logical base \(B\) but different distributions. The underlying sentential decision diagram (`sdd__darwiche2011`) may then be uncompressed, while the node of the probabilistic sentential decision diagram (`psdd__kisa2014`) family is compressed because its subdistributions are distinct. A merge based only on logical equality of subs would therefore be incorrect. Distributions must be compared and parameters and contexts preserved, rather than mechanically applying the rule of sentential decision diagrams (`sdd__darwiche2011`). ([Kisa et al., theorem 10 and compression discussion](https://cdn.aaai.org/ocs/8005/8005-36908-1-PB.pdf))

Consequently, canonical compression of probabilistic sentential decision diagrams (`psdd__kisa2014`) is not declared constructive by analogy with sentential decision diagrams (`sdd__darwiche2011`). The verdict “not as it stands” concerns direct representation and the absence of proof that the R rules preserve parameters and contexts. Coverage of canonical compression of the probabilistic sentential decision diagram (`psdd__kisa2014`) family remains to be analyzed separately. Later work also distinguishes logical compression \((p_i,s),(p_j,s)\mapsto(p_i\lor p_j,s)\), which changes the distribution of the probabilistic sentential decision diagram (`psdd__kisa2014`) family, from merging identical subs, which preserves prime structure. ([Geh et al., 2021](https://proceedings.mlr.press/v161/geh21a/geh21a.pdf))

These obstructions concern the R framework, not the existence of normal forms. The primary sources establish canonicity results specific to each type under their hypotheses, notably a fixed order or a vtree. What is missing is an instantiation of the R rules that reaches these forms with reconstruction and a proof of confluence. R-share alone does not provide this demonstration. ([Babar et al.](https://par.nsf.gov/servlets/purl/10128966), [Bryant](https://www.cs.cmu.edu/~bryant/pubdir/jar20.pdf), [Darwiche](https://www.ijcai.org/Proceedings/11/Papers/143.pdf), [Kisa et al.](https://cdn.aaai.org/ocs/8005/8005-36908-1-PB.pdf))

### 4.5 Favorable extensions of the framework

#### 4.5.1 weighted decision diagram (`wdd__reference_to_be_verified`): R-section-like minimum factorization

Hooker defines canonical costs by the condition that the smallest cost of the outgoing arcs of each node be a predefined value \(\alpha_i\). To normalize, \(c_{\min}-\alpha_i\) is subtracted from all outgoing arcs and added to all incoming arcs. Subgraphs are then merged when their labels and costs match. ([Hooker, Decision Diagrams and Dynamic Programming](https://johnhooker.tepper.cmu.edu/DDandDP2.pdf))

This is a natural instantiation of R-section: the common term is moved up to the parent and residues remain on the arcs. Additive reconstruction is reversible. Two conditions remain to be proved in the general framework. Propagation must reach every parent of a shared node. It must also trigger newly possible reductions. Local determinism is not sufficient to establish these two points.

#### 4.5.2 quantum multiple-valued decision diagram (`qmd__miller2006`): a plausible but typed correspondence

A quantum multiple-valued decision diagram (`qmd__miller2006`) has a root edge weighted by a complex number and \(r^2\) weighted outgoing arcs per node. Its reduced form forbids nodes whose arcs all have the same successor and weight, imposes node uniqueness, and represents every constant submatrix by a direct arc to the terminal. Normalization extracts a common factor \(N(M)\) such that \(M=N(M)\cdot\widehat M\). ([Niemann et al., IEEE TCAD 2016](https://s2.smu.edu/~mitch/ftp_dir/pubs/tcad16.pdf)) The canonical identifier retains the founding reference of Miller and Thornton, which presents the structure as new. ([Miller and Thornton, ISMVL 2006](https://s2.smu.edu/~mitch/ftp_dir/pubs/ismvl06a.pdf))

The natural correspondence is as follows:

- root edge weight in the term moved up from the root;
- normalized weights in arc residues;
- R-transparent for entirely redundant nodes;
- R-share for vertex uniqueness;
- absorption or fixed residue for constant submatrices and zero weights.

This correspondence requires several precautions. Block labels \(00,01,10,11\) must remain distinct in keys. Using only the complex weight as a key would cause collisions between several zero arcs. The label and weight residue must therefore be encoded jointly, or this information must be distributed across channels. Zero must be handled without a multiplicative inverse. Skipped levels and implicit identities must be carried by the controller context.

For exact arithmetic and a fixed normalization scheme, coverage is therefore plausible. For a floating-point implementation with approximate equality and tolerance \(\varepsilon\), a quotient or an approximate equality must also be defined. The document's exact canonical equality does not provide it.

#### 4.5.3 binary decision diagram (`bdd__reference_to_be_verified`) and zero-suppressed binary decision diagram (`zdd__reference_to_be_verified`): simple compositions

For a binary decision diagram (`bdd__reference_to_be_verified`), R-transparent corresponds to \((k,k)\Rightarrow k\) and R-share to the merging of isomorphic subgraphs. For a zero-suppressed binary decision diagram (`zdd__reference_to_be_verified`), the pattern is \((k,0)\Rightarrow k\). The high arc toward the default 0 can be absorbed, then R-transparent can be applied to the remaining fragment carried by the low child. The context must correctly interpret skipped variables. These two rules and their canonicity under a fixed order are recalled in the primary article on tagged binary decision diagrams (`tbdd__vandijk2017`). ([van Dijk et al., FMCAD 2017](https://www.cda.cit.tum.de/files/eda/2017_fmcad_tagged_bdds.pdf))

The framework can cover these two families through rule composition under explicit conventions, subject to the proofs in section 4.1. This potential coverage does not remove the constructive obstructions of the previous sections.

### 4.6 Extensions required before any universal claim

The following extensions are entry criteria for the coverage matrix. Their absence must be marked “not covered”, never compensated by an arbitrary encoding in \(\operatorname{Fix}\).

1. Define terminals, node sorts, and possible AND/OR nodes.
2. Forbid trivial encodings that hide a complete graph in \(\operatorname{Fix}\), or explicitly acknowledge that coverage becomes only encoding expressiveness.
3. Type arc payloads and their relationship with keys. Verify uniqueness after each R-section-v.
4. Add node construction if the edge-specified reduction binary decision diagram (`esrbdd__babar2019`) and tagged binary decision diagram (`tbdd__vandijk2017`) families are to be covered.
5. Generalize R-transparent to multi-node fragments and allow variable descriptor changes if the chain-reduced ordered binary decision diagram (`cbdd__bryant2018`) and chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`) families are to be covered.
6. Add paired-successor nodes and constructive compression if the sentential decision diagram (`sdd__darwiche2011`) family is to be covered.
7. For the probabilistic sentential decision diagram (`psdd__kisa2014`) family, type prime/sub/weight triples, carry the vtree and contexts, and prove preservation of normalization. Analyze their canonical compression separately instead of deducing it from sentential decision diagrams (`sdd__darwiche2011`).
8. Specify propagation to incoming arcs when several roots share a node.
9. Prove reconstruction for each controller and, when a canonical form is claimed, termination, normal strategy, and normal-form uniqueness. For the others, explicitly bound non-canonicity. R-share alone does not prove semantic canonicity.
10. Add an approximate equality relation for numeric diagrams that depend on it.

### 4.7 Open questions and documentary limit

The terminal representation convention remains to be fixed. Instantiations of \(\operatorname{Compat}\), \(T_q\), and \(D^{def}\) must then be proved family by family. For the probabilistic sentential decision diagram (`psdd__kisa2014`) family, it remains notably to determine whether a minimal extension can express canonical compression without changing the distribution, and to specify the treatment of prime distributions without effect when \(\theta_i=0\).

The metadata identify Alban Linard's thesis, "Sémantique paramétrable des Diagrammes de Décision : une démarche vers l’unification" (English translation: "Parameterizable semantics of Decision Diagrams: an approach toward unification"), Paris 6, defended on 29 September 2009, identifier 2009PA066655. ([theses.fr](https://www.theses.fr/2009PA066655))

The full text of this thesis could not be opened during the supplied verification, and the project library does not contain it. No unverified technical detail is therefore attributed to it. The thesis PDF remains necessary to compare its own definitions and theorems line by line with the R framework. This limit does not change the counterexamples established by the other primary sources. For the probabilistic sentential decision diagram (`psdd__kisa2014`) family, the primary source establishes the probabilistic structure and contexts, but not yet coverage of their canonical compression by the R rules.

### 4.8 Normative synthesis

The framework is broad for reconstructible local reductions and valued extensions, but it does not verify that every type of decision diagram fits into it. The defensible claim is conditional coverage, family by family, with instantiation and proof for each controller. For each family, either the necessary extensions must be specified and proved, or non-coverage or non-canonicity and its limits must be documented. Any universal claim is outside scope as things stand.

## 5. Roadmap by milestones

### M0. Executable scoping, initial catalog, reference oracle, and initial benchmarks

Prototype:

- Initialize the repository with gabarit, ADRs, the family glossary and its naming CI, semantic specification v0, structural coverage matrix, and reduction matrix.
- Fix terminal, node sort, descriptor, payload, and key conventions. Forbid encodings that hide a complete graph in \(\operatorname{Fix}\). Define for each proposed family the instantiation plan for the four properties of representation, reduction, reconstruction, and canonicity. Effective proofs are required at the family's milestone, not all in M0.
- Integrate the counterexamples of the edge-specified reduction binary decision diagram (`esrbdd__babar2019`), tagged binary decision diagram (`tbdd__vandijk2017`), chain-reduced ordered binary decision diagram (`cbdd__bryant2018`), chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`), sentential decision diagram (`sdd__darwiche2011`), and probabilistic sentential decision diagram (`psdd__kisa2014`) families into the coverage specification, with their source, oracle, and “covered”, “conditional”, or “not covered” status. Their complete implementation is not required in M0.
- Choose the kernel language. Absent a constraint, Rust is the proposed choice for the kernel, with an independent and deliberately simple reference interpreter.
- Initialize the onion-crate workspace and fix by ADR the boundaries of the kernel, families and reductions, operations, compilation, and adapters. Define the per-notion performance matrix, non-regression budgets, and pivot procedure of section 3.7.
- Create the `.gitignore` and the dedicated local directory for libsdd, Sylvan, OxiDD, and pnmc clones. Provide a script that fetches their pinned versions outside tracked sources, as well as a CI control refusing any tracked file in this directory. Local instrumentations and their patches remain in ignored clones.
- Write the WSL2 runbook: record the memory cap and available memory, headroom for the system and agent, per-job budget, sequential mode with build jobs and test threads set to one, lock against concurrent campaigns, monitoring, hard limit when available, and child process cleanup. A machine record is completed for each environment.
- Prototype a naive interpreter on explicit values and small finite domains.
- Build the v0 catalog with manifests, oracles, hand-computed cases, seeded generators, mutants, counterexamples, and imported examples when their license and format permit. Define the stratification and development, validation, and final evaluation partitions.
- Define parameterized reduction contracts, structural or semantic round-trip guarantees, static and dynamic controls, and the cost/benefit record format. Implement a toy reduction in the naive interpreter to exercise the entire measurement chain.
- Define the module conformance kit.
- Deliver the operational harness: time, memory, `ΔN`, `T_app`, `T_undo`, `ΔT_o`, `T_total`, deterministic counters, versioned inputs, pinned witnesses, raw results, and reproduction from a clean clone.
- Implement a first lisage slice limited to handles, node allocation, and the unique table. Measure creation with an absent or present node, hit/miss mixes, growth, rehash, bytes per node, allocation count, resident memory, reserved memory, and peak RSS. Compare each primitive with native equivalents in libsdd, Sylvan, and OxiDD when they exist, without turning an absence or emulation into a victory.
- Establish the initial functional comparability and configuration matrices for libsdd, Sylvan, and OxiDD, then the per-notion and per-layer performance matrix.
- Proposed choice: binary decision diagram (`bdd__reference_to_be_verified`) and hierarchical set decision diagram (`hsdd__reference_to_be_verified`) as the first two families. The third family will be chosen in M7 from the coverage matrix, among the initial candidate families algebraic decision diagram (`add__reference_to_be_verified`), multi-terminal binary decision diagram (`mtbdd__reference_to_be_verified`), and data decision diagram (`ddd__reference_to_be_verified`), or among a constructive family only if its extension is explicitly in scope.
- Proposed choice: start with reachability, dead states, and dead transitions to obtain a common denominator with pnmc; CTL comes later with an appropriate witness. ([pnmc](https://github.com/ahamez/pnmc/blob/5409057d26d4d2a97cfefdd1bd09ffe6d5a64d57/README.md))

Validation:

- Finite hand-computed examples compared with the interpreter.
- Automated audit of catalog coverage and oracle and manifest validity. Every coverage hole has an explicit issue.
- Structural matrix audit: every proposed family has a plan for its four properties and an explicit status, every counterexample has an oracle, and every node creation, multi-node fragment, paired successor, or context extension has an issue and a milestone. Effective proofs are controlled at each family's milestone.
- Naming convention audit: identifier uniqueness, presence of the full name and identifier in prose, absence of a family acronym alone in code, documented aliases, and verified founding or normative status for each reference.
- On the toy reduction: positive and negative tests, round trip according to the declared guarantee, static rejection or dynamic fallback with an invalid parameter function, and verification of every measurement record field.
- Dry run of the conformance kit against the naive interpreter.
- Initial campaign with the lisage allocation slice, naive interpreter, libsdd, Sylvan, and OxiDD, before any lisage optimization. Every comparable primitive has a time and memory result; every absence of an equivalent or observation limit is made explicit.
- Verify from a clean lisage clone that witnesses are fetched into the ignored directory and that none of their files appears in `git ls-files`. Any result depending on a local patch that is not replayable from a clean clone with only versioned artifacts is marked exploratory.
- Harness validation by mutation: a deliberately false semantic output must invalidate the campaign, an incomplete configuration or example manifest must be rejected, an altered node counter must be detected, and a deliberately modified result must be detected by cross-checking.
- Test the WSL2 safeguards with a disposable job and an artificially low cap: refusal or clean stop before OOM, no orphan process, and impossibility of launching a second campaign during the first.
- G0 review of the selected lisage name, scope, package and domain, structural coverage matrix and its counterexamples, families, application, catalog, reversibility protocol, onion-crate architecture, harness, ignored local clone policy, bounded-memory WSL2 runbook, three witnesses, per-notion performance matrix, budgets, and two initial benchmark matrices.

Exit criterion:

Every M1 issue has a semantic identifier, acceptance tests, a reproducible command, and a relevant benchmark. The WSL2 runbook, sequential mode, and memory safeguards are tested on a machine record. The harness works from a clean clone without any tracked third-party source code, deposits raw results, and produces a complete cost/benefit record for the toy reduction. The catalog covers the dimensions required for M1 or records every gap with its complementary issue. The matrices cover libsdd, Sylvan, and OxiDD, all notions planned for M0 and M1, and all operations planned for M1. The lisage allocation slice has time and memory measurements on comparable primitives. Every confirmed deficit has an issue, an ADR, and prototypes; M0 does not close this scope until the deficit is corrected or the scope and promise are reduced. No provisional identifier may be frozen in the public API until the full name and founding reference have been verified; every open case has an issue in M0. No family is declared structurally covered without a nontrivial representation, an expressible reduction, reconstruction, and a documented canonicity status. No performance claim is admitted without functional comparability and a documented measured configuration.

### M1. Minimal semantic kernel on the binary decision diagram (`bdd__reference_to_be_verified`) family and first measured reductions

Prototype:

- Node pool, stable handles, terminals, unique table, and controller fingerprint. Crate boundaries are instrumented, and static specialization of the binary decision diagram (`bdd__reference_to_be_verified`) family path is used to isolate generic dispatch overhead.
- Minimal controller of the binary decision diagram (`bdd__reference_to_be_verified`) family and the Boolean operations required to construct small diagrams.
- Instantiation of the ordered binary decision diagram (`obdd__reference_to_be_verified`) and reduced ordered binary decision diagram (`robdc__reference_to_be_verified`) families with a fixed order, terminal convention, R-transparent for \((k,k)\Rightarrow k\), R-share for isomorphic subgraphs, and a normal strategy. The complement enters the residue and key if complemented arcs are claimed.
- First reductions of the binary decision diagram (`bdd__reference_to_be_verified`) family with an unreduced reference, a descriptor of their parameter functions, an inverse or witness when reversibility is promised, and the planned static or dynamic controls.
- Operation descriptor with reads, writes, dependencies, effects, accepted reduced form, required materializations, and cache policy.
- For every applicable reduction × operation pair, an adapted path or generic fallback explicitly defined and measurable.
- Computed cache whose key includes operation, controller, operands, reduction version, and the version of every parameter function.
- v0 trace of applications, undoings, reversibility checks, materializations, and fallbacks, with minimal replay.
- Microbenchmarks of construction and every operation from their first version, with raw results and deposited cost/benefit records. Every notion is measured at its crate boundary, in generic and specialized versions, then compared with Sylvan and OxiDD on common native features and with libsdd when an exactly equivalent feature exists.

Validation:

- Differential tests against truth tables and the naive interpreter on small random formulas.
- The same function constructed through several paths: the same handle when canonicity is promised.
- Proof of termination, confluence or normal strategy, normal-form uniqueness, and sharing correctness in all contexts of the binary decision diagram (`bdd__reference_to_be_verified`) family. Rule pair tests and counterexamples accompany this proof; R-share alone does not replace it.
- Positive, negative, and mutation tests for every reduction applicable to the binary decision diagram (`bdd__reference_to_be_verified`) family.
- Structural or semantic round trips according to the contract, static rejection or dynamic fallback for invalid functions, and interaction tests when several functions parameterize the same reduction.
- Measurements of `ΔN`, `T_app`, `T_undo`, `ΔT_o`, and `T_total` on the binary decision diagram (`bdd__reference_to_be_verified`) subcatalog, comparing adapted, generic, and reference paths with cold and warm caches.
- Cache poisoning and invalidation tests after mutation, a new reduction version, or a parameter function change.
- Cross-checking with Sylvan and OxiDD on the same native functions of the binary decision diagram (`bdd__reference_to_be_verified`) family, and with libsdd only if an exactly equivalent feature is available in the pinned version.
- First per-notion performance comparison on exactly common native features, using the best measured configuration in each library's grid. Allocation, unique table, handles, caches, construction, and operations have distinct time and memory results. Every confirmed deficit feeds an ADR and prototypes according to section 3.7.

Exit criterion:

The binary decision diagram (`bdd__reference_to_be_verified`) family module passes the entire conformance kit. Its structural coverage row documents the four properties, and its reduction matrix and reduction × operation matrix are complete for this scope. Every reduction has a measurement record on applicable example classes. An optional reduction enabled by default has a reproducible net benefit on a predefined workload; otherwise it remains optional and disabled by default. A reduction required for correctness, reconstruction, or canonicity remains normative with its cost documented. A first clean report against comparable witnesses is deposited with its two matrices and the per-notion performance matrix. Generic dispatch overhead is quantified separately. No comparable notion is declared performant while lisage is beaten on it. Every deficit requires an ADR and prototypes; if none restores competitiveness, the scope or promise is reduced. The G1 package consolidates the real interfaces, catalogs, reversibility proofs, cost/benefit records, and these results for an after-the-fact presentation that does not block M2.

### M2. Operations adapted to reductions and genericity with the hierarchical set decision diagram (`hsdd__reference_to_be_verified`) family

Prototype:

- Complete the operation descriptor: propagation, persistent state between visits, write merging, errors, memoization, and termination.
- Implement lookup, map/filter, fold, and exists or their equivalents in the retained model.
- Add paths adapted to reduced forms, explicit partial or total materializations, and generic fallbacks. Propagate reduction metadata in descriptors, caches, and traces.
- Specify propagation to incoming arcs when a node is shared by several parents or roots. The mechanism must reach every parent, preserve contexts, and retrigger newly applicable reductions, notably for the weighted decision diagram (`wdd__reference_to_be_verified`), edge-valued binary decision diagram (`evbdd__reference_to_be_verified`), and probabilistic sentential decision diagram (`psdd__kisa2014`) families.
- Install a controller of the hierarchical set decision diagram (`hsdd__reference_to_be_verified`) family and its applicable reductions through the public module API, without modifying the kernel and with the same reversibility contracts.
- Reuse exactly the same conformance kit as for the binary decision diagram (`bdd__reference_to_be_verified`) family and extend the catalog with forms specific to the hierarchical set decision diagram (`hsdd__reference_to_be_verified`) family.

Validation:

- Differential tests of the binary decision diagram (`bdd__reference_to_be_verified`) and hierarchical set decision diagram (`hsdd__reference_to_be_verified`) families against the same interpreter on their common domain.
- Applicable algebraic laws: idempotence, commutativity, absorption, and fold behavior.
- Test of a node shared by at least two parents and two root contexts: propagation reaches every incoming arc, retriggers the necessary rules, preserves the semantics of each root, and invalidates the relevant caches.
- For every applicable reduction × operation pair: equality of results between reference, adapted path, and fallback; separate measurement of their times and any materialization; correct reconstruction of elided nodes when materialization is planned.
- Test of an operation requiring state between visits. If the read/write descriptor is insufficient, record the failure, evolve the descriptor, and present the new version in the next interface package.
- Invalidation tests when a reduction or parameter function changes, and verification that no materialization remains silent.
- Explicit audit of every kernel change: a necessary fork invalidates the genericity proof of the current interface.
- Comparison of the hierarchical set decision diagram (`hsdd__reference_to_be_verified`) family with libsdd as soon as operations are available, limited to their exactly common native features and using their best measured configurations. Times and memories are published per notion, then end to end. Sylvan and OxiDD are added on their possibly common features, without extrapolating a comparison of the hierarchical set decision diagram (`hsdd__reference_to_be_verified`) family to a family they do not support in the pinned version. ([libsdd](https://github.com/ahamez/libsdd/blob/5c3deb43523d062929f169c3d7a301240f0fb811/README.md))

Exit criterion:

Two families pass the same kit through the same public extension point and each has a structural coverage row, initial results against a witness, a per-notion performance matrix, and cost/benefit records for its reductions. Every confirmed deficit against libsdd, Sylvan, or OxiDD on a comparable notion has an issue, an ADR, and prototypes; it must be corrected or lead to an explicit reduction of scope or promise before M2 is closed on this scope. Propagation to incoming arcs and shared contexts is proved when claimed. Adapted operations and their fallbacks are measured, without silent materialization. Operation model limits are documented with counterexamples, not hidden by specific code.
### M3. Memory optimization, reductions, and operations guided by early measurements

Prototype:

- Use the harness, cost/benefit records, and results already produced in M0, M1, and M2 to profile arenas, tables, allocations, memory reclamation, compaction, and memory limits.
- For every notion where lisage is not the best measured, prototype at least two candidate architecture changes: handle and node representation, allocation, unique table, memory reclamation, caches, dispatch, or operation algorithms. Retain measurements of the generic and specialized versions.
- Retain, revise, make optional, or disable each optional reduction according to `ΔN`, `T_app`, `T_undo`, `ΔT_o`, witness memory, and `T_total`. Measure separately reductions required for correctness or canonicity without disabling them solely because of their cost. Prioritize optimization of adapted operations that dominate these measurements.
- Implement only optimizations corresponding to a measured bottleneck, with deterministic counters on nodes, arcs, allocations, bytes per structure, tables, and hits/misses.
- Extend the catalog according to poorly covered layers and configuration grids, separating selection workloads from final workloads.
- Allocate memory among nodes, unique table, computed caches, reversibility metadata, allocator, and application, distinguishing peak RSS from resident memory.

Validation:

- A/B comparison of every optimization and every reduction with the complete semantic suite and the same workloads as before optimization. The comparison includes nodes, memory, application, undoing, adapted operations and fallbacks, and total end-to-end time.
- Comparisons of the binary decision diagram (`bdd__reference_to_be_verified`) and hierarchical set decision diagram (`hsdd__reference_to_be_verified`) families extended to libsdd, Sylvan, and OxiDD according to their exactly common native features and best measured configurations. Every notion has its time and memory ratios; end-to-end results do not mask a local deficit.
- The same input and cross-check value for all witnesses; any divergence invalidates the campaign.
- Selection of configurations, enabled optional reductions, and their parameters on validation workloads, then evaluation on final workloads held out with the repetitions planned by the protocol; configuration search cost reported separately.
- Recorded thread count, repetitions, median, and min/max. Time comparisons use ratios within the same campaign and machine, without comparing absolute times across machines; hardware fingerprint and reproduction commands are deposited. ([lisage protocol](https://github.com/saucisson/lisage/blob/a5ee36bde82d06b1f1b105cf200ecc8f1129ec3a/docs/bench-confrontation-witnesses-and-measures.md))
- Reproduction from a clean clone by the experimental review pass.

Exit criterion:

Every retained optimization has a reproducible gain, a cost, and documented absence of semantic regression. For every comparable notion, the report states whether lisage is better, equal within noise, or beaten in time and memory. Every deficit persisting after M3 has an ADR comparing at least two prototyped architectures and must be corrected before M3 is closed on this scope; otherwise, the performance promise or scope is reduced. Every optional reduction enabled by default has a net benefit on at least one declared workload class, and its regressions on other classes are documented; otherwise it is optional or removed. A reduction required for correctness, reconstruction, or canonicity is not removed solely because of its cost: it remains normative and its overhead is documented. Conclusions are confirmed on final workloads. The report identifies real bottlenecks: nodes, node creation, rewritten fragments, unique table, computed cache, reversibility checks, propagation, allocator, operation, or application. Speculative optimizations such as shadow planes are launched only if early measurements justify them.

### M4. Saturation and first vertical application

Prototype:

- Symbolic reachability, static policy, then automatic saturation policy.
- Level memory if necessary, fixed-point detection, handling of non-local events, and typed rejection of cases outside guarantees.
- Application to the common properties selected with pnmc: reachable space, dead states, and dead transitions.
- Add real networks of varied sizes and topologies to the catalog, with their saturation workloads, applicable reductions, and adapted operations or their fallbacks.
- Trace fixed-point rounds, boundaries, frozen levels, rule triggers, and reduction applications or undoings.

Validation:

- Explicit state enumeration on small networks and comparison of cardinalities and properties.
- Cross-checking with pnmc on exactly common features, then performance comparison with the best measured configuration of pnmc in the documented grid.
- Automatic saturation compared with naive saturation and the static policy on the same corpus.
- Saturation with and without each applicable reduction, then with adapted operation and generic fallback: measurements of `ΔN`, `T_app`, `T_undo`, `ΔT_o`, and `T_total`, including the cost up to the fixed point.
- Specific tests of non-local events against an explicit reference product.
- Proof or termination condition on a bounded domain; maximum delay and explicit diagnostic outside this domain.
- Repeated executions to verify determinism of results and traces.

Exit criterion:

A complete application produces correct results and an honest comparison with pnmc/libsdd. The catalog contains application cases, and reduction records are updated with saturation measurements. If the automatic policy or an optional reduction provides no measured benefit, it remains behind an option disabled by default and is not presented as an achievement. A reduction required for canonicity remains enabled with its cost documented.

### M5. Compilation chain: controllers, transformations, and language

Prototype:

- Domain IR and low-level IR, explicit conversions, orders, alignments, and encodings.
- Transformation of a domain controller into a low-level controller with source mappings.
- Explicit IR extensions for node creation, multi-node rewrites, interval descriptors, paired or AND/OR successors, typed payloads, and order, vtree, tag, weight, probability, and incoming arc contexts. A family requiring a construction absent from the IR is rejected as not covered, never opaquely encoded in \(\operatorname{Fix}\).
- Simple analytical cost model fed by measurement records and a planner limited to a few measurable choices among optional reductions: apply a reduction or not, choose an adapted operation path, partial materialization, or complete undoing. Rules required for correctness, reconstruction, or canonicity are constraints, not options the planner may remove.
- Minimal textual language for types, controllers, operation descriptors, annotations, and queries.
- Machine distinction between mandatory semantic annotations and optimization hints.

Validation:

- Semantic equivalence before/after every transformation on the conformance corpus.
- Replay of the section 4.4 counterexamples for every claimed extension: creation of \(q_{H0}\) and \(q_{L0}\) for the edge-specified reduction binary decision diagram (`esrbdd__babar2019`) family, marker of the tagged binary decision diagram (`tbdd__vandijk2017`) family, pair to interval for the chain-reduced ordered binary decision diagram (`cbdd__bryant2018`) and chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`) families, prime/sub and new prime for the sentential decision diagram (`sdd__darwiche2011`) family. For the probabilistic sentential decision diagram (`psdd__kisa2014`) family, tests separately cover triples, normalization, contexts, distributions, and the case \(\theta_i=0\). An absent extension must produce a typed “not covered” rejection.
- Conversion round trips when the IR permits them, with measured cost and a distinction between semantic reconstruction and restitution of the exact structure.
- Comparison of the planner with a fixed order, systematic conversion, and concrete computation.
- Cost predictions compared with measurements for construction, `T_app`, `T_undo`, each operation, and `T_total`; the error is published instead of being hidden.
- Every transformation or annotation with a performance impact is evaluated by a reproducible A/B against the previous version and, when the feature is exactly comparable, against every relevant witness among libsdd, Sylvan, and OxiDD in its best measured configuration. Compilation time and memory, dispatch, and execution time are reported separately.
- Compilation followed by execution compared with the language's reference interpreter.
- Negative typing tests and annotation mutation tests: a false annotation must be rejected or disable the relevant optimization.
- Materializations and fallbacks must be explicit and traced, never silent.

Exit criterion:

The G2 package presents in a single review the IR, transformations, language, structural extensions or their explicit non-coverage, coverage matrix, reduction × operation matrix, and its errors. A new operation or family defined in the language passes the conformance kit without kernel modification and without opaque encoding. If the planner or adapted paths never outperform the fixed baselines, the relevant automation is postponed and conversions or operations remain manual and measured.

### M6. Debugging, replay, visualization, and layered-data

Prototype:

- Versioned trace schema, stable identifiers, operation scopes, reduction justifications, parameter function identities and versions, order, vtree, tag, weight, and probability contexts, incoming arcs, reversibility checks, node creations, fragment rewrites, applications, undoings, materializations, fallbacks, and memory/cache views.
- Deterministic replay, temporal cursor, pause/step, and source → controllers → physical nodes mapping.
- Visualization with abstraction of large diagrams, visible truncations, and SVG export.
- Optional layered-data adapter behind the trace interface.

Validation:

- Two identical executions produce byte-for-byte identical traces when determinism is promised.
- The replayed state matches the real state at sampled events.
- Observer enabled or disabled: identical semantic results and measured overhead.
- A seeded semantic bug is diagnosed solely from the trace and replay.
- An injected dynamic control failure is replayed with the same refusal or cancellation, the same fallback, and the same events.
- Load test on a large trace with a latency goal fixed before implementation.
- layered-data round trip without semantic recomputation in the visualizer.

Exit criterion:

The G3 package presents the interfaces, real views, and scale limits. The layered-data adapter can be disabled without losing the canonical trace or debugging.

### M7. CTL, third family, and hardening

Prototype:

- An explicitly enumerated CTL fragment, with semantics on finite Kripke structures, preimages, and fixed points.
- Witnesses or counterexamples if they are part of the accepted target.
- A third family chosen from the coverage matrix to test another dimension: algebraic decision diagram (`add__reference_to_be_verified`) or multi-terminal binary decision diagram (`mtbdd__reference_to_be_verified`) for the codomain and semi-rings; data decision diagram (`ddd__reference_to_be_verified`) for open domains and assumed non-canonicity; or a constructive family among the edge-specified reduction binary decision diagram (`esrbdd__babar2019`), tagged binary decision diagram (`tbdd__vandijk2017`), chain-reduced ordered binary decision diagram (`cbdd__bryant2018`), chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`), sentential decision diagram (`sdd__darwiche2011`), and probabilistic sentential decision diagram (`psdd__kisa2014`) families, only if its extension is explicitly in scope. This choice remains proposed and must be justified by a precise obstruction, not by witness availability alone.
- For every claimed numeric or probabilistic family: exact or approximate equality, zero treatment, normalization, and contexts. For the probabilistic sentential decision diagram (`psdd__kisa2014`) family: prime/sub/weight triples, vtree, invariants \(\sum_i\theta_i=1\), the case \(\theta_i=0\), and separate analysis of canonical compression.
- Extension of the catalog, reversibility contracts, structural coverage matrix, reduction × operation matrices, and cost/benefit records to CTL and this third family.
- Serialization, public API versioning, and reproduction documentation.
- Multicore is only a later extension conditioned on previous results.

Validation:

- Independent explicit verification on small random Kripke structures.
- Tests of every CTL operator, negations, and fixed points; replay of counterexamples when produced.
- Comparison with an appropriate CTL witness, not with pnmc on a feature it does not announce.
- Third family installed through the public API and submitted to the same conformance kit, without a kernel fork.
- Proof of representation, reduction, and reconstruction properties for the third family, with its coverage case, applicable structural counterexamples, and contexts. Canonicity is proved if claimed; otherwise non-canonicity and the absence of promised uniqueness are explicit. For the probabilistic sentential decision diagram (`psdd__kisa2014`) family, canonical compression is analyzed from distributions and parameters, never mechanically deduced from sentential decision diagrams (`sdd__darwiche2011`).
- For the third family, comparison with a witness whose native feature is exactly equivalent, in its best measured configuration; otherwise, explicit recording of the inability to compare.
- For CTL and the third family: positive, negative, mutation, and reversibility tests of every applicable reduction, then measurements of `ΔN`, `T_app`, `T_undo`, `ΔT_o`, and `T_total` on the new catalog strata and final workloads.
- If multicore is attempted: equivalence between single-thread and multithread executions, concurrency tests, repeated determinism, and scaling measurement separate from correctness.

Exit criterion:

The project has a reproducible candidate version, correctness and genericity proofs, an up-to-date structural coverage matrix, a stratified catalog, a cost/benefit record and a reversibility proof or explicit limit for each reduction, honest measurements on final workloads, a per-notion performance matrix against comparable witnesses, and an explicit list of limits. The candidate version is not declared performant while a mandatory notion remains beaten without measured correction; a documented pivot retains the “performance not validated” status. A time/memory trade-off is never presented as a victory on both axes. Every family requiring an ad hoc extension is recorded as a counterexample to framework universality. No universality is claimed from R-share, local determinism, or an arbitrary encoding in \(\operatorname{Fix}\).

## 6. Pivot or stop criteria

Negative results must modify the roadmap instead of being silently absorbed:

- The read/write descriptor cannot express a required operation without ad hoc state: revise the operation model before M2.
- The second family requires a kernel fork: the genericity interface is falsified in its current version.
- A family requires node creation, a multi-node rewrite, paired successors, or contexts absent from the framework: add an explicit extension and its proofs, or mark the family not covered. An arbitrary encoding in \(\operatorname{Fix}\) is not an acceptable outcome.
- Local determinism, key uniqueness, or R-share is presented as sufficient proof of canonicity: block the claim until termination, confluence or normal strategy, uniqueness, and sharing correctness in all contexts, or until explicitly documented non-canonicity.
- Canonical compression of probabilistic sentential decision diagrams (`psdd__kisa2014`) is deduced from that of sentential decision diagrams (`sdd__darwiche2011`): block this claim and analyze distributions, parameters, vtree, contexts, and the case \(\theta_i=0\) separately.
- Reductions are not confluent or destroy promised canonicity: add constraints to the controller or abandon this promise.
- Promised reversibility can be neither proved statically nor controlled dynamically with a safe fallback: require an explicit inverse or witness, restrict the domain, or remove this guarantee and forbid undoing.
- For an optional reduction, the node gain does not compensate `T_app`, `T_undo`, and operation losses on targeted workloads: disable the reduction by default, adapt the operations, or abandon it. For a reduction required by canonicity, document the overhead and revise the cost model without deleting the rule.
- Benefits measured in development are not confirmed on final workloads: revise the catalog, preconditions, and cost model before any generalization.
- Lisage is beaten in time or memory on an exactly comparable notion: open an issue, remove the relevant claim, and compare at least two prototyped architecture choices in an ADR. Do not change witnesses, widen tolerance after the fact, or hide adapter cost to preserve the result.
- Lisage wins on one axis and loses on the other: declare no global winner. Document the trade-off by workload class and retain both configurations if their benefits are reproducible.
- Generic overhead remains unacceptable after optimization: compile specializations per family while preserving the same semantics, then measure every notion and end to end again.
- An OOM, budget exceedance, or excessive memory pressure under WSL2 requires stopping workloads, cleaning up processes, returning to serial mode, reducing workers and workload sizes, and then reevaluating the machine budget. Compensating by weakening tests or increasing parallelism is forbidden. If the same memory cap cannot be applied to witnesses, the global comparison is inconclusive.
- Automatic saturation does not reach its fixed point in targeted cases or does not improve on the static policy: retain an explicit policy and reduce the automatic scope.
- The planner does not outperform simple baselines: remove automation from scope and keep measured manual conversions.
- layered-data cannot represent the trace without recomputation: keep the versioned trace as the canonical source and the adapter as an option.

## 7. First work package for Vibe Code

Startup can be split into nine autonomous issues:

1. Scoping ADR: selected lisage name, package and domain choice after verification of their availability, conditional scope and non-universality, non-goals, proposed families, common application, kernel language, onion-crate decomposition, per-notion performance matrix, best measured time and memory goal, and pivot procedure in case of deficit.
2. Semantic specification v0 and family glossary, with the convention of full name followed by the canonical identifier in parentheses in prose, canonical identifiers in code, CI control of acronyms used alone and collisions, founding or normative reference status, aliases, explicit provisional identifiers, four coverage properties, terminal and context conventions, and the prohibition of opaque encodings in \(\operatorname{Fix}\).
3. Initial family and reduction catalogs, CI matrices, parameter function contracts, static and dynamic reversibility mechanism, and cost/benefit record format.
4. Varied example catalog with manifests, oracles, seeded generators, and development/validation/final partitions, including the six sourced counterexamples; naive interpreter, toy reduction, and conformance kit skeleton.
5. Versioned interface records, changelog, and usage examples, including adapted operations, fallbacks, and node creation, multi-node fragment, paired successor, and context capabilities or their typed “not covered” rejection.
6. Operational harness from M0 onward measuring signed `ΔN`, created, deleted, and rewritten nodes, `T_app`, `T_undo`, `ΔT_o`, `T_total`, and witness and context memory; lisage slice for handles, node allocation, and unique table; libsdd, Sylvan, OxiDD, and pnmc clones in a local directory excluded by `.gitignore`, with CI control of the absence of tracked third-party sources; bounded-memory WSL2 runbook, sequential mode by default, and anti-OOM safeguards; initial campaign with this slice and the naive interpreter; functional comparability, configuration, and per-notion and per-layer performance matrices.
7. gabarit amendment adding semantic and experimental review passes, coverage matrix review, interface log, and grouped after-the-fact presentations.
8. First M1 vertical slice of the binary decision diagram (`bdd__reference_to_be_verified`) family, split into small issues with acceptance criteria, fixed-order canonicity proof, reversibility tests, adapted operations, and microbenchmarks.
9. Bounded feasibility records for the edge-specified reduction binary decision diagram (`esrbdd__babar2019`), tagged binary decision diagram (`tbdd__vandijk2017`), chain-reduced ordered binary decision diagram (`cbdd__bryant2018`), chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`), sentential decision diagram (`sdd__darwiche2011`), and probabilistic sentential decision diagram (`psdd__kisa2014`) families: prototype of the obstruction if the family is retained, otherwise justification of non-coverage. Canonical compression of the probabilistic sentential decision diagram (`psdd__kisa2014`) family is a separate question.

Only G0 requires an initial scoping decision. Interfaces may then evolve without prior approval: every change is logged and presented in the next package, with its diff, evidence, and revert cost. G1 consolidates after M1 the reduction and example catalogs, coverage matrix and proofs of the binary decision diagram (`bdd__reference_to_be_verified`) family, reversibility contracts, interfaces, first cost/benefit records, and benchmarks without blocking M2. G4 performance reviews start in M0 and present per-notion rankings, deficits, ADRs, and corrective prototypes without blocking independent issues. Merges remain conditioned on CI and applicable reviews; escalations unrelated to interfaces follow the gabarit protocol.

## 8. Sources and credibility notes

The credibility notes below reproduce the integrated report. They do not constitute a new independent evaluation of the publications. The Hooker and Niemann sources cited in section 4.5 receive no note in this table. The Miller and Thornton row is marked “Not rated” because it was added for the naming convention, without a report note.


| Source                                                                                                                                                                                  | Credibility in the supplied report | Publication year |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------- | ---------------- |
| [Babar et al., Binary Decision Diagrams with Edge-Specified Reductions, TACAS 2019](https://par.nsf.gov/servlets/purl/10128966)                                                         | 5/5                                | 2019             |
| [van Dijk, Wille and Meolic, Tagged BDDs: Combining Reduction Rules from Different Decision Diagram Types, FMCAD 2017](https://www.cda.cit.tum.de/files/eda/2017_fmcad_tagged_bdds.pdf) | 5/5                                | 2017             |
| [Bryant, Chain Reduction for Binary and Zero-Suppressed Decision Diagrams, TACAS 2018](https://www.cs.cmu.edu/~bryant/pubdir/tacas18.pdf)                                               | 5/5                                | 2018             |
| [Bryant, journal version of Chain Reduction, 2020](https://www.cs.cmu.edu/~bryant/pubdir/jar20.pdf)                                                                                     | 5/5                                | 2020             |
| [Darwiche, SDD: A New Canonical Representation of Propositional Knowledge Bases, IJCAI 2011](https://www.ijcai.org/Proceedings/11/Papers/143.pdf)                                      | 5/5                                | 2011             |
| [Kisa et al., Probabilistic Sentential Decision Diagrams, KR 2014](https://cdn.aaai.org/ocs/8005/8005-36908-1-PB.pdf)                                                                   | 5/5                                | 2014             |
| [Miller and Thornton, QMDD: A Decision Diagram Structure for Reversible and Quantum Circuits, ISMVL 2006](https://s2.smu.edu/~mitch/ftp_dir/pubs/ismvl06a.pdf)                          | Not rated                          | 2006             |
| [Geh et al., Learning Probabilistic Sentential Decision Diagrams Under Logic Constraints by Sampling, 2021](https://proceedings.mlr.press/v161/geh21a/geh21a.pdf)                       | 4/5                                | 2021             |
| [Linard et al., polyDD: Towards a Framework Generalizing Decision Diagrams, ACSD 2010](https://www.lip6.fr/fabrice.kordon/pdf/2010-acsd-dd.pdf)                                         | 5/5                                | 2010             |
| [Hamez et al., Specification of Decision Diagram Operations, SUMo 2010](https://ceur-ws.org/Vol-827/33_AlexandreHamez_article.pdf)                                                      | 5/5                                | 2010             |
| [theses.fr, record for thesis 2009PA066655](https://www.theses.fr/2009PA066655)                                                                                                         | 4/5                                | 2009             |


Performance witnesses are tracked on their official repositories: [libsdd](https://github.com/ahamez/libsdd), [Sylvan](https://github.com/trolando/sylvan), and [OxiDD](https://github.com/oxidd/oxidd). Their versions, commits, options, and configurations are pinned in M0 and then at every campaign. The [Sylvan](https://trolando.github.io/sylvan/) and [OxiDD](https://docs.rs/oxidd/latest/oxidd/) documentations identify possible settings and counters; they are not lisage measurements. No superiority is inferred from project claims alone.

The articles are primary sources for the cited definitions and algorithms. The year indicates the publication year when established, not a website update. The integrated report states that passages of polyDD and some PDF sections were cross-checked against indexed extracts of the same primary source because direct extraction was truncated or unavailable. The thesis has not been read in full text.

Later publications sometimes use the term “compression” for a different structural transformation. For the canonicity of probabilistic sentential decision diagrams (`psdd__kisa2014`), the roadmap retains the explicit definition of Kisa et al. and distinguishes this compression from sub merging. This distinction is normative for future tests and must not be lost during implementations.
