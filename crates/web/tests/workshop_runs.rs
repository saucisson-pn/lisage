//! Tests for the M5-2 write API (issue #40): the deterministic run
//! route behind the credentials middleware - the typed rejections,
//! the byte-identical replay, the record deposited through the same
//! seam the reads cross, and the reader pipeline over the narrated
//! trace.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use lisage_web::api::runs::protected_api_router;
use lisage_web::api::workshop::protected_workshop_router;
use lisage_web::api::{InMemoryRunRecordSource, RunId, RunRecordSource};
use lisage_web::auth::oidc::OidcClient;
use lisage_web::auth::routes::AuthState;
use lisage_web::auth::session::InMemorySessionStore;
use lisage_web::auth::verdicts::InMemoryVerdictStore;
use lisage_web::auth::{AuthConfig, SESSION_TTL};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

fn state(dev_bypass: bool, runs: Arc<dyn RunRecordSource>) -> Arc<AuthState> {
    let oidc = OidcClient::new("https://idp.example", "lisage-web", "unused")
        .expect("oidc client builds");
    AuthState::with_stores(
        AuthConfig {
            issuer: "https://idp.example".to_string(),
            client_id: "lisage-web".to_string(),
            client_secret: String::new(),
            allowed_audiences: Vec::new(),
            redirect_uri: "https://lisage.example/auth/callback".to_string(),
            session_ttl: SESSION_TTL,
            dev_bypass,
        },
        Arc::new(InMemorySessionStore::new()),
        oidc,
        Arc::new(InMemoryVerdictStore::new()),
        runs,
    )
}

fn router(dev_bypass: bool, runs: Arc<dyn RunRecordSource>) -> Router {
    let state = state(dev_bypass, runs);
    protected_api_router(state.clone()).merge(protected_workshop_router(state))
}

async fn post(
    runs: Arc<dyn RunRecordSource>,
    dev_bypass: bool,
    body: &str,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let response = router(dev_bypass, runs)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/workshop-runs")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, headers, String::from_utf8(bytes.to_vec()).unwrap())
}

fn window_request(n: u32, encoding: &str, anchor: &str) -> String {
    format!(
        r#"{{"schema_version":1,"scenario":"sliding_window","n":{n},"order":"positional","encoding":"{encoding}","switches":{{"collapse_absent":true,"generalized_default":true}},"composite_anchor":{anchor}}}"#
    )
}

fn problem_of(text: &str) -> serde_json::Value {
    serde_json::from_str(text).expect("the typed refusals are json")
}

#[tokio::test]
async fn the_run_is_deterministic_and_recorded() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    let first = post(runs.clone(), true, &window_request(4, "relative", "null")).await;
    let second = post(runs.clone(), true, &window_request(4, "relative", "null")).await;
    assert_eq!(first.0, StatusCode::CREATED);
    assert_eq!(second.0, StatusCode::CREATED);
    // Byte-identical: the permalink is the request, the response is a
    // pure function of it.
    assert_eq!(first.2, second.2, "the same request replays identically");
    assert_eq!(
        first.1.get(header::LOCATION).expect("the location"),
        second.1.get(header::LOCATION).expect("the location"),
        "the id is content-addressed"
    );
    let response: serde_json::Value = serde_json::from_str(&first.2).expect("json");
    assert_eq!(response["schema_version"], 1, "the response is versioned (F5)");
    assert_eq!(response["report"]["paths"], 81, "the cube of the ternary universe");
    let shared = response["report"]["shared"].as_u64().expect("shared");
    let unfolded = response["report"]["unfolded"].as_u64().expect("unfolded");
    assert!(shared <= unfolded, "the panel invariant");
    assert!(shared < unfolded, "the folding executes");
    // The narrated trace replays, the SVG is the reader's.
    let trace = response["trace"].as_str().expect("the trace text");
    let events = lisage_reader::wire::parse(trace).expect("the wire v1 gate");
    let replayed = lisage_reader::replay::replay(&events).expect("the invariants hold");
    assert_eq!(response["svg"].as_str().expect("svg"), lisage_reader::svg::render_svg(&replayed));
    // The record deposited: readable through the same seam, the
    // request echoed verbatim.
    let location = first
        .1
        .get(header::LOCATION)
        .expect("the location")
        .to_str()
        .expect("header text");
    let run_id = location.trim_start_matches("/api/runs/");
    let record = runs
        .get(&RunId::new(run_id.to_string()))
        .expect("the source reads")
        .expect("the record deposited");
    assert_eq!(record.request, window_request(4, "relative", "null"));
    // The content-addressed id is a pure function too: sha256 of the
    // owner, a newline, the request bytes - no clock, no counter.
    let mut hasher = Sha256::new();
    hasher.update(b"dev-bypass\n");
    hasher.update(window_request(4, "relative", "null").as_bytes());
    let expected: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(run_id, expected);
}

