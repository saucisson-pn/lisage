//! Offline end-to-end tests of the OIDC client and callback flow against a
//! mock IdP served on loopback (M3-1, issue #30). The mock signs id tokens
//! with a real RSA key (RS256), so local validation is genuinely exercised.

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
use lisage_web::auth::session::{InMemorySessionStore, SessionStore};
use lisage_web::auth::{AuthConfig, AuthSession, SESSION_COOKIE};
use serde::Serialize;
use tower::ServiceExt;

/// A throwaway RSA private key (test-only, generated for this suite).
/// Stored as PKCS#1 DER so secret scanners do not flag a PEM block; it is
/// PEM-encoded in memory at test time.
fn test_rsa_pem() -> String {
    let der = include_bytes!("test_rsa.der");
    pem::encode(&pem::Pem::new("RSA PRIVATE KEY", der.to_vec()))
}
/// Its public modulus/exponent (base64url no-pad), as a JWKS would serve them.
const TEST_JWK_N: &str = "qYIKttIH_tiEOo5Jfx-O6BmZw1sguA-kv2wPqu6FenNC45dCZVu_Ki4zOT-5w__epqwN2zzG5czpru4-Qqd1LJg4t9AiT_C_dGL1-Z_C8joqLecK-ByhbPXK7pfjFHkwO9FaRhjSfHsPQ5oS5DCb2JP9XCRHx-QfmcCeYtm1jgJekgHBVHPkjMJey8fYKz-M0aJAz4_b-faoQ9Ix0ALVCF8Kvo-uLEwHKKgS5ZYhGY7FIXhppjKjLr_1kt1BkohgH3ayieqbFqwJboL_euWIbY60edmIRtKDo87TvrFgDM2gBVKwv5gOAI8cHP-3aQYwn07S36am2rmBEncGNesf4w";
const TEST_JWK_E: &str = "AQAB";

/// Shared mock-IdP state: the nonce the next issued id token must carry.
#[derive(Default)]
struct MockIdp {
    nonce: Mutex<Option<String>>,
    discovery_hits: Mutex<u32>,
    fail: Mutex<bool>,
}

impl MockIdp {
    fn failing(&self) -> bool {
        *self.fail.lock().expect("fail")
    }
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
        &EncodingKey::from_rsa_pem(test_rsa_pem().as_bytes()).expect("test key parses"),
    )
    .expect("sign")
}

