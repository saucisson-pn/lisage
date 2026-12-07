//! Auth configuration read from the environment (ADR-0108).
//!
//! Unified saucisson env contract: `AUTH_ISSUER`, `AUTH_CLIENT_ID`,
//! `AUTH_CLIENT_SECRET`, `AUTH_ALLOWED_AUDIENCES`, `AUTH_DISABLED`, plus
//! `AUTH_REDIRECT_URI`. Secrets never live in the repository - they come
//! from GitHub Actions secrets and the VPS env file only.

use std::env;
use std::fmt;
use std::time::Duration;

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

/// The session lifetime pinned by ADR-0108: 12 hours.
pub const SESSION_TTL: Duration = Duration::from_secs(12 * 60 * 60);

/// The session cookie name pinned by ADR-0108.
pub const SESSION_COOKIE: &str = "lisage-session";

/// The default redirect URI registered on the IdP's lisage Web client.
pub const DEFAULT_REDIRECT_URI: &str = "https://lisage.linard.fr/auth/callback";

/// Typed auth error: nothing swallowed, the cause stays visible.
#[derive(Debug)]
pub enum AuthError {
    /// A required env var is missing or malformed.
    Config(String),
    /// `AUTH_DISABLED=1` was requested while `LISAGE_ENV` is not dev/test.
    DisabledOutsideDev,
    /// The IdP or the token flow refused the operation.
    Idp(String),
    /// The session is missing, unknown or expired.
    Session(String),
    /// The request is malformed (bad state, returnTo, ...).
    BadRequest(String),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AuthError::Config(reason) => write!(f, "auth config: {reason}"),
            AuthError::DisabledOutsideDev => write!(
                f,
                "AUTH_DISABLED=1 is a local-dev guard rail (LISAGE_ENV must be dev or test)"
            ),
            AuthError::Idp(reason) => write!(f, "identity provider: {reason}"),
            AuthError::Session(reason) => write!(f, "session: {reason}"),
            AuthError::BadRequest(reason) => write!(f, "bad request: {reason}"),
        }
    }
}

impl std::error::Error for AuthError {}

impl AuthError {
    /// The stable machine-readable reason (RFC 9457 problem+json `reason`).
    pub fn reason(&self) -> &'static str {
        match self {
            AuthError::Config(_) => "config_error",
            AuthError::DisabledOutsideDev => "auth_disabled_outside_dev",
            AuthError::Idp(_) => "idp_error",
            AuthError::Session(_) => "session_required",
            AuthError::BadRequest(_) => "bad_request",
        }
    }

    fn status(&self) -> StatusCode {
        match self {
            AuthError::BadRequest(_) => StatusCode::BAD_REQUEST,
            AuthError::Session(_) => StatusCode::UNAUTHORIZED,
            AuthError::Idp(_) => StatusCode::BAD_GATEWAY,
            AuthError::Config(_) | AuthError::DisabledOutsideDev => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }
    }
}

/// RFC 9457 problem details: the one typed error payload of the `/auth/*`
/// surface (and of any route using [`AuthError`]).
#[derive(Debug, Serialize)]
pub struct ProblemDetails {
    pub title: String,
    pub status: u16,
    pub reason: &'static str,
    pub detail: String,
}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let status = self.status();
        let problem = ProblemDetails {
            title: status.canonical_reason().unwrap_or("error").to_string(),
            status: status.as_u16(),
            reason: self.reason(),
            detail: self.to_string(),
        };
        let mut response = (status, axum::Json(problem)).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            axum::http::HeaderValue::from_static("application/problem+json"),
        );
        response
    }
}

/// Typed auth configuration, read once at startup.
#[derive(Clone)]
pub struct AuthConfig {
    /// The OIDC issuer, e.g. `https://auth.linard.fr`.
    pub issuer: String,
    /// The confidential web client id on the IdP.
    pub client_id: String,
    /// The confidential web client secret (server-side only).
    pub client_secret: String,
    /// Accepted audiences for machine tokens (M3-2), comma-separated.
    pub allowed_audiences: Vec<String>,
    /// The redirect URI registered on the IdP client.
    pub redirect_uri: String,
    /// Bounded session lifetime (ADR-0108 pins 12 hours).
    pub session_ttl: Duration,
    /// Local-dev bypass (`AUTH_DISABLED=1`, honored only in dev/test):
    /// the credentials middleware accepts a fixed dev principal.
    pub dev_bypass: bool,
}

impl fmt::Debug for AuthConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The client secret never appears in a Debug rendering (checklist 4:
        // secrets stay in masked/protected settings types).
        f.debug_struct("AuthConfig")
            .field("issuer", &self.issuer)
            .field("client_id", &self.client_id)
            .field("client_secret", &"***")
            .field("allowed_audiences", &self.allowed_audiences)
            .field("redirect_uri", &self.redirect_uri)
            .field("session_ttl", &self.session_ttl)
            .field("dev_bypass", &self.dev_bypass)
            .finish()
    }
}

fn env_var(name: &str) -> Result<String, AuthError> {
    env::var(name).map_err(|_| AuthError::Config(format!("{name} is not set")))
}

impl AuthConfig {
    /// Read the configuration from the environment.
    ///
    /// Returns `Ok(None)` when the feature flag is off (no `AUTH_ISSUER`, or
    /// `AUTH_DISABLED=1` inside dev/test) - the default, per N1. Returns
    /// `Err(DisabledOutsideDev)` when `AUTH_DISABLED=1` is active anywhere
    /// else: the guard rail fails loudly outside dev.
    pub fn from_env() -> Result<Option<AuthConfig>, AuthError> {
        let disabled = env::var("AUTH_DISABLED").as_deref() == Ok("1");
        if disabled {
            let env_name = env::var("LISAGE_ENV").unwrap_or_default();
            if env_name != "dev" && env_name != "test" {
                return Err(AuthError::DisabledOutsideDev);
            }
            // Dev bypass: the auth surface mounts, the middleware lets a
            // fixed dev principal through (M3-2).
            return Ok(Some(AuthConfig {
                issuer: "dev-bypass".to_string(),
                client_id: "dev".to_string(),
                client_secret: String::new(),
                allowed_audiences: Vec::new(),
                redirect_uri: String::new(),
                session_ttl: SESSION_TTL,
                dev_bypass: true,
            }));
        }
        let Ok(issuer) = env::var("AUTH_ISSUER") else {
            // Flag default off: no issuer configured, no auth surface.
            return Ok(None);
        };
        if issuer.is_empty() {
            return Ok(None);
        }
        let client_id = env_var("AUTH_CLIENT_ID")?;
        let client_secret = env_var("AUTH_CLIENT_SECRET")?;
        let allowed_audiences = env::var("AUTH_ALLOWED_AUDIENCES")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|audience| !audience.is_empty())
            .map(str::to_owned)
            .collect();
        let redirect_uri =
            env::var("AUTH_REDIRECT_URI").unwrap_or_else(|_| DEFAULT_REDIRECT_URI.to_string());
        Ok(Some(AuthConfig {
            issuer,
            client_id,
            client_secret,
            allowed_audiences,
            redirect_uri,
            session_ttl: SESSION_TTL,
            dev_bypass: false,
        }))
    }
}
