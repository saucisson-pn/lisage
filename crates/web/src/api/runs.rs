//! Owner-scoped run record reads (M4-1, issue #35):
//! `GET /api/runs/{run_id}`, behind the M3 credentials middleware.
//! Since M5-1 (issue #39, ADR-0109) the caller's records are also
//! listable: `GET /api/runs`, paginated, scoped at the port to the
//! caller's subject. Writes are born with the M5 write API (issue #40):
//! the store starts empty and stays empty until then - the routes are
//! an absent record is an honest `not_found`.
//!
//! The reads cross the [`RunRecordSource`] port - the same seam the
//! sessions and the verdicts cross (ADR-0108): the durable ADR-0101
//! store (its `run_records` kind) plugs in at the composition root; the
//! in-process implementation is the permanent local fallback. A record
//! owned by someone else answers exactly like an absent one: no
//! existence leak across owners. The port's `list_by_owner` mirrors
//! `Store::list_run_records_by_owner` (ADR-0109): the scoping is the
//! port's, so no route can list across owners.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use super::ApiError;
use crate::auth::middleware::AuthPrincipal;
use crate::auth::routes::AuthState;

/// A run identifier, distinct from any other string (review checklist C2:
/// identifiers get their own type at the boundary).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RunId(String);

impl RunId {
    /// Wrap a raw run identifier.
    pub fn new(raw: String) -> Self {
        Self(raw)
    }

    /// The raw run identifier.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A user account identifier, distinct from any other string (review
/// checklist C2: identifiers get their own type at the boundary). The
/// web crate never depends on lisage-backend (boundary M1-2), so the
/// type lives here, mirroring the backend's `AccountId`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AccountId(String);

impl AccountId {
    /// Wrap a raw account identifier.
    pub fn new(raw: String) -> Self {
        Self(raw)
    }

    /// The raw account identifier.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AccountId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A workshop run record as the API reads it (the ADR-0101 `run_records`
/// kind; the owner is the IdP subject of the run's caller).
#[derive(Debug, Clone)]
pub struct RunRecordView {
    pub id: RunId,
    pub owner: AccountId,
    /// The request is the permalink (the web directive): the stored
    /// request bytes rebuild the response deterministically.
    pub request: String,
    pub created_at: SystemTime,
}

/// The run record source port: the seam the durable ADR-0101 store plugs
/// into at the composition root (it mirrors `Store::get_run_record`).
pub trait RunRecordSource: Send + Sync {
    /// Fetch one record; `Ok(None)` when absent.
    fn get(&self, run_id: &RunId) -> Result<Option<RunRecordView>, ApiError>;
    /// Store one record, replacing any existing one with the same id.
    /// The write route is born in M5; tests and the seeding path cross
    /// the same seam.
    fn put(&self, record: RunRecordView) -> Result<(), ApiError>;
    /// List the owner's records, oldest first (ties by id): the
    /// per-user scoping of M5-1 (ADR-0109), mirroring
    /// `Store::list_run_records_by_owner` - the port owns the scoping,
    /// so no route can list across owners.
    fn list_by_owner(&self, owner: &AccountId) -> Result<Vec<RunRecordView>, ApiError>;
}

/// The in-process run record source: the permanent local fallback.
pub struct InMemoryRunRecordSource {
    records: Mutex<HashMap<RunId, RunRecordView>>,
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
    fn get(&self, run_id: &RunId) -> Result<Option<RunRecordView>, ApiError> {
        let records = self.records.lock().map_err(|_| lock_poisoned())?;
        Ok(records.get(run_id).cloned())
    }

    fn put(&self, record: RunRecordView) -> Result<(), ApiError> {
        let mut records = self.records.lock().map_err(|_| lock_poisoned())?;
        records.insert(record.id.clone(), record);
        Ok(())
    }

