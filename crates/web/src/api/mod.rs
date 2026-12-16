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
//!
//! Amended at M5-2 (issue #40): the write route (`POST
//! /api/workshop-runs`, [`workshop`]) and its scenario lane
//! ([`scenarios`]) mount here; the typed refusals of the write -
//! `scenario_unknown`, `budget_exceeded`, `scenario_not_executable`
//! - join [`ApiError`].

pub mod budgets;
pub mod scenarios;
pub mod gallery;
pub mod runs;
pub mod workshop;

pub use budgets::{
    InMemoryRateLimitStore, RateDecision, RateLimitState, RateLimitStore, RequestRateBudget,
    ScenarioBudget, check_scenario_budget, rate_limit_middleware, scenario_budget,
};
pub use gallery::{CaseId, gallery_router};
pub use runs::{
    AccountId, InMemoryRunRecordSource, PublicationRequest, PublicRunRecordResponse, PublicRunsPage,
    RunId, RunRecordSource, RunRecordView,
};
pub use workshop::{
    WORKSHOP_SCHEMA_VERSION, WorkshopRunRequest, protected_workshop_router, workshop_router,
};

use axum::Json;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::auth::config::ProblemDetails;

/// Typed API error: nothing swallowed, the cause stays visible. Rendered
/// as one RFC 9457 `application/problem+json` payload - the same shape
/// as the `/auth/*` surface (ADR-0108), one typed error contract per
/// surface.
#[derive(Debug, PartialEq, Eq)]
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
    /// The payload names a scenario outside the closed set (M5-2,
    /// issue #40): the enum gate, named.
    ScenarioUnknown(String),
    /// The request exceeds its scenario budget (M5-2, issue #40):
    /// the n cap or the cube guard.
    BudgetExceeded(String),
    /// The scenario is declared but not executable yet (M5-2,
    /// issue #40): the philosophers builder is not exposed; an
    /// honest absence, never a stub run.
    NotExecutable(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::NotFound(reason) => write!(f, "not found: {reason}"),
            ApiError::NotPublished(reason) => write!(f, "not published: {reason}"),
            ApiError::Invalid(reason) => write!(f, "invalid request: {reason}"),
            ApiError::Unavailable(reason) => write!(f, "store unavailable: {reason}"),
            ApiError::TooManyRequests(reason) => write!(f, "too many requests: {reason}"),
            ApiError::ScenarioUnknown(reason) => write!(f, "scenario unknown: {reason}"),
            ApiError::BudgetExceeded(reason) => write!(f, "budget exceeded: {reason}"),
            ApiError::NotExecutable(reason) => write!(f, "scenario not executable: {reason}"),
        }
    }
}

impl std::error::Error for ApiError {}

impl ApiError {
    /// The stable machine-readable reason (the problem+json `reason`).
    pub fn reason(&self) -> &'static str {
        match self {
            ApiError::NotFound(_) => "not_found",
            ApiError::NotPublished(_) => "not_published",
            ApiError::Invalid(_) => "bad_request",
            ApiError::Unavailable(_) => "store_unavailable",
            ApiError::TooManyRequests(_) => "rate_limited",
            ApiError::ScenarioUnknown(_) => "scenario_unknown",
            ApiError::BudgetExceeded(_) => "budget_exceeded",
            ApiError::NotExecutable(_) => "scenario_not_executable",
        }
    }

    fn status(&self) -> StatusCode {
        match self {
            ApiError::NotFound(_) | ApiError::NotPublished(_) => StatusCode::NOT_FOUND,
            ApiError::Invalid(_) => StatusCode::BAD_REQUEST,
            ApiError::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            ApiError::TooManyRequests(_) => StatusCode::TOO_MANY_REQUESTS,
            ApiError::ScenarioUnknown(_) | ApiError::BudgetExceeded(_) => StatusCode::BAD_REQUEST,
            ApiError::NotExecutable(_) => StatusCode::NOT_IMPLEMENTED,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status();
        let problem = ProblemDetails {
            title: status.canonical_reason().unwrap_or("error").to_string(),
            status: status.as_u16(),
            reason: self.reason(),
            detail: self.to_string(),
        };
        let mut response = (status, Json(problem)).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            axum::http::HeaderValue::from_static("application/problem+json"),
        );
        response
    }
}

#[cfg(test)]
mod tests {
    use super::ApiError;
    use axum::http::StatusCode;

    #[test]
    fn every_variant_maps_to_its_status_and_reason() {
        let cases = [
            (
                ApiError::NotFound("case".into()),
                StatusCode::NOT_FOUND,
                "not_found",
            ),
            (
                ApiError::NotPublished("svg".into()),
                StatusCode::NOT_FOUND,
                "not_published",
            ),
            (
                ApiError::Invalid("n".into()),
                StatusCode::BAD_REQUEST,
                "bad_request",
            ),
            (
                ApiError::Unavailable("lock".into()),
                StatusCode::SERVICE_UNAVAILABLE,
                "store_unavailable",
            ),
            (
                ApiError::TooManyRequests("budget".into()),
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
            ),
            (
                ApiError::ScenarioUnknown("order_comparison".into()),
                StatusCode::BAD_REQUEST,
                "scenario_unknown",
            ),
            (
                ApiError::BudgetExceeded("n".into()),
                StatusCode::BAD_REQUEST,
                "budget_exceeded",
            ),
            (
                ApiError::NotExecutable("philosophers".into()),
                StatusCode::NOT_IMPLEMENTED,
                "scenario_not_executable",
            ),
        ];
        for (error, status, reason) in cases {
            assert_eq!(error.status(), status);
            assert_eq!(error.reason(), reason);
        }
    }
}
