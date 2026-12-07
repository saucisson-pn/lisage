//! The store contract's data types (ADR-0101). Domain primitives are
//! distinct newtypes at the boundary (docs/engineering-rules.md, ADR-0008 C2):
//! identifiers are never bare strings or integers.

use std::fmt;
use std::time::SystemTime;

macro_rules! identifier {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name(String);

        impl $name {
            /// Wrap a raw identifier.
            pub fn new(raw: impl Into<String>) -> Self {
                Self(raw.into())
            }

            /// The raw identifier.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

identifier!(SessionId, "A server-side session identifier.");
identifier!(AccountId, "A user account identifier.");
identifier!(RunRecordId, "A workshop run record identifier.");
identifier!(
    DatabaseUrl,
    "A PostgreSQL connection URL, parsed at the env boundary."
);

/// A pull request number, distinct from any other integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PullRequestNumber(u64);

impl PullRequestNumber {
    /// Wrap a raw pull request number.
    pub fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// The raw pull request number.
    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for PullRequestNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A server-side session (M3 wires it to the httpOnly cookie).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: SessionId,
    pub data: String,
    pub expires_at: SystemTime,
}

/// A review verdict on a proposed daily test (M1-11 records these).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewVerdict {
    pub pull_request: PullRequestNumber,
    pub verdict: Verdict,
    pub reason: Option<String>,
    pub recorded_at: SystemTime,
}

/// Accepted or refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Accepted,
    Refused,
}

/// A user account (M5 scopes run records to it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: AccountId,
    pub display_name: String,
    pub created_at: SystemTime,
}

/// A durable workshop run record (M5-3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRecord {
    pub id: RunRecordId,
    pub owner: AccountId,
    pub request: String,
    pub created_at: SystemTime,
}
