//! The `/auth/*` routes (ADR-0108): login, callback, logout. Mounted only
//! when the feature flag is on ([`AuthConfig::from_env`] returns `Some`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::{
    Router,
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};

use super::config::{AuthConfig, AuthError};
use super::middleware::AuthPrincipal;
use super::oidc::{OidcClient, pkce_challenge};
use super::session::{
    AuthSession, InMemorySessionStore, PENDING_TTL, PendingAuth, SessionStore,
    clear_session_cookie, session_cookie, session_id_from_cookies,
};
use super::verdicts::{
    InMemoryVerdictStore, PullRequestNumber, ReviewVerdict, Verdict, VerdictStore,
};
use crate::api::{InMemoryRunRecordSource, RunRecordSource};

/// Shared auth state: config + OIDC client + session store + verdict
/// store + the run record source (M4-1's reads cross it behind the
/// credentials middleware) + pending logins.
pub struct AuthState {
    pub config: AuthConfig,
    pub oidc: OidcClient,
    pub sessions: Arc<dyn SessionStore>,
    pub verdicts: Arc<dyn VerdictStore>,
    /// The run record source (M4-1): the durable ADR-0101 store plugs in
    /// at the composition root; the in-process implementation is the
    /// local fallback.
    pub run_records: Arc<dyn RunRecordSource>,
    pending: Mutex<HashMap<String, PendingAuth>>,
}

impl AuthState {
    /// Build the state from the environment; `Ok(None)` when the flag is off.
    pub fn from_env() -> Result<Option<Arc<AuthState>>, AuthError> {
        match AuthConfig::from_env()? {
            None => Ok(None),
            Some(config) => Ok(Some(Self::new(
                config,
                Arc::new(InMemorySessionStore::new()),
                Arc::new(InMemoryVerdictStore::new()),
            ))),
        }
    }

    /// Build the state from an explicit config, session store and verdict
    /// store (tests).
    pub fn new(
        config: AuthConfig,
        sessions: Arc<dyn SessionStore>,
        verdicts: Arc<dyn VerdictStore>,
    ) -> Arc<Self> {
        let oidc = OidcClient::new(&config.issuer, &config.client_id, &config.client_secret)
            .expect("oidc client builds");
        Self::with_stores(
            config,
            sessions,
            oidc,
            verdicts,
            Arc::new(InMemoryRunRecordSource::new()),
        )
    }

    /// Build the state with an explicit OIDC client (tests: pre-seeded
    /// endpoints, no network discovery).
    pub fn with_client(
        config: AuthConfig,
        sessions: Arc<dyn SessionStore>,
        oidc: OidcClient,
        verdicts: Arc<dyn VerdictStore>,
    ) -> Arc<Self> {
        Self::with_stores(
            config,
            sessions,
            oidc,
            verdicts,
            Arc::new(InMemoryRunRecordSource::new()),
        )
    }

    /// Build the state with every store explicit (tests and the future
    /// composition root: the run record source is injectable).
    pub fn with_stores(
        config: AuthConfig,
        sessions: Arc<dyn SessionStore>,
        oidc: OidcClient,
        verdicts: Arc<dyn VerdictStore>,
        run_records: Arc<dyn RunRecordSource>,
    ) -> Arc<Self> {
        Arc::new(Self {
            config,
            oidc,
            sessions,
            verdicts,
            run_records,
            pending: Mutex::new(HashMap::new()),
        })
    }

    fn insert_pending(&self, state: String, pending: PendingAuth) {
        self.purge_pending();
        self.pending
            .lock()
            .expect("pending lock poisoned")
            .insert(state, pending);
    }

    fn take_pending(&self, state: &str) -> Option<PendingAuth> {
        self.purge_pending();
        self.pending
            .lock()
            .expect("pending lock poisoned")
            .remove(state)
    }

    fn purge_pending(&self) {
        let now = SystemTime::now();
        self.pending
            .lock()
            .expect("pending lock poisoned")
            .retain(|_, pending| {
                now.duration_since(pending.created_at)
                    .map(|age| age < PENDING_TTL)
                    .unwrap_or(false)
            });
    }
}

/// `GET /auth/login?returnTo=...` - start the Authorization Code + PKCE S256
/// flow: state + nonce + verifier are held server-side, 302 to authorize.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginQuery {
    return_to: Option<String>,
}

