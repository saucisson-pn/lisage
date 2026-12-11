//! The M4-4 HTTP integration harness (issue #38): the real `app()`
//! routes over a real TCP loopback server, driven by a real HTTP
//! client (reqwest), one scenario env at a time - the composition
//! root read exactly the way the server reads it at boot.
//!
//! Env is process-global, so every scenario holds the env lock for
//! its whole lifetime: the scenarios serialize inside this binary
//! (and run one process per test under nextest).

use std::sync::Mutex;
use std::sync::MutexGuard;

use lisage_web::app;

/// The process-wide env lock: one scenario at a time.
static ENV_LOCK: Mutex<()> = Mutex::new(());

/// The auth and budget knobs a scenario may own.
const AUTH_KNOBS: [&str; 6] = [
    "AUTH_DISABLED",
    "AUTH_ISSUER",
    "AUTH_CLIENT_ID",
    "AUTH_CLIENT_SECRET",
    "LISAGE_RATE_LIMIT_PER_MINUTE",
    "LISAGE_ENV",
];

/// Enter one scenario's env: clear the knobs, set the scenario's, and
/// hold the lock until the test ends. The lock survives a poisoned
/// unwind (the loud-misconfiguration test panics inside a scenario).
fn scenario(vars: &[(&str, &str)]) -> MutexGuard<'static, ()> {
    let guard = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for knob in AUTH_KNOBS {
        unsafe { std::env::remove_var(knob) };
    }
    for (key, value) in vars {
        unsafe { std::env::set_var(key, value) };
    }
    guard
}

/// Spawn the real server on an ephemeral loopback port: the same
/// `app()` the entry point serves, behind a real TCP listener.
async fn spawn_server() -> (reqwest::Url, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind the loopback");
    let port = listener.local_addr().expect("the bound addr").port();
    let router = app();
    let handle = tokio::spawn(async move {
        axum::serve(listener, router)
            .await
            .expect("the server serves");
    });
    let base = reqwest::Url::parse(&format!("http://127.0.0.1:{port}"))
        .expect("the base url");
    (base, handle)
}

/// GET one path on the running server.
async fn get(client: &reqwest::Client, base: &reqwest::Url, path: &str) -> reqwest::Response {
    client
        .get(base.join(path).expect("the url"))
        .send()
        .await
        .expect("the request")
}

#[tokio::test]
async fn the_public_surface_over_real_tcp() {
    let _env = scenario(&[("AUTH_DISABLED", "1"), ("LISAGE_ENV", "test")]);
    let (base, server) = spawn_server().await;
    let client = reqwest::Client::new();

    // The branded shell with the M4-2 hardening headers.
    let shell = get(&client, &base, "/").await;
    assert_eq!(shell.status(), reqwest::StatusCode::OK);
    let headers = shell.headers().clone();
    let body = shell.text().await.expect("the shell body");
    assert!(body.contains("Lisage"), "the shell is branded: {body}");
    assert_eq!(
        headers
            .get(reqwest::header::X_CONTENT_TYPE_OPTIONS)
            .expect("xcto"),
        "nosniff"
    );
    let csp = headers
        .get(reqwest::header::CONTENT_SECURITY_POLICY)
        .expect("the csp")
        .to_str()
        .expect("ascii");
    assert!(csp.starts_with("default-src 'self'"), "the CSP: {csp}");
    assert_eq!(
        headers.get(reqwest::header::CACHE_CONTROL).expect("cache"),
        "no-cache",
        "the shell revalidates"
    );

    // The gallery, the workshop schema, the robots policy, the OpenAPI
    // document: the whole public surface, over real TCP.
    let manifest: serde_json::Value = get(&client, &base, "/api/cases")
        .await
        .json()
        .await
        .expect("the manifest");
    assert_eq!(manifest["cases"].as_array().expect("cases").len(), 4);

    let svg = get(&client, &base, "/api/cases/philosophers-n3/svg").await;
    assert_eq!(svg.status(), reqwest::StatusCode::OK);
    assert_eq!(
        svg
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .expect("ct"),
        "image/svg+xml"
    );
    let svg_body = svg.text().await.expect("the svg body");
    assert!(svg_body.starts_with("<svg"), "the artifact: {svg_body}");

    let schema: serde_json::Value = get(&client, &base, "/api/workshop/schema")
        .await
        .json()
        .await
        .expect("the schema");
    assert_eq!(schema["budgets"]["philosophers"]["max_n"], 200);

    let robots = get(&client, &base, "/robots.txt").await;
    let robots_body = robots.text().await.expect("the robots body");
    assert!(
        robots_body.contains("User-agent: *"),
        "the policy: {robots_body}"
    );

    let openapi = get(&client, &base, "/api/openapi.yaml").await;
    assert_eq!(
        openapi
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .expect("ct"),
        "text/yaml; charset=utf-8"
    );
    let openapi_body = openapi.text().await.expect("the document");
    assert!(
        openapi_body.contains("openapi: 3"),
        "the document: {openapi_body}"
    );

    server.abort();
}

