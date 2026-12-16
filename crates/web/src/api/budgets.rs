//! The budgets (M4-3, issue #37): the request rate budget enforced by
//! a middleware over the API and auth zones, and the per-scenario
//! budgets (n cap, time, memory) expressed in the same mechanism -
//! one typed budget family, one store contract.
//!
//! The rate limit state crosses the [`RateLimitStore`] port, the same
//! mechanism as the sessions, the verdicts and the run records
//! (ADR-0108): the durable ADR-0101 store plugs in at the composition
//! root, the in-process implementation here is the permanent local
//! fallback. The clock is injectable so the window arithmetic is
//! deterministic under test.
//!
//! The scenario budgets are the mechanism the M5 run route (issue
//! #40) and the M6 executor enforce: the n cap is checked today at
//! the parse gate ([`check_scenario_budget`]); the time and memory
//! caps are carried typed, ready for the executor's watchdogs, and
//! the values are provisional configuration until the executor
//! calibrates them.
//!
//! Amended at M5-2 (issue #40): the n cap refusal is typed
//! `budget_exceeded` (the route's own typed 4xx, not a bare bad
//! request).

use std::collections::HashMap;
use std::env;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use axum::extract::{Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

use super::ApiError;
use super::workshop::{ScenarioName, WorkshopRunRequest};
use crate::auth::session::session_id_from_cookies;

/// The fixed rate window: one minute.
const WINDOW_SECONDS: u64 = 60;

/// The default request budget per window, per caller key (the env
/// override is `LISAGE_RATE_LIMIT_PER_MINUTE`).
const DEFAULT_REQUESTS_PER_MINUTE: u64 = 120;

/// The shared wall-clock cap of one run, in seconds (provisional).
const SHARED_TIME_CAP_SECONDS: u64 = 30;

/// The shared memory cap of one run, in bytes: 512 MiB (provisional).
const SHARED_MEMORY_CAP_BYTES: u64 = 512 * 1024 * 1024;

/// How many windows the store keeps live before evicting.
const LIVE_WINDOWS: u64 = 2;

/// The philosophers scenario's n cap (provisional).
const PHILOSOPHERS_MAX_N: u32 = 200;

/// The sliding-window scenario's n cap (provisional).
const SLIDING_WINDOW_MAX_N: u32 = 64;

/// The request rate budget: how many requests one caller key may make
/// per fixed window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestRateBudget {
    pub per_minute: u64,
}

/// The per-scenario budget (the mechanism the run route and the
/// executor enforce): the n cap, the time cap, the memory cap. The
/// values are provisional configuration until the M6 executor
/// calibrates them against measured runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScenarioBudget {
    /// The largest n the scenario accepts.
    pub max_n: u32,
    /// The wall-clock cap of one run, in seconds.
    pub max_time_seconds: u64,
    /// The memory cap of one run, in bytes.
    pub max_memory_bytes: u64,
}

/// The scenario's budget: the closed set follows the corpus.
pub fn scenario_budget(scenario: ScenarioName) -> ScenarioBudget {
    // The shared time and memory caps: provisional, expressed in the
    // same mechanism so the executor enforces them without a second
    // budget family.
    match scenario {
        ScenarioName::Philosophers => ScenarioBudget {
            max_n: PHILOSOPHERS_MAX_N,
            max_time_seconds: SHARED_TIME_CAP_SECONDS,
            max_memory_bytes: SHARED_MEMORY_CAP_BYTES,
        },
        ScenarioName::SlidingWindow => ScenarioBudget {
            max_n: SLIDING_WINDOW_MAX_N,
            max_time_seconds: SHARED_TIME_CAP_SECONDS,
            max_memory_bytes: SHARED_MEMORY_CAP_BYTES,
        },
    }
}

/// Check a parsed workshop request against its scenario budget: the n
/// cap is a parse-gate rejection (a loud, typed `bad_request`), never
/// a silent clamp. The time and memory caps are the executor's to
/// enforce when the run route is born (M5, issue #40).
pub fn check_scenario_budget(request: &WorkshopRunRequest) -> Result<(), ApiError> {
    let budget = scenario_budget(request.scenario);
    let scenario = match request.scenario {
        ScenarioName::Philosophers => "philosophers",
        ScenarioName::SlidingWindow => "sliding_window",
    };
    if request.n > budget.max_n {
        return Err(ApiError::BudgetExceeded(format!(
            "n = {} exceeds the {scenario} budget cap {}",
            request.n, budget.max_n
        )));
    }
    Ok(())
}

/// The rate limit decision: whether the request is allowed and, when
/// refused, how long until the window resets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateDecision {
    pub allowed: bool,
    pub retry_after_seconds: u64,
}

