//! Tests for the M4-1 read-only API (issue #35): the public gallery over
//! the real `app()` router, the served workshop schema, and the
//! owner-scoped run record reads behind the credentials middleware
//! (assembled state, the same seam the composition root wires).

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use lisage_web::api::runs::protected_api_router;
use lisage_web::api::{
    AccountId, InMemoryRunRecordSource, RunId, RunRecordSource, RunRecordView,
    WORKSHOP_SCHEMA_VERSION,
};
use lisage_web::app;
use lisage_web::auth::oidc::OidcClient;
use lisage_web::auth::routes::AuthState;
use lisage_web::auth::session::InMemorySessionStore;
use lisage_web::auth::verdicts::InMemoryVerdictStore;
use lisage_web::auth::{AuthConfig, DEV_BYPASS_SUBJECT, SESSION_TTL};
use tower::ServiceExt;

async fn get(uri: &str) -> (StatusCode, axum::http::HeaderMap, String) {
    let response = app()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, headers, String::from_utf8(bytes.to_vec()).unwrap())
}

fn config(dev_bypass: bool) -> AuthConfig {
    AuthConfig {
        issuer: "https://idp.example".to_string(),
        client_id: "lisage-web".to_string(),
        client_secret: String::new(),
        allowed_audiences: Vec::new(),
        redirect_uri: "https://lisage.example/auth/callback".to_string(),
        session_ttl: SESSION_TTL,
        dev_bypass,
    }
}

fn state(dev_bypass: bool, runs: Arc<dyn RunRecordSource>) -> Arc<AuthState> {
    let oidc =
        OidcClient::new("https://idp.example", "lisage-web", "unused").expect("oidc client builds");
    AuthState::with_stores(
        config(dev_bypass),
        Arc::new(InMemorySessionStore::new()),
        oidc,
        Arc::new(InMemoryVerdictStore::new()),
        runs,
    )
}

fn seeded_run(run_id: &str, owner: &str) -> RunRecordView {
    RunRecordView {
        id: RunId::new(run_id.to_string()),
        owner: AccountId::new(owner.to_string()),
        request: "{\"schema_version\":1,\"scenario\":\"philosophers\"}".to_string(),
        created_at: SystemTime::UNIX_EPOCH,
        published: false,
    }
}

fn seed_at(run_id: &str, owner: &str, created_at: SystemTime) -> RunRecordView {
    RunRecordView {
        id: RunId::new(run_id.to_string()),
        owner: AccountId::new(owner.to_string()),
        request: "{\"schema_version\":1,\"scenario\":\"philosophers\"}".to_string(),
        created_at,
        published: false,
    }
}

#[tokio::test]
async fn the_gallery_manifest_lists_the_corpus_cases() {
    let (status, _headers, body) = get("/api/cases").await;
    assert_eq!(status, StatusCode::OK);
    let manifest: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(
        manifest["schema_version"], 1,
        "the manifest is versioned (F5)"
    );
    let cases = manifest["cases"].as_array().expect("cases array");
    assert_eq!(cases.len(), 4, "the corpus's four cases: {body}");
    for case in cases {
        assert!(case["id"].is_string(), "every case has an id");
        assert!(!case["figures"].as_array().expect("figures").is_empty());
        assert!(case["source"].as_str().unwrap().starts_with("docs/"));
    }
    let sliding_window = cases
        .iter()
        .find(|case| case["id"] == "sliding-window")
        .expect("sliding window case");
    assert!(sliding_window["svg"].is_null(), "no placeholder svg");
}

#[tokio::test]
async fn a_case_page_serves_figures_with_their_source() {
    let (status, _headers, body) = get("/api/cases/philosophers-n5").await;
    assert_eq!(status, StatusCode::OK);
    let case: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert!(case["title"].as_str().unwrap().contains("philosophers"));
    let figures = case["figures"].as_array().expect("figures");
    let reachable = figures
        .iter()
        .find(|figure| figure["label"] == "reachable states")
        .expect("the reachable-states figure");
    assert_eq!(reachable["value"], "152", "the corpus's measured |R_5|");
    assert_eq!(
        case["source"],
        "docs/golden-thread-example-n-philosophers-end-to-end.md"
    );
}

#[tokio::test]
async fn an_unknown_case_is_a_typed_404() {
    let (status, headers, body) = get("/api/cases/does-not-exist").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).expect("ct"),
        "application/problem+json"
    );
    let problem: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(problem["reason"], "not_found");
    assert_eq!(problem["status"], 404);
}

