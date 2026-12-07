//! lisage-web: the axum server crate and the public HTTP surface.
//!
//! Born with M1-5 with its real page: the branded shell served at `/`. Since
//! M1-8 the front assets are embedded into the binary (crates/web/build.rs
//! embeds `web/dist`, built from `web/`). Skeleton boundary: depends on
//! lisage-core and lisage-reader, never on lisage-backend (see
//! tests/boundary.rs).

use axum::extract::OriginalUri;
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::{Router, routing::get};
use rust_embed::RustEmbed;

pub mod auth;

/// The embedded front assets (web/dist, embedded by build.rs).
#[derive(RustEmbed)]
#[folder = "../../web/dist"]
struct Assets;

/// The branded shell page, served at `/`.
async fn index() -> Response {
    match Assets::get("index.html") {
        Some(file) => Html(String::from_utf8_lossy(&file.data).into_owned()).into_response(),
        None => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "embedded index.html missing",
        )
            .into_response(),
    }
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("json") => "application/json; charset=utf-8",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Static assets from the embedded front build.
async fn asset(original_uri: OriginalUri) -> Response {
    let path = original_uri.path().trim_start_matches('/').to_string();
    match Assets::get(&path) {
        Some(file) => {
            let mime = content_type(&path);
            ([(header::CONTENT_TYPE, mime)], file.data.into_owned()).into_response()
        }
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

/// Liveness probe (M1-10's canary hits `/healthz`).
async fn healthz() -> &'static str {
    "ok"
}

/// Build the application router.
///
/// The `/auth/*` routes mount only when the ADR-0108 flag is on
/// (`AUTH_ISSUER` set, `AUTH_DISABLED` not `1`): default off (N1). A
/// misconfiguration (e.g. `AUTH_DISABLED=1` outside dev/test) aborts startup
/// loudly instead of silently disabling auth.
pub fn app() -> Router {
    let router = Router::new()
        .route("/", get(index))
        .route("/healthz", get(healthz))
        .route("/health", get(healthz))
        .fallback(get(asset));
    match auth::AuthState::from_env() {
        Ok(Some(state)) => {
            tracing::info!(issuer = %state.config.issuer, "auth routes mounted (ADR-0108)");
            router.merge(auth::auth_router(state))
        }
        Ok(None) => router,
        Err(error) => panic!("auth configuration: {error}"),
    }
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
