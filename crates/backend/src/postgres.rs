//! The PostgreSQL implementation of the store contract (ADR-0101, M1-9).
//!
//! One [`PostgresStore`] per deployment: a single connection guarded by an
//! async mutex (the simplest correct thing - the deployment is a single
//! loopback service). The schema is created idempotently at connect time;
//! on the VPS the database is the dedicated `lisage` database on the shared
//! `repo-postgres-1` container (M1-8 doc), credentials via `DATABASE_URL`.
//! Since M5-1 the run_records table carries a btree index on its owner
//! column (ADR-0109).

use std::future::Future;

use tokio::sync::Mutex;
use tokio_postgres::error::SqlState;
use tokio_postgres::{Client, NoTls};

use crate::models::{
    Account, AccountId, DatabaseUrl, PullRequestNumber, ReviewVerdict, RunRecord, RunRecordId,
    Session, SessionId, Verdict,
};
use crate::{Store, StoreError};

fn backend(error: tokio_postgres::Error) -> StoreError {
    if error.code() == Some(&SqlState::UNIQUE_VIOLATION) {
        return StoreError::Conflict(error.to_string());
    }
    StoreError::Backend(Box::new(error))
}

/// The PostgreSQL implementation of the store contract.
pub struct PostgresStore {
    client: Mutex<Client>,
}

impl PostgresStore {
    /// Connect to `database_url` and ensure the schema exists.
    pub async fn connect(database_url: &DatabaseUrl) -> Result<Self, StoreError> {
        let (client, connection) = tokio_postgres::connect(database_url.as_str(), NoTls)
            .await
            .map_err(backend)?;
        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::error!(error = %error, "postgres connection closed");
            }
        });
        let store = Self {
            client: Mutex::new(client),
        };
        store.init_schema().await?;
        Ok(store)
    }

    async fn init_schema(&self) -> Result<(), StoreError> {
        let client = self.client.lock().await;
        client
            .batch_execute(
                "CREATE TABLE IF NOT EXISTS sessions (
                    id TEXT PRIMARY KEY,
                    data TEXT NOT NULL,
                    expires_at TIMESTAMPTZ NOT NULL
                );
                CREATE TABLE IF NOT EXISTS review_verdicts (
                    pull_request BIGINT NOT NULL,
                    verdict TEXT NOT NULL,
                    reason TEXT,
                    recorded_at TIMESTAMPTZ NOT NULL
                );
                CREATE TABLE IF NOT EXISTS accounts (
                    id TEXT PRIMARY KEY,
                    display_name TEXT NOT NULL,
                    created_at TIMESTAMPTZ NOT NULL
                );
                CREATE TABLE IF NOT EXISTS run_records (
                    id TEXT PRIMARY KEY,
                    owner TEXT NOT NULL REFERENCES accounts(id),
                    request TEXT NOT NULL,
                    created_at TIMESTAMPTZ NOT NULL
                );
                CREATE INDEX IF NOT EXISTS run_records_owner_idx
                    ON run_records (owner);",
            )
            .await
            .map_err(backend)
    }

    /// Drop all rows - used by the contract harness for a fresh start.
    pub async fn clear(&self) -> Result<(), StoreError> {
        let client = self.client.lock().await;
        client
            .batch_execute("TRUNCATE run_records, review_verdicts, sessions, accounts")
            .await
            .map_err(backend)
    }
}

fn verdict_label(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Accepted => "accepted",
        Verdict::Refused => "refused",
    }
}

fn verdict_from_label(label: &str) -> Result<Verdict, StoreError> {
    match label {
        "accepted" => Ok(Verdict::Accepted),
        "refused" => Ok(Verdict::Refused),
        other => Err(StoreError::InvalidData(format!(
            "unknown verdict label in review_verdicts: {other:?}"
        ))),
    }
}

