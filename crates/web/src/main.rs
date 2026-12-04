//! lisage-web server entry point: bind loopback (M1-10 keeps the service
//! loopback-only; proxy, TLS and DNS stay with the human).

use lisage_web::app;

#[tokio::main]
async fn main() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080")
        .await
        .expect("bind loopback");
    axum::serve(listener, app()).await.expect("serve");
}
