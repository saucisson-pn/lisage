//! The workshop run request schema (M4-1, issue #35) and the write
//! route (M5-2, issue #40): the typed contract served at `GET
//! /api/workshop/schema`, and `POST /api/workshop-runs` - the one
//! route that executes engine code (the web directive). The permalink
//! is the request (the web directive): every replayable artifact
//! carries an explicit version, and the parse gate hard rejects every
//! version this schema does not implement, known or unknown alike
//! (F5, engineering-rules II.3); a foreign scenario crosses as
//! `ScenarioUnknown`, named, never improvised.
//!
//! The controls are exactly M8-1's list (issue #49): the collapse and
//! default switches, the order, the encoding, the composite anchor, n.
//! R-share is never a switch: it is measured, not chosen.

use std::sync::Arc;
use std::time::SystemTime;

use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::budgets::{check_scenario_budget, scenario_budget};
use super::runs::{AccountId, RunId, RunRecordView};
use super::scenarios;
use super::ApiError;
use crate::auth::middleware::AuthPrincipal;
use crate::auth::routes::AuthState;

/// The workshop request schema version (F5).
pub const WORKSHOP_SCHEMA_VERSION: u32 = 1;

/// The scenario: the closed set of the corpus's two golden threads.
/// A foreign scenario is hard-rejected by the enum itself (serde rejects
/// unknown variants), never improvised.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioName {
    Philosophers,
    SlidingWindow,
}

/// The encoding axis (spec section 2.4: relative in the interior,
/// absolute at the seams).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Encoding {
    Absolute,
    Relative,
}

/// The decomposition order: the corpus's positional order; further
/// orders arrive with the plan oracle (M2-10, issue #22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    Positional,
}

/// The two reduction switches (M8-1): the absent collapses (R-collapse)
/// and the generalized default (D-abs). R-share is never a switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Switches {
    pub collapse_absent: bool,
    pub generalized_default: bool,
}

/// The composite anchor specification (the sliding window's offsets
/// named per fragment); `None` for the plain positional anchor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompositeAnchor(pub String);

/// A workshop run request: the permalink payload, versioned (F5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkshopRunRequest {
    pub schema_version: u32,
    pub scenario: ScenarioName,
    pub n: u32,
    pub order: Order,
    pub encoding: Encoding,
    pub switches: Switches,
    pub composite_anchor: Option<CompositeAnchor>,
}

/// Typed schema error: a foreign or malformed payload is rejected
/// loudly, never improvised (F5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkshopSchemaError {
    /// The payload carries a version this schema does not implement.
    ForeignVersion { found: u64, expected: u32 },
    /// The payload is not a workshop request at all.
    Malformed(String),
    /// The payload names a scenario outside the closed set (M5-2,
    /// issue #40): named, never improvised.
    ScenarioUnknown { found: String },
}

impl std::fmt::Display for WorkshopSchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WorkshopSchemaError::ForeignVersion { found, expected } => {
                write!(f, "workshop schema version {found} is not {expected}")
            }
            WorkshopSchemaError::Malformed(reason) => write!(f, "malformed request: {reason}"),
            WorkshopSchemaError::ScenarioUnknown { found } => {
                write!(f, "the scenario {found:?} is not one of the corpus scenarios")
            }
        }
    }
}

impl std::error::Error for WorkshopSchemaError {}

impl WorkshopRunRequest {
    /// Parse a request payload; the version gate runs before anything
    /// else: a foreign version is hard-rejected, superseded or unknown
    /// alike (F5).
    pub fn parse(payload: &str) -> Result<Self, WorkshopSchemaError> {
        let value: serde_json::Value = serde_json::from_str(payload)
            .map_err(|error| WorkshopSchemaError::Malformed(error.to_string()))?;
        let found = value
            .get("schema_version")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| WorkshopSchemaError::Malformed("schema_version is missing".into()))?;
        if found != u64::from(WORKSHOP_SCHEMA_VERSION) {
            return Err(WorkshopSchemaError::ForeignVersion {
                found,
                expected: WORKSHOP_SCHEMA_VERSION,
            });
        }
        // The scenario gate (M5-2): a foreign scenario is named, never
        // left to the serde message.
        let scenario = value
            .get("scenario")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| WorkshopSchemaError::Malformed("scenario is missing".into()))?;
        if !matches!(scenario, "philosophers" | "sliding_window") {
            return Err(WorkshopSchemaError::ScenarioUnknown {
                found: scenario.to_string(),
            });
        }
        serde_json::from_value(value)
            .map_err(|error| WorkshopSchemaError::Malformed(error.to_string()))
    }
}