    fn list_by_owner(&self, owner: &AccountId) -> Result<Vec<RunRecordView>, ApiError> {
        let records = self.records.lock().map_err(|_| lock_poisoned())?;
        let mut owned: Vec<RunRecordView> = records
            .values()
            .filter(|record| &record.owner == owner)
            .cloned()
            .collect();
        // Stable sort: ties break by id, so the id pass runs first.
        owned.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
        owned.sort_by_key(|record| record.created_at);
        Ok(owned)
    }
}

/// The wire shape of one run record.
#[derive(Debug, Serialize)]
pub struct RunRecordResponse {
    pub id: RunId,
    pub request: String,
    /// Unix seconds: deterministic at the boundary, no clock formatting
    /// and no new dependency for an RFC 3339 renderer.
    pub created_at_unix: u64,
}

impl From<RunRecordView> for RunRecordResponse {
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

/// Pagination for `GET /api/runs`: offset/limit, capped (HTTP
/// checklist 6: list endpoints paginate, never unbounded).
#[derive(Debug, Deserialize)]
pub struct RunsQuery {
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: usize = 200;

fn default_limit() -> usize {
    DEFAULT_LIMIT
}

/// The paginated run record page.
#[derive(Debug, Serialize)]
pub struct RunsPage {
    pub items: Vec<RunRecordResponse>,
    pub total: usize,
    pub offset: usize,
    pub limit: usize,
}

/// `GET /api/runs/{run_id}` - one of the caller's run records: behind
/// the credentials middleware (`401 session_required` without a
/// principal), owner-scoped (`not_found` for anyone else's record).
async fn get_run(
    principal: AuthPrincipal,
    State(state): State<Arc<AuthState>>,
    Path(run_id): Path<RunId>,
) -> Result<Json<RunRecordResponse>, ApiError> {
    let record = state
        .run_records
        .get(&run_id)?
        .filter(|record| record.owner.as_str() == principal.subject)
        .ok_or_else(|| ApiError::NotFound(format!("no run record {run_id} for this caller")))?;
    tracing::debug!(run = %record.id, "api runs: record read");
    Ok(Json(RunRecordResponse::from(record)))
}

/// `GET /api/runs` - the caller's run records, oldest first, paginated:
/// behind the credentials middleware (`401 session_required` without a
/// principal), scoped at the port to the caller's subject (M5-1,
/// ADR-0109): the route can only ever name its own owner.
async fn list_runs(
    principal: AuthPrincipal,
    State(state): State<Arc<AuthState>>,
    Query(query): Query<RunsQuery>,
) -> Result<Json<RunsPage>, ApiError> {
    let limit = query.limit.min(MAX_LIMIT);
    let owned = state
        .run_records
        .list_by_owner(&AccountId::new(principal.subject.clone()))?;
    tracing::debug!(subject = %principal.subject, "api runs: list read");
    let total = owned.len();
    let items = owned
        .into_iter()
        .skip(query.offset)
        .take(limit)
        .map(RunRecordResponse::from)
        .collect();
    Ok(Json(RunsPage {
        items,
        total,
        offset: query.offset,
        limit,
    }))
}

/// The protected API router: mounted with the auth state, so the
/// credentials middleware resolves the principal (M4-1: born protected).
pub fn protected_api_router(state: Arc<AuthState>) -> Router {
    Router::new()
        .route("/api/runs", get(list_runs))
        .route("/api/runs/{run_id}", get(get_run))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn record(owner: &str) -> RunRecordView {
        RunRecordView {
            id: RunId::new("run-1".to_string()),
            owner: AccountId::new(owner.to_string()),
            request: "{\"scenario\":\"philosophers\"}".to_string(),
            created_at: SystemTime::UNIX_EPOCH,
        }
    }

    fn record_at(run_id: &str, owner: &str, created_at: SystemTime) -> RunRecordView {
        RunRecordView {
            id: RunId::new(run_id.to_string()),
            owner: AccountId::new(owner.to_string()),
            request: "{\"scenario\":\"philosophers\"}".to_string(),
            created_at,
        }
    }

    #[test]
    fn the_source_round_trips_and_replaces_by_id() {
        let source = InMemoryRunRecordSource::new();
        let run_id = RunId::new("run-1".to_string());
        assert!(source.get(&run_id).expect("get").is_none());
        source.put(record("alice")).expect("put");
        let read = source.get(&run_id).expect("get").expect("present");
        assert_eq!(read.owner.as_str(), "alice");
        source.put(record("bob")).expect("put");
        let read = source.get(&run_id).expect("get").expect("present");
        assert_eq!(read.owner.as_str(), "bob", "put replaces by id");
    }

    #[test]
    fn the_response_carries_unix_seconds() {
        let response = RunRecordResponse::from(record("alice"));
        assert_eq!(response.id, RunId::new("run-1".to_string()));
        assert_eq!(response.created_at_unix, 0);
        assert!(response.request.contains("philosophers"));
    }

    #[test]
    fn the_source_lists_by_owner_oldest_first() {
        let source = InMemoryRunRecordSource::new();
        let early = SystemTime::UNIX_EPOCH;
        let late = SystemTime::UNIX_EPOCH + Duration::from_secs(60);
        source.put(record_at("run-1", "alice", early)).expect("put");
        source.put(record_at("run-2", "alice", late)).expect("put");
        source.put(record_at("run-3", "bob", early)).expect("put");
        let owned = source
            .list_by_owner(&AccountId::new("alice".to_string()))
            .expect("list");
        assert_eq!(owned.len(), 2, "the list is scoped to the owner");
        assert_eq!(owned[0].id, RunId::new("run-1".to_string()));
        assert_eq!(owned[1].id, RunId::new("run-2".to_string()));
    }
}
