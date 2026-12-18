# Comparative campaign cmp-1 (feat/materialization)

`bench/run_compare.py --run-id cmp-1 --reps 3`. Medians of 3; witnesses
in fresh 1 GiB containers; lisage host lanes report their own peak RSS
(with a 1.5 GiB guard on the explicit lanes). All counts cross-checked:
every tool agrees on |R| for every model that completed.

- `table_philosophers.md` / `traces_lisage.jsonl` + `traces_witness.jsonl`:
  philosophers n = 6, 12, 63, 256, 1024 - lisage sweep (count-only),
  materialized, flat (sat-chained), explicit CTL EF vs libsdd ddd/sdd/hsdd
  reach and CTL.
- `table_hierarchy.md`: hierarchy comparison on the ring family - lisage
  tower (6-7 nodes, constant in n) vs libsdd-hsdd (32 -> 4104 nodes,
  0.4 ms -> 3.8 s at n=1024).
- `table_mcc.md` / `traces_mcc.jsonl`: the MCC corpus in document order,
  lisage flat (saturation-chained) vs libsdd ddd/sdd/hsdd. Includes the
  non-1-safe Kanban-5 (2 546 432) and CSRepetitions-2 (7 424), which the
  fixed libsdd witness now counts exactly. Honest failures: libsdd-hsdd on
  csrepetitions-2 exceeded the timeout (recorded, not dropped); the flat
  lane's |R| at philosophers n=63 is u64-wrapped (flagged).

Hierarchy note: structural ring-module detection
(`tower_reach::detect_ring_modules`) shows philosophers is the only
ring-replicated model of the corpus, so the lisage tower hierarchy is
benched on the ring family; on the other MCC models lisage competes with
the flat lane.