/// `GET /api/workshop/schema` - the served contract document: the
/// request this schema accepts and the response envelope the run route
/// will emit. Public: a contract document, like the OpenAPI surface
/// (M4-2); it leaks nothing and the permalink needs it before login.
async fn workshop_schema() -> Json<serde_json::Value> {
    tracing::debug!(
        version = WORKSHOP_SCHEMA_VERSION,
        "api workshop: schema served"
    );
    let philosophers = scenario_budget(ScenarioName::Philosophers);
    let sliding_window = scenario_budget(ScenarioName::SlidingWindow);
    Json(serde_json::json!({
        "schema_version": WORKSHOP_SCHEMA_VERSION,
        "method": "POST",
        "path": "/api/workshop-runs",
        "availability": "live (M5-2): POST /api/workshop-runs, behind the credentials middleware",
        "permalink": "the request is the permalink: replay is deterministic",
        "request": {
            "schema_version": "u32, must equal 1; foreign versions are hard-rejected (F5)",
            "scenario": "philosophers | sliding_window",
            "n": "u32, bounded by the per-scenario budget (see budgets)",
            "order": "positional",
            "encoding": "absolute | relative",
            "switches": {
                "collapse_absent": "bool (R-collapse: the absent collapses)",
                "generalized_default": "bool (D-abs: the generalized default)"
            },
            "composite_anchor": "string | null: one fragment+shift pair at most (base+1); the horizon fragment is reserved to n; the absolute encoding pins the rotation, so name no anchor under it"
        },
        "response": {
            "schema_version": "u32, 1 (F5)",
            "report": {
                "shared": "u64: the reachable corpus after the GC",
                "paths": "u64: one per assignment of the cube",
                "unfolded": "u64: the explicit trie, leaves included",
                "hits": "u64: the unique-table hits (R-share, measured)",
                "creations": "u64: the unique-table misses",
                "collected": "u64: the merge forms the GC collected"
            },
            "trace": "the JSONL v1 wire text: one op span, one completed visit per word of the cube, the paths count on the S channel",
            "svg": "the SVG the reader renders from the replayed trace",
            "determinism": "the same request yields byte-identical bytes; the run id is content-addressed per owner and lives in the Location header, never in the body"
        },
        "budgets": {
            "mechanism": "one budget family through the store contract (issue #37)",
            "philosophers": {
                "max_n": philosophers.max_n,
                "max_time_seconds": philosophers.max_time_seconds,
                "max_memory_bytes": philosophers.max_memory_bytes
            },
            "sliding_window": {
                "max_n": sliding_window.max_n,
                "max_time_seconds": sliding_window.max_time_seconds,
                "max_memory_bytes": sliding_window.max_memory_bytes
            },
            "work_bound": {
                "cube": scenarios::CUBE_BOUND,
                "note": "the kernel enumerates one word per cube assignment: the cube is the work, bounded until the M6 executor calibrates the watchdogs"
            },
            "scenarios": "sliding_window executes; philosophers waits for its core builder (scenario_not_executable)"
        }
    }))
}

/// The workshop schema router (a public contract document).
pub fn workshop_router() -> Router {
    Router::new().route("/api/workshop/schema", get(workshop_schema))
}