#[tokio::test]
async fn head_and_the_spa_fallback_over_real_tcp() {
    let _env = scenario(&[("AUTH_DISABLED", "1"), ("LISAGE_ENV", "test")]);
    let (base, server) = spawn_server().await;
    let client = reqwest::Client::new();

    // HEAD answers 200 with no body (M4-2).
    let head = client
        .head(base.join("/").expect("the root"))
        .send()
        .await
        .expect("the head request");
    assert_eq!(head.status(), reqwest::StatusCode::OK);
    assert_eq!(
        head.text().await.expect("the body"),
        "",
        "HEAD carries no body"
    );

    // A client-side route serves the shell, the front router picks it
    // up; a missing asset stays an honest 404.
    let spa = get(&client, &base, "/workshop/philosophers-n5").await;
    assert_eq!(spa.status(), reqwest::StatusCode::OK);
    assert_eq!(
        spa
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .expect("ct"),
        "text/html; charset=utf-8"
    );
    let missing = get(&client, &base, "/assets/does-not-exist.js").await;
    assert_eq!(missing.status(), reqwest::StatusCode::NOT_FOUND);

    server.abort();
}

#[tokio::test]
async fn the_protected_zone_over_real_tcp() {
    // The dev bypass (AUTH_DISABLED=1 inside test): the run record
    // reads are authenticated, and the empty store answers honestly.
    let _env = scenario(&[("AUTH_DISABLED", "1"), ("LISAGE_ENV", "test")]);
    let (base, server) = spawn_server().await;
    let client = reqwest::Client::new();

    let response = get(&client, &base, "/api/runs/absent").await;
    assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);
    assert_eq!(
        response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .expect("ct"),
        "application/problem+json"
    );
    let problem: serde_json::Value = response.json().await.expect("the problem");
    assert_eq!(problem["reason"], "not_found");

    server.abort();
}

#[tokio::test]
async fn the_protected_zone_requires_credentials_over_real_tcp() {
    // A configured issuer, no bypass, no credential: the protected
    // zone answers 401 with the typed problem, over real TCP.
    let _env = scenario(&[
        ("AUTH_ISSUER", "https://idp.example"),
        ("AUTH_CLIENT_ID", "lisage-web"),
        ("AUTH_CLIENT_SECRET", "unused"),
    ]);
    let (base, server) = spawn_server().await;
    let client = reqwest::Client::new();

    let response = get(&client, &base, "/api/runs/run-1").await;
    assert_eq!(response.status(), reqwest::StatusCode::UNAUTHORIZED);
    let problem: serde_json::Value = response.json().await.expect("the problem");
    assert_eq!(problem["reason"], "session_required");

    server.abort();
}

#[tokio::test]
async fn the_rate_limit_over_real_tcp() {
    // The env knob of M4-3, read by the composition root: two requests
    // per window, the third is refused with the typed 429, and the
    // probes stay free.
    let _env = scenario(&[("LISAGE_RATE_LIMIT_PER_MINUTE", "2")]);
    let (base, server) = spawn_server().await;
    let client = reqwest::Client::new();

    for _ in 0..2 {
        let response = get(&client, &base, "/api/cases").await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);
    }
    let refused = get(&client, &base, "/api/cases").await;
    assert_eq!(refused.status(), reqwest::StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        refused
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .expect("ct"),
        "application/problem+json"
    );
    let retry_after: u64 = refused
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .expect("retry-after")
        .to_str()
        .expect("ascii")
        .parse()
        .expect("seconds");
    assert!((1..=60).contains(&retry_after), "window: {retry_after}");
    let problem: serde_json::Value = refused.json().await.expect("the problem");
    assert_eq!(problem["reason"], "rate_limited");

    let probe = get(&client, &base, "/healthz").await;
    assert_eq!(probe.status(), reqwest::StatusCode::OK, "the probe is exempt");

    server.abort();
}

#[test]
fn a_misconfigured_bypass_aborts_the_composition_root_loudly() {
    // AUTH_DISABLED=1 outside dev/test is a guard-rail failure: the
    // composition root panics, it never silently disables auth.
    let _env = scenario(&[("AUTH_DISABLED", "1"), ("LISAGE_ENV", "production")]);
    let result = std::panic::catch_unwind(app);
    assert!(result.is_err(), "the misconfiguration aborts loudly");
}
