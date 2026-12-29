use img2mesh_core::{
    BinaryMask, ProjectManifest, RuntimeCapabilities, extrude_binary_mask,
    geospatial::{CoordinateReferenceSystem, validate_crs},
};
use rmcp::{
    ServiceExt, handler::server::wrapper::Parameters, schemars, tool, tool_router, transport::stdio,
};

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct ValidateManifestArgs {
    /// Complete JSON contents of a project manifest.
    manifest_json: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct ValidateCrsArgs {
    /// CRS name (e.g., "WGS 84").
    name: String,
    /// EPSG code (e.g., 4326); optional.
    epsg_code: Option<u32>,
    /// CRS type: "geographic", "projected" or "local".
    crs_type: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct ExtrudeMaskArgs {
    /// Silhouette width in pixels.
    width: u32,
    /// Silhouette height in pixels.
    height: u32,
    /// Row-major foreground mask; true marks object pixels.
    pixels: Vec<bool>,
    /// Extrusion depth in project-local units.
    depth: f32,
}

#[derive(Clone)]
struct Img2MeshMcp;

#[tool_router(server_handler)]
impl Img2MeshMcp {
    #[tool(description = "Return implemented and planned img2mesh runtime capabilities.")]
    fn capabilities(&self) -> String {
        serde_json::to_string_pretty(&RuntimeCapabilities::current())
            .unwrap_or_else(|error| format!("capability serialization failed: {error}"))
    }

    #[tool(description = "Validate an img2mesh project manifest supplied as JSON.")]
    fn validate_project_manifest(
        &self,
        Parameters(args): Parameters<ValidateManifestArgs>,
    ) -> String {
        match serde_json::from_str::<ProjectManifest>(&args.manifest_json) {
            Ok(project) => match project.validate() {
                Ok(()) => format!("Valid project manifest: {}", project.name),
                Err(error) => format!("Manifest validation failed: {error}"),
            },
            Err(error) => format!("Manifest JSON is invalid: {error}"),
        }
    }
    #[tool(
        description = "Validate a coordinate reference system definition (name, optional EPSG code, type) and report errors."
    )]
    fn validate_crs(&self, Parameters(args): Parameters<ValidateCrsArgs>) -> String {
        let crs_type = match args.crs_type.as_str() {
            "geographic" => img2mesh_core::geospatial::CrsType::Geographic,
            "projected" => img2mesh_core::geospatial::CrsType::Projected,
            "local" => img2mesh_core::geospatial::CrsType::Local,
            other => {
                return format!(
                    "Unknown CRS type '{other}' (expected geographic, projected or local)"
                );
            }
        };
        let crs = CoordinateReferenceSystem {
            epsg_code: args.epsg_code,
            name: args.name.clone(),
            crs_type,
            wkt: None,
            proj_string: None,
        };
        match validate_crs(&crs) {
            Ok(()) => format!("CRS '{}' is valid", args.name),
            Err(error) => format!("CRS validation failed: {error}"),
        }
    }

    #[tool(
        description = "Extrude a user-confirmed binary silhouette into a deterministic 2.5D OBJ mesh. This does not infer hidden surfaces."
    )]
    fn extrude_mask(&self, Parameters(args): Parameters<ExtrudeMaskArgs>) -> String {
        let mask = BinaryMask {
            width: args.width,
            height: args.height,
            pixels: args.pixels,
        };
        match extrude_binary_mask(&mask, args.depth) {
            Ok(mesh) => mesh.to_obj(),
            Err(error) => format!("Relief generation failed: {error}"),
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let service = Img2MeshMcp.serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
