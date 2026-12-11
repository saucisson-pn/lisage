//! Owner-scoped run record reads (M4-1, issue #35):
//! `GET /api/runs/{run_id}`, behind the M3 credentials middleware.
//! Writes are born with the M5 write API (issue #40): the store starts
//! empty and stays empty until then - the route is born protected, and
//! an absent record is an honest `not_found`.
//!
//! The reads cross the [`RunRecordSource`] port - the same seam the
//! sessions and the verdicts cross (ADR-0108): the durable ADR-0101
//! store (its `run_records` kind) plugs in at the composition root; the
//! in-process implementation is the permanent local fallback. A record
//! owned by someone else answers exactly like an absent one: no
//! existence leak across owners.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::auth::middleware::AuthPrincipal;
use crate::auth::routes::AuthState;
use super::ApiError;

/// A workshop run record as the API reads it (the ADR-0101 `run_records`
/// kind; the owner is the IdP subject of the run's caller).
#[derive(Debug, Clone)]
pub struct RunRecordView {
    pub id: String,
    pub owner: String,
    /// The request is the permalink (the web directive): the stored
    /// request bytes rebuild the response deterministically.
    pub request: String,
    pub created_at: SystemTime,
}

/// The run record source port: the seam the durable ADR-0101 store plugs
/// into at the composition root (it mirrors `Store::get_run_record`).
pub trait RunRecordSource: Send + Sync {
    /// Fetch one record; `Ok(None)` when absent.
    fn get(&self, run_id: &str) -> Result<Option<RunRecordView>, ApiError>;
    /// Store one record, replacing any existing one with the same id.
    /// The write route is born in M5; tests and the seeding path cross
    /// the same seam.
    fn put(&self, record: RunRecordView) -> Result<(), ApiError>;
}

/// The in-process run record source: the permanent local fallback.
pub struct InMemoryRunRecordSource {
    records: Mutex<HashMap<String, RunRecordView>>,
}

/// The lock-poisoned reason: both store operations cross the same lock,
/// the reason is the same honest one.
fn lock_poisoned() -> ApiError {
    ApiError::Unavailable("lock poisoned".to_string())
}

impl InMemoryRunRecordSource {
    /// An empty store.
    pub fn new() -> Self {
        Self {
            records: Mutex::new(HashMap::new()),
        }
    }
}

impl Default for InMemoryRunRecordSource {
    fn default() -> Self {
        Self::new()
    }
}

impl RunRecordSource for InMemoryRunRecordSource {
    fn get(&self, run_id: &str) -> Result<Option<RunRecordView>, ApiError> {
        let records = self.records.lock().map_err(|_| lock_poisoned())?;
        Ok(records.get(run_id).cloned())
    }

    fn put(&self, record: RunRecordView) -> Result<(), ApiError> {
        let mut records = self.records.lock().map_err(|_| lock_poisoned())?;
        records.insert(record.id.clone(), record);
        Ok(())
    }
}

/// The wire shape of one run record.
#[derive(Debug, Serialize)]
pub struct RunRecordDto {
    pub id: String,
    pub request: String,
    /// Unix seconds: deterministic at the boundary, no clock formatting
    /// and no new dependency for an RFC 3339 renderer.
    pub created_at_unix: u64,
}

impl From<RunRecordView> for RunRecordDto {
    fn from(record: RunRecordView) -> Self {
        let created_at_unix = record
            .created_at
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        Self {
            id: record.id,
            request: record.request,
            created_at_unix,
        }
    }
}

/// `GET /api/runs/{run_id}` - one of the caller's run records: behind
/// the credentials middleware (`401 session_required` without a
/// principal), owner-scoped (`not_found` for anyone else's record).
async fn get_run(
    principal: AuthPrincipal,
    State(state): State<Arc<AuthState>>,
    Path(run_id): Path<String>,
) -> Result<Json<RunRecordDto>, ApiError> {
    let record = state
        .run_records
        .get(&run_id)?
        .filter(|record| record.owner == principal.subject)
        .ok_or_else(|| ApiError::NotFound(format!("no run record {run_id} for this caller")))?;
    tracing::debug!(run = %record.id, "api runs: record read");
    Ok(Json(RunRecordDto::from(record)))
}

/// The protected API router: mounted with the auth state, so the
/// credentials middleware resolves the principal (M4-1: born protected).
pub fn protected_api_router(state: Arc<AuthState>) -> Router {
    Router::new()
        .route("/api/runs/{run_id}", get(get_run))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(owner: &str) -> RunRecordView {
        RunRecordView {
            id: "run-1".to_string(),
            owner: owner.to_string(),
            request: "{\"scenario\":\"philosophers\"}".to_string(),
            created_at: SystemTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn the_source_round_trips_and_replaces_by_id() {
        let source = InMemoryRunRecordSource::new();
        assert!(source.get("run-1").expect("get").is_none());
        source.put(record("alice")).expect("put");
        let read = source.get("run-1").expect("get").expect("present");
        assert_eq!(read.owner, "alice");
        source.put(record("bob")).expect("put");
        let read = source.get("run-1").expect("get").expect("present");
        assert_eq!(read.owner, "bob", "put replaces by id");
    }

    #[test]
    fn the_dto_carries_unix_seconds() {
        let dto = RunRecordDto::from(record("alice"));
        assert_eq!(dto.id, "run-1");
        assert_eq!(dto.created_at_unix, 0);
        assert!(dto.request.contains("philosophers"));
    }
}