#[tokio::test]
async fn a_foreign_scenario_is_a_typed_refusal() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    let body = window_request(4, "relative", "null").replace("sliding_window", "order_comparison");
    let (status, headers, text) = post(runs, true, &body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(headers.get(header::CONTENT_TYPE).expect("ct"), "application/problem+json");
    let problem = problem_of(&text);
    assert_eq!(problem["reason"], "scenario_unknown");
}

#[tokio::test]
async fn the_budgets_refuse_before_the_work() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    // The n cap (64 for the sliding window).
    let over_cap = post(runs.clone(), true, &window_request(65, "relative", "null")).await;
    assert_eq!(over_cap.0, StatusCode::BAD_REQUEST);
    assert_eq!(problem_of(&over_cap.2)["reason"], "budget_exceeded");
    // The boundary: the philosophers cube at the bound itself (2^14
    // words) crosses the guard and reaches its own honest refusal;
    // past it (2^15) the guard refuses before the work.
    let at_bound = window_request(14, "relative", "null").replace("sliding_window", "philosophers");
    let (at_status, _headers, at_text) = post(runs.clone(), true, &at_bound).await;
    assert_eq!(at_status, StatusCode::NOT_IMPLEMENTED);
    let at_problem: serde_json::Value = serde_json::from_str(&at_text).expect("json");
    assert_eq!(at_problem["reason"], "scenario_not_executable");
    let past_bound =
        window_request(15, "relative", "null").replace("sliding_window", "philosophers");
    let (past_status, _headers, past_text) = post(runs.clone(), true, &past_bound).await;
    assert_eq!(past_status, StatusCode::BAD_REQUEST);
    let past_problem: serde_json::Value = serde_json::from_str(&past_text).expect("json");
    assert_eq!(past_problem["reason"], "budget_exceeded");
    // The cube guard: 3^9 exceeds the work bound before the work runs.
    let over_cube = post(runs, true, &window_request(9, "relative", "null")).await;
    assert_eq!(over_cube.0, StatusCode::BAD_REQUEST);
    assert_eq!(problem_of(&over_cube.2)["reason"], "budget_exceeded");
}

#[tokio::test]
async fn philosophers_waits_for_its_builder_honestly() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    let body = window_request(5, "relative", "null").replace("sliding_window", "philosophers");
    let (status, _headers, text) = post(runs, true, &body).await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
    let problem = problem_of(&text);
    assert_eq!(problem["reason"], "scenario_not_executable");
}

#[tokio::test]
async fn the_absolute_reading_pins_the_rotation() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    // A named base under the absolute encoding is a phantom control:
    // refused, not ignored.
    let named = post(runs.clone(), true, &window_request(4, "absolute", "\"base+1\"")).await;
    assert_eq!(named.0, StatusCode::BAD_REQUEST);
    assert_eq!(problem_of(&named.2)["reason"], "bad_request");
    // The plain absolute reading runs.
    let plain = post(runs, true, &window_request(4, "absolute", "null")).await;
    assert_eq!(plain.0, StatusCode::CREATED);
}

#[tokio::test]
async fn without_a_principal_the_route_refuses() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    let (status, headers, _text) = post(runs, false, &window_request(4, "relative", "null")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(headers.get(header::CONTENT_TYPE).expect("ct"), "application/problem+json");
}
