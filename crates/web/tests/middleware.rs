//! Tests for the M3-2 credentials middleware (issue #31), through the
//! protected `GET /api/me` route against a loopback mock IdP.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::extract::State as AxumState;
use axum::http::{Request, StatusCode, header};
use axum::response::Json;
use axum::routing::{get, post};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use lisage_web::auth::oidc::{Endpoints, OidcClient};
use lisage_web::auth::routes::{AuthState, auth_router};
use lisage_web::auth::session::{AuthSession, InMemorySessionStore};
use lisage_web::auth::{AuthConfig, SESSION_COOKIE, SESSION_TTL};
use serde::Serialize;
use tower::ServiceExt;

/// Throwaway RSA key (PKCS#1 DER, PEM-encoded in memory; shared with the
/// oidc suite's key material shape - regenerated here to keep suites
/// independent).
fn test_rsa_pem() -> String {
    let der = include_bytes!("test_rsa.der");
    pem::encode(&pem::Pem::new("RSA PRIVATE KEY", der.to_vec()))
}

const TEST_JWK_N: &str = include_str!("test_jwk_n.txt");
const TEST_JWK_E: &str = "AQAB";

/// Mock introspection behavior: which token is "active" and with which aud.
#[derive(Default)]
struct MockIdp {
    active_token: Mutex<Option<(String, String)>>, // (token, aud)
}

fn sign_access_token(aud: &str, sub: &str) -> String {
    #[derive(Serialize)]
    struct Claims<'a> {
        sub: &'a str,
        iss: &'a str,
        aud: &'a str,
        exp: u64,
        iat: u64,
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    let claims = Claims {
        sub,
        iss: "https://idp.example",
        aud,
        exp: now + 600,
        iat: now,
    };
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("test-key".to_string());
    jsonwebtoken::encode(
        &header,
        &claims,
        &EncodingKey::from_rsa_pem(test_rsa_pem().as_bytes()).expect("test key parses"),
    )
    .expect("sign")
}

async fn jwks() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "keys": [{ "kty": "RSA", "kid": "test-key", "use": "sig", "alg": "RS256", "n": TEST_JWK_N.trim(), "e": TEST_JWK_E }]
    }))
}

async fn introspect(
    AxumState(mock): AxumState<Arc<MockIdp>>,
    body: String,
) -> Json<serde_json::Value> {
    let token = body
        .split('&')
        .find_map(|pair| {
            pair.split_once('=')
                .filter(|(k, _)| *k == "token")
                .map(|(_, v)| v.to_string())
        })
        .expect("token in form");
    let guard = mock.active_token.lock().expect("active");
    match guard.as_ref() {
        Some((active, aud)) if *active == token => {
            Json(serde_json::json!({ "active": true, "sub": "pat-user", "aud": aud }))
        }
        _ => Json(serde_json::json!({ "active": false })),
    }
}

async fn spawn_mock_idp() -> (String, Arc<MockIdp>) {
    let mock = Arc::new(MockIdp::default());
    let router = Router::new()
        .route("/jwks", get(jwks))
        .route("/introspect", post(introspect))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, router).await.expect("serve") });
    (format!("http://{addr}"), mock)
}

fn test_config() -> AuthConfig {
    AuthConfig {
        issuer: "https://idp.example".to_string(),
        client_id: "lisage-web".to_string(),
        client_secret: "s3cret-value".to_string(),
        allowed_audiences: vec!["lisage-api".to_string()],
        redirect_uri: "https://lisage.example/auth/callback".to_string(),
        session_ttl: SESSION_TTL,
        dev_bypass: false,
    }
}

async fn test_state() -> (Arc<AuthState>, Arc<MockIdp>) {
    let (base, mock) = spawn_mock_idp().await;
    let oidc = OidcClient::new("https://idp.example", "lisage-web", "s3cret-value")
        .expect("client")
        .with_endpoints(Endpoints {
            authorization_endpoint: format!("{base}/authorize"),
            token_endpoint: format!("{base}/token"),
            jwks_uri: format!("{base}/jwks"),
            introspection_endpoint: Some(format!("{base}/introspect")),
            revocation_endpoint: Some(format!("{base}/revoke")),
            end_session_endpoint: Some(format!("{base}/end_session")),
        });
    let state = AuthState::with_client(
        test_config(),
        Arc::new(InMemorySessionStore::new()),
        oidc,
        Arc::new(lisage_web::auth::InMemoryVerdictStore::new()),
    );
    (state, mock)
}

