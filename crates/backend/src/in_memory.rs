//! The in-memory store: the permanent local fallback implementation of the
//! store contract (ADR-0101). State lives only inside this contracted
//! store - never in files or uncontracted memory.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Mutex;

use crate::models::{
    Account, AccountId, ReviewVerdict, RunRecord, RunRecordId, Session, SessionId,
};
use crate::{Store, StoreError};

#[derive(Default)]
struct Inner {
    sessions: HashMap<SessionId, Session>,
    verdicts: Vec<ReviewVerdict>,
    accounts: HashMap<AccountId, Account>,
    run_records: HashMap<RunRecordId, RunRecord>,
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
// on public traits); every impl method below is desugared the same way.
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
                .map_err(|e| StoreError::LockPoisoned(e.to_string()))?;
            if inner.sessions.insert(session.id.clone(), session).is_some() {
                return Err(StoreError::Conflict("session id already exists".into()));
            }
            Ok(())
        }
    }

    fn get_session(
        &self,
        id: &SessionId,
    ) -> impl Future<Output = Result<Option<Session>, StoreError>> + Send {
        async move {
            let inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::LockPoisoned(e.to_string()))?;
            Ok(inner.sessions.get(id).cloned())
        }
    }

    fn delete_session(
        &self,
        id: &SessionId,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let mut inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::LockPoisoned(e.to_string()))?;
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
                .map_err(|e| StoreError::LockPoisoned(e.to_string()))?;
            inner.verdicts.push(verdict);
            Ok(())
        }
    }

    fn list_verdicts(&self) -> impl Future<Output = Result<Vec<ReviewVerdict>, StoreError>> + Send {
        async move {
            let inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::LockPoisoned(e.to_string()))?;
            Ok(inner.verdicts.clone())
        }
    }

    fn create_account(
        &self,
        account: Account,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let mut inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::LockPoisoned(e.to_string()))?;
            if inner.accounts.insert(account.id.clone(), account).is_some() {
                return Err(StoreError::Conflict("account id already exists".into()));
            }
            Ok(())
        }
    }

    fn get_account(
        &self,
        id: &AccountId,
    ) -> impl Future<Output = Result<Option<Account>, StoreError>> + Send {
        async move {
            let inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::LockPoisoned(e.to_string()))?;
            Ok(inner.accounts.get(id).cloned())
        }
    }

    fn ensure_account(
        &self,
        account: Account,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let mut inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::LockPoisoned(e.to_string()))?;
            // First-write-wins: or_insert keeps the existing row.
            inner.accounts.entry(account.id.clone()).or_insert(account);
            Ok(())
        }
    }

    fn list_run_records_by_owner(
        &self,
        owner: &AccountId,
    ) -> impl Future<Output = Result<Vec<RunRecord>, StoreError>> + Send {
        async move {
            // The local fallback scans its bounded state; the durable
            // store owns the owner index (ADR-0109).
            let inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::LockPoisoned(e.to_string()))?;
            let mut records: Vec<RunRecord> = inner
                .run_records
                .values()
                .filter(|record| &record.owner == owner)
                .cloned()
                .collect();
            // Stable sort: ties break by id, so the id pass runs first.
            records.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
            records.sort_by(|a, b| a.created_at.cmp(&b.created_at));
            Ok(records)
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
                .map_err(|e| StoreError::LockPoisoned(e.to_string()))?;
            inner.run_records.insert(record.id.clone(), record);
            Ok(())
        }
    }

    fn get_run_record(
        &self,
        id: &RunRecordId,
    ) -> impl Future<Output = Result<Option<RunRecord>, StoreError>> + Send {
        async move {
            let inner = self
                .inner
                .lock()
                .map_err(|e| StoreError::LockPoisoned(e.to_string()))?;
            Ok(inner.run_records.get(id).cloned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{PullRequestNumber, Verdict};
    use std::time::SystemTime;

    fn now() -> SystemTime {
        SystemTime::now()
    }

    #[tokio::test]
    async fn session_round_trip_and_delete() {
        let store = InMemoryStore::new();
        let session = Session {
            id: SessionId::new("s1"),
            data: "payload".into(),
            expires_at: now(),
        };
        store.create_session(session.clone()).await.unwrap();
        assert_eq!(
            store.get_session(&SessionId::new("s1")).await.unwrap(),
            Some(session.clone())
        );
        assert!(matches!(
            store.create_session(session.clone()).await,
            Err(StoreError::Conflict(_))
        ));
        store.delete_session(&SessionId::new("s1")).await.unwrap();
        assert_eq!(
            store.get_session(&SessionId::new("s1")).await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn verdicts_list_in_insertion_order() {
        let store = InMemoryStore::new();
        let first = ReviewVerdict {
            pull_request: PullRequestNumber::new(63),
            verdict: Verdict::Accepted,
            reason: None,
            recorded_at: now(),
        };
        let second = ReviewVerdict {
            pull_request: PullRequestNumber::new(64),
            verdict: Verdict::Refused,
            reason: Some("flaky".into()),
            recorded_at: now(),
        };
        store.record_verdict(first.clone()).await.unwrap();
        store.record_verdict(second.clone()).await.unwrap();
        assert_eq!(
            store.list_verdicts().await.unwrap(),
            vec![first, second],
            "verdicts must come back in recording order"
        );
    }

    #[tokio::test]
    async fn poisoned_lock_surfaces_as_lock_poisoned() {
        let store = InMemoryStore::new();
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _guard = store.inner.lock().unwrap();
                    panic!("poison the store lock on purpose");
                })
                .join()
                .expect_err("the poison thread must panic while holding the lock");
        });
        let result = store.get_session(&SessionId::new("s1")).await;
        assert!(
            matches!(result, Err(StoreError::LockPoisoned(_))),
            "a poisoned lock must surface as LockPoisoned, got: {result:?}"
        );
    }

    #[tokio::test]
    async fn account_and_run_record_round_trip() {
        let store = InMemoryStore::new();
        let account = Account {
            id: AccountId::new("a1"),
            display_name: "alban".into(),
            created_at: now(),
        };
        store.create_account(account.clone()).await.unwrap();
        assert_eq!(
            store.get_account(&AccountId::new("a1")).await.unwrap(),
            Some(account)
        );

        let record = RunRecord {
            id: RunRecordId::new("r1"),
            owner: AccountId::new("a1"),
            request: "{\"scenario\":\"window\"}".into(),
            created_at: now(),
        };
        store.put_run_record(record.clone()).await.unwrap();
        assert_eq!(
            store.get_run_record(&RunRecordId::new("r1")).await.unwrap(),
            Some(record)
        );
    }
}
