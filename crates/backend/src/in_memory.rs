//! The in-memory store: the permanent local fallback implementation of the
//! store contract (ADR-0101). State lives only inside this contracted
//! store - never in files or uncontracted memory.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Mutex;

use crate::models::{Account, ReviewVerdict, RunRecord, Session};
use crate::{Store, StoreError};

#[derive(Default)]
struct Inner {
    sessions: HashMap<String, Session>,
    verdicts: Vec<ReviewVerdict>,
    accounts: HashMap<String, Account>,
    run_records: HashMap<String, RunRecord>,
}

/// The in-memory implementation of the store contract.
pub struct InMemoryStore {
    inner: Mutex<Inner>,
}

impl Default for InMemoryStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryStore {
    /// A fresh, empty store.
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
        }
    }
}

// The trait desugars to `impl Future + Send` (async_fn_in_trait is denied
// on public traits); the matching impl cannot use `async fn` syntax.
#[allow(clippy::manual_async_fn)]
impl Store for InMemoryStore {
    fn create_session(
        &self,
        session: Session,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let mut inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::Unavailable(e.to_string()))?;
            if inner.sessions.insert(session.id.clone(), session).is_some() {
                return Err(StoreError::Conflict("session id already exists".into()));
            }
            Ok(())
        }
    }

    fn get_session(
        &self,
        id: &str,
    ) -> impl Future<Output = Result<Option<Session>, StoreError>> + Send {
        async move {
            let inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::Unavailable(e.to_string()))?;
            Ok(inner.sessions.get(id).cloned())
        }
    }

    fn delete_session(&self, id: &str) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let mut inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::Unavailable(e.to_string()))?;
            inner.sessions.remove(id);
            Ok(())
        }
    }

    fn record_verdict(
        &self,
        verdict: ReviewVerdict,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let mut inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::Unavailable(e.to_string()))?;
            inner.verdicts.push(verdict);
            Ok(())
        }
    }

    async fn list_verdicts(&self) -> Result<Vec<ReviewVerdict>, StoreError> {
        let inner = self
            .inner
            .lock()
            .map_err(|e| StoreError::Unavailable(e.to_string()))?;
        Ok(inner.verdicts.clone())
    }

    fn create_account(
        &self,
        account: Account,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let mut inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::Unavailable(e.to_string()))?;
            if inner.accounts.insert(account.id.clone(), account).is_some() {
                return Err(StoreError::Conflict("account id already exists".into()));
            }
            Ok(())
        }
    }

    fn get_account(
        &self,
        id: &str,
    ) -> impl Future<Output = Result<Option<Account>, StoreError>> + Send {
        async move {
            let inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::Unavailable(e.to_string()))?;
            Ok(inner.accounts.get(id).cloned())
        }
    }

    fn put_run_record(
        &self,
        record: RunRecord,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let mut inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::Unavailable(e.to_string()))?;
            inner.run_records.insert(record.id.clone(), record);
            Ok(())
        }
    }

    fn get_run_record(
        &self,
        id: &str,
    ) -> impl Future<Output = Result<Option<RunRecord>, StoreError>> + Send {
        async move {
            let inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::Unavailable(e.to_string()))?;
            Ok(inner.run_records.get(id).cloned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Verdict;
    use std::time::SystemTime;

    fn now() -> SystemTime {
        SystemTime::now()
    }

    #[tokio::test]
    async fn session_round_trip_and_delete() {
        let store = InMemoryStore::new();
        let session = Session {
            id: "s1".into(),
            data: "payload".into(),
            expires_at: now(),
        };
        store.create_session(session.clone()).await.unwrap();
        assert_eq!(
            store.get_session("s1").await.unwrap(),
            Some(session.clone())
        );
        assert!(matches!(
            store.create_session(session.clone()).await,
            Err(StoreError::Conflict(_))
        ));
        store.delete_session("s1").await.unwrap();
        assert_eq!(store.get_session("s1").await.unwrap(), None);
    }

    #[tokio::test]
    async fn verdicts_list_in_order() {
        let store = InMemoryStore::new();
        let verdict = ReviewVerdict {
            pull_request: 63,
            verdict: Verdict::Accepted,
            reason: None,
            recorded_at: now(),
        };
        store.record_verdict(verdict.clone()).await.unwrap();
        assert_eq!(store.list_verdicts().await.unwrap(), vec![verdict]);
    }

    #[tokio::test]
    async fn account_and_run_record_round_trip() {
        let store = InMemoryStore::new();
        let account = Account {
            id: "a1".into(),
            display_name: "alban".into(),
            created_at: now(),
        };
        store.create_account(account.clone()).await.unwrap();
        assert_eq!(store.get_account("a1").await.unwrap(), Some(account));

        let record = RunRecord {
            id: "r1".into(),
            owner: "a1".into(),
            request: "{\"scenario\":\"window\"}".into(),
            created_at: now(),
        };
        store.put_run_record(record.clone()).await.unwrap();
        assert_eq!(store.get_run_record("r1").await.unwrap(), Some(record));
    }
}
