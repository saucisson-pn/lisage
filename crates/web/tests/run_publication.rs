//! Tests for the M5-3 ownership surface (issue #41): the visibility of
//! the run records - private by default, published by the owner's
//! explicit act, the public gallery reading only the published part
//! without a principal and without the owner in the wire.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use lisage_web::api::runs::{protected_api_router, public_run_router};
use lisage_web::api::workshop::protected_workshop_router;
use lisage_web::api::{AccountId, InMemoryRunRecordSource, RunId, RunRecordSource, RunRecordView};
use lisage_web::auth::oidc::OidcClient;
use lisage_web::auth::routes::AuthState;
use lisage_web::auth::session::InMemorySessionStore;
use lisage_web::auth::verdicts::InMemoryVerdictStore;
use lisage_web::auth::{AuthConfig, DEV_BYPASS_SUBJECT, SESSION_TTL};
use tower::ServiceExt;

fn state(runs: Arc<dyn RunRecordSource>) -> Arc<AuthState> {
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
            dev_bypass: true,
        },
        Arc::new(InMemorySessionStore::new()),
        oidc,
        Arc::new(InMemoryVerdictStore::new()),
        runs,
    )
}

fn router(runs: Arc<dyn RunRecordSource>) -> Router {
    let state = state(runs.clone());
    protected_api_router(state.clone())
        .merge(public_run_router(runs))
        .merge(protected_workshop_router(state))
}

async fn call(
    router: &Router,
    method: &str,
    uri: &str,
    body: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut builder = Request::builder().method(method).uri(uri);
    if body.is_some() {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    let response = router
        .clone()
        .oneshot(
            builder
                .body(Body::from(body.unwrap_or("").to_string()))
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

fn window_request() -> String {
    r#"{"schema_version":1,"scenario":"sliding_window","n":4,"order":"positional","encoding":"relative","switches":{"collapse_absent":true,"generalized_default":true},"composite_anchor":null}"#
        .to_string()
}

fn seed(
    runs: &Arc<InMemoryRunRecordSource>,
    run_id: &str,
    owner: &str,
    published: bool,
    created_at: SystemTime,
) {
    runs.put(RunRecordView {
        id: RunId::new(run_id.to_string()),
        owner: AccountId::new(owner.to_string()),
        request: window_request(),
        created_at,
        published,
    })
    .expect("seed");
}

fn problem_of(text: &str) -> serde_json::Value {
    serde_json::from_str(text).expect("the typed refusals are json")
}

#[tokio::test]
async fn the_owner_publishes_and_the_public_reads() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    let app = router(runs.clone());
    // A run through the write API: deposited private.
    let (status, headers, _body) = call(
        &app,
        "POST",
        "/api/workshop-runs",
        Some(&window_request()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let run_id = headers
        .get(header::LOCATION)
        .expect("the location")
        .to_str()
        .expect("header text")
        .trim_start_matches("/api/runs/")
        .to_string();
    // Private by default: absent on the public surface.
    let (status, _headers, body) = call(
        &app,
        "GET",
        &format!("/api/gallery/runs/{run_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(problem_of(&body)["reason"], "not_found");
    // The owner publishes: one bit, owner-scoped.
    let (status, _headers, body) = call(
        &app,
        "PUT",
        &format!("/api/runs/{run_id}/publication"),
        Some(r#"{"published":true}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let updated: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(updated["published"], true);
    // The public reads: no principal, and no owner in the wire.
    let (status, _headers, body) = call(
        &app,
        "GET",
        &format!("/api/gallery/runs/{run_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let public: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert!(public.get("owner").is_none(), "the subject never crosses");
    assert_eq!(public["request"], serde_json::Value::String(window_request()));
    // The private view shows the owner what the public surface sees.
    let (status, _headers, body) = call(
        &app,
        "GET",
        &format!("/api/runs/{run_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let private: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(private["published"], true);
    // Unpublishing hides the record again.
    let (status, _headers, _body) = call(
        &app,
        "PUT",
        &format!("/api/runs/{run_id}/publication"),
        Some(r#"{"published":false}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _headers, _body) = call(
        &app,
        "GET",
        &format!("/api/gallery/runs/{run_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn publication_by_a_non_owner_is_an_absent_record() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    seed(
        &runs,
        "run-alice",
        "alice",
        false,
        SystemTime::UNIX_EPOCH,
    );
    let app = router(runs);
    // The dev-bypass principal owns nothing here: no existence leak.
    let (status, _headers, body) = call(
        &app,
        "PUT",
        "/api/runs/run-alice/publication",
        Some(r#"{"published":true}"#),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(problem_of(&body)["reason"], "not_found");
}

#[tokio::test]
async fn the_public_list_carries_only_published_records_newest_first() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    let early = SystemTime::UNIX_EPOCH;
    let late = SystemTime::UNIX_EPOCH + Duration::from_secs(60);
    seed(&runs, "run-hidden", "alice", false, early);
    seed(&runs, "run-old", "alice", true, early);
    seed(&runs, "run-new", "bob", true, late);
    let app = router(runs);
    let (status, _headers, body) = call(&app, "GET", "/api/gallery/runs", None).await;
    assert_eq!(status, StatusCode::OK);
    let page: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(page["total"], 2, "only the published records cross");
    let items = page["items"].as_array().expect("items");
    assert_eq!(items[0]["id"], "run-new", "newest first");
    assert_eq!(items[1]["id"], "run-old");
    for item in items {
        assert!(item.get("owner").is_none(), "no owner in the wire");
    }
}

#[tokio::test]
async fn the_run_deposits_private_even_when_the_owner_published_before() {
    let runs = Arc::new(InMemoryRunRecordSource::new());
    let app = router(runs.clone());
    // A first run, published.
    let (_, headers, _) = call(
        &app,
        "POST",
        "/api/workshop-runs",
        Some(&window_request()),
    )
    .await;
    let first = headers
        .get(header::LOCATION)
        .expect("the location")
        .to_str()
        .expect("header text")
        .trim_start_matches("/api/runs/")
        .to_string();
    let (_, _, _) = call(
        &app,
        "PUT",
        &format!("/api/runs/{first}/publication"),
        Some(r#"{"published":true}"#),
    )
    .await;
    // The same request again: the deposit replaces by id and stays
    // private - publication is never inherited by a replay.
    let (_, headers2, _) = call(
        &app,
        "POST",
        "/api/workshop-runs",
        Some(&window_request()),
    )
    .await;
    let replay = headers2
        .get(header::LOCATION)
        .expect("the location")
        .to_str()
        .expect("header text")
        .trim_start_matches("/api/runs/")
        .to_string();
    assert_eq!(first, replay, "the id is content-addressed");
    let record = runs
        .get(&RunId::new(replay))
        .expect("the source reads")
        .expect("the record");
    assert!(!record.published, "the replay deposits private");
    assert_eq!(record.owner.as_str(), DEV_BYPASS_SUBJECT);
}