// Same desugaring as the in-memory impl: the trait's RPITIT methods require
// explicit Send futures; clippy's manual_async_fn would misfire on the impl.
#[allow(clippy::manual_async_fn)]
impl Store for PostgresStore {
    fn create_session(
        &self,
        session: Session,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let client = self.client.lock().await;
            client
                .execute(
                    "INSERT INTO sessions (id, data, expires_at) VALUES ($1, $2, $3)",
                    &[&session.id.as_str(), &session.data, &session.expires_at],
                )
                .await
                .map_err(backend)?;
            Ok(())
        }
    }

    fn get_session(
        &self,
        id: &SessionId,
    ) -> impl Future<Output = Result<Option<Session>, StoreError>> + Send {
        async move {
            let client = self.client.lock().await;
            let row = client
                .query_opt(
                    "SELECT id, data, expires_at FROM sessions WHERE id = $1",
                    &[&id.as_str()],
                )
                .await
                .map_err(backend)?;
            Ok(row.map(|row| Session {
                id: SessionId::new(row.get::<_, String>(0)),
                data: row.get(1),
                expires_at: row.get(2),
            }))
        }
    }

    fn delete_session(
        &self,
        id: &SessionId,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let client = self.client.lock().await;
            client
                .execute("DELETE FROM sessions WHERE id = $1", &[&id.as_str()])
                .await
                .map_err(backend)?;
            Ok(())
        }
    }

    fn record_verdict(
        &self,
        verdict: ReviewVerdict,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let client = self.client.lock().await;
            client
                .execute(
                    "INSERT INTO review_verdicts (pull_request, verdict, reason, recorded_at)
                     VALUES ($1, $2, $3, $4)",
                    &[
                        &(verdict.pull_request.get() as i64),
                        &verdict_label(verdict.verdict),
                        &verdict.reason,
                        &verdict.recorded_at,
                    ],
                )
                .await
                .map_err(backend)?;
            Ok(())
        }
    }

    fn list_verdicts(&self) -> impl Future<Output = Result<Vec<ReviewVerdict>, StoreError>> + Send {
        async move {
            let client = self.client.lock().await;
            let rows = client
                .query(
                    "SELECT pull_request, verdict, reason, recorded_at FROM review_verdicts
                     ORDER BY recorded_at, pull_request",
                    &[],
                )
                .await
                .map_err(backend)?;
            let mut verdicts = Vec::with_capacity(rows.len());
            for row in rows {
                verdicts.push(ReviewVerdict {
                    pull_request: PullRequestNumber::new(row.get::<_, i64>(0) as u64),
                    verdict: verdict_from_label(&row.get::<_, String>(1))?,
                    reason: row.get(2),
                    recorded_at: row.get(3),
                });
            }
            Ok(verdicts)
        }
    }

    fn create_account(
        &self,
        account: Account,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let client = self.client.lock().await;
            client
                .execute(
                    "INSERT INTO accounts (id, display_name, created_at) VALUES ($1, $2, $3)",
                    &[
                        &account.id.as_str(),
                        &account.display_name,
                        &account.created_at,
                    ],
                )
                .await
                .map_err(backend)?;
            Ok(())
        }
    }

    fn get_account(
        &self,
        id: &AccountId,
    ) -> impl Future<Output = Result<Option<Account>, StoreError>> + Send {
        async move {
            let client = self.client.lock().await;
            let row = client
                .query_opt(
                    "SELECT id, display_name, created_at FROM accounts WHERE id = $1",
                    &[&id.as_str()],
                )
                .await
                .map_err(backend)?;
            Ok(row.map(|row| Account {
                id: AccountId::new(row.get::<_, String>(0)),
                display_name: row.get(1),
                created_at: row.get(2),
            }))
        }
    }

    fn ensure_account(
        &self,
        account: Account,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let client = self.client.lock().await;
            client
                .execute(
                    "INSERT INTO accounts (id, display_name, created_at) VALUES ($1, $2, $3)
                     ON CONFLICT (id) DO NOTHING",
                    &[
                        &account.id.as_str(),
                        &account.display_name,
                        &account.created_at,
                    ],
                )
                .await
                .map_err(backend)?;
            Ok(())
        }
    }

    fn list_run_records_by_owner(
        &self,
        owner: &AccountId,
    ) -> impl Future<Output = Result<Vec<RunRecord>, StoreError>> + Send {
        async move {
            let client = self.client.lock().await;
            let rows = client
                .query(
                    "SELECT id, owner, request, created_at FROM run_records
                     WHERE owner = $1
                     ORDER BY created_at, id",
                    &[&owner.as_str()],
                )
                .await
                .map_err(backend)?;
            let mut records = Vec::with_capacity(rows.len());
            for row in rows {
                records.push(RunRecord {
                    id: RunRecordId::new(row.get::<_, String>(0)),
                    owner: AccountId::new(row.get::<_, String>(1)),
                    request: row.get(2),
                    created_at: row.get(3),
                });
            }
            Ok(records)
        }
    }

    fn put_run_record(
        &self,
        record: RunRecord,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        async move {
            let client = self.client.lock().await;
            client
                .execute(
                    "INSERT INTO run_records (id, owner, request, created_at)
                     VALUES ($1, $2, $3, $4)
                     ON CONFLICT (id) DO UPDATE SET owner = $2, request = $3, created_at = $4",
                    &[
                        &record.id.as_str(),
                        &record.owner.as_str(),
                        &record.request,
                        &record.created_at,
                    ],
                )
                .await
                .map_err(backend)?;
            Ok(())
        }
    }

    fn get_run_record(
        &self,
        id: &RunRecordId,
    ) -> impl Future<Output = Result<Option<RunRecord>, StoreError>> + Send {
        async move {
            let client = self.client.lock().await;
            let row = client
                .query_opt(
                    "SELECT id, owner, request, created_at FROM run_records WHERE id = $1",
                    &[&id.as_str()],
                )
                .await
                .map_err(backend)?;
            Ok(row.map(|row| RunRecord {
                id: RunRecordId::new(row.get::<_, String>(0)),
                owner: AccountId::new(row.get::<_, String>(1)),
                request: row.get(2),
                created_at: row.get(3),
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn verdict_labels_round_trip() {
        assert_eq!(
            verdict_from_label(verdict_label(Verdict::Accepted)).unwrap(),
            Verdict::Accepted
        );
        assert_eq!(
            verdict_from_label(verdict_label(Verdict::Refused)).unwrap(),
            Verdict::Refused
        );
    }

    #[test]
    fn unknown_verdict_label_is_a_typed_error_not_a_coercion() {
        assert!(matches!(
            verdict_from_label("corrupted"),
            Err(StoreError::InvalidData(_))
        ));
    }

    #[test]
    fn system_time_maps_to_timestamptz() {
        fn assert_to_sql<T: tokio_postgres::types::ToSql>() {}
        assert_to_sql::<SystemTime>();
    }
}