/// The rate limit caller key, distinct from any other string (review
/// checklist C2: identifiers get their own type at the boundary).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CallerId(String);

impl CallerId {
    /// Wrap a raw caller key.
    pub fn new(raw: String) -> Self {
        Self(raw)
    }
}

/// The rate limit store port (the store contract, M4-3): the seam the
/// durable ADR-0101 store plugs into at the composition root; the
/// in-process implementation is the permanent local fallback.
pub trait RateLimitStore: Send + Sync {
    /// Count one hit for the caller key against the budget; the window
    /// arithmetic is the implementation's, the budget is the policy.
    fn hit(&self, key: &CallerId, budget: &RequestRateBudget) -> Result<RateDecision, ApiError>;
}

/// The in-process fixed-window rate limit store, with an injectable
/// clock so the window arithmetic is deterministic under test.
pub struct InMemoryRateLimitStore {
    clock: Box<dyn Fn() -> u64 + Send + Sync>,
    windows: Mutex<HashMap<(u64, CallerId), u64>>,
}

impl InMemoryRateLimitStore {
    /// A store reading the injected clock (unix seconds).
    pub fn new(clock: Box<dyn Fn() -> u64 + Send + Sync>) -> Self {
        Self {
            clock,
            windows: Mutex::new(HashMap::new()),
        }
    }

    /// A store reading the system clock.
    pub fn with_system_clock() -> Self {
        Self::new(Box::new(|| {
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .expect("the clock is after the epoch")
                .as_secs()
        }))
    }
}

impl RateLimitStore for InMemoryRateLimitStore {
    fn hit(&self, key: &CallerId, budget: &RequestRateBudget) -> Result<RateDecision, ApiError> {
        let now = (self.clock)();
        let window_start = now - (now % WINDOW_SECONDS);
        let mut windows = self
            .windows
            .lock()
            .map_err(|_| ApiError::Unavailable("lock poisoned".to_string()))?;
        // Keep only the live windows: the map stays bounded.
        windows.retain(|(start, _), _| now.saturating_sub(*start) < LIVE_WINDOWS * WINDOW_SECONDS);
        let count = windows.entry((window_start, key.clone())).or_insert(0);
        *count += 1;
        if *count <= budget.per_minute {
            return Ok(RateDecision {
                allowed: true,
                retry_after_seconds: 0,
            });
        }
        Ok(RateDecision {
            allowed: false,
            retry_after_seconds: WINDOW_SECONDS - (now % WINDOW_SECONDS),
        })
    }
}

/// The rate limit state: the budget (the policy) and the store (the
/// mechanism), the seam the composition root wires.
#[derive(Clone)]
pub struct RateLimitState {
    store: Arc<dyn RateLimitStore>,
    budget: RequestRateBudget,
}

impl RateLimitState {
    /// The state with every part explicit (tests and the future
    /// composition root).
    pub fn new(budget: RequestRateBudget, store: Arc<dyn RateLimitStore>) -> Self {
        Self { store, budget }
    }

    /// The state from the environment: `LISAGE_RATE_LIMIT_PER_MINUTE`
    /// overrides the default (120); a malformed value aborts startup
    /// loudly, never a silent fallback.
    pub fn from_env() -> Self {
        let per_minute = match env::var("LISAGE_RATE_LIMIT_PER_MINUTE") {
            Ok(value) => match value.parse::<u64>() {
                Ok(per_minute) => per_minute,
                Err(error) => {
                    panic!("LISAGE_RATE_LIMIT_PER_MINUTE must be a positive number: {error}")
                }
            },
            Err(_) => DEFAULT_REQUESTS_PER_MINUTE,
        };
        Self::new(
            RequestRateBudget { per_minute },
            Arc::new(InMemoryRateLimitStore::with_system_clock()),
        )
    }

    fn budget(&self) -> &RequestRateBudget {
        &self.budget
    }
}

/// The rate limit middleware (M4-3): one fixed window per caller key
/// over the `/api/*` and `/auth/*` zones (the health probes and the
/// static shell are exempt); a refused request answers `429` with the
/// typed problem+json (`rate_limited`) and a `Retry-After` header.
///
/// The caller key is the sha256 of the credential (the bearer token
/// or the session cookie), so distinct callers get distinct buckets
/// and no secret is stored; a request with no credential shares the
/// `anonymous` bucket.
pub async fn rate_limit_middleware(
    State(state): State<RateLimitState>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    if !path.starts_with("/api/") && !path.starts_with("/auth/") {
        return next.run(request).await;
    }
    let key = caller_key(&request);
    match state.store.hit(&key, state.budget()) {
        Ok(RateDecision { allowed: true, .. }) => {
            tracing::debug!(path = %path, "api budgets: request within budget");
            next.run(request).await
        }
        Ok(RateDecision {
            allowed: false,
            retry_after_seconds,
        }) => {
            tracing::warn!(
                path = %path,
                retry_after_seconds,
                "api budgets: request refused, the caller exceeded its budget"
            );
            let error = ApiError::TooManyRequests(format!(
                "the caller exceeded {} requests per minute",
                state.budget().per_minute
            ));
            let mut response = error.into_response();
            response.headers_mut().insert(
                header::RETRY_AFTER,
                HeaderValue::from_str(&retry_after_seconds.to_string())
                    .expect("a u64 is valid header text"),
            );
            response
        }
        Err(error) => error.into_response(),
    }
}

