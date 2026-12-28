use img2mesh_core::{ProjectManifest, RuntimeCapabilities};
use rmcp::{
    handler::server::wrapper::Parameters,
    schemars, tool, tool_router, ServiceExt,
    transport::stdio,
};

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct ValidateManifestArgs {
    /// Complete JSON contents of a project manifest.
    manifest_json: String,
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
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let service = Img2MeshMcp.serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
