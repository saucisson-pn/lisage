//! The read-only API (M4-1, issue #35): the public gallery over the
//! committed corpus cases, owner-scoped run record reads behind the M3
//! credentials middleware, and the typed workshop request schema.
//! Writes are born with the M5 write API (issue #40): no route on this
//! surface mutates state.
//!
//! Zone contract (docs/lisage-web-v1/web-interface-directive.md,
//! section 1): the gallery emits no authenticated request and works
//! fully without an account; the run record reads require a principal
//! (`401 session_required` otherwise); the workshop schema is a
//! contract document, served like the OpenAPI surface (M4-2).
//!
//! The durable ADR-0101 store wiring happens at the composition root
//! (recorded follow-up, ADR-0108): reads cross the [`runs::RunRecordSource`]
//! port, the in-process implementation ships here, as it did for the
//! sessions and the verdicts at M3. Since M4-3 the budgets (the
//! request rate middleware and the per-scenario caps) live in
//! [`budgets`], crossing the same store contract.

pub mod budgets;
pub mod gallery;
pub mod runs;
pub mod workshop;

pub use budgets::{
    InMemoryRateLimitStore, RateDecision, RateLimitState, RateLimitStore, RequestRateBudget,
    ScenarioBudget, check_scenario_budget, rate_limit_middleware, scenario_budget,
};
pub use gallery::gallery_router;
pub use runs::{InMemoryRunRecordSource, RunRecordSource, RunRecordView};
pub use workshop::{WORKSHOP_SCHEMA_VERSION, WorkshopRunRequest, workshop_router};

use axum::Json;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::auth::config::ProblemDetails;

/// Typed API error: nothing swallowed, the cause stays visible. Rendered
/// as one RFC 9457 `application/problem+json` payload - the same shape
/// as the `/auth/*` surface (ADR-0108), one typed error contract per
/// surface.
#[derive(Debug)]
pub enum ApiError {
    /// The addressed resource does not exist (or is not the caller's).
    NotFound(String),
    /// The resource exists but is not published yet (an honest absence,
    /// never placeholder bytes: no stub route, issue #35).
    NotPublished(String),
    /// The request is malformed.
    Invalid(String),
    /// A backing store refused or failed.
    Unavailable(String),
    /// The caller exceeded its request budget (M4-3): the surface
    /// refuses before doing the work.
    TooManyRequests(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::NotFound(reason) => write!(f, "not found: {reason}"),
            ApiError::NotPublished(reason) => write!(f, "not published: {reason}"),
            ApiError::Invalid(reason) => write!(f, "invalid request: {reason}"),
            ApiError::Unavailable(reason) => write!(f, "store unavailable: {reason}"),
            ApiError::TooManyRequests(reason) => write!(f, "too many requests: {reason}"),
        }
    }
}

impl std::error::Error for ApiError {}
