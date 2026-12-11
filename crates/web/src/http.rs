//! The HTTP hardening module (M4-2, issue #36): the MIME table, the
//! cache policy, and the security headers, each defined exactly once
//! and applied to every response of the surface by one middleware.
//!
//! HSTS is deliberately absent: the server terminates plain HTTP
//! behind the TLS proxy, and the proxy owns the
//! Strict-Transport-Security header of the TLS hop. Sending it from
//! the plain-HTTP hop would claim a guarantee that hop does not carry.

use axum::extract::Request;
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::Response;

/// The MIME table: the one place a file extension maps to a content
/// type (the served assets and the API artifacts share it). A table,
/// not a match: the arm count is data, not control flow, so the table
/// can grow without moving the complexity budget.
const MIME_TABLE: &[(&str, &str)] = &[
    ("html", "text/html; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("css", "text/css; charset=utf-8"),
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("ico", "image/x-icon"),
    ("json", "application/json; charset=utf-8"),
    ("yaml", "text/yaml; charset=utf-8"),
    ("txt", "text/plain; charset=utf-8"),
    ("woff2", "font/woff2"),
];

/// The content type of one path, from the MIME table; unknown
/// extensions are the honest binary default.
pub(crate) fn content_type(path: &str) -> &'static str {
    let extension = path.rsplit('.').next().unwrap_or("");
    MIME_TABLE
        .iter()
        .find(|(name, _)| *name == extension)
        .map(|(_, mime)| *mime)
        .unwrap_or("application/octet-stream")
}

/// The cache policy for one request path, the one definition: the
/// content-hashed front bundles under `assets/` are immutable; every
/// other response (the shell, the API, the documents) revalidates.
pub(crate) fn cache_control(path: &str) -> &'static str {
    if path.trim_start_matches('/').starts_with("assets/") {
        CACHE_IMMUTABLE
    } else {
        CACHE_REVALIDATE
    }
}

/// The hashed bundles: cache for a year, they never change.
pub(crate) const CACHE_IMMUTABLE: &str = "public, max-age=31536000, immutable";
/// Everything else: revalidate on every use, nothing stale is served.
pub(crate) const CACHE_REVALIDATE: &str = "no-cache";

/// The Content-Security-Policy: everything from `self`, nothing
/// third-party. Inline scripts and styles stay allowed for the
/// shell's theme bootstrap (an inline script that applies the
/// persisted theme before first paint, so the page never flashes the
/// wrong theme); no third-party script is ever loaded.
pub(crate) const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self' 'unsafe-inline'; \
    style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; \
    connect-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'";

/// The hardening middleware (M4-2): the security headers and the
/// cache policy, defined exactly once here, applied to every
/// response of the surface - routes and fallback alike. Mounted last
/// in `app()`, so it wraps the whole router.
pub(crate) async fn harden(request: Request, next: Next) -> Response {
    let path = request.uri().path().to_string();
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(cache_control(&path)),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::{
        CACHE_IMMUTABLE, CACHE_REVALIDATE, CONTENT_SECURITY_POLICY, cache_control, content_type,
        harden,
    };
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use axum::routing::get;
    use tower::ServiceExt;

    #[tokio::test]
    async fn the_middleware_sets_every_security_and_cache_header() {
        let router = Router::new()
            .route("/", get(|| async { "ok" }))
            .layer(axum::middleware::from_fn(harden));
        let response = router
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let headers = response.headers();
        assert_eq!(
            headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff"
        );
        assert_eq!(headers.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
        assert_eq!(
            headers.get(header::REFERRER_POLICY).unwrap(),
            "strict-origin-when-cross-origin"
        );
        assert_eq!(
            headers.get(header::CONTENT_SECURITY_POLICY).unwrap(),
            CONTENT_SECURITY_POLICY
        );
        assert_eq!(
            headers.get(header::CACHE_CONTROL).unwrap(),
            CACHE_REVALIDATE
        );
    }

    #[tokio::test]
    async fn the_middleware_caches_hashed_bundles_as_immutable() {
        let router = Router::new()
            .route("/assets/app.js", get(|| async { "ok" }))
            .layer(axum::middleware::from_fn(harden));
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/assets/app.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            response.headers().get(header::CACHE_CONTROL).unwrap(),
            CACHE_IMMUTABLE
        );
    }

    #[test]
    fn the_mime_table_maps_every_served_extension() {
        assert_eq!(content_type("index.html"), "text/html; charset=utf-8");
        assert_eq!(content_type("bundle.js"), "text/javascript; charset=utf-8");
        assert_eq!(content_type("styles.css"), "text/css; charset=utf-8");
        assert_eq!(content_type("diagram.svg"), "image/svg+xml");
        assert_eq!(content_type("favicon.ico"), "image/x-icon");
        assert_eq!(content_type("data.json"), "application/json; charset=utf-8");
        assert_eq!(content_type("openapi.yaml"), "text/yaml; charset=utf-8");
        assert_eq!(content_type("robots.txt"), "text/plain; charset=utf-8");
        assert_eq!(content_type("font.woff2"), "font/woff2");
        assert_eq!(content_type("blob.bin"), "application/octet-stream");
    }

    #[test]
    fn hashed_bundles_are_immutable_and_everything_else_revalidates() {
        assert_eq!(cache_control("assets/index-C2F4E1.js"), CACHE_IMMUTABLE);
        assert_eq!(cache_control("/assets/app-9A3B.js"), CACHE_IMMUTABLE);
        assert_eq!(cache_control("index.html"), CACHE_REVALIDATE);
        assert_eq!(cache_control("/"), CACHE_REVALIDATE);
        assert_eq!(cache_control("/api/cases"), CACHE_REVALIDATE);
        assert_eq!(cache_control("logos/lisage-favicon.svg"), CACHE_REVALIDATE);
    }
}
