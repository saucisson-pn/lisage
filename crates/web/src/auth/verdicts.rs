//! Durable review verdicts behind a port (M3-4, issue #33; M1-11 recorded
//! them through the ADR-0101 store contract).
//!
//! Same boundary note as sessions (ADR-0108): the M1-2 boundary forbids
//! `lisage-web` from depending on `lisage-backend`, so the verdicts live
//! behind this port with an in-process implementation here; the durable
//! store wiring happens at the composition root in a later milestone.

use std::collections::VecDeque;
use std::fmt;
use std::sync::Mutex;
use std::time::SystemTime;

use super::config::AuthError;

/// A pull request number, distinct from any other integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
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

/// The verdict label (closed set).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The proposed daily test is accepted.
    Accepted,
    /// Refused; `reason` on the record is mandatory.
    Refused,
}

impl Verdict {
    /// The wire label.
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Accepted => "accepted",
            Verdict::Refused => "refused",
        }
    }

    /// Parse a wire label; `None` for anything else (closed set).
    pub fn parse(label: &str) -> Option<Self> {
        match label {
            "accepted" => Some(Verdict::Accepted),
            "refused" => Some(Verdict::Refused),
            _ => None,
        }
    }
}

/// A review verdict on a proposed daily test (M1-11), recorded in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewVerdict {
    pub pull_request: PullRequestNumber,
    pub verdict: Verdict,
    pub reason: Option<String>,
    pub recorded_at: SystemTime,
}

/// The verdict store port: the seam the durable ADR-0101 store plugs into at
/// the composition root.
pub trait VerdictStore: Send + Sync {
    /// Record a verdict, appended in recording order.
    fn record(&self, verdict: ReviewVerdict) -> Result<(), AuthError>;
    /// List all verdicts, in recording order.
    fn list(&self) -> Result<Vec<ReviewVerdict>, AuthError>;
}

/// The in-process verdict store shipped at M3-4.
pub struct InMemoryVerdictStore {
    verdicts: Mutex<VecDeque<ReviewVerdict>>,
}

impl InMemoryVerdictStore {
    /// An empty store.
    pub fn new() -> Self {
        Self {
            verdicts: Mutex::new(VecDeque::new()),
        }
    }
}

impl Default for InMemoryVerdictStore {
    fn default() -> Self {
        Self::new()
    }
}

impl VerdictStore for InMemoryVerdictStore {
    fn record(&self, verdict: ReviewVerdict) -> Result<(), AuthError> {
        self.verdicts
            .lock()
            .expect("verdicts lock poisoned")
            .push_back(verdict);
        Ok(())
    }

    fn list(&self) -> Result<Vec<ReviewVerdict>, AuthError> {
        Ok(self
            .verdicts
            .lock()
            .expect("verdicts lock poisoned")
            .iter()
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_labels_round_trip() {
        assert_eq!(
            Verdict::parse(Verdict::Accepted.as_str()),
            Some(Verdict::Accepted)
        );
        assert_eq!(
            Verdict::parse(Verdict::Refused.as_str()),
            Some(Verdict::Refused)
        );
        assert_eq!(Verdict::parse("maybe"), None);
    }

    #[test]
    fn in_memory_store_preserves_recording_order() {
        let store = InMemoryVerdictStore::new();
        let first = ReviewVerdict {
            pull_request: PullRequestNumber::new(63),
            verdict: Verdict::Accepted,
            reason: None,
            recorded_at: SystemTime::now(),
        };
        let second = ReviewVerdict {
            pull_request: PullRequestNumber::new(64),
            verdict: Verdict::Refused,
            reason: Some("needs a correction issue".to_string()),
            recorded_at: SystemTime::now(),
        };
        // Record out of key order: recording order must win.
        store.record(second.clone()).expect("record");
        store.record(first.clone()).expect("record");
        let listed = store.list().expect("list");
        assert_eq!(listed, vec![second, first]);
    }
}