/// The caller key: the sha256 of the credential, or the shared
/// `anonymous` bucket. No secret is stored, only its digest.
fn caller_key(request: &Request) -> CallerId {
    let headers = request.headers();
    let credential = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::to_string)
        .or_else(|| {
            headers
                .get(header::COOKIE)
                .and_then(|value| value.to_str().ok())
                .and_then(session_id_from_cookies)
                .map(|id| id.as_str().to_string())
        });
    match credential {
        Some(secret) => CallerId::new(
            Sha256::digest(secret.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        ),
        None => CallerId::new("anonymous".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::{
        CallerId, InMemoryRateLimitStore, RateDecision, RateLimitStore, RequestRateBudget,
    };
    use super::{check_scenario_budget, scenario_budget};
    use crate::api::ApiError;
    use crate::api::workshop::{
        Encoding, Order, ScenarioName, Switches, WORKSHOP_SCHEMA_VERSION, WorkshopRunRequest,
    };

    fn request(scenario: ScenarioName, n: u32) -> WorkshopRunRequest {
        WorkshopRunRequest {
            schema_version: WORKSHOP_SCHEMA_VERSION,
            scenario,
            n,
            order: Order::Positional,
            encoding: Encoding::Absolute,
            switches: Switches {
                collapse_absent: false,
                generalized_default: false,
            },
            composite_anchor: None,
        }
    }

    #[test]
    fn the_scenario_budgets_are_the_corpus_caps() {
        let philosophers = scenario_budget(ScenarioName::Philosophers);
        assert_eq!(philosophers.max_n, 200);
        assert!(philosophers.max_time_seconds > 0);
        assert!(philosophers.max_memory_bytes > 0);
        let window = scenario_budget(ScenarioName::SlidingWindow);
        assert_eq!(window.max_n, 64);
        assert_eq!(window.max_time_seconds, philosophers.max_time_seconds);
    }

    #[test]
    fn the_n_cap_is_a_loud_rejection_never_a_clamp() {
        assert_eq!(
            check_scenario_budget(&request(ScenarioName::Philosophers, 200)),
            Ok(())
        );
        let over = check_scenario_budget(&request(ScenarioName::Philosophers, 201));
        assert!(matches!(over, Err(ApiError::BudgetExceeded(_))));
        let sliding = check_scenario_budget(&request(ScenarioName::SlidingWindow, 65));
        assert!(matches!(sliding, Err(ApiError::BudgetExceeded(_))));
    }

    #[test]
    fn the_fixed_window_refuses_and_resets() {
        let clock = Arc::new(AtomicU64::new(1_000));
        let store = InMemoryRateLimitStore::new({
            let clock = Arc::clone(&clock);
            Box::new(move || clock.load(Ordering::SeqCst))
        });
        let budget = RequestRateBudget { per_minute: 2 };

        assert_eq!(
            store.hit(&CallerId::new("alice".to_string()), &budget),
            Ok(RateDecision {
                allowed: true,
                retry_after_seconds: 0
            })
        );
        assert_eq!(
            store.hit(&CallerId::new("alice".to_string()), &budget),
            Ok(RateDecision {
                allowed: true,
                retry_after_seconds: 0
            })
        );
        // The third hit in the same window is refused, with the
        // seconds until the window resets; another key is unaffected.
        let refused = store
            .hit(&CallerId::new("alice".to_string()), &budget)
            .expect("the decision");
        assert!(!refused.allowed);
        assert_eq!(
            refused.retry_after_seconds, 20,
            "1_000 is 40s into the window"
        );
        assert_eq!(
            store.hit(&CallerId::new("bob".to_string()), &budget),
            Ok(RateDecision {
                allowed: true,
                retry_after_seconds: 0
            })
        );

        // The next window starts clean.
        clock.store(1_060, Ordering::SeqCst);
        assert_eq!(
            store.hit(&CallerId::new("alice".to_string()), &budget),
            Ok(RateDecision {
                allowed: true,
                retry_after_seconds: 0
            })
        );
    }
}
