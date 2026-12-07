//! Server-side sessions (ADR-0108): a `SessionStore` port with an
//! in-process implementation, and the `lisage-session` cookie helpers.
//!
//! The port exists because the M1-2 boundary forbids `lisage-web` from
//! depending on `lisage-backend`: the durable ADR-0101 store is wired at the
//! composition root in a later milestone (recorded in ADR-0108). The
//! directive explicitly allows process-memory sessions in v1.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};

use super::config::{AuthError, SESSION_COOKIE, SESSION_TTL};

/// A server-side session identifier, distinct from any other string.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId(String);

impl SessionId {
    /// A fresh random session id (256 bits, base64url): sessions rotate at
    /// every login (ADR-0108).
    pub fn generate() -> Self {
        let mut bytes = [0u8; 32];
        rand::fill(&mut bytes);
        Self(URL_SAFE_NO_PAD.encode(bytes))
    }

    /// Wrap a raw identifier (e.g. read back from the cookie).
    pub fn from_raw(raw: &str) -> Self {
        Self(raw.to_string())
    }

    /// The raw identifier.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A server-side session bound to the httpOnly cookie.
#[derive(Clone)]
pub struct AuthSession {
    pub id: SessionId,
    /// The IdP subject (`sub` claim).
    pub subject: String,
    /// The id token, kept for RP-initiated logout (`id_token_hint`).
    pub id_token: String,
    /// The access token, kept for revocation at logout.
    pub access_token: Option<String>,
    pub created_at: SystemTime,
    pub expires_at: SystemTime,
}

impl fmt::Debug for AuthSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Tokens never appear in a Debug rendering (checklist 4).
        f.debug_struct("AuthSession")
            .field("id", &self.id)
            .field("subject", &self.subject)
            .field("id_token", &"***")
            .field("access_token", &self.access_token.as_ref().map(|_| "***"))
            .field("created_at", &self.created_at)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

impl AuthSession {
    /// Create a session with the ADR-0108 bounded lifetime (12 hours).
    pub fn new(subject: String, id_token: String, access_token: Option<String>) -> Self {
        let created_at = SystemTime::now();
        Self {
            id: SessionId::generate(),
            subject,
            id_token,
            access_token,
            created_at,
            expires_at: created_at + SESSION_TTL,
        }
    }

    /// Whether the session is still valid at `now`.
    pub fn is_valid(&self, now: SystemTime) -> bool {
        now < self.expires_at
    }
}

/// The session store port (ADR-0108): the seam a durable implementation
/// plugs into at the composition root.
pub trait SessionStore: Send + Sync {
    /// Persist a session.
    fn create(&self, session: AuthSession) -> Result<(), AuthError>;
    /// Fetch a live session by id; `Ok(None)` when absent or expired.
    fn get(&self, id: &SessionId) -> Result<Option<AuthSession>, AuthError>;
    /// Drop a session; a no-op when absent.
    fn delete(&self, id: &SessionId) -> Result<(), AuthError>;
}

/// The in-process session store shipped at M3-1 (process-memory sessions are
/// allowed by the directive; see ADR-0108).
pub struct InMemorySessionStore {
    sessions: Mutex<HashMap<SessionId, AuthSession>>,
}

impl InMemorySessionStore {
    /// An empty store.
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
        }
    }

    fn purge_expired(&self, now: SystemTime) {
        let mut sessions = self.sessions.lock().expect("sessions lock poisoned");
        sessions.retain(|_, session| session.is_valid(now));
    }
}

impl Default for InMemorySessionStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionStore for InMemorySessionStore {
    fn create(&self, session: AuthSession) -> Result<(), AuthError> {
        let mut sessions = self.sessions.lock().expect("sessions lock poisoned");
        sessions.insert(session.id.clone(), session);
        Ok(())
    }

    fn get(&self, id: &SessionId) -> Result<Option<AuthSession>, AuthError> {
        self.purge_expired(SystemTime::now());
        let sessions = self.sessions.lock().expect("sessions lock poisoned");
        Ok(sessions.get(id).cloned())
    }

    fn delete(&self, id: &SessionId) -> Result<(), AuthError> {
        let mut sessions = self.sessions.lock().expect("sessions lock poisoned");
        sessions.remove(id);
        Ok(())
    }
}

/// Build the `Set-Cookie` value for a fresh session (ADR-0108 attributes:
/// HttpOnly, Secure, SameSite=Lax, Path=/, Max-Age = session TTL).
pub fn session_cookie(session: &AuthSession) -> String {
    format!(
        "{SESSION_COOKIE}={}; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age={}",
        session.id.as_str(),
        SESSION_TTL.as_secs()
    )
}

/// Build the `Set-Cookie` value that destroys the session cookie.
pub fn clear_session_cookie() -> String {
    format!("{SESSION_COOKIE}=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0")
}

/// Extract the session id from a `Cookie` header; `None` when absent.
pub fn session_id_from_cookies(cookie_header: &str) -> Option<SessionId> {
    cookie_header.split(';').map(str::trim).find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == SESSION_COOKIE).then(|| SessionId::from_raw(value))
    })
}

/// A pending login round-trip (state -> verifier/nonce/returnTo), held until
/// the callback. Entries expire after `PENDING_TTL`.
#[derive(Debug, Clone)]
pub struct PendingAuth {
    pub code_verifier: String,
    pub nonce: String,
    pub return_to: String,
    pub created_at: SystemTime,
}

/// How long a pending login may wait for its callback (10 minutes).
pub const PENDING_TTL: Duration = Duration::from_secs(10 * 60);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_ids_are_unique_and_rotated() {
        let first = SessionId::generate();
        let second = SessionId::generate();
        assert_ne!(first, second);
        assert!(first.as_str().len() >= 32);
    }

    #[test]
    fn session_expires_after_the_pinned_ttl() {
        let session = AuthSession::new("sub".to_string(), "id".to_string(), None);
        assert!(session.is_valid(session.created_at));
        assert!(!session.is_valid(session.created_at + SESSION_TTL + Duration::from_secs(1)));
    }

    #[test]
    fn in_memory_store_round_trip_and_delete() {
        let store = InMemorySessionStore::new();
        let session = AuthSession::new("sub".to_string(), "id".to_string(), Some("at".to_string()));
        let id = session.id.clone();
        store.create(session).expect("create");
        let fetched = store.get(&id).expect("get").expect("present");
        assert_eq!(fetched.subject, "sub");
        store.delete(&id).expect("delete");
        assert!(store.get(&id).expect("get").is_none());
    }

    #[test]
    fn cookie_carries_the_pinned_attributes() {
        let session = AuthSession::new("sub".to_string(), "id".to_string(), None);
        let cookie = session_cookie(&session);
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(cookie.contains("Path=/"));
        assert!(cookie.contains(&format!("Max-Age={}", SESSION_TTL.as_secs())));
        assert!(cookie.starts_with(&format!("{SESSION_COOKIE}={}", session.id.as_str())));
        assert!(clear_session_cookie().contains("Max-Age=0"));
    }

    #[test]
    fn cookie_header_parsing_finds_the_session() {
        let session = AuthSession::new("sub".to_string(), "id".to_string(), None);
        let header = format!(
            "other=1; {SESSION_COOKIE}={}; theme=dark",
            session.id.as_str()
        );
        assert_eq!(
            session_id_from_cookies(&header).map(|id| id.as_str().to_string()),
            Some(session.id.as_str().to_string())
        );
        assert!(session_id_from_cookies("other=1").is_none());
    }
}
