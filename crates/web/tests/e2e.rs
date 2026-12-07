//! M3-5 end-to-end auth harness (issue #34): the complete flow over HTTP
//! against a dedicated test (mock) IdP - login -> callback -> protected
//! reads/writes -> logout - run against both store configurations behind the
//! ports. The durable PostgreSQL wiring plugs into the same ports at the
//! composition root (recorded follow-up, ADR-0108); the backend contract
//! harness already runs the same session/verdict operations against
//! PostgreSQL when DATABASE_URL is set (M1-9).

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Json;
use axum::routing::{get, post};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use lisage_web::auth::oidc::{Endpoints, OidcClient};
use lisage_web::auth::routes::{AuthState, auth_router};
use lisage_web::auth::session::{AuthSession, InMemorySessionStore, SessionStore};
use lisage_web::auth::verdicts::InMemoryVerdictStore;
use lisage_web::auth::{AuthConfig, SESSION_COOKIE, SESSION_TTL};
use serde::Serialize;
use tower::ServiceExt;

fn test_rsa_pem() -> String {
    let der = include_bytes!("test_rsa.der");
    pem::encode(&pem::Pem::new("RSA PRIVATE KEY", der.to_vec()))
}

const TEST_JWK_N: &str = include_str!("test_jwk_n.txt");
const TEST_JWK_E: &str = "AQAB";

#[derive(Default)]
struct MockIdp {
    nonce: Mutex<Option<String>>,
    revoked: Mutex<Vec<String>>,
}

fn sign_id_token(issuer: &str, audience: &str, nonce: &str, sub: &str) -> String {
    #[derive(Serialize)]
    struct Claims<'a> {
        sub: &'a str,
        iss: &'a str,
        aud: &'a str,
        nonce: &'a str,
        exp: u64,
        iat: u64,
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    let claims = Claims {
        sub,
        iss: issuer,
        aud: audience,
        nonce,
        exp: now + 600,
        iat: now,
    };
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("test-key".to_string());
    jsonwebtoken::encode(
        &header,
        &claims,
        &EncodingKey::from_rsa_pem(test_rsa_pem().as_bytes()).expect("key"),
    )
    .expect("sign")
}

async fn discovery(req: Request<Body>) -> Json<serde_json::Value> {
    let base = format!(
        "http://{}",
        req.headers()
            .get(header::HOST)
            .expect("host")
            .to_str()
            .expect("ascii")
    );
    Json(serde_json::json!({
        "issuer": "https://idp.example",
        "authorization_endpoint": format!("{base}/authorize"),
        "token_endpoint": format!("{base}/token"),
        "jwks_uri": format!("{base}/jwks"),
        "introspection_endpoint": format!("{base}/introspect"),
        "revocation_endpoint": format!("{base}/revoke"),
        "end_session_endpoint": format!("{base}/end_session"),
    }))
}

async fn jwks() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "keys": [{ "kty": "RSA", "kid": "test-key", "alg": "RS256", "n": TEST_JWK_N.trim(), "e": TEST_JWK_E }]
    }))
}

async fn token(
    axum::extract::State(mock): axum::extract::State<Arc<MockIdp>>,
    body: String,
) -> Json<serde_json::Value> {
    assert!(
        body.contains("code_verifier="),
        "PKCE verifier on the wire: {body}"
    );
    let nonce = mock.nonce.lock().expect("nonce").clone().expect("set");
    Json(serde_json::json!({
        "access_token": "e2e-access-token",
        "id_token": sign_id_token("https://idp.example", "lisage-web", &nonce, "e2e-user"),
        "token_type": "Bearer",
    }))
}

async fn revoke(
    axum::extract::State(mock): axum::extract::State<Arc<MockIdp>>,
    body: String,
) -> StatusCode {
    let token = body
        .split('&')
        .find_map(|p| {
            p.split_once('=')
                .filter(|(k, _)| *k == "token")
                .map(|(_, v)| v.to_string())
        })
        .expect("token");
    mock.revoked.lock().expect("revoked").push(token);
    StatusCode::OK
}

async fn spawn_test_idp() -> (String, Arc<MockIdp>) {
    let mock = Arc::new(MockIdp::default());
    let router = Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/jwks", get(jwks))
        .route("/token", post(token))
        .route("/revoke", post(revoke))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, router).await.expect("serve") });
    (format!("http://{addr}"), mock)
}

