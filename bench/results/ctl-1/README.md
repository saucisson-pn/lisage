# CTL reachability run ctl-1 (follow-up on feat/materialization)

Same follow-up fixed the libsdd witness for non-1-safe nets: pnml_mini
gained a multi-valued parse (any initial marking, arc weights via the
weight attribute or inscription), and libsdd_reach/libsdd_ctl use it
(values are token counts). Validation: Kanban-5 (place with 5 initial
tokens) now gives 2546432 on libsdd-hsdd and libsdd-ddd — exact match
with lisage and the MCC; philosophers-n6 regression 416 unchanged.

New witness binary libsdd_hsdd_ctl evaluates CTL EF(p) / EF(p ∧ q)
symbolically (EX = sum of transposed firing homomorphisms, EF = fixpoint
of id + EX, counted exactly within R). Cross-checked against lisage's
explicit evaluation on the real P/T net — full agreement (table.md).
