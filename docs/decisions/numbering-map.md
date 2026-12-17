# ADR numbering map

Reserved numbers for the planned decisions of the lisage rebuild
(rebuild plan v3, section 4). A number is claimed here before a drafting
pull request opens; a draft never takes a number reserved for another
decision. The adr-sequence gate (ADR-0011 process, `gabarit adr-sequence`)
runs in CI from the seed. After 0111, numbers are claimed at drafting,
next free, recorded in this map before the pull request opens.

| Number | Decision | Drafted at | Status |
| ------ | -------- | ---------- | ------ |
| 0100 | Rust adaptation of the gabarit mechanics (what is adapted, what is inert) | M1-2 | reserved (fixed by the plan) |
| 0101 | Store contract | M1-6 | reserved (fixed by the plan) |
| 0102 | SOCLE reduction chain (five rules as a total chain, adjacent guards) | M2-5 | draft (date-opened 2026-12-07, issue #17) |
| 0103 | Core interface (Pool, KeyAlgebra, extended controller, Observer, blind pool) | M2-2 | draft (date-opened 2026-12-07, issue #14) |
| 0104 | Memory observability (trace v1 events) | M2-9 | draft (date-opened 2026-12-07, issue #21) |
| 0105 | Arc store port, per-controller-instance layouts | M2-11 | draft (date-opened 2026-12-07, issue #23) |
| 0106 | Inline exact-class entries and owned resolve | M2-11 | draft (date-opened 2026-12-07, issue #23) |
| 0107 | Local Docker witnesses for external BDD libraries | M2-15 | draft (date-opened 2026-12-07, issue #27) |
| 0108 | Authentication (OIDC server, Authorization Code + PKCE, server-side sessions) | M3-1 | draft (date-opened 2026-12-07, issue #30) |
| 0109 | Accounts and per-user scoping | M5-1 | draft (date-opened 2026-12-11, issue #39) |
| 0110 | Trace and run-record versioning (v1 schemas, protocol-level gate) | M6-1 | proposed |
| 0112 | Two-tier mutation gate: diff-scoped per PR, full audit periodic | CI discipline | draft (date-opened 2026-12-12, PR #91 follow-up) |
| 0111 | Web surface for lisage.linard.fr | M7-1 (moved from draft to accepted at M10-2) | proposed |
| 0113 | Independent pools and the merge of their reachable forms (M2-17) | M2-17 | draft (date-opened 2026-12-15, issue #29) |
| 0114 | Measurement data (bench/traces, bench/results) excluded from the review bundle like tests | PR #187 | draft (date-opened 2026-12-17, issue #167) |

Correspondence with the original repository's project ADRs (old to new):

| Original ADR | Subject | Fate in the rebuild |
| ------------ | ------- | ------------------- |
| adr-0100 (accepted) | M1 core interface | Re-carried at M2-2 as new 0103 |
| adr-0101 (accepted) | Pull request size budget ~1000 lines | No re-carrier in the plan; if the budget must become project doctrine again, it claims the next free number at drafting |
| adr-0102 (accepted) | Local Docker witnesses (CUDD) | Re-carried at M2-15 as new 0107 |
| adr-0103 (draft) | Arc storage port and controller layouts | Re-carried at M2-11 as new 0105 |
| adr-0104 (draft) | Inline exact-class entries, owned resolve | Re-carried at M2-11 as new 0106 |
| adr-0105 (draft) | Blind routing to structure, INV1-INV10 | Substance folded into M2-2's criteria (the pool stays blind); a standalone record, if the invariants need one, claims the next free number at M2-11 |
| adr-0106 (accepted) | CI tool install via pinned action, CI gate set | Superseded by the template (ADR-0004, ADR-0012) and M1-3; no re-carrier |
| adr-0107 (accepted) | Web surface for lisage.linard.fr | Re-carried at M7-1 as new 0111, accepted at M10-2 |
| adr-0108 (accepted) | Bench configuration axis (two tiers, selection grids) | Absorbed by M2-15's criteria (confrontation runner, caps, fingerprints); a standalone record claims the next free number at drafting if needed |
| adr-0108 (accepted, the duplicate) | gh-first GitHub client and short CI | Superseded by the template (ADR-0001); no re-carrier. The duplicate itself motivated the adr-sequence gate |
