//! Reconstruction pipeline contract types.
//!
//! This module defines the typed boundary for the multi-view photogrammetry
//! pipeline: capture QA, feature extraction, SfM, dense reconstruction,
//! point cloud processing and mesh generation.

use serde::{Deserialize, Serialize};

/// Pipeline stage identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineStage {
    /// Capture QA: duplicates, blur, exposure, camera groups, overlap, GPS checks.
    CaptureQa,
    /// Feature extraction and matching.
    FeatureExtraction,
    /// Structure-from-Motion: camera poses and sparse landmarks.
    SfM,
    /// Bundle adjustment.
    BundleAdjustment,
    /// Dense MVS: depth estimation, filtering, fusion.
    DenseReconstruction,
    /// Point cloud processing: filtering, normals, LOD.
    PointCloudProcessing,
    /// Surface reconstruction: Poisson, ball pivoting, alpha shapes.
    SurfaceReconstruction,
    /// Mesh cleanup: topology, UV, texture, decimation.
    MeshCleanup,
    /// Gaussian splat initialization and optimization.
    GaussianSplat,
}

/// Pipeline stage status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum StageStatus {
    /// Stage not started.
    Pending,
    /// Stage running with progress (0.0 to 1.0).
    Running { progress: f32 },
    /// Stage completed successfully.
    Completed { duration_ms: u64 },
    /// Stage failed with error message.
    Failed { error: String },
    /// Stage cancelled.
    Cancelled,
}

/// Capture QA result for a single image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureQaResult {
    /// Image identifier.
    pub image_id: String,
    /// Duplicate detection: list of duplicate image IDs.
    pub duplicates: Vec<String>,
    /// Blur score (0.0 to 1.0, higher is sharper).
    pub blur_score: f32,
    /// Exposure score (0.0 to 1.0, 0.5 is ideal).
    pub exposure_score: f32,
    /// Camera group identifier.
    pub camera_group: Option<String>,
    /// Overlap with other images (0.0 to 1.0).
    pub overlap_score: f32,
    /// GPS validity check.
    pub gps_valid: bool,
    /// Warnings.
    pub warnings: Vec<String>,
}

/// Feature extraction result for a single image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeatureExtractionResult {
    /// Image identifier.
    pub image_id: String,
    /// Number of features extracted.
    pub feature_count: usize,
    /// Feature descriptors (simplified representation).
    pub descriptors: Vec<Vec<f32>>,
    /// Keypoint locations [x, y].
    pub keypoints: Vec<[f32; 2]>,
}

/// Feature matching result between two images.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeatureMatchResult {
    /// First image identifier.
    pub image_id_1: String,
    /// Second image identifier.
    pub image_id_2: String,
    /// Number of matches.
    pub match_count: usize,
    /// Match quality score (0.0 to 1.0).
    pub quality_score: f32,
    /// Geometrically verified matches.
    pub verified_matches: Vec<VerifiedMatch>,
}

/// A geometrically verified feature match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerifiedMatch {
    /// Keypoint in first image [x, y].
    pub keypoint_1: [f32; 2],
    /// Keypoint in second image [x, y].
    pub keypoint_2: [f32; 2],
    /// Reprojection error.
    pub reprojection_error: f32,
}

/// Camera pose from SfM.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraPose {
    /// Image identifier.
    pub image_id: String,
    /// Rotation matrix (3x3, row-major).
    pub rotation: Vec<f64>,
    /// Translation vector [x, y, z].
    pub translation: [f64; 3],
    /// Focal length.
    pub focal_length: f64,
    /// Principal point [x, y].
    pub principal_point: [f64; 2],
    /// Reprojection error.
    pub reprojection_error: f32,
}

/// Sparse landmark from SfM.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SparseLandmark {
    /// Landmark identifier.
    pub landmark_id: String,
    /// 3D position [x, y, z].
    pub position: [f64; 3],
    /// Observations: list of (image_id, keypoint_index).
    pub observations: Vec<(String, usize)>,
    /// Reprojection error.
    pub reprojection_error: f32,
}