/// The response of one run (M5-2): the measured report, the narrated
/// trace (the JSONL v1 wire text), the SVG the reader renders from
/// the replay. Deterministic by construction: no clock, no
/// identifier, the bytes are a function of the request alone (the
/// permalink is the request).
#[derive(Debug, Serialize)]
pub struct WorkshopRunResponse {
    /// The response schema version (F5).
    pub schema_version: u32,
    /// The triptych and the pool telemetry, the panel invariant
    /// shared <= unfolded.
    pub report: WorkshopReportResponse,
    /// The JSONL v1 wire text of the narrated build.
    pub trace: String,
    /// The SVG rendered by the reader from the replayed trace.
    pub svg: String,
}

/// The measured report of one run.
#[derive(Debug, Serialize)]
pub struct WorkshopReportResponse {
    pub shared: u64,
    pub paths: u64,
    pub unfolded: u64,
    pub hits: u64,
    pub creations: u64,
    pub collected: u64,
}

impl From<lisage_core::workshop::WorkshopReport> for WorkshopReportResponse {
    fn from(report: lisage_core::workshop::WorkshopReport) -> Self {
        Self {
            shared: report.shared,
            paths: report.paths,
            unfolded: report.unfolded,
            hits: report.hits,
            creations: report.creations,
            collected: report.collected,
        }
    }
}

/// The content-addressed run id: the sha256 of the owner and the
/// request bytes - the same request by the same caller is the same
/// run (the deposit replaces by id, replay is idempotent), a
/// different caller's run never collides. The id lives in the
/// `Location` header and the run record, never in the deterministic
/// body.
fn run_id_for(subject: &str, request: &str) -> RunId {
    let mut hasher = Sha256::new();
    hasher.update(subject.as_bytes());
    hasher.update(b"\n");
    hasher.update(request.as_bytes());
    RunId::new(
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    )
}

/// `POST /api/workshop-runs` - the write API (M5-2, issue #40): the
/// one route that executes engine code (the web directive). The
/// typed request crosses the schema gate (a foreign version or
/// scenario is named, never improvised), the budgets refuse before
/// the work (the n cap, then the cube guard), the scenario lane
/// executes the core workshop kernel with the narration on, the
/// reader replays the narrated trace and renders its SVG, and the
/// response - report, trace, svg - is byte-identical for the same
/// request. The record deposits through the same
/// [`RunRecordSource`] seam the reads cross, the permalink is the
/// request.
async fn post_workshop_run(
    principal: AuthPrincipal,
    State(state): State<Arc<AuthState>>,
    body: String,
) -> Result<Response, ApiError> {
    let request = WorkshopRunRequest::parse(&body).map_err(|error| match error {
        WorkshopSchemaError::ForeignVersion { found, expected } => {
            ApiError::Invalid(format!("workshop schema version {found} is not {expected}"))
        }
        WorkshopSchemaError::ScenarioUnknown { found } => ApiError::ScenarioUnknown(format!(
            "the scenario {found:?} is not one of the corpus scenarios"
        )),
        WorkshopSchemaError::Malformed(reason) => ApiError::Invalid(reason),
    })?;
    check_scenario_budget(&request)?;
    scenarios::check_scenario_cube(&request)?;
    let (report, events) = scenarios::run(&request)?;
    let trace = lisage_reader::wire::serialize(&events);
    let replayed = lisage_reader::replay::replay(&events).map_err(|error| {
        ApiError::Unavailable(format!("the narrated trace does not replay: {error}"))
    })?;
    let svg = lisage_reader::svg::render_svg(&replayed);
    let run_id = run_id_for(&principal.subject, &body);
    state.run_records.put(RunRecordView {
        id: run_id.clone(),
        owner: AccountId::new(principal.subject.clone()),
        request: body,
        created_at: SystemTime::now(),
        // Private by default (M5-3, issue #41): sharing is the
        // owner's explicit act, never the deposit's.
        published: false,
    })?;
    tracing::debug!(
        subject = %principal.subject,
        run = %run_id,
        "api workshop: run recorded (the permalink is the request)"
    );
    let mut response = (
        StatusCode::CREATED,
        Json(WorkshopRunResponse {
            schema_version: WORKSHOP_SCHEMA_VERSION,
            report: report.into(),
            trace,
            svg,
        }),
    )
        .into_response();
    let location = format!("/api/runs/{run_id}");
    response.headers_mut().insert(
        header::LOCATION,
        HeaderValue::from_str(&location).expect("a hex id is valid header text"),
    );
    Ok(response)
}

