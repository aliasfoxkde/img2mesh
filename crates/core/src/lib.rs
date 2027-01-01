//! Target-neutral contracts shared by the browser, CLI, API and MCP interfaces.
//!
//! This crate deliberately contains no UI, filesystem, HTTP, GPU or model-runtime
//! dependencies. Processing engines will be added behind these stable contracts.

pub mod artifact_io;
pub mod capture_qa;
pub mod decimation;
pub mod dense_reconstruction;
pub mod gaussian_splat;
pub mod geospatial;
pub mod image_decode;
pub mod inference_eval;
pub mod jobs;
pub mod las;
pub mod mesh_generation;
pub mod model_package;
pub mod model_registry;
pub mod preprocessing;
pub mod project;
pub mod reconstruction;
pub mod relief;
pub mod runtime_adapter;
pub mod segmentation;
pub mod sfm;
pub mod sfm_geometry;
pub mod triangulation;
pub mod viewer;

pub use project::{
    ArchiveFile, ProjectArchive, ProjectArchiveError, build_project_archive, content_hash,
    manifest_from_json, manifest_to_json, read_project_archive,
};
pub use relief::{
    BinaryMask, ReliefError, TriangleMesh, extrude_binary_mask, validate_relief_inputs,
};

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use thiserror::Error;

pub const PROJECT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Mesh,
    PointCloud,
    GaussianSplat,
}

