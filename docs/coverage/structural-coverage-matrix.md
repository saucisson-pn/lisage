# Structural coverage matrix

Normative artifact and CI control (roadmap sections 3.1 and 3.2,
amendment 2.2.3, owner directive of 2027-01-01, ADR-0101).
`make matrices-check` validates every row: the required fields are
present and non-empty, the status comes from the controlled
vocabulary, and the canonical identifier is well-formed and unique.

A family is declared structurally covered only when its row documents
representation, reduction, reconstruction, and a canonicity status. An
encoding that hides the graph in arbitrary residues does not satisfy
the requirement. In prose, every family mention pairs its full name
with its canonical identifier; code uses the canonical identifier.

Status vocabulary: `to-be-specified`, `implemented`, `tested`,
`traced`, `measured`, `validated`, `not-applicable`.

The rows and their evidence are presented to the human in the G1
package (after M1, without blocking M2); a family claimed as covered
without its four properties blocks that claim, not independent merges.

## Family: binary decision diagram (`bdd__reference_to_be_verified`)

- **Representation**: to be specified in M1 - nodes, arcs, roots,
  terminals, descriptors, and contexts explicit, no complete graph
  hidden in residues.
- **Reduction**: to be specified in M1 - ordered instantiation with a
  fixed order, terminal convention, R-transparent for (k,k) => k,
  R-share for isomorphic subgraphs, and a normal strategy.
- **Reconstruction**: to be specified in M1 - recoverable initial data
  at the promised structural or semantic level, witnesses counted in
  the cost.
- **Canonicity**: to be proved in M1 - termination, confluence or a
  normal strategy, uniqueness, and sharing correctness in all
  contexts; R-share alone is not sufficient.
- **Contexts**: to be specified in M1 - variable order and incoming
  arcs.
- **Source**: roadmap glossary; founding reference provisional (the
  Lee, Akers, Bryant 1986 question) -
  https://www.cs.cmu.edu/~bryant/pubdir/ieeetc86.pdf
- **Counterexample**: to be established in M0/M1 with the conformance
  kit and the rule-pair tests.
- **Status**: to-be-specified

## Family: ordered binary decision diagram (`obdd__reference_to_be_verified`)

- **Representation**: to be specified in M1 - the fixed-order
  instantiation of the binary decision diagram
  (`bdd__reference_to_be_verified`) family: nodes, arcs, roots,
  terminals explicit under a fixed variable order.
- **Reduction**: to be specified in M1 - R-transparent for (k,k) => k
  and R-share for isomorphic subgraphs, with a normal strategy.
- **Reconstruction**: to be specified in M1.
- **Canonicity**: to be proved in M1 for the fixed order - termination,
  confluence or normal strategy, uniqueness, and sharing correctness
  in all contexts.
- **Contexts**: to be specified in M1 - the fixed variable order.
- **Source**: roadmap glossary; founding reference provisional, to be
  established in M0 on primary sources.
- **Counterexample**: to be established in M1 with the rule-pair tests.
- **Status**: to-be-specified

## Family: reduced ordered binary decision diagram (`robdc__reference_to_be_verified`)

- **Representation**: to be specified in M1 - the reduced fixed-order
  instantiation of the binary decision diagram
  (`bdd__reference_to_be_verified`) family (identifier as written in
  the roadmap glossary).
- **Reduction**: to be specified in M1 - the full reduction set of the
  ordered instantiation, with a normal strategy.
- **Reconstruction**: to be specified in M1.
- **Canonicity**: to be proved in M1 - normal-form uniqueness and
  sharing correctness in all contexts for the fixed order.
- **Contexts**: to be specified in M1 - the fixed variable order and
  terminal convention.
- **Source**: roadmap glossary; founding reference provisional, to be
  established in M0 on primary sources.
- **Counterexample**: to be established in M1 with the rule-pair tests.
- **Status**: to-be-specified

## Family: data decision diagram (`ddd__reference_to_be_verified`)

- **Representation**: to be specified in M0 - initial-scope family per
  the owner ruling of 2027-01-01 (three families upfront, ADR-0101);
  open domains and assumed non-canonicity are the dimensions this
  family tests (roadmap M7 criteria).
- **Reduction**: to be specified in M0/M2.
- **Reconstruction**: to be specified in M0/M2.
- **Canonicity**: non-canonicity and its limits are expected to be
  explicit rather than proved away; to be established in M0/M2.
- **Contexts**: to be specified in M0 - open domains.
- **Source**: roadmap glossary; founding reference Couvreur to verify
  on primary sources in M0 before any identifier is frozen.
- **Counterexample**: to be established in M0/M2.
- **Status**: to-be-specified

## Family: hierarchical set decision diagram (`hsdd__reference_to_be_verified`)

- **Representation**: to be specified in M0 - initial-scope family per
  the owner ruling of 2027-01-01 (three families upfront, ADR-0101);
  installed through the public module API without forking the kernel
  (roadmap M2 genericity proof).
- **Reduction**: to be specified in M0/M2 with the same reversibility
  contracts as the binary decision diagram (`bdd__reference_to_be_verified`)
  family.
- **Reconstruction**: to be specified in M0/M2.
- **Canonicity**: to be established in M0/M2 - proved if claimed,
  otherwise non-canonicity and its limits explicit.
- **Contexts**: to be specified in M0 - set hierarchies and incoming
  arcs.
- **Source**: roadmap glossary; founding reference Hamez to verify on
  primary sources in M0 before any identifier is frozen
  (https://ceur-ws.org/Vol-827/33_AlexandreHamez_article.pdf cross-checks
  the name, not the founding reference).