/// SfM result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SfMResult {
    /// Registered images.
    pub cameras: Vec<CameraPose>,
    /// Sparse landmarks.
    pub landmarks: Vec<SparseLandmark>,
    /// Total reprojection error.
    pub total_reprojection_error: f32,
    /// Number of registered images.
    pub registered_image_count: usize,
    /// Number of unregistered images.
    pub unregistered_image_count: usize,
    /// Component connectivity (which images form connected components).
    pub components: Vec<Vec<String>>,
}

/// Dense depth map for a single image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepthMap {
    /// Image identifier.
    pub image_id: String,
    /// Depth values (row-major, width × height).
    pub depth: Vec<f32>,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// Confidence map (0.0 to 1.0).
    pub confidence: Vec<f32>,
}

/// Dense point cloud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DensePointCloud {
    /// Point positions [x, y, z].
    pub positions: Vec<[f64; 3]>,
    /// Point colors [r, g, b] (0.0 to 1.0).
    pub colors: Vec<[f32; 3]>,
    /// Point normals [nx, ny, nz].
    pub normals: Vec<[f32; 3]>,
    /// Point confidence (0.0 to 1.0).
    pub confidence: Vec<f32>,
    /// Coordinate frame.
    pub coordinate_frame: String,
}

/// Surface reconstruction method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceReconstructionMethod {
    /// Poisson surface reconstruction.
    Poisson,
    /// Ball pivoting.
    BallPivoting,
    /// Alpha shapes.
    AlphaShapes,
}

/// Mesh generation result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshGenerationResult {
    /// Mesh vertices [x, y, z].
    pub vertices: Vec<[f64; 3]>,
    /// Mesh triangles (vertex indices).
    pub triangles: Vec<[u32; 3]>,
    /// Vertex normals [nx, ny, nz].
    pub normals: Vec<[f32; 3]>,
    /// UV coordinates [u, v].
    pub uvs: Vec<[f32; 2]>,
    /// Method used.
    pub method: SurfaceReconstructionMethod,
    /// Quality metrics.
    pub quality: MeshQualityMetrics,
}

/// Mesh quality metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshQualityMetrics {
    /// Vertex count.
    pub vertex_count: usize,
    /// Triangle count.
    pub triangle_count: usize,
    /// Watertight (closed manifold).
    pub watertight: bool,
    /// Genus (number of holes).
    pub genus: u32,
    /// Average edge length.
    pub average_edge_length: f32,
    /// Bounding box [min_x, min_y, min_z, max_x, max_y, max_z].
    pub bounding_box: [f64; 6],
}

/// Pipeline settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PipelineSettings {
    /// Capture QA settings.
    pub capture_qa: CaptureQaSettings,
    /// Feature extraction settings.
    pub feature_extraction: FeatureExtractionSettings,
    /// SfM settings.
    pub sfm: SfMSettings,
    /// Dense reconstruction settings.
    pub dense_reconstruction: DenseReconstructionSettings,
    /// Surface reconstruction settings.
    pub surface_reconstruction: SurfaceReconstructionSettings,
}


/// Capture QA settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureQaSettings {
    /// Blur threshold (0.0 to 1.0).
    pub blur_threshold: f32,
    /// Exposure threshold (0.0 to 1.0).
    pub exposure_threshold: f32,
    /// Minimum overlap (0.0 to 1.0).
    pub min_overlap: f32,
    /// Detect duplicates.
    pub detect_duplicates: bool,
}

impl Default for CaptureQaSettings {
    fn default() -> Self {
        Self {
            blur_threshold: 0.3,
            exposure_threshold: 0.2,
            min_overlap: 0.6,
            detect_duplicates: true,
        }
    }
}

/// Feature extraction settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeatureExtractionSettings {
    /// Maximum features per image.
    pub max_features: usize,
    /// Feature detector: "sift", "orb", "akaze".
    pub detector: String,
    /// Matching strategy: "exhaustive", "sequential", "vocabulary".
    pub matching_strategy: String,
}

impl Default for FeatureExtractionSettings {
    fn default() -> Self {
        Self {
            max_features: 2000,
            detector: "sift".to_string(),
            matching_strategy: "exhaustive".to_string(),
        }
    }
}

