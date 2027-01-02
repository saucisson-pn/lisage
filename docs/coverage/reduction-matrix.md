# Reduction matrix

Normative artifact and CI control (roadmap section 3.2, amendment
2.2.3, owner directive of 2027-01-01, ADR-0101). `make matrices-check`
validates every row: the required fields are present and non-empty,
the status comes from the controlled vocabulary, and the reduction
identifier is well-formed and unique.

A reduction in scope without proof, justification, or a measurement
record blocks CI. A disabled rule that makes no test fail reveals a
coverage hole, not a success. Non-applicability is a formal
justification recorded in the row, never a silent omission. The
dedicated reduction review (roadmap amendment 2.2.3) reads this matrix
with the structural coverage matrix, the example catalog, and the
reversibility contracts; the rows and their first cost/benefit records
are presented to the human in the G1 package (after M1, without
blocking M2).

Status vocabulary: `to-be-specified`, `implemented`, `tested`,
`traced`, `measured`, `validated`, `covered`, `conditional`,
`not-covered`, `not-applicable`. `covered` requires real evidence in
every required field; `conditional`, `not-covered`, and
`not-applicable` require a formal `Justification` field. The reduction
contract has no `Source` field: `Source` belongs to structural coverage
rows, while a `conditional` or `not-covered` reduction must carry a real
`Counterexample` oracle in addition to its justification.

The initial rows are the candidate reductions of the roadmap section
3.2 (sharing, collapse, generalized default, absorption, section,
fixing) and the ordered-instantiation rules of roadmap M1
(R-transparent, R-share); adoption in the target version is not
presumed.

## Reduction: sharing

- **Semantic condition**: to be specified in M1 - precondition and
  preserved invariant (denotation identical before and after).
- **Family or controller**: to be specified in M1 - candidate for the
  binary decision diagram (`bdd__reference_to_be_verified`) family
  first.
- **Representation**: to be specified in M1 - isomorphic subgraphs
  shared, no graph hidden in residues.
- **Reconstruction**: to be specified in M1.
- **Canonicity**: to be specified in M1 - sharing correctness in all
  contexts is part of the canonicity proof, not a substitute for it.
- **Context and propagation**: to be specified in M1 - shared roots and
  incoming arcs.
- **Implementation**: to be specified in M1.
- **Positive test**: to be specified in M1 - linked to the example
  catalog.
- **Negative test**: to be specified in M1.
- **Counterexample**: to be specified in M1.
- **Mutation**: to be specified in M1 - a test must fail when the rule
  is disabled or altered.
- **Trace**: to be specified in M1 - before/after event with parameter
  identifiers and emitted justification.
- **Parameter functions**: to be specified in M1 - signatures, domains,
  required properties, version.
- **Reversibility**: to be specified in M1 - static control, dynamic
  control, or both; failure behavior and safe fallback.
- **Operations**: to be specified in M1 - adapted paths, materialization,
  generic fallback, cache effect.
- **Measurements**: to be specified in M1 - cost/benefit record by
  example class and workload (delta-N, T_app, T_undo, delta-T_o,
  T_total).
- **Status**: to-be-specified

## Reduction: collapse

- **Semantic condition**: to be specified in M1.
- **Family or controller**: to be specified in M1 - candidate for the
  binary decision diagram (`bdd__reference_to_be_verified`) family.
- **Representation**: to be specified in M1.
- **Reconstruction**: to be specified in M1 - elided nodes recoverable
  at the promised level when materialization is planned.
- **Canonicity**: to be specified in M1.
- **Context and propagation**: to be specified in M1.
- **Implementation**: to be specified in M1.
- **Positive test**: to be specified in M1.
- **Negative test**: to be specified in M1.
- **Counterexample**: to be specified in M1.
- **Mutation**: to be specified in M1.
- **Trace**: to be specified in M1.
- **Parameter functions**: to be specified in M1.
- **Reversibility**: to be specified in M1.
- **Operations**: to be specified in M1.
- **Measurements**: to be specified in M1.
- **Status**: to-be-specified

## Reduction: generalized-default

- **Semantic condition**: to be specified in M1.
- **Family or controller**: to be specified in M1 - candidate for the
  binary decision diagram (`bdd__reference_to_be_verified`) family.
- **Representation**: to be specified in M1.
- **Reconstruction**: to be specified in M1.
- **Canonicity**: to be specified in M1.
- **Context and propagation**: to be specified in M1.
- **Implementation**: to be specified in M1.
- **Positive test**: to be specified in M1.
- **Negative test**: to be specified in M1.
- **Counterexample**: to be specified in M1.
- **Mutation**: to be specified in M1.
- **Trace**: to be specified in M1.
- **Parameter functions**: to be specified in M1.
- **Reversibility**: to be specified in M1.
- **Operations**: to be specified in M1.
- **Measurements**: to be specified in M1.
- **Status**: to-be-specified

## Reduction: absorption

- **Semantic condition**: to be specified in M1.
- **Family or controller**: to be specified in M1 - candidate for the
  binary decision diagram (`bdd__reference_to_be_verified`) family.
