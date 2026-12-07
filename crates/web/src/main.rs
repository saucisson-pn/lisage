//! lisage-web server entry point: bind loopback (M1-10 keeps the service
//! loopback-only; proxy, TLS and DNS stay with the human).

use lisage_web::app;

#[tokio::main]
async fn main() {
    // Loopback-only by contract (M1-10); the reverse proxy, TLS and DNS stay
    // with the human. The compose file maps this to 127.0.0.1:8095 on the host.
    let addr = std::env::var("LISAGE_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|error| panic!("bind {addr}: {error}"));
    axum::serve(listener, app()).await.expect("serve");
}
