use axum::{
    Json, Router,
    body::Bytes,
    http::StatusCode,
    routing::{get, post},
};
use img2mesh_core::{
    BinaryMask, RuntimeCapabilities, extrude_binary_mask,
    gaussian_splat::{parse_ply_splats, validate_splat_cloud},
    geospatial::{CoordinateReferenceSystem, validate_crs},
};
use serde_json::json;
use std::net::SocketAddr;

#[derive(serde::Deserialize)]
struct ReliefRequest {
    mask: BinaryMask,
    depth: f32,
}

#[derive(serde::Deserialize)]
struct CrsRequest {
    epsg_code: Option<u32>,
    name: String,
    crs_type: img2mesh_core::geospatial::CrsType,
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

async fn validate_splat_ply(body: Bytes) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cloud = parse_ply_splats(&body).map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    let report = validate_splat_cloud(&cloud);
    Ok(Json(serde_json::json!({
        "valid": report.valid,
        "splat_count": report.splat_count,
        "errors": report.errors,
        "warnings": report.warnings,
        "bounding_box": cloud.bounding_box,
    })))
}

async fn validate_crs_endpoint(
    Json(request): Json<CrsRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let crs = CoordinateReferenceSystem {
        epsg_code: request.epsg_code,
        name: request.name,
        crs_type: request.crs_type,
        wkt: None,
        proj_string: None,
    };
    validate_crs(&crs).map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    Ok(Json(json!({ "valid": true, "name": crs.name })))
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
        .route("/api/v1/splats/validate", post(validate_splat_ply))
        .route("/api/v1/crs/validate", post(validate_crs_endpoint))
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
