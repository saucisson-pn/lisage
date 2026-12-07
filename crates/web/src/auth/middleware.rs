//! Credentials middleware (M3-2, issue #31; ADR-0108): every protected route
//! takes an [`AuthPrincipal`] extractor, resolved in this order:
//!
//! 1. dev bypass - `AUTH_DISABLED=1` (honored only when `LISAGE_ENV` is
//!    dev/test, guard-tested at M3-1) yields a fixed local principal;
//! 2. the `lisage-session` cookie, resolved through the session store;
//! 3. `Authorization: Bearer <JWT>` - local RS256 validation against the
//!    JWKS, audience checked against `AUTH_ALLOWED_AUDIENCES` (the lisage API
//!    client id, pinned in the ADR);
//! 4. `Authorization: Bearer <PAT>` - Zitadel introspection (the Rust
//!    equivalent of the notify brick; PATs are opaque, not JWTs).
//!
//! Anything else is a `401 application/problem+json` with
//! `reason: "session_required"`.

use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use super::config::{AuthConfig, AuthError};
use super::routes::AuthState;
use super::session::{SessionStore, session_id_from_cookies};

/// The authenticated caller of a protected route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthPrincipal {
    /// The IdP subject (`sub`), or the dev-bypass marker.
    pub subject: String,
    /// Which credential kind authenticated the call (audit trail).
    pub credential: CredentialKind,
}

/// The credential kind that produced a principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialKind {
    /// The dev bypass (`AUTH_DISABLED=1`, dev/test only).
    DevBypass,
    /// The `lisage-session` cookie.
    SessionCookie,
    /// A locally validated RS256 JWT.
    BearerJwt,
    /// An introspected PAT.
    BearerPat,
}

/// The dev-bypass subject, only reachable when `AUTH_DISABLED=1` is honored.
pub const DEV_BYPASS_SUBJECT: &str = "dev-bypass";

impl FromRequestParts<Arc<AuthState>> for AuthPrincipal {
    type Rejection = AuthError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AuthState>,
    ) -> Result<Self, Self::Rejection> {
        resolve_principal(parts, state).await
    }
}

/// Resolve the principal from the request headers (M3-2 order, see module
/// docs).
pub async fn resolve_principal(
    parts: &Parts,
    state: &Arc<AuthState>,
) -> Result<AuthPrincipal, AuthError> {
    let config: &AuthConfig = &state.config;
    if config.dev_bypass {
        tracing::debug!(
            subject = DEV_BYPASS_SUBJECT,
            "auth: dev bypass (AUTH_DISABLED=1)"
        );
        return Ok(AuthPrincipal {
            subject: DEV_BYPASS_SUBJECT.to_string(),
            credential: CredentialKind::DevBypass,
        });
    }
    if let Some(session) = parts
        .headers
        .get(axum::http::header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(session_id_from_cookies)
        .map(|id| SessionStore::get(&*state.sessions, &id))
        .transpose()?
        .flatten()
    {
        tracing::debug!(subject = %session.subject, "auth: session cookie accepted");
        return Ok(AuthPrincipal {
            subject: session.subject,
            credential: CredentialKind::SessionCookie,
        });
    }
    if let Some(bearer) = bearer_token(parts) {
        // A JWT is validated locally, never introspected; an opaque PAT is
        // introspected, never locally validated - no cross-protocol fallback.
        if looks_like_jwt(bearer) {
            let claims = state
                .oidc
                .validate_access_token(bearer, &config.allowed_audiences)
                .await
                .map_err(|error| {
                    tracing::debug!(error = %error, "auth: bearer JWT rejected");
                    AuthError::Session("invalid bearer JWT".to_string())
                })?;
            tracing::debug!(subject = %claims.sub, "auth: bearer JWT accepted (local RS256)");
            return Ok(AuthPrincipal {
                subject: claims.sub,
                credential: CredentialKind::BearerJwt,
            });
        }
        let introspection = state.oidc.introspect(bearer).await?;
        if introspection.active {
            let subject = introspection
                .sub
                .ok_or_else(|| AuthError::Idp("introspection returned no subject".to_string()))?;
            if !audience_allowed(&introspection.aud, &config.allowed_audiences) {
                return Err(AuthError::Session("token audience not allowed".to_string()));
            }
            tracing::debug!(subject = %subject, "auth: bearer PAT accepted (introspection)");
            return Ok(AuthPrincipal {
                subject,
                credential: CredentialKind::BearerPat,
            });
        }
        return Err(AuthError::Session("token is not active".to_string()));
    }
    Err(AuthError::Session(
        "no session cookie and no bearer token".to_string(),
    ))
}

fn bearer_token(parts: &Parts) -> Option<&str> {
    parts
        .headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
}

/// A JWT has three base64url segments; a PAT is opaque.
fn looks_like_jwt(token: &str) -> bool {
    token.split('.').count() == 3
}

/// The introspection `aud` may be a string or an array (OIDC claim shape).
fn audience_allowed(aud: &Option<serde_json::Value>, allowed: &[String]) -> bool {
    let Some(aud) = aud else {
        return allowed.is_empty();
    };
    match aud {
        serde_json::Value::String(single) => allowed.iter().any(|a| a == single),
        serde_json::Value::Array(list) => list.iter().any(|item| {
            item.as_str()
                .map(|value| allowed.iter().any(|a| a == value))
                .unwrap_or(false)
        }),
        _ => false,
    }
}
