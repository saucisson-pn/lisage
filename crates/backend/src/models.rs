//! The store contract's data types (ADR-0101). Plain data, no behavior
//! beyond construction.

use std::time::SystemTime;

/// A server-side session (M3 wires it to the httpOnly cookie).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub data: String,
    pub expires_at: SystemTime,
}

/// A review verdict on a proposed daily test (M1-11 records these).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewVerdict {
    pub pull_request: u64,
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
    pub id: String,
    pub display_name: String,
    pub created_at: SystemTime,
}

/// A durable workshop run record (M5-3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRecord {
    pub id: String,
    pub owner: String,
    pub request: String,
    pub created_at: SystemTime,
}
