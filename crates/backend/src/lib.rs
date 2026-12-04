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

pub use in_memory::InMemoryStore;
pub use models::{Account, ReviewVerdict, RunRecord, Session, Verdict};

use std::fmt;

/// Typed store error: nothing is swallowed, the cause stays visible.
#[derive(Debug)]
pub enum StoreError {
    /// The backend refused the operation (e.g. unique constraint).
    Conflict(String),
    /// The backend is unreachable or misconfigured.
    Unavailable(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Conflict(reason) => write!(f, "store conflict: {reason}"),
            StoreError::Unavailable(reason) => write!(f, "store unavailable: {reason}"),
        }
    }
}

impl std::error::Error for StoreError {}

/// The store contract: every server-side state kind, behind one seam.
pub trait Store: Send + Sync {
    async fn create_session(&self, session: Session) -> Result<(), StoreError>;
    async fn get_session(&self, id: &str) -> Result<Option<Session>, StoreError>;
    async fn delete_session(&self, id: &str) -> Result<(), StoreError>;

    async fn record_verdict(&self, verdict: ReviewVerdict) -> Result<(), StoreError>;
    async fn list_verdicts(&self) -> Result<Vec<ReviewVerdict>, StoreError>;

    async fn create_account(&self, account: Account) -> Result<(), StoreError>;
    async fn get_account(&self, id: &str) -> Result<Option<Account>, StoreError>;

    async fn put_run_record(&self, record: RunRecord) -> Result<(), StoreError>;
    async fn get_run_record(&self, id: &str) -> Result<Option<RunRecord>, StoreError>;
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