/// The write API router (M5-2): mounted with the auth state, behind
/// the credentials middleware like the run reads (`401
/// session_required` without a principal).
pub fn protected_workshop_router(state: Arc<AuthState>) -> Router {
    Router::new()
        .route("/api/workshop-runs", post(post_workshop_run))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request_payload() -> String {
        serde_json::to_string(&WorkshopRunRequest {
            schema_version: WORKSHOP_SCHEMA_VERSION,
            scenario: ScenarioName::SlidingWindow,
            n: 4,
            order: Order::Positional,
            encoding: Encoding::Relative,
            switches: Switches {
                collapse_absent: true,
                generalized_default: true,
            },
            composite_anchor: Some(CompositeAnchor("base+0".to_string())),
        })
        .expect("serialize")
    }

    #[test]
    fn the_request_round_trips_through_the_parse_gate() {
        let parsed = WorkshopRunRequest::parse(&request_payload()).expect("parse");
        assert_eq!(parsed.scenario, ScenarioName::SlidingWindow);
        assert_eq!(parsed.n, 4);
        assert!(parsed.switches.collapse_absent);
        let reserialized = serde_json::to_string(&parsed).expect("serialize");
        assert_eq!(
            WorkshopRunRequest::parse(&reserialized).expect("parse"),
            parsed
        );
    }

    #[test]
    fn a_foreign_version_is_hard_rejected() {
        let payload = request_payload().replace("schema_version\":1", "schema_version\":2");
        assert_eq!(
            WorkshopRunRequest::parse(&payload),
            Err(WorkshopSchemaError::ForeignVersion {
                found: 2,
                expected: WORKSHOP_SCHEMA_VERSION,
            })
        );
        // And a superseded-or-huge version is rejected the same way,
        // not wrapped or guessed.
        let payload =
            request_payload().replace("schema_version\":1", "schema_version\":4294967296");
        assert_eq!(
            WorkshopRunRequest::parse(&payload),
            Err(WorkshopSchemaError::ForeignVersion {
                found: 4294967296,
                expected: WORKSHOP_SCHEMA_VERSION,
            })
        );
    }

    #[test]
    fn a_malformed_payload_is_rejected_not_improvised() {
        assert!(matches!(
            WorkshopRunRequest::parse("not json"),
            Err(WorkshopSchemaError::Malformed(_))
        ));
        let missing_version = request_payload().replace("\"schema_version\":1,", "");
        assert!(matches!(
            WorkshopRunRequest::parse(&missing_version),
            Err(WorkshopSchemaError::Malformed(_))
        ));
        let body = &request_payload()[1..request_payload().len() - 1];
        let unknown_field = format!("{{{},\"extra\":1}}", body);
        assert!(matches!(
            WorkshopRunRequest::parse(&unknown_field),
            Err(WorkshopSchemaError::Malformed(_))
        ));
    }

    #[test]
    fn a_foreign_scenario_is_named_not_improvised() {
        let payload = request_payload().replace("sliding_window", "order_comparison");
        assert_eq!(
            WorkshopRunRequest::parse(&payload),
            Err(WorkshopSchemaError::ScenarioUnknown {
                found: "order_comparison".to_string(),
            })
        );
        // A missing scenario stays a malformed payload.
        let mut value: serde_json::Value =
            serde_json::from_str(&request_payload()).expect("json");
        value.as_object_mut().expect("object").remove("scenario");
        let missing = serde_json::to_string(&value).expect("serialize");
        assert!(matches!(
            WorkshopRunRequest::parse(&missing),
            Err(WorkshopSchemaError::Malformed(_))
        ));
    }
}
