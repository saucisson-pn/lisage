//! The workshop run request schema (M4-1, issue #35): the typed contract
//! of the future `POST /api/workshop-runs` (the route is born with the
//! M5 write API, issue #40), served at `GET /api/workshop/schema`.
//! The permalink is the request (the web directive): every replayable
//! artifact carries an explicit version, and the parse gate hard
//! rejects every version this schema does not implement, known or
//! unknown alike (F5, engineering-rules II.3).
//!
//! The controls are exactly M8-1's list (issue #49): the collapse and
//! default switches, the order, the encoding, the composite anchor, n.
//! R-share is never a switch: it is measured, not chosen.

use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use super::budgets::scenario_budget;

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
}

impl std::fmt::Display for WorkshopSchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WorkshopSchemaError::ForeignVersion { found, expected } => {
                write!(f, "workshop schema version {found} is not {expected}")
            }
            WorkshopSchemaError::Malformed(reason) => write!(f, "malformed request: {reason}"),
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
        "availability": "declared; the route is born with the M5 write API (issue #40)",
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
            "composite_anchor": "string | null (offsets named per fragment; the sliding window's)"
        },
        "response": {
            "report": "the measured report (the shared/paths/unfolded triptych)",
            "trace": "the JSONL event trace (its format is versioned by M6-1, issue #43)",
            "svg": "the diagram rendered by the reader"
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
            }
        }
    }))
}

/// The workshop schema router (a public contract document).
pub fn workshop_router() -> Router {
    Router::new().route("/api/workshop/schema", get(workshop_schema))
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
}
