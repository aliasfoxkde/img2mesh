use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use img2mesh_core::{BinaryMask, ProjectManifest, RuntimeCapabilities, extrude_binary_mask};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Parser)]
#[command(
    name = "img2mesh",
    version,
    about = "Browser-first 3D reconstruction toolkit"
)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Print the capabilities exposed by this build.
    Capabilities,
    /// Create a new project manifest.
    Init {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "project.img2mesh.json")]
        output: PathBuf,
    },
    /// Validate a project manifest.
    Validate {
        #[arg(value_name = "MANIFEST")]
        manifest: PathBuf,
    },
    /// Extrude a user-confirmed binary silhouette into a deterministic 2.5D OBJ relief.
    Relief {
        /// JSON file containing width, height and row-major boolean pixels.
        #[arg(long)]
        mask: PathBuf,
        /// Extrusion depth in project-local units.
        #[arg(long, default_value_t = 0.1)]
        depth: f32,
        /// Output Wavefront OBJ path.
        #[arg(long, default_value = "relief.obj")]
        output: PathBuf,
    },
}

fn main() -> Result<()> {
    match Args::parse().command {
        Command::Capabilities => {
            println!(
                "{}",
                serde_json::to_string_pretty(&RuntimeCapabilities::current())?
            );
        }
        Command::Init { name, output } => {
            let epoch = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            let manifest =
                ProjectManifest::new(format!("project-{epoch}"), name, format!("unix:{epoch}"));
            manifest
                .validate()
                .context("new project manifest failed validation")?;
            fs::write(&output, serde_json::to_vec_pretty(&manifest)?)
                .with_context(|| format!("could not write {}", output.display()))?;
            println!("Created {}", output.display());
        }
        Command::Validate { manifest } => {
            let contents = fs::read_to_string(&manifest)
                .with_context(|| format!("could not read {}", manifest.display()))?;
            let project: ProjectManifest = serde_json::from_str(&contents)
                .with_context(|| format!("invalid JSON in {}", manifest.display()))?;
            project
                .validate()
                .context("project manifest validation failed")?;
            println!("Valid img2mesh project: {}", project.name);
        }
        Command::Relief {
            mask,
            depth,
            output,
        } => {
            let contents = fs::read_to_string(&mask)
                .with_context(|| format!("could not read {}", mask.display()))?;
            let binary_mask: BinaryMask = serde_json::from_str(&contents)
                .with_context(|| format!("invalid mask JSON in {}", mask.display()))?;
            let mesh = extrude_binary_mask(&binary_mask, depth)
                .context("could not extrude binary mask")?;
            fs::write(&output, mesh.to_obj())
                .with_context(|| format!("could not write {}", output.display()))?;
            println!(
                "Wrote {} vertices and {} triangles to {}",
                mesh.vertices.len(),
                mesh.triangles.len(),
                output.display()
            );
        }
    }
    Ok(())
}
