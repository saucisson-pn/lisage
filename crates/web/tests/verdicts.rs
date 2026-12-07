//! M3-4 review panel API tests (issue #33): /api/verdicts behind auth.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Json;
use axum::routing::get;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use lisage_web::auth::oidc::{Endpoints, OidcClient};
use lisage_web::auth::routes::{AuthState, auth_router};
use lisage_web::auth::session::InMemorySessionStore;
use lisage_web::auth::{AuthConfig, InMemoryVerdictStore, SESSION_TTL};
use serde::Serialize;
use tower::ServiceExt;

fn test_rsa_pem() -> String {
    let der = include_bytes!("test_rsa.der");
    pem::encode(&pem::Pem::new("RSA PRIVATE KEY", der.to_vec()))
}

const TEST_JWK_N: &str = include_str!("test_jwk_n.txt");
const TEST_JWK_E: &str = "AQAB";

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
        &EncodingKey::from_rsa_pem(test_rsa_pem().as_bytes()).expect("key"),
    )
    .expect("sign")
}

async fn jwks() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "keys": [{ "kty": "RSA", "kid": "test-key", "alg": "RS256", "n": TEST_JWK_N.trim(), "e": TEST_JWK_E }]
    }))
}

#[derive(Default)]
struct MockIdp {
    _unused: Mutex<()>,
}

async fn spawn_mock() -> String {
    let router = Router::new()
        .route("/jwks", get(jwks))
        .with_state(Arc::new(MockIdp::default()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, router).await.expect("serve") });
    format!("http://{addr}")
}

async fn test_state() -> (Arc<AuthState>, String) {
    let base = spawn_mock().await;
    let config = AuthConfig {
        issuer: "https://idp.example".to_string(),
        client_id: "lisage-web".to_string(),
        client_secret: "s3cret-value".to_string(),
        allowed_audiences: vec!["lisage-api".to_string()],
        redirect_uri: "https://lisage.example/auth/callback".to_string(),
        session_ttl: SESSION_TTL,
        dev_bypass: false,
    };
    let oidc = OidcClient::new("https://idp.example", "lisage-web", "s3cret-value")
        .expect("client")
        .with_endpoints(Endpoints {
            authorization_endpoint: format!("{base}/authorize"),
            token_endpoint: format!("{base}/token"),
            jwks_uri: format!("{base}/jwks"),
            introspection_endpoint: None,
            revocation_endpoint: None,
            end_session_endpoint: None,
        });
    let jwt = sign_access_token("lisage-api", "reviewer-user");
    let state = AuthState::with_client(
        config,
        Arc::new(InMemorySessionStore::new()),
        oidc,
        Arc::new(InMemoryVerdictStore::new()),
    );
    (state, jwt)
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
async fn verdicts_require_authentication() {
    let (state, _jwt) = test_state().await;
    let response = auth_router(state)
        .oneshot(
            Request::builder()
                .uri("/api/verdicts")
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

/// Minimal subscriber recording event messages (pins the narration contract).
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
async fn recording_a_verdict_narrates_a_debug_event() {
    let (state, jwt) = test_state().await;
    let recorder = recorder();
    let response = auth_router(state)
        .oneshot(
            Request::builder()
                .uri("/api/verdicts")
                .method("POST")
                .header(header::AUTHORIZATION, format!("Bearer {jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"pull_request":70,"verdict":"accepted"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let events = recorder.events.lock().expect("events").clone();
    assert!(
        events
            .iter()
            .any(|message| message.contains("review panel: verdict recorded")),
        "the record section narrates a DEBUG event, got {events:?}"
    );
}

#[tokio::test]
async fn any_authenticated_user_records_and_lists_verdicts() {
    let (state, jwt) = test_state().await;
    let router = auth_router(state);
    let auth = || Request::builder().header(header::AUTHORIZATION, format!("Bearer {jwt}"));

    // Accept PR 63.
    let response = router
        .clone()
        .oneshot(
            auth()
                .uri("/api/verdicts")
                .method("POST")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"pull_request":63,"verdict":"accepted"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    // Refuse PR 64 without a reason: 400, never recorded.
    let response = router
        .clone()
        .oneshot(
            auth()
                .uri("/api/verdicts")
                .method("POST")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"pull_request":64,"verdict":"refused"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // Refuse PR 64 with a reason: 201.
    let response = router
        .clone()
        .oneshot(
            auth()
                .uri("/api/verdicts")
                .method("POST")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"pull_request":64,"verdict":"refused","reason":"needs a correction issue"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    // Unknown verdict label: 400.
    let response = router
        .clone()
        .oneshot(
            auth()
                .uri("/api/verdicts")
                .method("POST")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"pull_request":65,"verdict":"maybe"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // List: paginated (items/total/offset/limit), recording order, the
    // refused-without-reason absent.
    let response = router
        .clone()
        .oneshot(
            auth()
                .uri("/api/verdicts?offset=0&limit=1")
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
    assert_eq!(page["total"], 2);
    assert_eq!(page["limit"], 1);
    assert_eq!(page["items"].as_array().expect("items").len(), 1);
    assert_eq!(page["items"][0]["pull_request"], 63);
    assert_eq!(page["items"][0]["verdict"], "accepted");

    let response = router
        .oneshot(
            auth()
                .uri("/api/verdicts?offset=1&limit=50")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let page: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    let items = page["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["pull_request"], 64);
    assert_eq!(items[0]["verdict"], "refused");
    assert_eq!(items[0]["reason"], "needs a correction issue");
}
