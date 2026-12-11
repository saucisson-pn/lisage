//! The store contract harness (M1-9): one generic suite, run against every
//! implementation of the `Store` contract - in-memory always, PostgreSQL
//! when `DATABASE_URL` is set (CI provides a postgres service and sets it).

use std::time::{SystemTime, UNIX_EPOCH};

use lisage_backend::models::DatabaseUrl;
use lisage_backend::models::{
    Account, AccountId, PullRequestNumber, ReviewVerdict, RunRecord, RunRecordId, Session,
    SessionId, Verdict,
};
use lisage_backend::{InMemoryStore, PostgresStore, Store, StoreError};

/// The current time truncated to microseconds: TIMESTAMPTZ keeps micros,
/// so the contract compares times at that precision across implementations.
fn now() -> SystemTime {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch");
    UNIX_EPOCH + std::time::Duration::from_micros(since_epoch.as_micros() as u64)
}

fn unique(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    format!("{prefix}-{nanos}")
}

/// The full contract, exercised against one store implementation.
async fn contract<S: Store>(store: &S) {
    // Sessions: create, read, conflict on duplicate, delete.
    let session_id = SessionId::new(unique("s"));
    let session = Session {
        id: session_id.clone(),
        data: "payload".into(),
        expires_at: now(),
    };
    store.create_session(session.clone()).await.unwrap();
    assert_eq!(
        store.get_session(&session_id).await.unwrap(),
        Some(session.clone())
    );
    assert!(matches!(
        store.create_session(session.clone()).await,
        Err(StoreError::Conflict(_))
    ));
    store.delete_session(&session_id).await.unwrap();
    assert_eq!(store.get_session(&session_id).await.unwrap(), None);

    // Verdicts: recorded in order, readable back.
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
    let verdicts = store.list_verdicts().await.unwrap();
    assert!(
        verdicts.len() >= 2 && verdicts[verdicts.len() - 2..] == [first, second],
        "verdicts must come back with the recorded ones last, in order: {verdicts:?}"
    );

    // Accounts and run records: round trip, run record owned by the account.
    let account_id = AccountId::new(unique("a"));
    let account = Account {
        id: account_id.clone(),
        display_name: "alban".into(),
        created_at: now(),
    };
    store.create_account(account.clone()).await.unwrap();
    assert_eq!(store.get_account(&account_id).await.unwrap(), Some(account));
    let record_id = RunRecordId::new(unique("r"));
    let record = RunRecord {
        id: record_id.clone(),
        owner: account_id.clone(),
        request: "{\"scenario\":\"window\"}".into(),
        created_at: now(),
    };
    store.put_run_record(record.clone()).await.unwrap();
    assert_eq!(
        store.get_run_record(&record_id).await.unwrap(),
        Some(record)
    );

    // M5-1 (issue #39): ensure_account is idempotent, the first row wins.
    let ensured = Account {
        id: account_id.clone(),
        display_name: "renamed-later".into(),
        created_at: now(),
    };
    store.ensure_account(ensured).await.unwrap();
    let stored = store
        .get_account(&account_id)
        .await
        .unwrap()
        .expect("ensure keeps the account present");
    assert_ne!(
        stored.display_name,
        "renamed-later",
        "ensure never rewrites an existing account"
    );

    // M5-1 (issue #39): the owner's records come back scoped and ordered.
    let other_id = AccountId::new(unique("a"));
    let other = Account {
        id: other_id.clone(),
        display_name: "other".into(),
        created_at: now(),
    };
    store.ensure_account(other).await.unwrap();
    let foreign = RunRecord {
        id: RunRecordId::new(unique("r")),
        owner: other_id.clone(),
        request: "{\"scenario\":\"window\"}".into(),
        created_at: now(),
    };
    store.put_run_record(foreign).await.unwrap();
    let second = RunRecord {
        id: RunRecordId::new(unique("r")),
        owner: account_id.clone(),
        request: "{\"scenario\":\"philosophers\"}".into(),
        created_at: now(),
    };
    store.put_run_record(second.clone()).await.unwrap();
    let owned = store
        .list_run_records_by_owner(&account_id)
        .await
        .unwrap();
    assert_eq!(
        owned.len(),
        2,
        "the list carries only the owner's records: {owned:?}"
    );
    assert!(owned.iter().all(|record| record.owner == account_id));
    assert_eq!(owned[0].id, record_id, "the oldest record comes first");
    assert_eq!(owned[1].id, second.id, "the newest comes second");
}

#[tokio::test]
async fn in_memory_store_meets_the_contract() {
    contract(&InMemoryStore::new()).await;
}

#[tokio::test]
async fn postgres_store_meets_the_contract() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!(
            "DATABASE_URL not set: PostgreSQL contract run skipped (CI sets it; locally use the compose db)"
        );
        return;
    };
    let store = PostgresStore::connect(&DatabaseUrl::new(database_url))
        .await
        .unwrap();
    store.clear().await.unwrap();
    contract(&store).await;
}