impl ArtifactKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mesh => "mesh",
            Self::PointCloud => "point_cloud",
            Self::GaussianSplat => "gaussian_splat",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeometryOrigin {
    Imported,
    MultiViewObserved,
    SingleImageInferred,
    Generated,
    ManuallyEdited,
    Derived,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureAsset {
    pub id: String,
    pub file_name: String,
    pub media_type: String,
    pub size_bytes: u64,
    /// Optional content hash. The value is algorithm-qualified (for example sha256:<hex>).
    pub content_hash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtifactRecord {
    pub id: String,
    pub name: String,
    pub kind: ArtifactKind,
    pub format: String,
    pub relative_path: String,
    pub origin: GeometryOrigin,
    /// IDs of source captures or upstream artifacts.
    pub source_refs: Vec<String>,
    pub producer: Option<String>,
    /// Optional typed metadata for the artifact's representation.
    #[serde(default)]
    pub details: Option<ArtifactDetails>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshDetails {
    pub vertex_count: u64,
    pub triangle_count: u64,
    pub has_vertex_normals: bool,
    pub has_uvs: bool,
    pub material_count: u32,
    pub texture_count: u32,
    pub is_watertight: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointCloudDetails {
    pub point_count: u64,
    pub has_rgb: bool,
    pub has_normals: bool,
    pub has_intensity: bool,
    pub has_classification: bool,
    pub crs: Option<String>,
    pub vertical_datum: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GaussianSplatDetails {
    pub splat_count: u64,
    pub spherical_harmonics_degree: Option<u8>,
    pub has_anisotropic_scale: bool,
    pub has_rotation: bool,
    pub encoding: String,
    pub compression: Option<String>,
}

/// Representation-specific metadata. These variants deliberately remain distinct:
/// a point cloud is not a mesh, and Gaussian splats are not ordinary points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "properties", rename_all = "snake_case")]
pub enum ArtifactDetails {
    Mesh(MeshDetails),
    PointCloud(PointCloudDetails),
    GaussianSplat(GaussianSplatDetails),
}

impl ArtifactDetails {
    pub const fn kind(&self) -> ArtifactKind {
        match self {
            Self::Mesh(_) => ArtifactKind::Mesh,
            Self::PointCloud(_) => ArtifactKind::PointCloud,
            Self::GaussianSplat(_) => ArtifactKind::GaussianSplat,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinateFrame {
    /// Human-readable identifier, such as project-local, ENU, ECEF or an EPSG code.
    pub id: String,
    pub handedness: String,
    pub up_axis: String,
    pub linear_unit: String,
    pub crs: Option<String>,
    pub vertical_datum: Option<String>,
}

impl Default for CoordinateFrame {
    fn default() -> Self {
        Self {
            id: "project-local".into(),
            handedness: "right".into(),
            up_axis: "Z".into(),
            linear_unit: "meter".into(),
            crs: None,
            vertical_datum: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub schema_version: u32,
    pub project_id: String,
    pub name: String,
    pub created_at: String,
    pub coordinate_frame: CoordinateFrame,
    pub captures: Vec<CaptureAsset>,
    pub artifacts: Vec<ArtifactRecord>,
}

impl ProjectManifest {
    pub fn new(
        project_id: impl Into<String>,
        name: impl Into<String>,
        created_at: impl Into<String>,
    ) -> Self {
        Self {
            schema_version: PROJECT_SCHEMA_VERSION,
            project_id: project_id.into(),
            name: name.into(),
            created_at: created_at.into(),
            coordinate_frame: CoordinateFrame::default(),
            captures: Vec::new(),
            artifacts: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<(), ProjectValidationError> {
        if self.schema_version != PROJECT_SCHEMA_VERSION {
            return Err(ProjectValidationError::UnsupportedSchema(
                self.schema_version,
            ));
        }
        if self.project_id.trim().is_empty() {
            return Err(ProjectValidationError::EmptyProjectId);
        }
        if self.name.trim().is_empty() {
            return Err(ProjectValidationError::EmptyProjectName);
        }
        if self.created_at.trim().is_empty() {
            return Err(ProjectValidationError::MissingCreatedAt);
        }

        let mut ids = HashSet::new();
        for capture in &self.captures {
            if capture.id.trim().is_empty() || !ids.insert(capture.id.as_str()) {
                return Err(ProjectValidationError::InvalidOrDuplicateAssetId(
                    capture.id.clone(),
                ));
            }
            // Capture IDs and file names become path segments under captures/;
            // reject traversal and platform-specific separators before any
            // filesystem adapter joins them.
            if !is_safe_path_segment(&capture.id) {
                return Err(ProjectValidationError::UnsafeCapturePath(
                    capture.id.clone(),
                ));
            }
            if capture.file_name.trim().is_empty() || !is_safe_path_segment(&capture.file_name) {
                return Err(ProjectValidationError::UnsafeCapturePath(
                    capture.file_name.clone(),
                ));
            }
        }

        for artifact in &self.artifacts {
            if artifact.id.trim().is_empty() || !ids.insert(artifact.id.as_str()) {
                return Err(ProjectValidationError::InvalidOrDuplicateAssetId(
                    artifact.id.clone(),
                ));
            }
            if let Some(details) = &artifact.details
                && details.kind() != artifact.kind
            {
                return Err(ProjectValidationError::ArtifactDetailsKindMismatch {
                    artifact_id: artifact.id.clone(),
                    artifact_kind: artifact.kind,
                    details_kind: details.kind(),
                });
            }
            let path = artifact.relative_path.as_str();
            if path.trim().is_empty() {
                return Err(ProjectValidationError::EmptyArtifactPath(
                    artifact.id.clone(),
                ));
            }
            // Project archive paths are normalized to forward-slash relative paths.
            // Reject platform-specific roots, drive prefixes, traversal and control chars
            // before any later filesystem adapter resolves the path.
            if !is_safe_relative_path(path) {
                return Err(ProjectValidationError::UnsafeArtifactPath(path.to_string()));
            }
            for source in &artifact.source_refs {
                if source == &artifact.id
                    || (!self.captures.iter().any(|capture| capture.id == *source)
                        && !self
                            .artifacts
                            .iter()
                            .any(|candidate| candidate.id == *source))
                {
                    return Err(ProjectValidationError::UnknownSourceReference {
                        artifact_id: artifact.id.clone(),
                        source_id: source.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeCapabilities {
    pub project_schema_versions: Vec<u32>,
    /// Artifact families represented by the project schema; this does not imply
    /// that reconstruction or rendering engines are implemented in this build.
    pub output_kinds: Vec<ArtifactKind>,
    pub implemented_operations: Vec<String>,
    pub planned_operations: Vec<String>,
}

impl RuntimeCapabilities {
    pub fn current() -> Self {
        Self {
            project_schema_versions: vec![PROJECT_SCHEMA_VERSION],
            output_kinds: vec![
                ArtifactKind::Mesh,
                ArtifactKind::PointCloud,
                ArtifactKind::GaussianSplat,
            ],
            implemented_operations: vec![
                "project_manifest_validation".into(),
                "runtime_capability_discovery".into(),
            ],
            planned_operations: vec![
                "capture_metadata_extraction".into(),
                "sparse_reconstruction".into(),
                "dense_reconstruction".into(),
                "surface_reconstruction".into(),
                "gaussian_splat_optimization".into(),
                "single_image_to_3d".into(),
                "geospatial_adjustment".into(),
            ],
        }
    }
}

/// A single path segment (no separators, no traversal, no control characters).
fn is_safe_path_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && !segment.contains('/')
        && !segment.contains('\\')
        && !segment.contains(':')
        && !segment.chars().any(char::is_control)
}

/// A forward-slash relative path whose every segment is safe.
fn is_safe_relative_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && !path.chars().any(char::is_control)
        && path.split('/').all(is_safe_path_segment)
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProjectValidationError {
    #[error("unsupported project schema version: {0}")]
    UnsupportedSchema(u32),
    #[error("project ID must not be empty")]
    EmptyProjectId,
    #[error("project name must not be empty")]
    EmptyProjectName,
    #[error("created_at must not be empty")]
    MissingCreatedAt,
    #[error("asset ID is empty or duplicated: {0}")]
    InvalidOrDuplicateAssetId(String),
    #[error("artifact path must not be empty (artifact {0})")]
    EmptyArtifactPath(String),
    #[error("artifact path is unsafe: {0}")]
    UnsafeArtifactPath(String),
    #[error("capture ID or file name is unsafe: {0}")]
    UnsafeCapturePath(String),
    #[error(
        "artifact {artifact_id} declares kind {artifact_kind:?} but its details are for {details_kind:?}"
    )]
    ArtifactDetailsKindMismatch {
        artifact_id: String,
        artifact_kind: ArtifactKind,
        details_kind: ArtifactKind,
    },
    #[error("artifact {artifact_id} references unknown source {source_id}")]
    UnknownSourceReference {
        artifact_id: String,
        source_id: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_manifest_is_valid() {
        let manifest = ProjectManifest::new("project-1", "Test project", "unix:1");
        assert_eq!(manifest.validate(), Ok(()));
    }

    #[test]
    fn rejects_path_traversal() {
        let mut manifest = ProjectManifest::new("project-1", "Test project", "unix:1");
        manifest.artifacts.push(ArtifactRecord {
            id: "artifact-1".into(),
            name: "unsafe".into(),
            kind: ArtifactKind::Mesh,
            format: "glb".into(),
            relative_path: "../outside.glb".into(),
            origin: GeometryOrigin::Imported,
            source_refs: vec![],
            producer: None,
            details: None,
        });
        assert_eq!(
            manifest.validate(),
            Err(ProjectValidationError::UnsafeArtifactPath(
                "../outside.glb".into()
            ))
        );
    }

    #[test]
    fn rejects_representation_details_for_the_wrong_artifact_kind() {
        let mut manifest = ProjectManifest::new("project-1", "Test project", "unix:1");
        manifest.artifacts.push(ArtifactRecord {
            id: "artifact-1".into(),
            name: "mismatched".into(),
            kind: ArtifactKind::PointCloud,
            format: "ply".into(),
            relative_path: "artifacts/cloud.ply".into(),
            origin: GeometryOrigin::Imported,
            source_refs: vec![],
            producer: None,
            details: Some(ArtifactDetails::Mesh(MeshDetails {
                vertex_count: 8,
                triangle_count: 12,
                has_vertex_normals: true,
                has_uvs: false,
                material_count: 0,
                texture_count: 0,
                is_watertight: Some(true),
            })),
        });
        assert!(matches!(
            manifest.validate(),
            Err(ProjectValidationError::ArtifactDetailsKindMismatch { .. })
        ));
    }

    #[test]
    fn accepts_matching_gaussian_splat_details() {
        let mut manifest = ProjectManifest::new("project-1", "Test project", "unix:1");
        manifest.artifacts.push(ArtifactRecord {
            id: "artifact-1".into(),
            name: "scene".into(),
            kind: ArtifactKind::GaussianSplat,
            format: "sog".into(),
            relative_path: "artifacts/scene.sog".into(),
            origin: GeometryOrigin::SingleImageInferred,
            source_refs: vec![],
            producer: Some("example-model@sha256:abc".into()),
            details: Some(ArtifactDetails::GaussianSplat(GaussianSplatDetails {
                splat_count: 1200,
                spherical_harmonics_degree: Some(3),
                has_anisotropic_scale: true,
                has_rotation: true,
                encoding: "sog".into(),
                compression: Some("quantized".into()),
            })),
        });
        assert_eq!(manifest.validate(), Ok(()));
    }

    #[test]
    fn rejects_windows_style_paths() {
        let mut manifest = ProjectManifest::new("project-1", "Test project", "unix:1");
        manifest.artifacts.push(ArtifactRecord {
            id: "artifact-1".into(),
            name: "unsafe".into(),
            kind: ArtifactKind::Mesh,
            format: "glb".into(),
            relative_path: "..\\outside.glb".into(),
            origin: GeometryOrigin::Imported,
            source_refs: vec![],
            producer: None,
            details: None,
        });
        assert!(matches!(
            manifest.validate(),
            Err(ProjectValidationError::UnsafeArtifactPath(_))
        ));
    }

    #[test]
    fn rejects_capture_file_name_traversal() {
        let mut manifest = ProjectManifest::new("project-1", "Test project", "unix:1");
        manifest.captures.push(CaptureAsset {
            id: "capture-1".into(),
            file_name: "../../../etc/passwd".into(),
            media_type: "image/jpeg".into(),
            size_bytes: 100,
            content_hash: None,
        });
        assert_eq!(
            manifest.validate(),
            Err(ProjectValidationError::UnsafeCapturePath(
                "../../../etc/passwd".into()
            ))
        );
    }

    #[test]
    fn rejects_capture_id_traversal() {
        let mut manifest = ProjectManifest::new("project-1", "Test project", "unix:1");
        manifest.captures.push(CaptureAsset {
            id: "../escape".into(),
            file_name: "photo.jpg".into(),
            media_type: "image/jpeg".into(),
            size_bytes: 100,
            content_hash: None,
        });
        assert!(matches!(
            manifest.validate(),
            Err(ProjectValidationError::UnsafeCapturePath(_))
        ));
    }

    #[test]
    fn rejects_empty_capture_file_name() {
        let mut manifest = ProjectManifest::new("project-1", "Test project", "unix:1");
        manifest.captures.push(CaptureAsset {
            id: "capture-1".into(),
            file_name: "  ".into(),
            media_type: "image/jpeg".into(),
            size_bytes: 100,
            content_hash: None,
        });
        assert!(matches!(
            manifest.validate(),
            Err(ProjectValidationError::UnsafeCapturePath(_))
        ));
    }

    #[test]
    fn accepts_valid_capture_paths() {
        let mut manifest = ProjectManifest::new("project-1", "Test project", "unix:1");
        manifest.captures.push(CaptureAsset {
            id: "capture-1".into(),
            file_name: "photo.jpg".into(),
            media_type: "image/jpeg".into(),
            size_bytes: 100,
            content_hash: None,
        });
        assert_eq!(manifest.validate(), Ok(()));
    }
}