pub async fn login(
    State(state): State<Arc<AuthState>>,
    Query(query): Query<LoginQuery>,
) -> Result<Response, AuthError> {
    let return_to = query.return_to.unwrap_or_else(|| "/".to_string());
    if !is_internal_path(&return_to) {
        return Err(AuthError::BadRequest(format!(
            "returnTo must be an internal path, got {return_to:?}"
        )));
    }
    let endpoints = state.oidc.endpoints().await?;
    tracing::debug!(return_to = %return_to, "auth login: starting PKCE round trip");
    let state_param = random_token(16);
    let nonce = random_token(16);
    let mut verifier_bytes = [0u8; 32];
    rand::fill(&mut verifier_bytes);
    let code_verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);
    let challenge = pkce_challenge(&code_verifier);
    state.insert_pending(
        state_param.clone(),
        PendingAuth {
            code_verifier,
            nonce: nonce.clone(),
            return_to,
            created_at: SystemTime::now(),
        },
    );
    let location = format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&scope=openid+profile+email&state={}&nonce={}&code_challenge={}&code_challenge_method=S256",
        endpoints.authorization_endpoint,
        urlencode(&state.config.client_id),
        urlencode(&state.config.redirect_uri),
        urlencode(&state_param),
        urlencode(&nonce),
        challenge,
    );
    Ok((StatusCode::FOUND, [(header::LOCATION, location)]).into_response())
}

/// `GET /auth/callback?code=...&state=...` - verify state/nonce, exchange the
/// code, validate the id token locally (RS256), create the session (rotated),
/// set the httpOnly cookie, 302 to returnTo.
#[derive(Debug, Deserialize)]
pub struct CallbackQuery {
    code: String,
    state: String,
}

pub async fn callback(
    State(state): State<Arc<AuthState>>,
    Query(query): Query<CallbackQuery>,
) -> Result<Response, AuthError> {
    let Some(pending) = state.take_pending(&query.state) else {
        return Err(AuthError::BadRequest(
            "unknown or expired state".to_string(),
        ));
    };
    let tokens = state
        .oidc
        .exchange_code(
            &query.code,
            &pending.code_verifier,
            &state.config.redirect_uri,
        )
        .await?;
    let claims = state
        .oidc
        .validate_id_token(&tokens.id_token, &pending.nonce)
        .await?;
    let session = AuthSession::new(claims.sub, tokens.id_token, Some(tokens.access_token));
    tracing::debug!(subject = %session.subject, "auth callback: id token validated, session created");
    state.sessions.create(session.clone())?;
    Ok((
        StatusCode::FOUND,
        [
            (header::SET_COOKIE, session_cookie(&session)),
            (header::LOCATION, pending.return_to),
        ],
    )
        .into_response())
}

/// `POST /auth/logout` - revoke the access token, destroy the session and the
/// cookie, and hand back the RP-initiated end_session URL.
#[derive(Debug, Serialize)]
pub struct LogoutResponse {
    pub end_session_url: Option<String>,
}

pub async fn logout(
    State(state): State<Arc<AuthState>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    let cookie_header = headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let mut end_session_url = None;
    if let Some(id) = session_id_from_cookies(cookie_header) {
        if let Some(session) = state.sessions.get(&id)? {
            tracing::debug!(subject = %session.subject, "auth logout: revoking token, destroying session");
            if let Some(access_token) = &session.access_token {
                state.oidc.revoke(access_token).await?;
            }
            end_session_url = state.oidc.end_session_url(&session.id_token).await?;
        }
        state.sessions.delete(&id)?;
    }
    Ok((
        StatusCode::OK,
        [(header::SET_COOKIE, clear_session_cookie())],
        Json(LogoutResponse { end_session_url }),
    )
        .into_response())
}

/// `GET /api/me` - the caller's principal; proves the M3-2 credentials
/// middleware and gives the front a session check.
#[derive(Debug, Serialize)]
pub struct MeResponse {
    pub subject: String,
    pub credential: String,
}

pub async fn me(principal: AuthPrincipal) -> Json<MeResponse> {
    Json(MeResponse {
        subject: principal.subject,
        credential: match principal.credential {
            super::middleware::CredentialKind::DevBypass => "dev_bypass",
            super::middleware::CredentialKind::SessionCookie => "session_cookie",
            super::middleware::CredentialKind::BearerJwt => "bearer_jwt",
            super::middleware::CredentialKind::BearerPat => "bearer_pat",
        }
        .to_string(),
    })
}

/// `GET /api/echo?n=<u64>` - protected echo used by the M3-3 harness to pin
/// that authentication happens before deep parameter parsing: without
/// credentials a malformed `n` still yields 401, not 400.
#[derive(Debug, Deserialize)]
pub struct EchoQuery {
    n: u64,
}

pub async fn echo(
    principal: AuthPrincipal,
    Query(query): Query<EchoQuery>,
) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "subject": principal.subject, "n": query.n }))
}

