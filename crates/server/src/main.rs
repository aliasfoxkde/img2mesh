use axum::{Json, Router, routing::get};
use img2mesh_core::RuntimeCapabilities;
use serde_json::json;
use std::net::SocketAddr;

async fn health() -> &'static str {
    "ok"
}

async fn capabilities() -> Json<RuntimeCapabilities> {
    Json(RuntimeCapabilities::current())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let app = Router::new()
        .route("/health", get(health))
        .route("/api/v1/capabilities", get(capabilities))
        .route(
            "/",
            get(|| async { Json(json!({"service": "img2mesh", "status": "ready"})) }),
        );

    // Loopback-only by default. LAN/public exposure requires an explicit future option
    // with authentication and an origin policy.
    let address = SocketAddr::from(([127, 0, 0, 1], 8787));
    let listener = tokio::net::TcpListener::bind(address).await?;
    println!("img2mesh API listening on http://{address}");
    axum::serve(listener, app).await?;
    Ok(())
}
