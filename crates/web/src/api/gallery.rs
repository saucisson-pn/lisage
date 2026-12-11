//! The public gallery API (M4-1, issue #35): the committed corpus cases
//! served as a manifest (`cases.json`), one page per case, and the
//! per-case SVG. Public by the zone contract: no authenticated request,
//! no account, nothing here is protected - and nothing is a stub.
//!
//! The case data lives in `crates/web/cases/` (committed with the code,
//! embedded by `rust-embed`): the manifest is parsed into typed entries
//! once at startup, every figure carries its corpus source. The site
//! pages of the gallery (M7-2) and the reader-published SVGs (M6) build
//! on this seam later; until a case's SVG is published the route says
//! so honestly (`not_published`), it never serves placeholder bytes.

use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};

use std::fmt;

use super::ApiError;
use crate::http::content_type;

/// A gallery case identifier, distinct from any other string (review
/// checklist C2: identifiers get their own type at the boundary).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CaseId(String);

impl CaseId {
    /// Wrap a raw case identifier.
    pub fn new(raw: String) -> Self {
        Self(raw)
    }

    /// The raw case identifier.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CaseId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The gallery manifest schema version (F5: what survives the process
/// is versioned; a foreign version is a loud failure, never a guess).
pub const CASES_SCHEMA_VERSION: u32 = 1;

/// The committed case assets (`crates/web/cases`, embedded at build
/// time): the manifest and the per-case SVG artifacts.
#[derive(RustEmbed)]
#[folder = "cases"]
struct CaseAssets;

/// One measured figure of a case.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseFigure {
    pub label: String,
    pub value: String,
}

/// One gallery case: the manifest entry is the case page's data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseEntry {
    pub id: CaseId,
    pub title: String,
    pub summary: String,
    pub figures: Vec<CaseFigure>,
    /// The embedded SVG artifact; `None` until the reader publishes
    /// one (M6): an honest absence, never a placeholder.
    pub svg: Option<String>,
    /// The corpus document the figures were measured in: every figure
    /// links back to its source (M7-2's rule, held from day one).
    pub source: String,
}

/// The committed `cases.json` manifest.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CasesManifest {
    pub schema_version: u32,
    pub cases: Vec<CaseEntry>,
}

/// Gallery state: the parsed manifest, loaded once at the composition
/// root. A malformed manifest is a startup failure - the pinned tests
/// keep the committed file valid, and a broken build fails loudly
/// instead of serving errors per request.
#[derive(Clone)]
pub struct GalleryState {
    manifest: CasesManifest,
}

impl GalleryState {
    /// Parse and check the embedded manifest.
    pub fn load() -> Self {
        let bytes = CaseAssets::get("cases.json").expect("cases.json is embedded");
        let manifest: CasesManifest = serde_json::from_slice(&bytes.data)
            .unwrap_or_else(|error| panic!("cases.json is malformed: {error}"));
        assert!(
            manifest.schema_version == CASES_SCHEMA_VERSION,
            "cases.json schema version {} is not {CASES_SCHEMA_VERSION}",
            manifest.schema_version
        );
        for case in &manifest.cases {
            if let Some(svg) = &case.svg {
                assert!(
                    CaseAssets::get(svg).is_some(),
                    "case {} names the svg {svg} but it is not embedded",
                    case.id
                );
            }
        }
        Self { manifest }
    }

    fn case(&self, case_id: &CaseId) -> Option<&CaseEntry> {
        self.manifest.cases.iter().find(|case| &case.id == case_id)
    }
}

/// `GET /api/cases` - the manifest: every case with its figures and
/// its corpus source.
async fn list_cases(State(state): State<GalleryState>) -> Json<CasesManifest> {
    tracing::debug!(
        count = state.manifest.cases.len(),
        "api gallery: manifest served"
    );
    Json(state.manifest.clone())
}

/// `GET /api/cases/{case_id}` - one case page's data.
async fn case_page(
    State(state): State<GalleryState>,
    Path(case_id): Path<CaseId>,
) -> Result<Json<CaseEntry>, ApiError> {
    let case = state
        .case(&case_id)
        .ok_or_else(|| ApiError::NotFound(format!("case {case_id} is not in the manifest")))?;
    tracing::debug!(case = %case.id, "api gallery: case page served");
    Ok(Json(case.clone()))
}

/// `GET /api/cases/{case_id}/svg` - the committed diagram artifact.
async fn case_svg(
    State(state): State<GalleryState>,
    Path(case_id): Path<CaseId>,
) -> Result<Response, ApiError> {
    let case = state
        .case(&case_id)
        .ok_or_else(|| ApiError::NotFound(format!("case {case_id} is not in the manifest")))?;
    let svg = case.svg.as_ref().ok_or_else(|| {
        ApiError::NotPublished(format!("case {case_id} has no published svg yet"))
    })?;
    let file = CaseAssets::get(svg).ok_or_else(|| {
        ApiError::Unavailable(format!(
            "case {case_id} names the svg {svg} but it is not embedded"
        ))
    })?;
    tracing::debug!(case = %case.id, "api gallery: svg served");
    Ok((
        [(header::CONTENT_TYPE, content_type(svg))],
        file.data.into_owned(),
    )
        .into_response())
}

/// The gallery router: the public zone, mounted unconditionally (the
/// landing and the gallery emit no authenticated request).
pub fn gallery_router() -> Router {
    Router::new()
        .route("/api/cases", get(list_cases))
        .route("/api/cases/{case_id}", get(case_page))
        .route("/api/cases/{case_id}/svg", get(case_svg))
        .with_state(GalleryState::load())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_committed_manifest_parses_and_holds_the_corpus_cases() {
        let state = GalleryState::load();
        let ids: Vec<&str> = state
            .manifest
            .cases
            .iter()
            .map(|case| case.id.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "philosophers-n3",
                "philosophers-n4",
                "philosophers-n5",
                "sliding-window"
            ],
            "the corpus cases, in manifest order"
        );
        for case in &state.manifest.cases {
            assert!(!case.figures.is_empty(), "case {} carries figures", case.id);
            assert!(
                case.source.starts_with("docs/"),
                "case {} cites its corpus source",
                case.id
            );
        }
    }

    #[test]
    fn every_published_svg_is_actually_embedded() {
        let state = GalleryState::load();
        let philosophers_svg = "philosophers-7-forms.svg";
        for case in &state.manifest.cases {
            if let Some(svg) = &case.svg {
                assert_eq!(svg, philosophers_svg, "case {} svg", case.id);
                assert!(CaseAssets::get(svg).is_some());
            }
        }
        assert!(
            CaseAssets::get(philosophers_svg)
                .expect("the corpus svg is embedded")
                .data
                .starts_with(b"<svg")
        );
    }
}
