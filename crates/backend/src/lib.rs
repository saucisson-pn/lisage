//! lisage-backend: durable stores behind the store contract (ADR-0101,
//! drafted at M1-6).
//!
//! The contract ([`Store`]) is the single seam for all server-side state:
//! sessions, review verdicts, accounts, run records. No server state lives
//! in files or in uncontracted memory. The in-memory implementation
//! ([`InMemoryStore`]) is the permanent local fallback; the PostgreSQL
//! implementation lands at M1-9 behind the same contract.

pub mod in_memory;
pub mod models;
pub mod postgres;

pub use in_memory::InMemoryStore;
pub use models::{
    Account, AccountId, DatabaseUrl, PullRequestNumber, ReviewVerdict, RunRecord, RunRecordId,
    Session, SessionId, Verdict,
};
pub use postgres::PostgresStore;

use std::fmt;

/// Typed store error: nothing is swallowed, the cause stays visible.
#[derive(Debug)]
pub enum StoreError {
    /// The backend refused the operation (e.g. unique constraint).
    Conflict(String),
    /// The backend is unreachable or misconfigured.
    Unavailable(String),
    /// A store lock was poisoned by a panic while held. The poisoning
    /// marker's message is preserved verbatim (PoisonError carries no
    /// inner cause, so the chain ends here by construction).
    LockPoisoned(String),
    /// The backend reported an error; the original error stays the source.
    Backend(Box<dyn std::error::Error + Send + Sync>),
    /// A stored value violated the domain's closed set (e.g. an unknown
    /// verdict label read back from the database).
    InvalidData(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Conflict(reason) => write!(f, "store conflict: {reason}"),
            StoreError::Unavailable(reason) => write!(f, "store unavailable: {reason}"),
            StoreError::LockPoisoned(reason) => write!(f, "store lock poisoned: {reason}"),
            StoreError::Backend(_) => write!(f, "store backend error"),
            StoreError::InvalidData(reason) => write!(f, "store data invalid: {reason}"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StoreError::Backend(error) => Some(error.as_ref()),
            _ => None,
        }
    }
}

/// The store contract: every server-side state kind, behind one seam.
/// Signatures are desugared async (Send futures), not `async fn`, so the
/// auto-trait bounds are explicit (clippy `async_fn_in_trait`).
pub trait Store: Send + Sync {
    /// Persist a session; `Conflict` when the id already exists.
    fn create_session(
        &self,
        session: Session,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Fetch a session by id; `Ok(None)` when absent.
    fn get_session(
        &self,
        id: &SessionId,
    ) -> impl Future<Output = Result<Option<Session>, StoreError>> + Send;
    // Edition-stable form: rustfmt 2024 would reindent the return-type
    // continuation of the one-line parameter list, rustfmt 2021 requires
    // the deeper indent - skip keeps both editions clean.
    #[rustfmt::skip]
    /// Drop a session; a no-op when absent.
    fn delete_session(&self, id: &SessionId)
    -> impl Future<Output = Result<(), StoreError>> + Send;

    /// Record a review verdict, appended in order.
    fn record_verdict(
        &self,
        verdict: ReviewVerdict,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// List all recorded verdicts, in recording order.
    fn list_verdicts(&self) -> impl Future<Output = Result<Vec<ReviewVerdict>, StoreError>> + Send;

    /// Persist an account; `Conflict` when the id already exists.
    fn create_account(
        &self,
        account: Account,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Fetch an account by id; `Ok(None)` when absent.
    fn get_account(
        &self,
        id: &AccountId,
    ) -> impl Future<Output = Result<Option<Account>, StoreError>> + Send;

    /// Ensure the account exists: create it when absent, keep the
    /// existing row when present - idempotent, never `Conflict`, never a
    /// rewrite (first-write-wins). The account id is the IdP subject; the
    /// M5-2 write route calls this at the door (ADR-0109).
    fn ensure_account(
        &self,
        account: Account,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// List the owner's run records, oldest first (ties by id): the
    /// per-user scoping of M5-1 (ADR-0109). The durable store owns the
    /// owner index; no caller ever sees another owner's records.
    fn list_run_records_by_owner(
        &self,
        owner: &AccountId,
    ) -> impl Future<Output = Result<Vec<RunRecord>, StoreError>> + Send;

    /// Persist a run record, replacing any existing one with the same id.
    fn put_run_record(
        &self,
        record: RunRecord,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Fetch a run record by id; `Ok(None)` when absent.
    fn get_run_record(
        &self,
        id: &RunRecordId,
    ) -> impl Future<Output = Result<Option<RunRecord>, StoreError>> + Send;
}

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-backend"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-backend");
    }
}
