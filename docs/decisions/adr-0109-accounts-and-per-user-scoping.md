# ADR-0109: Accounts and per-user scoping

- Status: draft (date-opened: 2026-12-11; acceptance per ADR-0011 - seven-day
  draft window and a respected-in-code reviewer verdict required; the backing
  issue #39 carries `needs-human` to track acceptance)
- Date: 2026-12-11
- Drafted at: M5-1 (issue #39), number reserved by the rebuild plan v3
  numbering map.
- Reversal cost: every part is additive behind existing seams - two store
  methods, one schema index, one port method, one read route. Removing them
  deletes the list surface without touching the M4 reads or any other route.

## Context

The store contract has carried accounts since M1-6
(`create_account`/`get_account`) and run records have carried an owner
since M4-1, but no surface ever used the ownership: the reads fetched by id
and filtered by the caller's subject after the fetch. M5 needs the opposite
door: the write API (issue #40) creates records owned by their caller, M5-3
shares them, and the reads must answer "what are my records?" without ever
seeing another owner's data. ADR-0108 already fixed the identity: the
caller is the IdP subject (`sub`), no local account exists. The two
notions - the IdP subject and the store's `AccountId` - must now be one
thing, and the store needs an operation that answers the owner's list
without a full-table read.

## Options considered

1. Scope by raw subject strings, keep the accounts kind inert. Rejected:
   the contract already types the owner as `AccountId`; string scoping
   would fork the two notions and leave `create_account` unused forever.
2. A local account table mapping IdP subjects to internal account ids.
   Rejected: ADR-0108 forbids local accounts; the IdP subject is stable and
   unique, a second indirection buys nothing and costs a synchronization
   problem.
3. The account id is the IdP subject verbatim; accounts are ensured
   idempotently at the door; run records are listed through an
   owner-indexed store operation. Chosen.

## Decision

- The `AccountId` is the IdP subject verbatim. Accounts are created by
  `Store::ensure_account` - idempotent: absent, create; present, keep the
  existing row (first-write-wins on `display_name`), never `Conflict`.
  The write route (M5-2, issue #40) calls it at the door; no surface creates
  accounts by hand.
- The store contract grows `Store::list_run_records_by_owner(owner)`:
  exactly the owner's records, oldest first, ties by id. The PostgreSQL
  implementation migrates the schema at connect time with a btree index on
  `run_records (owner)` - the durable store owns the index; the in-memory
  fallback scans its bounded local state (the fallback is honest about not
  being a production index).
- The web layer never sees `lisage-backend` (the M1-2 boundary,
  `tests/boundary.rs`): the reads cross the `RunRecordSource` port
  (crates/web/src/api/runs.rs), which grows the same shape -
  `list_by_owner(owner)` - and the composition root (the recorded
  ADR-0108 follow-up) wires the durable store behind it.
- `GET /api/runs` lists the caller's records: behind the credentials
  middleware (`401 session_required` without a principal), scoped at the
  port (the subject is the only owner the route can name), paginated
  (default 50, max 200, like `/api/verdicts`).

## Consequences

- Ownership is checkable in one place: the port carries the scoping, no
  route can list across owners even by mistake.
- The gallery stays public and untouched: the zone contract of M4-1 is
  unchanged.
- `put_run_record` replaces by id, so a re-put with a different owner
  reassigns ownership; the M5-2 write route always re-derives the owner from
  the caller, so reassignment happens only through the owner's own
  replacement. Recorded here so M5-3's sharing rules revisit it explicitly.
- The owner index adds a small write cost on `run_records`; the by-id and
  gallery reads are unaffected.

## HTTP surface contract (the M5-1 addition, mounted with the auth state)

| Route | Method | Success | Errors |
|---|---|---|---|
| `/api/runs?offset=&limit=` | GET | `200` `{items: RunRecord[], total, offset, limit}` | `401` session_required, `503` store_unavailable |
