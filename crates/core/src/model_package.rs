//! AI model package and runtime contract types.
//!
//! This module defines the typed boundary for model discovery, validation,
//! download, execution and provenance recording across browser, native and
//! remote execution backends.

use serde::{Deserialize, Serialize};

/// Model family identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelFamily {
    /// Stable family ID (e.g., "triposr", "tripsG", "trellis2").
    pub id: String,
    /// Display name.
    pub display_name: String,
    /// Upstream repository URL.
    pub upstream_repository: String,
    /// Upstream revision (commit hash or tag).
    pub upstream_revision: String,
    /// Task type (e.g., "single-image-to-3d", "text-to-3d").
    pub task: String,
}

/// Model package manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelPackageManifest {
    /// Schema version.
    pub schema_version: u32,
    /// Model ID (unique identifier).
    pub model_id: String,
    /// Model family.
    pub family: ModelFamily,
    /// Model version.
    pub version: String,
    /// Package files.
    pub files: Vec<ModelPackageFile>,
    /// Resolved architecture configuration.
    pub architecture: serde_json::Value,
    /// Preprocessing configuration.
    pub preprocessing: serde_json::Value,
    /// Supported devices/providers.
    pub supported_providers: Vec<InferenceProvider>,
    /// Required runtime/operator set.
    pub required_operators: Vec<String>,
    /// License records.
    pub licenses: Vec<LicenseRecord>,
    /// Source URLs and attribution.
    pub attribution: Attribution,
    /// Quality/performance baseline references.
    pub baselines: Vec<BaselineReference>,
}

/// Model package file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelPackageFile {
    /// Relative path within package.
    pub path: String,
    /// Byte length.
    pub byte_length: u64,
    /// SHA-256 hash.
    pub sha256: String,
    /// Role (e.g., "weights", "decoder", "config").
    pub role: String,
    /// Optional tensor inventory.
    pub tensor_inventory: Option<serde_json::Value>,
}

/// Inference provider/backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InferenceProvider {
    /// Browser WebGPU.
    WebGPU,
    /// Browser WASM (CPU).
    WASM,
    /// Native CUDA.
    CUDA,
    /// Native Vulkan.
    Vulkan,
    /// Native Metal.
    Metal,
    /// Remote API.
    Remote,
}

/// License record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LicenseRecord {
    /// Asset type (code, weights, auxiliary, dataset).
    pub asset_type: String,
    /// License identifier (e.g., "MIT", "Apache-2.0").
    pub license_id: String,
    /// License URL.
    pub license_url: String,
    /// Attribution text.
    pub attribution: String,
}

/// Attribution and source information.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attribution {
    /// Source URLs.
    pub source_urls: Vec<String>,
    /// Authorship.
    pub authorship: String,
    /// Retrieval date (ISO 8601).
    pub retrieval_date: String,
}

/// Baseline reference for quality/performance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BaselineReference {
    /// Baseline ID.
    pub id: String,
    /// Description.
    pub description: String,
    /// Metrics (e.g., quality score, latency, memory).
    pub metrics: serde_json::Value,
}

/// Runtime capabilities for model execution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuntimeCapabilities {
    /// Supported providers.
    pub supported_providers: Vec<InferenceProvider>,
    /// Available device memory (bytes).
    pub device_memory_bytes: Option<u64>,
    /// Available system memory (bytes).
    pub system_memory_bytes: Option<u64>,
    /// Supported operators.
    pub supported_operators: Vec<String>,
}

/// Model execution request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelExecutionRequest {
    /// Model ID.
    pub model_id: String,
    /// Input data (e.g., image bytes, text prompt).
    pub input: serde_json::Value,
    /// Preprocessing parameters.
    pub preprocessing: serde_json::Value,
    /// Execution provider.
    pub provider: InferenceProvider,
    /// Seed for reproducibility.
    pub seed: Option<u64>,
    /// Settings (e.g., quality, resolution).
    pub settings: serde_json::Value,
}

/// Model execution result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelExecutionResult {
    /// Output data (e.g., mesh, point cloud, splats).
    pub output: serde_json::Value,
    /// Provenance record.
    pub provenance: ModelProvenance,
    /// Execution metrics.
    pub metrics: ExecutionMetrics,
}

/// Model provenance record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelProvenance {
    /// Source image ID/hash.
    pub source_image_id: Option<String>,
    /// Model ID and version.
    pub model_id: String,
    pub model_version: String,
    /// Weights hash.
    pub weights_hash: String,
    /// License record.
    pub license: LicenseRecord,
    /// Runtime/backend/precision.
    pub provider: InferenceProvider,
    pub precision: String,
    /// Hardware capability.
    pub hardware: serde_json::Value,
    /// Preprocessing/mask information.
    pub preprocessing: serde_json::Value,
    /// User constraints (category, prompt, symmetry, dimensions).
    pub user_constraints: serde_json::Value,
    /// Settings/seed.
    pub settings: serde_json::Value,
    pub seed: Option<u64>,
    /// Timestamp (ISO 8601).
    pub timestamp: String,
    /// App version.
    pub app_version: String,
}

/// Execution metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionMetrics {
    /// Inference time (milliseconds).
    pub inference_time_ms: u64,
    /// Peak device memory (bytes).
    pub peak_device_memory_bytes: Option<u64>,
    /// Peak system memory (bytes).
    pub peak_system_memory_bytes: Option<u64>,
    /// Output quality score (if available).
    pub quality_score: Option<f32>,
}

/// Preprocessing contract for a model family.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreprocessingContract {
    /// Family ID.
    pub family_id: String,
    /// Input dimensions (width, height).
    pub input_dimensions: (u32, u32),
    /// Color space (e.g., "RGB", "RGBA").
    pub color_space: String,
    /// Orientation (e.g., "upright", "exif-corrected").
    pub orientation: String,
    /// Preprocessing steps.
    pub steps: Vec<PreprocessingStep>,
}

/// Preprocessing step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreprocessingStep {
    /// Step name (e.g., "resize", "normalize", "crop").
    pub name: String,
    /// Step parameters.
    pub parameters: serde_json::Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_model_package_manifest_serialization() {
        let manifest = ModelPackageManifest {
            schema_version: 1,
            model_id: "triposr-int8".to_string(),
            family: ModelFamily {
                id: "triposr".to_string(),
                display_name: "TripoSR".to_string(),
                upstream_repository: "https://github.com/VAST-AI-Research/TripoSR".to_string(),
                upstream_revision: "abc123".to_string(),
                task: "single-image-to-3d".to_string(),
            },
            version: "1.0.0".to_string(),
            files: vec![],
            architecture: serde_json::json!({}),
            preprocessing: serde_json::json!({}),
            supported_providers: vec![InferenceProvider::WebGPU],
            required_operators: vec![],
            licenses: vec![],
            attribution: Attribution {
                source_urls: vec![],
                authorship: "VAST AI Research".to_string(),
                retrieval_date: "2026-12-28".to_string(),
            },
            baselines: vec![],
        };

        let json = serde_json::to_string(&manifest).unwrap();
        let deserialized: ModelPackageManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(manifest, deserialized);
    }

    #[test]
    fn test_inference_provider_serialization() {
        let provider = InferenceProvider::WebGPU;
        let json = serde_json::to_string(&provider).unwrap();
        assert_eq!(json, "\"webgpu\"");
    }
}
