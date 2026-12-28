use axum::{
    Json, Router,
    http::StatusCode,
    routing::{get, post},
};
use img2mesh_core::{BinaryMask, RuntimeCapabilities, extrude_binary_mask};
use serde_json::json;
use std::net::SocketAddr;

#[derive(serde::Deserialize)]
struct ReliefRequest {
    mask: BinaryMask,
    depth: f32,
}

async fn relief(
    Json(request): Json<ReliefRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mesh = extrude_binary_mask(&request.mask, request.depth)
        .map_err(|error| (StatusCode::BAD_REQUEST, error.to_string()))?;
    Ok(Json(serde_json::json!({
        "format": "obj",
        "vertex_count": mesh.vertices.len(),
        "triangle_count": mesh.triangles.len(),
        "content": mesh.to_obj(),
        "geometry_origin": "derived"
    })))
}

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
        .route("/api/v1/relief", post(relief))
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
