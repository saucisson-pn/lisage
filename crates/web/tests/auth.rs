//! Integration tests for the ADR-0108 auth surface (M3-1, issue #30).
//!
//! The full code-exchange path is exercised end-to-end by the M3-5 harness
//! against a dedicated test client on a test IdP; here the routes are tested
//! offline with pre-seeded OIDC endpoints.

use std::env;
use std::sync::{Arc, Mutex, OnceLock};

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use lisage_web::auth::oidc::{Endpoints, OidcClient};
use lisage_web::auth::routes::{AuthState, auth_router, is_internal_path};
use lisage_web::auth::session::{InMemorySessionStore, session_cookie};
use lisage_web::auth::{AuthConfig, AuthError, SESSION_COOKIE};
use tower::ServiceExt;

/// Env-mutating tests run under one lock: the process env is global.
fn env_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn test_config() -> AuthConfig {
    AuthConfig {
        issuer: "https://idp.example".to_string(),
        client_id: "lisage-web".to_string(),
        client_secret: "s3cret-value".to_string(),
        allowed_audiences: vec!["lisage-api".to_string()],
        redirect_uri: "https://lisage.example/auth/callback".to_string(),
        session_ttl: lisage_web::auth::SESSION_TTL,
        dev_bypass: false,
    }
}

fn test_state() -> Arc<AuthState> {
    let endpoints = Endpoints {
        authorization_endpoint: "https://idp.example/oauth/v2/authorize".to_string(),
        token_endpoint: "https://idp.example/oauth/v2/token".to_string(),
        jwks_uri: "https://idp.example/oauth/v2/keys".to_string(),
        introspection_endpoint: Some("https://idp.example/oauth/v2/introspect".to_string()),
        revocation_endpoint: Some("https://idp.example/oauth/v2/revoke".to_string()),
        end_session_endpoint: Some("https://idp.example/oidc/v1/end_session".to_string()),
    };
    let oidc = OidcClient::new("https://idp.example", "lisage-web", "secret")
        .expect("client")
        .with_endpoints(endpoints);
    AuthState::with_client(
        test_config(),
        Arc::new(InMemorySessionStore::new()),
        oidc,
        Arc::new(lisage_web::auth::InMemoryVerdictStore::new()),
    )
}

#[test]
fn flag_is_off_without_issuer() {
    let _guard = env_lock().lock().expect("lock");
    // SAFETY: edition 2024 makes env mutation unsafe; the env lock serializes
    // every env-mutating test in this process, vars removed before returning.
    unsafe { env::remove_var("AUTH_ISSUER") };
    unsafe { env::remove_var("AUTH_DISABLED") };
    assert!(matches!(AuthConfig::from_env(), Ok(None)));
}

#[test]
fn auth_disabled_fails_outside_dev() {
    let _guard = env_lock().lock().expect("lock");
    // SAFETY: serialized by env_lock, removed before the test returns.
    unsafe { env::set_var("AUTH_DISABLED", "1") };
    unsafe { env::set_var("LISAGE_ENV", "production") };
    let result = AuthConfig::from_env();
    // SAFETY: serialized by env_lock.
    unsafe { env::remove_var("AUTH_DISABLED") };
    unsafe { env::remove_var("LISAGE_ENV") };
    assert!(
        matches!(result, Err(AuthError::DisabledOutsideDev)),
        "the guard rail must fail outside dev, got {result:?}"
    );
}

#[test]
fn auth_disabled_is_honored_in_dev() {
    let _guard = env_lock().lock().expect("lock");
    // SAFETY: serialized by env_lock, removed before the test returns.
    unsafe { env::set_var("AUTH_DISABLED", "1") };
    unsafe { env::set_var("LISAGE_ENV", "dev") };
    let result = AuthConfig::from_env();
    // SAFETY: serialized by env_lock.
    unsafe { env::remove_var("AUTH_DISABLED") };
    unsafe { env::remove_var("LISAGE_ENV") };
    // In dev the bypass config mounts the auth surface with dev_bypass set
    // (the M3-2 middleware then accepts the dev principal).
    let config = result.expect("bypass config").expect("some");
    assert!(config.dev_bypass);
}

#[tokio::test]
async fn login_redirects_to_authorize_with_pkce_and_state() {
    let router = auth_router(test_state());
    let response = router
        .oneshot(
            Request::builder()
                .uri("/auth/login?returnTo=/workshop")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FOUND);
    let location = response
        .headers()
        .get(header::LOCATION)
        .expect("location")
        .to_str()
        .expect("ascii")
        .to_string();
    assert!(
        location.starts_with("https://idp.example/oauth/v2/authorize?"),
        "{location}"
    );
    assert!(location.contains("response_type=code"));
    assert!(location.contains("client_id=lisage-web"));
    assert!(location.contains("code_challenge_method=S256"));
    assert!(location.contains("code_challenge="));
    assert!(location.contains("state="));
    assert!(location.contains("nonce="));
}

#[tokio::test]
async fn login_rejects_an_external_return_to() {
    let router = auth_router(test_state());
    let response = router
        .oneshot(
            Request::builder()
                .uri("/auth/login?returnTo=https://evil.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn errors_are_typed_problem_json() {
    let router = auth_router(test_state());
    let response = router
        .oneshot(
            Request::builder()
                .uri("/auth/callback?code=abc&state=nope")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .expect("content-type")
            .to_str()
            .expect("ascii"),
        "application/problem+json",
        "every /auth/* error is the same typed payload (RFC 9457)"
    );
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let problem: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(problem["reason"], "bad_request");
    assert_eq!(problem["status"], 400);
}

#[test]
fn secrets_never_appear_in_debug_renderings() {
    let config = test_config();
    let rendered = format!("{config:?}");
    assert!(
        !rendered.contains("s3cret-value"),
        "client secret leaked into Debug: {rendered}"
    );
    assert!(rendered.contains("***"));
    let session = lisage_web::auth::AuthSession::new(
        "sub".into(),
        "id-token-value".into(),
        Some("access-token-value".into()),
    );
    let rendered = format!("{session:?}");
    assert!(
        !rendered.contains("id-token-value") && !rendered.contains("access-token-value"),
        "tokens leaked: {rendered}"
    );
}

#[tokio::test]
async fn callback_rejects_an_unknown_state() {
    let router = auth_router(test_state());
    let response = router
        .oneshot(
            Request::builder()
                .uri("/auth/callback?code=abc&state=nope")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn logout_without_session_clears_the_cookie() {
    let router = auth_router(test_state());
    let response = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/logout")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .expect("set-cookie")
        .to_str()
        .expect("ascii");
    assert!(
        cookie.starts_with(&format!("{SESSION_COOKIE}=;")),
        "{cookie}"
    );
    assert!(cookie.contains("Max-Age=0"));
}

#[test]
fn internal_path_validation() {
    assert!(is_internal_path("/"));
    assert!(is_internal_path("/gallery/philosophers-3"));
    assert!(!is_internal_path("//evil.example"));
    assert!(!is_internal_path("https://evil.example"));
    assert!(!is_internal_path("javascript:alert(1)"));
}

#[test]
fn session_cookie_attributes_are_pinned() {
    let session = lisage_web::auth::AuthSession::new("sub".into(), "id-token".into(), None);
    let cookie = session_cookie(&session);
    for attribute in ["HttpOnly", "Secure", "SameSite=Lax", "Path=/"] {
        assert!(cookie.contains(attribute), "{cookie} lacks {attribute}");
    }
}