#[tokio::test]
async fn the_case_svg_serves_the_corpus_diagram() {
    let (status, headers, body) = get("/api/cases/philosophers-n3/svg").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).expect("ct"),
        "image/svg+xml"
    );
    assert!(
        body.starts_with("<svg"),
        "the artifact is the corpus diagram"
    );
}

#[tokio::test]
async fn a_case_without_a_published_svg_says_so_honestly() {
    let (status, headers, body) = get("/api/cases/sliding-window/svg").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).expect("ct"),
        "application/problem+json"
    );
    let problem: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(
        problem["reason"], "not_published",
        "never placeholder bytes"
    );
}

#[tokio::test]
async fn the_workshop_schema_pins_the_declared_contract() {
    let (status, _headers, body) = get("/api/workshop/schema").await;
    assert_eq!(status, StatusCode::OK);
    let schema: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(schema["schema_version"], WORKSHOP_SCHEMA_VERSION);
    assert_eq!(schema["method"], "POST");
    assert_eq!(schema["path"], "/api/workshop-runs");
    let request = schema["request"].as_object().expect("request fields");
    for field in [
        "scenario",
        "n",
        "order",
        "encoding",
        "switches",
        "composite_anchor",
    ] {
        assert!(
            request.contains_key(field),
            "the {field} control is declared"
        );
    }
    assert!(
        !body.contains("\"r_share\""),
        "R-share is never a switch (M8-1): {body}"
    );
}

#[tokio::test]
async fn run_reads_require_credentials() {
    let router = protected_api_router(state(false, Arc::new(InMemoryRunRecordSource::new())));
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/runs/run-1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).expect("ct"),
        "application/problem+json"
    );
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let problem: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(problem["reason"], "session_required");
}

#[tokio::test]
async fn run_reads_are_owner_scoped() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    RunRecordSource::put(&*runs, seeded_run("run-own", DEV_BYPASS_SUBJECT)).expect("seed");
    RunRecordSource::put(&*runs, seeded_run("run-foreign", "someone-else")).expect("seed");
    let router = protected_api_router(state(true, runs));

    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/runs/run-own")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let record: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(record["id"], "run-own");
    assert_eq!(record["created_at_unix"], 0);
    assert!(record["request"].as_str().unwrap().contains("philosophers"));

    // A foreign record answers exactly like an absent one: no leak.
    for uri in ["/api/runs/run-foreign", "/api/runs/absent"] {
        let response = router
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let problem: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        assert_eq!(problem["reason"], "not_found", "{uri}");
    }
}

#[tokio::test]
async fn the_run_list_requires_credentials() {
    let router = protected_api_router(state(false, Arc::new(InMemoryRunRecordSource::new())));
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/runs")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let problem: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(problem["reason"], "session_required");
}

#[tokio::test]
async fn the_run_list_is_owner_scoped_and_ordered() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    let early = SystemTime::UNIX_EPOCH;
    let late = SystemTime::UNIX_EPOCH + Duration::from_secs(60);
    RunRecordSource::put(&*runs, seed_at("run-early", DEV_BYPASS_SUBJECT, early)).expect("seed");
    RunRecordSource::put(&*runs, seed_at("run-late", DEV_BYPASS_SUBJECT, late)).expect("seed");
    RunRecordSource::put(&*runs, seed_at("run-foreign", "someone-else", early)).expect("seed");
    let router = protected_api_router(state(true, runs));

    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/runs")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let page: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(page["total"], 2, "the foreign record never appears: {page}");
    let ids: Vec<&str> = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["id"].as_str().expect("id"))
        .collect();
    assert_eq!(ids, vec!["run-early", "run-late"], "oldest first: {page}");
    assert_eq!(page["offset"], 0);
    assert_eq!(page["limit"], 50, "the default limit is 50");
}

#[tokio::test]
async fn the_run_list_paginates() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    let epoch = SystemTime::UNIX_EPOCH;
    RunRecordSource::put(&*runs, seed_at("run-a", DEV_BYPASS_SUBJECT, epoch)).expect("seed");
    RunRecordSource::put(&*runs, seed_at("run-b", DEV_BYPASS_SUBJECT, epoch)).expect("seed");
    let router = protected_api_router(state(true, runs));

    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/runs?offset=1&limit=1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let page: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    let items = page["items"].as_array().expect("items");
    assert_eq!(items.len(), 1, "the page carries one record: {page}");
    assert_eq!(page["total"], 2);
    assert_eq!(page["offset"], 1);
    assert_eq!(page["limit"], 1);

    // A limit above the cap is clamped to 200, never unbounded.
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/runs?limit=9999")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let page: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(page["limit"], 200, "the limit is capped at 200: {page}");
}