- **Counterexample**: to be established in M0/M2.
- **Status**: to-be-specified

## Family: edge-specified reduction binary decision diagram (`esrbdd__babar2019`)

- **Representation**: not in the initial scope; bounded feasibility
  record per roadmap work package item 9 - node creation of q_H0 and
  q_L0 is the obstruction to prototype if the family is retained.
- **Reduction**: not in the initial scope; edge-specified reductions
  are the family's founding contribution.
- **Reconstruction**: not in the initial scope.
- **Canonicity**: not in the initial scope.
- **Contexts**: not in the initial scope - edge labels.
- **Source**: verified founding reference - Babar et al., TACAS 2019,
  https://par.nsf.gov/servlets/purl/10128966
- **Counterexample**: sourced counterexample catalog entry (roadmap
  section 3.3); the M5 replay covers the q_H0/q_L0 node creation.
- **Status**: to-be-specified

## Family: tagged binary decision diagram (`tbdd__vandijk2017`)

- **Representation**: not in the initial scope; bounded feasibility
  record per roadmap work package item 9 - the node marker is the
  obstruction to prototype if the family is retained.
- **Reduction**: not in the initial scope; tagged reduction rules
  combining different diagram types are the founding contribution.
- **Reconstruction**: not in the initial scope.
- **Canonicity**: not in the initial scope.
- **Contexts**: not in the initial scope - node tags.
- **Source**: verified founding reference - van Dijk et al., FMCAD
  2017, https://www.cda.cit.tum.de/files/eda/2017_fmcad_tagged_bdds.pdf
- **Counterexample**: sourced counterexample catalog entry (roadmap
  section 3.3); the M5 replay covers the marker.
- **Status**: to-be-specified

## Family: chain-reduced ordered binary decision diagram (`cbdd__bryant2018`)

- **Representation**: not in the initial scope; bounded feasibility
  record per roadmap work package item 9 - the pair-to-interval
  successor encoding is the obstruction to prototype if the family is
  retained.
- **Reduction**: not in the initial scope; chain reduction is the
  founding contribution.
- **Reconstruction**: not in the initial scope.
- **Canonicity**: not in the initial scope.
- **Contexts**: not in the initial scope - chains and intervals.
- **Source**: verified founding reference - Bryant, TACAS 2018,
  https://www.cs.cmu.edu/~bryant/pubdir/tacas18.pdf
- **Counterexample**: sourced counterexample catalog entry (roadmap
  section 3.3); the M5 replay covers the pair-to-interval conversion.
- **Status**: to-be-specified

## Family: chain-reduced zero-suppressed binary decision diagram (`czdd__bryant2018`)

- **Representation**: not in the initial scope; bounded feasibility
  record per roadmap work package item 9 - same pair-to-interval
  obstruction as the chain-reduced ordered binary decision diagram
  (`cbdd__bryant2018`) family, with zero-suppressed terminals.
- **Reduction**: not in the initial scope; chain reduction with
  zero-suppression is the founding contribution.
- **Reconstruction**: not in the initial scope.
- **Canonicity**: not in the initial scope.
- **Contexts**: not in the initial scope - chains, intervals, and
  zero-suppressed terminals.
- **Source**: verified founding reference - Bryant, TACAS 2018,
  https://www.cs.cmu.edu/~bryant/pubdir/tacas18.pdf
- **Counterexample**: sourced counterexample catalog entry (roadmap
  section 3.3); the M5 replay covers the pair-to-interval conversion.
- **Status**: to-be-specified

## Family: sentential decision diagram (`sdd__darwiche2011`)

- **Representation**: not in the initial scope; bounded feasibility
  record per roadmap work package item 9 - prime/sub successors and
  new prime creation are the obstruction to prototype if the family is
  retained.
- **Reduction**: not in the initial scope; decomposition and
  compression are the founding contributions.
- **Reconstruction**: not in the initial scope.
- **Canonicity**: not in the initial scope; canonical for a fixed
  vtree per the founding paper.
- **Contexts**: not in the initial scope - vtree.
- **Source**: verified founding reference - Darwiche, IJCAI 2011,
  https://www.ijcai.org/Proceedings/11/Papers/143.pdf
- **Counterexample**: sourced counterexample catalog entry (roadmap
  section 3.3); the M5 replay covers prime/sub and new prime.
- **Status**: to-be-specified

## Family: probabilistic sentential decision diagram (`psdd__kisa2014`)

- **Representation**: not in the initial scope; bounded feasibility
  record per roadmap work package item 9 - prime/sub/weight triples,
  normalization, and contexts are the obstruction to prototype if the
  family is retained.
- **Reduction**: not in the initial scope; canonical compression is a
  SEPARATE question from the sentential decision diagram
  (`sdd__darwiche2011`) family - analyzed from distributions,
  parameters, vtree, contexts, and the theta_i = 0 case, never
  mechanically deduced.
- **Reconstruction**: not in the initial scope.
- **Canonicity**: not in the initial scope; the compression distinction
  of the founding paper is normative for future tests.
- **Contexts**: not in the initial scope - vtree, weights,
  probabilities.
- **Source**: verified founding reference - Kisa et al., KR 2014,
  https://cdn.aaai.org/ocs/8005/8005-36908-1-PB.pdf
- **Counterexample**: sourced counterexample catalog entry (roadmap
  section 3.3); the M5 replay covers triples, normalization, contexts,
  distributions, and theta_i = 0 separately.
- **Status**: to-be-specified
