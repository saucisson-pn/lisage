//! lisage-web: the axum server crate and the public HTTP surface.
//!
//! Born with M1-5 with its real page: the branded shell served at `/`.
//! Skeleton boundary: depends on lisage-core and lisage-reader, never on
//! lisage-backend (see tests/boundary.rs).

use axum::{Router, routing::get};

/// The branded shell page, served at `/` (M1-5: the real page, no
/// placeholder).
pub const SHELL_HTML: &str = include_str!("shell.html");

/// Build the application router.
pub fn app() -> Router {
    Router::new()
        .route("/", get(|| async { axum::response::Html(SHELL_HTML) }))
        .route("/health", get(|| async { "ok" }))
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
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