async fn get_me(
    router: Router,
    request: Request<Body>,
) -> (StatusCode, Option<header::HeaderMap>, String) {
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        Some(headers),
        String::from_utf8(bytes.to_vec()).unwrap(),
    )
}

#[tokio::test]
async fn no_credentials_is_a_401_problem_json() {
    let (state, _mock) = test_state().await;
    let (status, headers, body) = get_me(
        auth_router(state),
        Request::builder()
            .uri("/api/me")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        headers
            .expect("headers")
            .get(header::CONTENT_TYPE)
            .expect("ct")
            .to_str()
            .expect("ascii"),
        "application/problem+json"
    );
    let problem: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(problem["reason"], "session_required");
    assert_eq!(problem["status"], 401);
}

#[tokio::test]
async fn session_cookie_authenticates() {
    let (state, _mock) = test_state().await;
    let session = AuthSession::new("cookie-user".to_string(), "id".to_string(), None);
    let cookie = format!("{SESSION_COOKIE}={}", session.id.as_str());
    lisage_web::auth::SessionStore::create(&*state.sessions, session).expect("create");
    let (status, _headers, body) = get_me(
        auth_router(state),
        Request::builder()
            .uri("/api/me")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let me: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(me["subject"], "cookie-user");
    assert_eq!(me["credential"], "session_cookie");
}

#[tokio::test]
async fn bearer_jwt_with_allowed_audience_authenticates() {
    let (state, _mock) = test_state().await;
    let token = sign_access_token("lisage-api", "jwt-user");
    let (status, _headers, body) = get_me(
        auth_router(state),
        Request::builder()
            .uri("/api/me")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let me: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(me["subject"], "jwt-user");
    assert_eq!(me["credential"], "bearer_jwt");
}

#[tokio::test]
async fn bearer_jwt_with_wrong_audience_is_rejected_not_introspected() {
    let (state, mock) = test_state().await;
    // Even if the IdP would introspect this token as active, a JWT with the
    // wrong audience must be rejected locally.
    let token = sign_access_token("other-api", "jwt-user");
    *mock.active_token.lock().expect("active") = Some((token.clone(), "other-api".to_string()));
    let (status, _headers, body) = get_me(
        auth_router(state),
        Request::builder()
            .uri("/api/me")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
}

#[tokio::test]
async fn bearer_pat_is_validated_by_introspection() {
    let (state, mock) = test_state().await;
    *mock.active_token.lock().expect("active") =
        Some(("opaque-pat-123".to_string(), "lisage-api".to_string()));
    let (status, _headers, body) = get_me(
        auth_router(state),
        Request::builder()
            .uri("/api/me")
            .header(header::AUTHORIZATION, "Bearer opaque-pat-123")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let me: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(me["subject"], "pat-user");
    assert_eq!(me["credential"], "bearer_pat");
}

#[tokio::test]
async fn inactive_or_wrong_audience_pat_is_rejected() {
    let (state, mock) = test_state().await;
    *mock.active_token.lock().expect("active") =
        Some(("opaque-pat-123".to_string(), "other-api".to_string()));
    let (status, _headers, _body) = get_me(
        auth_router(state.clone()),
        Request::builder()
            .uri("/api/me")
            .header(header::AUTHORIZATION, "Bearer opaque-pat-123")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Inactive PAT.
    *mock.active_token.lock().expect("active") = None;
    let (status, _headers, _body) = get_me(
        auth_router(state.clone()),
        Request::builder()
            .uri("/api/me")
            .header(header::AUTHORIZATION, "Bearer opaque-pat-123")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn dev_bypass_accepts_the_dev_principal_without_credentials() {
    let mut config = test_config();
    config.dev_bypass = true;
    let state = AuthState::new(
        config,
        Arc::new(InMemorySessionStore::new()),
        Arc::new(lisage_web::auth::InMemoryVerdictStore::new()),
    );
    let (status, _headers, body) = get_me(
        auth_router(state),
        Request::builder()
            .uri("/api/me")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let me: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(me["subject"], "dev-bypass");
    assert_eq!(me["credential"], "dev_bypass");
}

/// The M3-3 curl matrix against the test (mock) IdP: every cell pinned.
#[tokio::test]
async fn the_curl_matrix() {
    let (state, mock) = test_state().await;
    *mock.active_token.lock().expect("active") =
        Some(("opaque-pat-123".to_string(), "lisage-api".to_string()));
    let router = auth_router(state.clone());
    let jwt = sign_access_token("lisage-api", "jwt-user");
    let bad_jwt = sign_access_token("other-api", "jwt-user");

    type Case = (
        &'static str,
        Option<(&'static str, String)>,
        StatusCode,
        Option<&'static str>,
    );
    let cases: Vec<Case> = vec![
        // (label, optional (header, value), expected status, expected reason)
        (
            "no token",
            None,
            StatusCode::UNAUTHORIZED,
            Some("session_required"),
        ),
        (
            "bad token",
            Some(("authorization", "Bearer garbage".to_string())),
            StatusCode::UNAUTHORIZED,
            Some("session_required"),
        ),
        (
            "bad jwt (wrong aud)",
            Some(("authorization", format!("Bearer {bad_jwt}"))),
            StatusCode::UNAUTHORIZED,
            Some("session_required"),
        ),
        (
            "valid jwt",
            Some(("authorization", format!("Bearer {jwt}"))),
            StatusCode::OK,
            None,
        ),
        (
            "valid pat",
            Some(("authorization", "Bearer opaque-pat-123".to_string())),
            StatusCode::OK,
            None,
        ),
    ];
    for (label, header_pair, expected_status, expected_reason) in cases {
        let mut builder = Request::builder().uri("/api/me");
        if let Some((name, value)) = header_pair {
            builder = builder.header(name, value);
        }
        let (status, headers, body) =
            get_me(router.clone(), builder.body(Body::empty()).unwrap()).await;
        assert_eq!(status, expected_status, "{label}: {body}");
        if let Some(reason) = expected_reason {
            assert_eq!(
                headers
                    .expect("headers")
                    .get(header::CONTENT_TYPE)
                    .expect("ct")
                    .to_str()
                    .expect("ascii"),
                "application/problem+json",
                "{label}: typed 401 payload"
            );
            let problem: serde_json::Value = serde_json::from_str(&body).expect("json");
            assert_eq!(problem["reason"], reason, "{label}");
        }
    }

    // Authentication happens before deep parameter parsing: a malformed n
    // without credentials is still 401, with credentials it is 400.
    let (status, _h, _b) = get_me(
        router.clone(),
        Request::builder()
            .uri("/api/echo?n=not-a-number")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "auth precedes parameter parsing"
    );
    let (status, _h, body) = get_me(
        router.clone(),
        Request::builder()
            .uri("/api/echo?n=not-a-number")
            .header(header::AUTHORIZATION, format!("Bearer {jwt}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "with credentials the parser runs: {body}"
    );
    let (status, _h, body) = get_me(
        router,
        Request::builder()
            .uri("/api/echo?n=42")
            .header(header::AUTHORIZATION, format!("Bearer {jwt}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("42"));
}

/// returnTo round trip pinned at harness level: login carries it, the
/// callback redirects back to it (full round trip is in tests/oidc.rs).
#[tokio::test]
async fn login_return_to_is_an_internal_path_in_the_redirect() {
    let (state, _mock) = test_state().await;
    let router = auth_router(state);
    let (status, headers, _body) = get_me(
        router.clone(),
        Request::builder()
            .uri("/auth/login?returnTo=/workshop/run/7?x=1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::FOUND);
    let location = headers
        .expect("headers")
        .get(header::LOCATION)
        .expect("loc")
        .to_str()
        .expect("ascii")
        .to_string();
    assert!(location.contains("state="), "{location}");
    // And an external returnTo is refused before any redirect.
    let (status, _h, body) = get_me(
        router,
        Request::builder()
            .uri("/auth/login?returnTo=https://evil.example")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains("returnTo"), "{body}");
}
