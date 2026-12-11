//! Tests for the M4-2 hardening (issue #36): the security and cache
//! headers applied to every response (routes and fallback alike), the
//! SPA fallback, robots.txt, the served OpenAPI document, and HEAD
//! support.

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use lisage_web::app;
use tower::ServiceExt;

async fn call(method: &str, uri: &str) -> (StatusCode, HeaderMap, String) {
    let response = app()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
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

/// The M4-2 security headers, every one of them, on one response.
fn assert_security_headers(headers: &HeaderMap) {
    assert_eq!(
        headers.get(header::X_CONTENT_TYPE_OPTIONS).expect("xcto"),
        "nosniff"
    );
    assert_eq!(headers.get(header::X_FRAME_OPTIONS).expect("xfo"), "DENY");
    assert_eq!(
        headers.get(header::REFERRER_POLICY).expect("referrer"),
        "strict-origin-when-cross-origin"
    );
    let csp = headers
        .get(header::CONTENT_SECURITY_POLICY)
        .expect("csp")
        .to_str()
        .expect("ascii");
    assert!(csp.starts_with("default-src 'self'"), "the CSP: {csp}");
    assert!(csp.contains("object-src 'none'"), "the CSP: {csp}");
    assert!(csp.contains("frame-ancestors 'none'"), "the CSP: {csp}");
}

#[tokio::test]
async fn every_response_carries_the_security_headers() {
    // The shell, the API, and the fallback's 404: the middleware wraps
    // the whole surface, defined exactly once.
    for uri in ["/", "/api/cases", "/assets/does-not-exist.js"] {
        let (status, headers, _body) = call("GET", uri).await;
        assert!(
            status == StatusCode::OK || status == StatusCode::NOT_FOUND,
            "{uri}"
        );
        assert_security_headers(&headers);
    }
}

#[tokio::test]
async fn head_is_supported_on_the_shell() {
    let (status, headers, body) = call("HEAD", "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty(), "HEAD carries no body");
    assert_security_headers(&headers);
}

#[tokio::test]
async fn the_shell_revalidates_and_hashed_bundles_are_immutable() {
    let (_status, headers, _body) = call("GET", "/").await;
    assert_eq!(
        headers.get(header::CACHE_CONTROL).expect("cache"),
        "no-cache",
        "the shell revalidates: no stale page"
    );
    // The immutable direction (the hashed assets under assets/) is
    // pinned by the unit tests of the http module: a fresh checkout
    // embeds no hashed bundle to serve here.
}

#[tokio::test]
async fn the_spa_fallback_serves_the_shell_only_for_client_routes() {
    let (status, headers, body) = call("GET", "/workshop/philosophers-n5").await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a client-side route serves the shell"
    );
    assert_eq!(
        headers.get(header::CONTENT_TYPE).expect("ct"),
        "text/html; charset=utf-8"
    );
    assert!(body.contains("Lisage"), "the shell is branded: {body}");

    // An asset path that does not exist stays an honest 404, and so
    // does anything under the API and the auth zones.
    for uri in [
        "/assets/does-not-exist.js",
        "/api/not-a-route",
        "/auth/not-a-route",
    ] {
        let (status, _headers, _body) = call("GET", uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri} stays a 404");
    }
}

#[tokio::test]
async fn robots_txt_welcomes_crawlers() {
    let (status, headers, body) = call("GET", "/robots.txt").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).expect("ct"),
        "text/plain; charset=utf-8"
    );
    assert!(body.contains("User-agent: *"), "the robots policy: {body}");
    assert!(body.contains("Allow: /"), "the gallery is public: {body}");
}

#[tokio::test]
async fn the_openapi_document_is_served_with_the_code() {
    let (status, headers, body) = call("GET", "/api/openapi.yaml").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).expect("ct"),
        "text/yaml; charset=utf-8"
    );
    assert!(body.contains("openapi: 3"), "an OpenAPI 3 document: {body}");
    assert!(
        body.contains("/api/cases"),
        "the gallery is described: {body}"
    );
    assert!(
        body.contains("/api/runs/{run_id}"),
        "the run record reads are described: {body}"
    );
}
