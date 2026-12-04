# ADR-0101: Store contract

- Status: draft (date-opened: 2026-12-04; acceptance per ADR-0011)
- Date: 2026-12-04
- Drafted at: M1-6 (issue #6), reserved by the rebuild plan v3 numbering map.

## Context

Lisage keeps server-side state from day one: sessions (M3),
review verdicts (M1-11), accounts and per-user scoping (M5), run
records (M5). The first attempt kept such state in files and in
uncontracted memory; the rebuild forbids both. The state must live
behind one contract so the deployment store can change without touching
the server logic.

## Options considered

1. Per-domain storage ad hoc (a file here, a static map there). Rejected:
   no durability guarantee, no single seam, the exact failure mode of the
   first attempt.
2. One store contract trait with two implementations: in-memory as the
   permanent local fallback, PostgreSQL for deployment. Chosen.
3. Go straight to PostgreSQL only. Rejected: local dev, tests and the
   offline posture need a fallback that needs no infrastructure.

## Decision

- The contract is one trait, `lisage_backend::Store`, covering exactly the
  four state kinds: sessions, review verdicts, accounts, run records.
  Nothing else is server state.
- Implementations: `InMemoryStore` (lands with this ADR at M1-6, the
  permanent local fallback, all state inside the contracted store) and the
  PostgreSQL implementation (M1-9) behind the same trait, with the contract
  harness run against both at M1-9.
- Errors are typed (`StoreError`: conflict / unavailable), never swallowed.
- The web crate depends on the contract, never on a concrete store; the
  implementation is chosen at startup.

## Consequences

- Local development and tests run with zero infrastructure (in-memory).
- Deployment swaps one implementation; handlers and tests are unchanged.
- The contract is the boundary the M1-9 harness pins: both implementations
  must pass the same suite.