- **Representation**: to be specified in M1.
- **Reconstruction**: to be specified in M1.
- **Canonicity**: to be specified in M1.
- **Context and propagation**: to be specified in M1.
- **Implementation**: to be specified in M1.
- **Positive test**: to be specified in M1.
- **Negative test**: to be specified in M1.
- **Counterexample**: to be specified in M1.
- **Mutation**: to be specified in M1.
- **Trace**: to be specified in M1.
- **Parameter functions**: to be specified in M1.
- **Reversibility**: to be specified in M1.
- **Operations**: to be specified in M1.
- **Measurements**: to be specified in M1.
- **Status**: to-be-specified

## Reduction: section

- **Semantic condition**: to be specified in M1.
- **Family or controller**: to be specified in M1 - candidate for the
  binary decision diagram (`bdd__reference_to_be_verified`) family.
- **Representation**: to be specified in M1.
- **Reconstruction**: to be specified in M1.
- **Canonicity**: to be specified in M1.
- **Context and propagation**: to be specified in M1.
- **Implementation**: to be specified in M1.
- **Positive test**: to be specified in M1.
- **Negative test**: to be specified in M1.
- **Counterexample**: to be specified in M1.
- **Mutation**: to be specified in M1.
- **Trace**: to be specified in M1.
- **Parameter functions**: to be specified in M1.
- **Reversibility**: to be specified in M1.
- **Operations**: to be specified in M1.
- **Measurements**: to be specified in M1.
- **Status**: to-be-specified

## Reduction: fixing

- **Semantic condition**: to be specified in M1.
- **Family or controller**: to be specified in M1 - candidate for the
  binary decision diagram (`bdd__reference_to_be_verified`) family.
- **Representation**: to be specified in M1.
- **Reconstruction**: to be specified in M1.
- **Canonicity**: to be specified in M1.
- **Context and propagation**: to be specified in M1.
- **Implementation**: to be specified in M1.
- **Positive test**: to be specified in M1.
- **Negative test**: to be specified in M1.
- **Counterexample**: to be specified in M1.
- **Mutation**: to be specified in M1.
- **Trace**: to be specified in M1.
- **Parameter functions**: to be specified in M1.
- **Reversibility**: to be specified in M1.
- **Operations**: to be specified in M1.
- **Measurements**: to be specified in M1.
- **Status**: to-be-specified

## Reduction: r-transparent

- **Semantic condition**: to be specified in M1 - the (k,k) => k
  reduction of the ordered instantiation, denotation preserved.
- **Family or controller**: ordered binary decision diagram
  (`obdd__reference_to_be_verified`) and reduced ordered binary
  decision diagram (`robdc__reference_to_be_verified`) instantiation
  of the binary decision diagram (`bdd__reference_to_be_verified`)
  family in M1.
- **Representation**: to be specified in M1 - redundant test nodes
  eliminated explicitly.
- **Reconstruction**: to be specified in M1.
- **Canonicity**: to be proved in M1 as part of the normal-strategy
  proof; local determinism alone is not sufficient.
- **Context and propagation**: to be specified in M1 - fixed order.
- **Implementation**: to be specified in M1.
- **Positive test**: to be specified in M1.
- **Negative test**: to be specified in M1.
- **Counterexample**: to be specified in M1 - rule-pair tests.
- **Mutation**: to be specified in M1.
- **Trace**: to be specified in M1.
- **Parameter functions**: to be specified in M1.
- **Reversibility**: to be specified in M1.
- **Operations**: to be specified in M1.
- **Measurements**: to be specified in M1 - normative when required for
  canonicity, with its cost documented.
- **Status**: to-be-specified

## Reduction: r-share

- **Semantic condition**: to be specified in M1 - isomorphic subgraphs
  shared, denotation preserved.
- **Family or controller**: ordered binary decision diagram
  (`obdd__reference_to_be_verified`) and reduced ordered binary
  decision diagram (`robdc__reference_to_be_verified`) instantiation
  of the binary decision diagram (`bdd__reference_to_be_verified`)
  family in M1.
- **Representation**: to be specified in M1 - unique table and stable
  handles.
- **Reconstruction**: to be specified in M1.
- **Canonicity**: to be proved in M1 - R-share alone does not replace
  the termination, confluence or normal strategy, uniqueness, and
  sharing correctness proof in all contexts.
- **Context and propagation**: to be specified in M1 - shared roots and
  incoming arcs.
- **Implementation**: to be specified in M1.
- **Positive test**: to be specified in M1 - the same function
  constructed through several paths yields the same handle when
  canonicity is promised.
- **Negative test**: to be specified in M1.
- **Counterexample**: to be specified in M1.
- **Mutation**: to be specified in M1.
- **Trace**: to be specified in M1.
- **Parameter functions**: to be specified in M1.
- **Reversibility**: to be specified in M1.
- **Operations**: to be specified in M1 - cache keys include the
  reduction version.
- **Measurements**: to be specified in M1.
- **Status**: to-be-specified