/// SfM settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SfMSettings {
    /// Maximum iterations for bundle adjustment.
    pub max_iterations: usize,
    /// Reprojection error threshold.
    pub reprojection_threshold: f32,
    /// Use GPS priors.
    pub use_gps_priors: bool,
    /// Camera model: "pinhole", "fisheye", "full".
    pub camera_model: String,
}

impl Default for SfMSettings {
    fn default() -> Self {
        Self {
            max_iterations: 100,
            reprojection_threshold: 2.0,
            use_gps_priors: false,
            camera_model: "pinhole".to_string(),
        }
    }
}

/// Dense reconstruction settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DenseReconstructionSettings {
    /// Depth estimation method: "mvs", "learning".
    pub depth_method: String,
    /// Depth filtering threshold.
    pub depth_filter_threshold: f32,
    /// Fusion method: "voxel", "ball_pivoting".
    pub fusion_method: String,
    /// Voxel size for fusion.
    pub voxel_size: f32,
}

impl Default for DenseReconstructionSettings {
    fn default() -> Self {
        Self {
            depth_method: "mvs".to_string(),
            depth_filter_threshold: 0.5,
            fusion_method: "voxel".to_string(),
            voxel_size: 0.01,
        }
    }
}

/// Surface reconstruction settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurfaceReconstructionSettings {
    /// Method: "poisson", "ball_pivoting", "alpha_shapes".
    pub method: SurfaceReconstructionMethod,
    /// Depth (for Poisson).
    pub depth: u32,
    /// Scale (for Poisson).
    pub scale: f32,
    /// Alpha (for alpha shapes).
    pub alpha: f32,
}

impl Default for SurfaceReconstructionSettings {
    fn default() -> Self {
        Self {
            method: SurfaceReconstructionMethod::Poisson,
            depth: 8,
            scale: 1.0,
            alpha: 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pipeline_settings_default() {
        let settings = PipelineSettings::default();
        assert_eq!(settings.capture_qa.blur_threshold, 0.3);
        assert_eq!(settings.feature_extraction.max_features, 2000);
        assert_eq!(settings.sfm.max_iterations, 100);
    }

    #[test]
    fn test_capture_qa_result_serialization() {
        let result = CaptureQaResult {
            image_id: "img-1".to_string(),
            duplicates: vec!["img-2".to_string()],
            blur_score: 0.8,
            exposure_score: 0.5,
            camera_group: Some("camera-1".to_string()),
            overlap_score: 0.7,
            gps_valid: true,
            warnings: vec!["Low overlap".to_string()],
        };
        let json = serde_json::to_string(&result).unwrap();
        let deserialized: CaptureQaResult = serde_json::from_str(&json).unwrap();
        assert_eq!(result, deserialized);
    }

    #[test]
    fn test_sfm_result_serialization() {
        let result = SfMResult {
            cameras: vec![CameraPose {
                image_id: "img-1".to_string(),
                rotation: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                translation: [0.0, 0.0, 5.0],
                focal_length: 50.0,
                principal_point: [320.0, 240.0],
                reprojection_error: 0.5,
            }],
            landmarks: vec![],
            total_reprojection_error: 0.5,
            registered_image_count: 1,
            unregistered_image_count: 0,
            components: vec![vec!["img-1".to_string()]],
        };
        let json = serde_json::to_string(&result).unwrap();
        let deserialized: SfMResult = serde_json::from_str(&json).unwrap();
        assert_eq!(result, deserialized);
    }

    #[test]
    fn test_mesh_generation_result_serialization() {
        let result = MeshGenerationResult {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
            normals: vec![[0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            method: SurfaceReconstructionMethod::Poisson,
            quality: MeshQualityMetrics {
                vertex_count: 3,
                triangle_count: 1,
                watertight: false,
                genus: 0,
                average_edge_length: 1.0,
                bounding_box: [0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
            },
        };
        let json = serde_json::to_string(&result).unwrap();
        let deserialized: MeshGenerationResult = serde_json::from_str(&json).unwrap();
        assert_eq!(result, deserialized);
    }
}
