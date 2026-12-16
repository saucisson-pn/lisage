//! lisage-web: the axum server crate and the public HTTP surface.
//!
//! Born with M1-5 with its real page: the branded shell served at `/`. Since
//! M1-8 the front assets are embedded into the binary (crates/web/build.rs
//! embeds `web/dist`, built from `web/`). Skeleton boundary: depends on
//! lisage-core and lisage-reader, never on lisage-backend (see
//! tests/boundary.rs). Since M4-1 the read-only API (gallery, run record
//! reads, workshop schema) mounts here; since M5-2 the write API (`POST
//! /api/workshop-runs`, the one route that executes engine code) mounts
//! with the auth state. Since M4-2 the hardening (MIME table, cache
//! policy, security headers) lives in [`http`] and wraps the whole
//! surface.

use axum::extract::OriginalUri;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Router, routing::get};
use rust_embed::RustEmbed;

pub mod api;
pub mod auth;
pub(crate) mod http;

/// The embedded front assets (web/dist, embedded by build.rs).
#[derive(RustEmbed)]
#[folder = "../../web/dist"]
struct Assets;

/// The OpenAPI document, kept with the code (M4-2): served at
/// `/api/openapi.yaml`, the one machine-readable description of the
/// surface. It describes the read-only surface exactly as it is: the
/// write routes are born with M5.
const OPENAPI_YAML: &str = include_str!("../openapi.yaml");

/// The branded shell page, served at `/`.
async fn index() -> Response {
    shell_response()
}

/// The shell response: the embedded index.html.
fn shell_response() -> Response {
    match Assets::get("index.html") {
        Some(file) => (
            [(header::CONTENT_TYPE, http::content_type("index.html"))],
            String::from_utf8_lossy(&file.data).into_owned(),
        )
            .into_response(),
        None => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "embedded index.html missing",
        )
            .into_response(),
    }
}

/// Static assets from the embedded front build, with the SPA fallback:
/// an extension-less path that is not under `assets/`, `api/` or
/// `auth/` is a client-side route and serves the shell.
async fn asset(original_uri: OriginalUri) -> Response {
    let path = original_uri.path().trim_start_matches('/').to_string();
    match Assets::get(&path) {
        Some(file) => (
            [(header::CONTENT_TYPE, http::content_type(&path))],
            file.data.into_owned(),
        )
            .into_response(),
        None => spa_fallback(&path),
    }
}

/// The SPA fallback: the front owns the routes behind `/`, so a
/// client-side route serves the shell (200) and the front router
/// picks it up; anything else is an honest 404.
fn spa_fallback(path: &str) -> Response {
    let client_route = !path.contains('.')
        && !path.starts_with("assets/")
        && !path.starts_with("api/")
        && !path.starts_with("auth/");
    if client_route {
        shell_response()
    } else {
        (StatusCode::NOT_FOUND, "not found").into_response()
    }
}

/// `robots.txt`: the gallery is public, crawlers are welcome.
async fn robots() -> &'static str {
    "User-agent: *\nAllow: /\n"
}

/// `GET /api/openapi.yaml` - the OpenAPI document kept with the code.
async fn openapi() -> Response {
    (
        [(header::CONTENT_TYPE, http::content_type("openapi.yaml"))],
        OPENAPI_YAML,
    )
        .into_response()
}

/// Liveness probe (M1-10's canary hits `/healthz`).
async fn healthz() -> &'static str {
    "ok"
}

/// Build the application router.
///
/// The read-only API of M4-1 mounts in two zones (the directive's zone
/// contract): the gallery and the workshop schema are public, always
/// mounted; the run record reads and the M5-2 write route
/// (`POST /api/workshop-runs`, the one route that executes engine
/// code) mount with the auth state, behind the M3 credentials
/// middleware (`401 session_required` without a principal); the
/// public gallery of the published records (M5-3) reads the same
/// source without a principal. The `/auth/*` routes mount only when the ADR-0108 flag
/// is on (`AUTH_ISSUER` set, `AUTH_DISABLED` not `1`): default off
/// (N1). A misconfiguration (e.g. `AUTH_DISABLED=1` outside dev/test)
/// aborts startup loudly instead of silently disabling auth. The M4-3
/// rate limit covers the `/api/*` and `/auth/*` zones (the probes and
/// the static shell are exempt), and the M4-2 hardening middleware
/// wraps the whole result last: the security and cache headers are
/// defined exactly once and cover everything, 429s included.
pub fn app() -> Router {
    let router = Router::new()
        .route("/", get(index))
        .route("/healthz", get(healthz))
        .route("/health", get(healthz))
        .route("/robots.txt", get(robots))
        .route("/api/openapi.yaml", get(openapi))
        .fallback(get(asset))
        .merge(api::gallery_router())
        .merge(api::workshop_router());
    let router = match auth::AuthState::from_env() {
        Ok(Some(state)) => {
            tracing::info!(issuer = %state.config.issuer, "auth routes mounted (ADR-0108)");
            router
                .merge(auth::auth_router(state.clone()))
                .merge(api::runs::protected_api_router(state.clone()))
                .merge(api::runs::public_run_router(state.run_records.clone()))
                .merge(api::workshop::protected_workshop_router(state))
        }
        Ok(None) => router,
        Err(error) => panic!("auth configuration: {error}"),
    };
    router
        .layer(axum::middleware::from_fn_with_state(
            api::budgets::RateLimitState::from_env(),
            api::budgets::rate_limit_middleware,
        ))
        .layer(axum::middleware::from_fn(http::harden))
}

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-web"
}

#[cfg(test)]
mod tests {
    use super::{app, crate_name};
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-web");
    }

    #[tokio::test]
    async fn serves_the_branded_shell() {
        let response = app()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(body.contains("Lisage"), "the shell is branded: {body}");
    }

    #[tokio::test]
    async fn health_route() {
        for uri in ["/healthz", "/health"] {
            let response = app()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{uri} answers 200");
        }
    }

    #[tokio::test]
    async fn unknown_asset_is_a_404() {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/assets/does-not-exist.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
