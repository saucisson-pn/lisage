# Phase 2 — one shared order pipeline

`prepare_orders.py` produces, per model, ONE prepared file:
`bench/orders/prepared/<model>.pnml` (places reordered) +
`<model>.order` (the level order). Every static-order tool in the fair
campaign reads exactly these files; the raw models stay in
`bench/models/mcc/` and `crates/bench/models/` for the raw-order
reference rows.

Candidates (deterministic, no order tool, no measurement): doc,
bfs, greedy min-degree over the place-adjacency graph. Selection rule:
smallest total transition span (sum over transitions of max-min level of
the support), ties to doc. Reproduce from a clean checkout:

    python3 bench/orders/prepare_orders.py --check

Semantics preservation is pinned by the oracle gates (prepared
kanban-5 still counts 2 546 432 reachable markings). Note: the unified
min-span rule keeps the measured best order on 6 of the 8 original
study models; rwmutex-r10w10, simpleloadbal-2 and peterson-2 switch
from doc to mindeg under the single rule — recorded here so the Phase
5 report can attribute any verdict change to the order policy.