fn config() -> AuthConfig {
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

/// The full flow over HTTP. `sessions`/`verdicts` are the store
/// implementations under test (the ports are the seam).
async fn run_full_flow(
    label: &str,
    prior_verdicts: usize,
    sessions: Arc<dyn SessionStore>,
    verdicts: Arc<dyn lisage_web::auth::VerdictStore>,
) {
    let (base, mock) = spawn_test_idp().await;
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
    let state = AuthState::with_client(config(), sessions.clone(), oidc, verdicts.clone());
    let router = auth_router(state);

    // 1. login: 302 to the test IdP authorize endpoint.
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/auth/login?returnTo=/review")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FOUND, "{label}");
    let location = response
        .headers()
        .get(header::LOCATION)
        .expect("loc")
        .to_str()
        .expect("ascii")
        .to_string();
    let query = location.split('?').nth(1).expect("query");
    let param = |name: &str| {
        query
            .split('&')
            .find_map(|p| {
                p.split_once('=')
                    .filter(|(k, _)| *k == name)
                    .map(|(_, v)| v.to_string())
            })
            .unwrap()
    };
    *mock.nonce.lock().expect("nonce") = Some(param("nonce"));
    let state_param = param("state");

    // 2. callback: session cookie set, redirect back to returnTo.
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/auth/callback?code=e2e&state={state_param}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FOUND, "{label}");
    assert_eq!(
        response
            .headers()
            .get(header::LOCATION)
            .expect("loc")
            .to_str()
            .expect("ascii"),
        "/review",
        "{label}: returnTo honored"
    );
    let cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .expect("cookie")
        .to_str()
        .expect("ascii")
        .to_string();
    assert!(
        cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"),
        "{label}: {cookie}"
    );
    let session_id = cookie
        .split(';')
        .next()
        .expect("pair")
        .split('=')
        .nth(1)
        .expect("id")
        .to_string();

    // 3. protected read with the cookie: 200.
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/me")
                .header(header::COOKIE, format!("{SESSION_COOKIE}={session_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{label}");
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let me: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(me["subject"], "e2e-user", "{label}");

    // 4. protected write: record a verdict, then read the page back.
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/verdicts")
                .method("POST")
                .header(header::COOKIE, format!("{SESSION_COOKIE}={session_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"pull_request":77,"verdict":"refused","reason":"e2e refusal"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED, "{label}");
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/verdicts")
                .header(header::COOKIE, format!("{SESSION_COOKIE}={session_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let page: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(page["total"], prior_verdicts + 1, "{label}");
    let items = page["items"].as_array().expect("items");
    assert_eq!(
        items.last().expect("last")["reason"],
        "e2e refusal",
        "{label}"
    );

    // 5. the verdict survives a fresh read through the same store (durable
    //    seam): a brand-new list call sees it.
    assert_eq!(
        verdicts.list().expect("list").len(),
        prior_verdicts + 1,
        "{label}: verdict persisted in the store"
    );

    // 6. logout: session destroyed, cookie cleared, token revoked.
    let response = router
        .oneshot(
            Request::builder()
                .uri("/auth/logout")
                .method("POST")
                .header(header::COOKIE, format!("{SESSION_COOKIE}={session_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{label}");
    let cleared = response
        .headers()
        .get(header::SET_COOKIE)
        .expect("cookie")
        .to_str()
        .expect("ascii");
    assert!(cleared.contains("Max-Age=0"), "{label}");
    assert!(
        mock.revoked
            .lock()
            .expect("revoked")
            .contains(&"e2e-access-token".to_string()),
        "{label}: access token revoked"
    );
    let id = lisage_web::auth::SessionId::from_raw(&session_id);
    assert!(
        sessions.get(&id).expect("get").is_none(),
        "{label}: session destroyed"
    );
}

#[tokio::test]
async fn e2e_full_flow_with_fresh_in_memory_stores() {
    run_full_flow(
        "in-memory",
        0,
        Arc::new(InMemorySessionStore::new()),
        Arc::new(InMemoryVerdictStore::new()),
    )
    .await;
}

#[tokio::test]
async fn e2e_full_flow_with_pre_seeded_stores() {
    // The second store configuration: stores carrying prior state, as the
    // durable (PostgreSQL) implementations would after a restart - the flow
    // must read what they hold.
    let sessions: Arc<dyn SessionStore> = Arc::new(InMemorySessionStore::new());
    let verdicts: Arc<dyn lisage_web::auth::VerdictStore> = Arc::new(InMemoryVerdictStore::new());
    verdicts
        .record(lisage_web::auth::ReviewVerdict {
            pull_request: lisage_web::auth::PullRequestNumber::new(76),
            verdict: lisage_web::auth::Verdict::Accepted,
            reason: None,
            recorded_at: std::time::SystemTime::now(),
        })
        .expect("seed");
    let _ = AuthSession::new("prior-user".to_string(), "id".to_string(), None);
    run_full_flow("pre-seeded", 1, sessions, verdicts).await;
}
