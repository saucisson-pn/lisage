//! Tests for the M4-3 budgets (issue #37): the fixed-window rate
//! limit over the API zone with an injected clock, the exempt
//! probes, the typed 429, and the clean window reset.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use axum::routing::get as get_route;
use lisage_web::api::{
    InMemoryRateLimitStore, RateLimitState, RequestRateBudget,
    rate_limit_middleware,
};
use tower::ServiceExt;

/// A router with the rate limit middleware mounted exactly as `app()`
/// mounts it, a budget of two per window, and an injectable clock so
/// the window arithmetic is deterministic.
fn router(clock: Arc<AtomicU64>) -> Router {
    let store = InMemoryRateLimitStore::new({
        let clock = Arc::clone(&clock);
        Box::new(move || clock.load(Ordering::SeqCst))
    });
    let state = RateLimitState::new(RequestRateBudget { per_minute: 2 }, Arc::new(store));
    Router::new()
        .route("/api/ping", get_route(|| async { "pong" }))
        .route("/healthz", get_route(|| async { "ok" }))
        .layer(axum::middleware::from_fn_with_state(
            state,
            rate_limit_middleware,
        ))
}

async fn get(router: &Router, uri: &str) -> (StatusCode, HeaderMap, String) {
    let response = router
        .clone()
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

#[tokio::test]
async fn the_api_zone_is_rate_limited_with_a_typed_refusal() {
    let clock = Arc::new(AtomicU64::new(1_000));
    let app = router(Arc::clone(&clock));

    for _ in 0..2 {
        let (status, _headers, body) = get(&app, "/api/ping").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "pong");
    }
    let (status, headers, body) = get(&app, "/api/ping").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).expect("ct"),
        "application/problem+json"
    );
    // 1_000 is 40s into the 60s window: 20 seconds remain.
    assert_eq!(headers.get(header::RETRY_AFTER).expect("retry-after"), "20");
    let problem: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(problem["reason"], "rate_limited");
    assert_eq!(problem["status"], 429);
}

#[tokio::test]
async fn the_probes_are_exempt_from_the_rate_limit() {
    let clock = Arc::new(AtomicU64::new(1_000));
    let app = router(Arc::clone(&clock));

    let _ = get(&app, "/api/ping").await;
    let _ = get(&app, "/api/ping").await;
    for _ in 0..3 {
        let (status, _headers, _body) = get(&app, "/healthz").await;
        assert_eq!(status, StatusCode::OK, "the probe consumes no budget");
    }
}

#[tokio::test]
async fn the_next_window_starts_clean() {
    let clock = Arc::new(AtomicU64::new(1_000));
    let app = router(Arc::clone(&clock));

    let _ = get(&app, "/api/ping").await;
    let _ = get(&app, "/api/ping").await;
    let (status, _headers, _body) = get(&app, "/api/ping").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);

    clock.store(1_060, Ordering::SeqCst);
    let (status, _headers, body) = get(&app, "/api/ping").await;
    assert_eq!(status, StatusCode::OK, "the new window starts clean");
    assert_eq!(body, "pong");
}
