//! Authentication for lisage-web (ADR-0108, drafted at M3-1, issue #30).
//!
//! Server-driven OIDC Authorization Code + PKCE S256 against the Zitadel IdP
//! (`https://auth.linard.fr`): the browser never sees an OIDC token. Routes
//! mount only when [`config::AuthConfig::from_env`] reports the feature
//! enabled - the flag is off by default (engineering-rules N1).
//!
//! Sessions are server-side, behind the [`session::SessionStore`] port, and
//! bound to the `lisage-session` httpOnly cookie (Secure, SameSite=Lax,
//! rotated at login, 12-hour lifetime pinned by ADR-0108).

pub mod config;
pub mod middleware;
pub mod oidc;
pub mod routes;
pub mod session;
pub mod verdicts;

pub use config::{AuthConfig, AuthError, SESSION_COOKIE, SESSION_TTL};
pub use middleware::{AuthPrincipal, CredentialKind, DEV_BYPASS_SUBJECT};
pub use routes::{AuthState, auth_router};
pub use session::{AuthSession, InMemorySessionStore, SessionId, SessionStore};
pub use verdicts::{InMemoryVerdictStore, PullRequestNumber, ReviewVerdict, Verdict, VerdictStore};