/// One verdict as sent on the wire (M3-4 panel API).
#[derive(Debug, Serialize, Deserialize)]
pub struct VerdictDto {
    pub pull_request: u64,
    pub verdict: String,
    #[serde(default)]
    pub reason: Option<String>,
}

/// Pagination for `GET /api/verdicts`: offset/limit, capped (HTTP checklist
/// 6: list endpoints paginate, never unbounded).
#[derive(Debug, Deserialize)]
pub struct VerdictsQuery {
    #[serde(default)]
    offset: usize,
    #[serde(default = "default_limit")]
    limit: usize,
}

const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: usize = 200;

fn default_limit() -> usize {
    DEFAULT_LIMIT
}

/// The paginated verdict page.
#[derive(Debug, Serialize)]
pub struct VerdictPage {
    pub items: Vec<VerdictDto>,
    pub total: usize,
    pub offset: usize,
    pub limit: usize,
}

/// `GET /api/verdicts?offset=&limit=` - recorded verdicts in recording order,
/// paginated (default 50, max 200). Protected: any authenticated caller.
pub async fn list_verdicts(
    _principal: AuthPrincipal,
    State(state): State<Arc<AuthState>>,
    Query(query): Query<VerdictsQuery>,
) -> Result<Json<VerdictPage>, AuthError> {
    let limit = query.limit.min(MAX_LIMIT);
    let all = state.verdicts.list()?;
    let total = all.len();
    let items = all
        .into_iter()
        .skip(query.offset)
        .take(limit)
        .map(|recorded| VerdictDto {
            pull_request: recorded.pull_request.get(),
            verdict: recorded.verdict.as_str().to_string(),
            reason: recorded.reason,
        })
        .collect();
    Ok(Json(VerdictPage {
        items,
        total,
        offset: query.offset,
        limit,
    }))
}

/// `POST /api/verdicts` - record a verdict. Any authenticated user may
/// accept or refuse (recorded answer, issue #33); a refusal without a reason
/// is a 400, never recorded.
pub async fn record_verdict(
    _principal: AuthPrincipal,
    State(state): State<Arc<AuthState>>,
    Json(payload): Json<VerdictDto>,
) -> Result<(StatusCode, Json<VerdictDto>), AuthError> {
    let verdict = Verdict::parse(&payload.verdict)
        .ok_or_else(|| AuthError::BadRequest(format!("unknown verdict {:?}", payload.verdict)))?;
    let reason = payload.reason.filter(|reason| !reason.trim().is_empty());
    if verdict == Verdict::Refused && reason.is_none() {
        return Err(AuthError::BadRequest(
            "a refused verdict requires a reason".to_string(),
        ));
    }
    let recorded = ReviewVerdict {
        pull_request: PullRequestNumber::new(payload.pull_request),
        verdict,
        reason,
        recorded_at: SystemTime::now(),
    };
    tracing::debug!(pull_request = %recorded.pull_request, verdict = recorded.verdict.as_str(), "review panel: verdict recorded");
    state.verdicts.record(recorded.clone())?;
    Ok((
        StatusCode::CREATED,
        Json(VerdictDto {
            pull_request: recorded.pull_request.get(),
            verdict: recorded.verdict.as_str().to_string(),
            reason: recorded.reason,
        }),
    ))
}

/// The auth router, mounted only when the flag is on (ADR-0108 / N1); in dev
/// bypass mode the credentials middleware lets the dev principal through.
pub fn auth_router(state: Arc<AuthState>) -> Router {
    Router::new()
        .route("/auth/login", get(login))
        .route("/auth/callback", get(callback))
        .route("/auth/logout", post(logout))
        .route("/api/me", get(me))
        .route("/api/echo", get(echo))
        .route("/api/verdicts", get(list_verdicts).post(record_verdict))
        .with_state(state)
}

/// A `returnTo` must be an internal path: starts with `/`, is not `//`
/// (protocol-relative), holds no scheme and no control characters.
pub fn is_internal_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.starts_with("//")
        && !path.contains('\\')
        && !path.contains("://")
        && path.bytes().all(|b| b.is_ascii_graphic() || b == b'/')
}

fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::fill(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

fn urlencode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_to_accepts_only_internal_paths() {
        assert!(is_internal_path("/"));
        assert!(is_internal_path("/workshop?run=1"));
        assert!(!is_internal_path("https://evil.example"));
        assert!(!is_internal_path("//evil.example"));
        assert!(!is_internal_path("\\\\evil.example"));
        assert!(!is_internal_path(""));
        assert!(!is_internal_path("/ok\nHost: x"));
    }
}