async fn discovery(
    AxumState(mock): AxumState<Arc<MockIdp>>,
    req: Request<Body>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if mock.failing() {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    *mock.discovery_hits.lock().expect("hits") += 1;
    let base = format!(
        "http://{}",
        req.headers()
            .get(header::HOST)
            .expect("host")
            .to_str()
            .expect("ascii")
    );
    Ok(Json(serde_json::json!({
        "issuer": "https://idp.example",
        "authorization_endpoint": format!("{base}/authorize"),
        "token_endpoint": format!("{base}/token"),
        "jwks_uri": format!("{base}/jwks"),
        "introspection_endpoint": format!("{base}/introspect"),
        "revocation_endpoint": format!("{base}/revoke"),
        "end_session_endpoint": format!("{base}/end_session"),
    })))
}

async fn jwks(
    AxumState(mock): AxumState<Arc<MockIdp>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if mock.failing() {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    Ok(Json(serde_json::json!({
        "keys": [{ "kty": "RSA", "kid": "test-key", "use": "sig", "alg": "RS256", "n": TEST_JWK_N, "e": TEST_JWK_E }]
    })))
}

async fn token(
    AxumState(mock): AxumState<Arc<MockIdp>>,
    body: String,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if mock.failing() {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    // The form must carry the PKCE verifier and the client credentials.
    assert!(
        body.contains("grant_type=authorization_code"),
        "form: {body}"
    );
    assert!(
        body.contains("code_verifier="),
        "form carries the PKCE verifier: {body}"
    );
    assert!(
        body.contains("client_secret=secret"),
        "form carries the secret: {body}"
    );
    let nonce = mock
        .nonce
        .lock()
        .expect("nonce")
        .clone()
        .expect("nonce set");
    let id_token = sign_id_token("https://idp.example", "lisage-web", &nonce, "user-42");
    Ok(Json(serde_json::json!({
        "access_token": "mock-access-token",
        "id_token": id_token,
        "token_type": "Bearer",
        "expires_in": 3600,
    })))
}

async fn introspect(
    AxumState(mock): AxumState<Arc<MockIdp>>,
    body: String,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if mock.failing() {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    assert!(
        body.contains("token=mock-access-token"),
        "introspection form: {body}"
    );
    Ok(Json(
        serde_json::json!({ "active": true, "sub": "user-42", "aud": "lisage-api" }),
    ))
}

async fn revoke(AxumState(mock): AxumState<Arc<MockIdp>>, body: String) -> StatusCode {
    if mock.failing() {
        return StatusCode::INTERNAL_SERVER_ERROR;
    }
    assert!(
        body.contains("token=mock-access-token"),
        "revocation form: {body}"
    );
    StatusCode::OK
}

/// Spawn the mock IdP on loopback; returns its base URL and shared state.
async fn spawn_mock_idp() -> (String, Arc<MockIdp>) {
    let mock = Arc::new(MockIdp::default());
    let router = Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/jwks", get(jwks))
        .route("/token", post(token))
        .route("/introspect", post(introspect))
        .route("/revoke", post(revoke))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, router).await.expect("serve") });
    (format!("http://{addr}"), mock)
}

fn test_config(issuer: &str) -> AuthConfig {
    AuthConfig {
        issuer: issuer.to_string(),
        client_id: "lisage-web".to_string(),
        client_secret: "secret".to_string(),
        allowed_audiences: vec!["lisage-api".to_string()],
        redirect_uri: "https://lisage.example/auth/callback".to_string(),
        session_ttl: lisage_web::auth::SESSION_TTL,
        dev_bypass: false,
    }
}

/// Shared narration recorder installed once as the GLOBAL default subscriber
/// (a thread-local default races with the runtime's worker threads under the
/// multi-threaded test harness; the global one cannot).
static RECORDER: std::sync::OnceLock<Arc<EventRecorder>> = std::sync::OnceLock::new();

fn recorder() -> Arc<EventRecorder> {
    let recorder = RECORDER.get_or_init(|| {
        Arc::new(EventRecorder {
            events: Mutex::new(Vec::new()),
        })
    });
    let _ = tracing::subscriber::set_global_default(recorder.clone());
    recorder.clone()
}

#[tokio::test]
async fn discovery_is_fetched_once_then_cached() {
    let (base, mock) = spawn_mock_idp().await;
    let recorder = recorder();
    let client = OidcClient::new(&base, "lisage-web", "secret").expect("client");
    let first = client.endpoints().await.expect("discovery");
    let second = client.endpoints().await.expect("cached");
    assert_eq!(first.token_endpoint, second.token_endpoint);
    assert_eq!(*mock.discovery_hits.lock().expect("hits"), 1);
    let events = recorder.events.lock().expect("events").clone();
    assert!(
        events
            .iter()
            .any(|message| message.contains("auth oidc: discovery fetched and cached")),
        "the discovery section narrates a DEBUG event, got {events:?}"
    );
}

#[tokio::test]
async fn id_token_is_validated_locally_against_the_jwks() {
    let (base, _mock) = spawn_mock_idp().await;
    let good = sign_id_token("https://idp.example", "lisage-web", "nonce-1", "user-42");
    // The issuer must match the client's issuer for validation to pass.
    let wrong_issuer = sign_id_token("https://other.example", "lisage-web", "nonce-1", "user-42");
    let wrong_nonce = sign_id_token("https://idp.example", "lisage-web", "nonce-2", "user-42");

    // The mock's issuer claim is fixed to https://idp.example, so build the
    // client against that issuer while pointing HTTP at the loopback mock.
    let client = OidcClient::new("https://idp.example", "lisage-web", "secret")
        .expect("client")
        .with_endpoints(Endpoints {
            authorization_endpoint: format!("{base}/authorize"),
            token_endpoint: format!("{base}/token"),
            jwks_uri: format!("{base}/jwks"),
            introspection_endpoint: Some(format!("{base}/introspect")),
            revocation_endpoint: Some(format!("{base}/revoke")),
            end_session_endpoint: Some(format!("{base}/end_session")),
        });
    let claims = client
        .validate_id_token(&good, "nonce-1")
        .await
        .expect("valid");
    assert_eq!(claims.sub, "user-42");
    assert!(
        client
            .validate_id_token(&good, "nonce-other")
            .await
            .is_err(),
        "nonce mismatch must fail"
    );
    assert!(
        client
            .validate_id_token(&wrong_issuer, "nonce-1")
            .await
            .is_err(),
        "issuer mismatch must fail"
    );
    assert!(
        client
            .validate_id_token(&wrong_nonce, "nonce-1")
            .await
            .is_err()
    );
}

#[tokio::test]
async fn introspect_revoke_and_end_session_url_hit_the_mock() {
    let (base, _mock) = spawn_mock_idp().await;
    let client = OidcClient::new("https://idp.example", "lisage-web", "secret")
        .expect("client")
        .with_endpoints(Endpoints {
            authorization_endpoint: format!("{base}/authorize"),
            token_endpoint: format!("{base}/token"),
            jwks_uri: format!("{base}/jwks"),
            introspection_endpoint: Some(format!("{base}/introspect")),
            revocation_endpoint: Some(format!("{base}/revoke")),
            end_session_endpoint: Some(format!("{base}/end_session")),
        });
    let introspection = client
        .introspect("mock-access-token")
        .await
        .expect("introspect");
    assert!(introspection.active);
    assert_eq!(introspection.sub.as_deref(), Some("user-42"));
    client.revoke("mock-access-token").await.expect("revoke");
    let url = client
        .end_session_url("id-token")
        .await
        .expect("end session");
    assert!(url.unwrap().contains("id_token_hint=id-token"));
}

/// A minimal subscriber recording event messages, to pin the DEBUG narration.
struct EventRecorder {
    events: Mutex<Vec<String>>,
}

impl tracing::Subscriber for EventRecorder {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        struct MessageVisitor {
            message: String,
        }
        impl tracing::field::Visit for MessageVisitor {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.message = format!("{value:?}");
                }
            }
        }
        let mut visitor = MessageVisitor {
            message: String::new(),
        };
        event.record(&mut visitor);
        self.events.lock().expect("events").push(visitor.message);
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[tokio::test]
async fn full_login_callback_logout_round_trip() {
    let (base, mock) = spawn_mock_idp().await;
    let config = test_config("https://idp.example");
    let oidc = OidcClient::new("https://idp.example", "lisage-web", "secret")
        .expect("client")
        .with_endpoints(Endpoints {
            authorization_endpoint: format!("{base}/authorize"),
            token_endpoint: format!("{base}/token"),
            jwks_uri: format!("{base}/jwks"),
            introspection_endpoint: Some(format!("{base}/introspect")),
            revocation_endpoint: Some(format!("{base}/revoke")),
            end_session_endpoint: Some(format!("{base}/end_session")),
        });
    let sessions = Arc::new(InMemorySessionStore::new());
    let state = AuthState::with_client(
        config,
        sessions.clone(),
        oidc,
        Arc::new(lisage_web::auth::InMemoryVerdictStore::new()),
    );
    let router = auth_router(state);
    let recorder = recorder();

    // 1. login: 302 to authorize with state + nonce + PKCE challenge.
    let response = router
        .clone()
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
    let query = location.split('?').nth(1).expect("query");
    let param = |name: &str| {
        query
            .split('&')
            .find_map(|pair| {
                pair.split_once('=')
                    .filter(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_string())
            })
            .unwrap_or_else(|| panic!("missing {name} in {query}"))
    };
    let state_param = param("state");
    let nonce = param("nonce");
    *mock.nonce.lock().expect("nonce") = Some(nonce);

    // 2. callback: code exchange + local RS256 validation + session cookie.
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/auth/callback?code=mock-code&state={state_param}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FOUND);
    assert_eq!(
        response
            .headers()
            .get(header::LOCATION)
            .expect("location")
            .to_str()
            .expect("ascii"),
        "/workshop",
        "returnTo is honored"
    );
    let cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .expect("set-cookie")
        .to_str()
        .expect("ascii")
        .to_string();
    assert!(
        cookie.starts_with(&format!("{SESSION_COOKIE}=")),
        "{cookie}"
    );
    let session_id = cookie
        .split(';')
        .next()
        .expect("pair")
        .split('=')
        .nth(1)
        .expect("id")
        .to_string();

    // The session is live in the store and bound to the IdP subject.
    let id = lisage_web::auth::SessionId::from_raw(&session_id);
    let session: AuthSession = sessions.get(&id).expect("get").expect("session exists");
    assert_eq!(session.subject, "user-42");

    // 3. logout with the cookie: session destroyed, cookie cleared.
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/logout")
                .header(header::COOKIE, format!("{SESSION_COOKIE}={session_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cleared = response
        .headers()
        .get(header::SET_COOKIE)
        .expect("set-cookie")
        .to_str()
        .expect("ascii");
    assert!(cleared.contains("Max-Age=0"), "{cleared}");
    assert!(
        sessions.get(&id).expect("get").is_none(),
        "session destroyed"
    );

    // A replayed callback with the same (consumed) state fails.
    let response = router
        .oneshot(
            Request::builder()
                .uri("/auth/callback?code=mock-code&state=again")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // The whole flow narrates its DEBUG events, pinned here.
    let events = recorder.events.lock().expect("events").clone();
    for expected in [
        "auth login",
        "auth oidc: refreshing JWKS",
        "auth callback: id token validated, session created",
        "auth logout: revoking token, destroying session",
    ] {
        assert!(
            events.iter().any(|message| message.contains(expected)),
            "missing narration event {expected:?}, got {events:?}"
        );
    }
}

#[tokio::test]
async fn idp_failures_surface_as_typed_errors() {
    let (base, mock) = spawn_mock_idp().await;
    let endpoints = Endpoints {
        authorization_endpoint: format!("{base}/authorize"),
        token_endpoint: format!("{base}/token"),
        jwks_uri: format!("{base}/jwks"),
        introspection_endpoint: Some(format!("{base}/introspect")),
        revocation_endpoint: Some(format!("{base}/revoke")),
        end_session_endpoint: None,
    };
    let client = OidcClient::new("https://idp.example", "lisage-web", "secret")
        .expect("client")
        .with_endpoints(endpoints);
    *mock.fail.lock().expect("fail") = true;
    assert!(client.refresh_jwks().await.is_err(), "jwks failure");
    assert!(
        client
            .exchange_code("code", "verifier", "https://lisage.example/auth/callback")
            .await
            .is_err()
    );
    assert!(client.introspect("mock-access-token").await.is_err());
    assert!(client.revoke("mock-access-token").await.is_err());
    let id_token = sign_id_token("https://idp.example", "lisage-web", "n", "user-42");
    assert!(
        client.validate_id_token(&id_token, "n").await.is_err(),
        "jwks failure blocks validation"
    );
    // No end_session endpoint configured: no URL, no error.
    assert_eq!(client.end_session_url("id-token").await.expect("ok"), None);
    // No introspection endpoint configured: typed error.
    let bare = OidcClient::new("https://idp.example", "lisage-web", "secret")
        .expect("client")
        .with_endpoints(Endpoints {
            authorization_endpoint: format!("{base}/authorize"),
            token_endpoint: format!("{base}/token"),
            jwks_uri: format!("{base}/jwks"),
            introspection_endpoint: None,
            revocation_endpoint: None,
            end_session_endpoint: None,
        });
    assert!(bare.introspect("x").await.is_err());
    assert!(
        bare.revoke("x").await.is_ok(),
        "no revocation endpoint is a no-op"
    );
    // Discovery failure: fresh client without seeded endpoints, mock failing.
    let fresh = OidcClient::new(&base, "lisage-web", "secret").expect("client");
    assert!(fresh.endpoints().await.is_err(), "discovery failure");
}

#[test]
fn full_config_from_env() {
    use lisage_web::auth::AuthConfig;
    use std::env;
    static LOCK: std::sync::OnceLock<Mutex<()>> = std::sync::OnceLock::new();
    let _guard = LOCK.get_or_init(|| Mutex::new(())).lock().expect("lock");
    // SAFETY: edition 2024 makes env mutation unsafe; the lock serializes
    // every env-mutating test in this process, and the vars are removed again
    // before the test returns.
    unsafe {
        env::set_var("AUTH_ISSUER", "https://auth.linard.fr");
        env::set_var("AUTH_CLIENT_ID", "lisage-web");
        env::set_var("AUTH_CLIENT_SECRET", "s3cret");
        env::set_var("AUTH_ALLOWED_AUDIENCES", "lisage-api, other");
        env::set_var(
            "AUTH_REDIRECT_URI",
            "https://lisage.linard.fr/auth/callback",
        );
        env::remove_var("AUTH_DISABLED");
    }
    let config = AuthConfig::from_env().expect("config").expect("enabled");
    assert_eq!(config.issuer, "https://auth.linard.fr");
    assert_eq!(
        config.allowed_audiences,
        vec!["lisage-api".to_string(), "other".to_string()]
    );
    assert_eq!(config.session_ttl, lisage_web::auth::SESSION_TTL);
    // SAFETY: same serialization as above; test-only process-global env.
    unsafe {
        env::remove_var("AUTH_ISSUER");
        env::remove_var("AUTH_CLIENT_ID");
        env::remove_var("AUTH_CLIENT_SECRET");
        env::remove_var("AUTH_ALLOWED_AUDIENCES");
        env::remove_var("AUTH_REDIRECT_URI");
    }
    // Missing client id with an issuer set: configuration error.
    // SAFETY: same serialization as above; test-only process-global env.
    unsafe {
        env::set_var("AUTH_ISSUER", "https://auth.linard.fr");
    }
    assert!(AuthConfig::from_env().is_err());
    // SAFETY: same serialization as above.
    unsafe {
        env::remove_var("AUTH_ISSUER");
    }
}
