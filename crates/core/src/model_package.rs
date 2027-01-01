//! AI model package and runtime contract types.
//!
//! This module defines the typed boundary for model discovery, validation,
//! download, execution and provenance recording across browser, native and
//! remote execution backends.
//!
//! Package inspection follows the architecture contract: reject traversal
//! paths, mismatched hashes, unexpected files in strict mode, incomplete
//! packages and unsupported manifest versions. Inspection never executes
//! model-supplied code.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Errors produced while inspecting a model package.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelPackageError {
    /// The manifest schema version is not supported by this build.
    #[error(
        "unsupported model package schema version {0}; this build supports {SUPPORTED_MODEL_PACKAGE_SCHEMA_VERSION}"
    )]
    UnsupportedSchemaVersion(u32),
    /// A required identifier is empty.
    #[error("model package {field} is empty")]
    EmptyField { field: &'static str },
    /// A package file path is unsafe (traversal, absolute, control characters).
    #[error("unsafe package file path: {0}")]
    UnsafeEntryPath(String),
    /// Two package files declare the same relative path.
    #[error("duplicate package file path: {0}")]
    DuplicateEntryPath(String),
    /// A package file declares a zero byte length.
    #[error("package file {path} declares zero bytes")]
    EmptyFile { path: String },
    /// A package file declares an unknown role.
    #[error("package file {path} has unknown role: {role}")]
    UnknownRole { path: String, role: String },
    /// A SHA-256 value is not 64 lowercase hex characters.
    #[error("package file {path} has invalid sha256: {hash}")]
    InvalidHash { path: String, hash: String },
    /// The package declares no license records.
    #[error("model package declares no license records")]
    MissingLicenses,
    /// A license record is missing its identifier.
    #[error("license record for {asset_type} has empty license id")]
    EmptyLicenseId { asset_type: String },
    /// Attribution is missing source URLs or authorship.
    #[error("model package attribution is incomplete")]
    IncompleteAttribution,
    /// A file listed in the manifest is absent from the package.
    #[error("package file missing from package: {0}")]
    MissingFile(String),
    /// A file present in the package is not listed in the manifest (strict mode).
    #[error("unexpected package file: {0}")]
    UnexpectedFile(String),
    /// A file's byte length does not match the manifest.
    #[error("package file {path}: expected {expected} bytes, found {actual}")]
    SizeMismatch {
        path: String,
        expected: u64,
        actual: u64,
    },
    /// A file's SHA-256 does not match the manifest.
    #[error("package file {path}: hash mismatch (expected {expected}, found {actual})")]
    HashMismatch {
        path: String,
        expected: String,
        actual: String,
    },
}

/// The manifest schema version supported by this build.
pub const SUPPORTED_MODEL_PACKAGE_SCHEMA_VERSION: u32 = 1;

/// Roles a package file may declare.
pub const PACKAGE_FILE_ROLES: [&str; 5] =
    ["weights", "decoder", "config", "tokenizer", "auxiliary"];

/// Validate a package file path: relative, no traversal, no control characters.
fn validate_package_path(path: &str) -> Result<(), ModelPackageError> {
    let unsafe_path = path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
        || path.chars().any(char::is_control)
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..");
    if unsafe_path {
        return Err(ModelPackageError::UnsafeEntryPath(path.to_string()));
    }
    Ok(())
}

/// Validate a SHA-256 value: 64 lowercase hex characters.
fn validate_sha256(path: &str, hash: &str) -> Result<(), ModelPackageError> {
    let valid = hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !valid {
        return Err(ModelPackageError::InvalidHash {
            path: path.to_string(),
            hash: hash.to_string(),
        });
    }
    Ok(())
}

impl ModelPackageManifest {
    /// Validate the manifest structure and declared metadata.
    ///
    /// Checks schema version, required identifiers, file paths (no traversal,
    /// no duplicates), hash format, roles, license records and attribution.
    /// This never reads package files and never executes model-supplied code.
    pub fn validate(&self) -> Result<(), ModelPackageError> {
        if self.schema_version != SUPPORTED_MODEL_PACKAGE_SCHEMA_VERSION {
            return Err(ModelPackageError::UnsupportedSchemaVersion(
                self.schema_version,
            ));
        }
        if self.model_id.trim().is_empty() {
            return Err(ModelPackageError::EmptyField { field: "model_id" });
        }
        if self.family.id.trim().is_empty() {
            return Err(ModelPackageError::EmptyField { field: "family.id" });
        }
        if self.version.trim().is_empty() {
            return Err(ModelPackageError::EmptyField { field: "version" });
        }
        if self.files.is_empty() {
            return Err(ModelPackageError::EmptyField { field: "files" });
        }
        let mut seen = std::collections::HashSet::new();
        for file in &self.files {
            validate_package_path(&file.path)?;
            if !seen.insert(file.path.as_str()) {
                return Err(ModelPackageError::DuplicateEntryPath(file.path.clone()));
            }
            if file.byte_length == 0 {
                return Err(ModelPackageError::EmptyFile {
                    path: file.path.clone(),
                });
            }
            if !PACKAGE_FILE_ROLES.contains(&file.role.as_str()) {
                return Err(ModelPackageError::UnknownRole {
                    path: file.path.clone(),
                    role: file.role.clone(),
                });
            }
            validate_sha256(&file.path, &file.sha256)?;
        }
        if self.licenses.is_empty() {
            return Err(ModelPackageError::MissingLicenses);
        }
        for license in &self.licenses {
            if license.license_id.trim().is_empty() {
                return Err(ModelPackageError::EmptyLicenseId {
                    asset_type: license.asset_type.clone(),
                });
            }
        }
        if self.attribution.source_urls.is_empty() || self.attribution.authorship.trim().is_empty()
        {
            return Err(ModelPackageError::IncompleteAttribution);
        }
        Ok(())
    }
}

/// Verify package files against a manifest: presence, byte length and SHA-256.
///
/// `files` maps relative package paths to their bytes. In strict mode, files
/// present but not declared in the manifest are rejected. Hashes are computed
/// over the provided bytes; no model-supplied code is executed.
pub fn verify_package_files(
    manifest: &ModelPackageManifest,
    files: &std::collections::HashMap<String, Vec<u8>>,
    strict: bool,
) -> Result<(), ModelPackageError> {
    manifest.validate()?;
    for file in &manifest.files {
        let data = files
            .get(&file.path)
            .ok_or_else(|| ModelPackageError::MissingFile(file.path.clone()))?;
        if data.len() as u64 != file.byte_length {
            return Err(ModelPackageError::SizeMismatch {
                path: file.path.clone(),
                expected: file.byte_length,
                actual: data.len() as u64,
            });
        }
        let mut hasher = Sha256::new();
        hasher.update(data);
        let actual = format!("{:x}", hasher.finalize());
        if actual != file.sha256 {
            return Err(ModelPackageError::HashMismatch {
                path: file.path.clone(),
                expected: file.sha256.clone(),
                actual,
            });
        }
    }
    if strict {
        for path in files.keys() {
            if !manifest.files.iter().any(|f| &f.path == path) {
                return Err(ModelPackageError::UnexpectedFile(path.clone()));
            }
        }
    }
    Ok(())
}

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
    /// Quantization records for GGUF or other quantized variants.
    pub quantizations: Vec<QuantizationRecord>,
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

/// Where model execution takes place.
///
/// Distinguishes true in-browser execution (WebGPU/WASM inside the CSR app)
/// from local native processes and remote servers. Remote execution requires
/// explicit user consent per the product requirements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExecutionLocation {
    /// True in-browser execution inside the CSR application.
    InBrowser,
    /// Local native process on the user's machine.
    LocalNative,
    /// Remote server execution; requires explicit user consent.
    Remote,
}

impl InferenceProvider {
    /// The execution location this provider implies.
    pub fn location(self) -> ExecutionLocation {
        match self {
            InferenceProvider::WebGPU | InferenceProvider::WASM => ExecutionLocation::InBrowser,
            InferenceProvider::CUDA | InferenceProvider::Vulkan | InferenceProvider::Metal => {
                ExecutionLocation::LocalNative
            }
            InferenceProvider::Remote => ExecutionLocation::Remote,
        }
    }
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

/// Quantization record for GGUF or other quantized model variants.
///
/// Tracks the quantization method, baseline reference, and per-backend
/// validation results. Quantized variants must be validated against the
/// baseline (e.g. Q8) for quality, performance and memory parity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuantizationRecord {
    /// Quantization method (e.g. "Q4_K_M", "Q5_K_M", "Q8_0").
    pub method: String,
    /// Baseline method this variant is compared against (e.g. "Q8_0").
    pub baseline_method: String,
    /// Quality parity score (0.0 to 1.0, where 1.0 is identical to baseline).
    pub quality_parity: f64,
    /// Performance ratio (quantized latency / baseline latency, where < 1.0 is faster).
    pub performance_ratio: f64,
    /// Memory ratio (quantized memory / baseline memory, where < 1.0 is smaller).
    pub memory_ratio: f64,
    /// Per-backend validation results.
    pub backend_validations: Vec<BackendValidation>,
}

/// Per-backend validation result for a quantized variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackendValidation {
    /// Backend identifier (e.g. "cuda", "vulkan", "webgpu").
    pub backend: String,
    /// Whether this backend passed validation.
    pub passed: bool,
    /// Quality score on this backend (0.0 to 1.0).
    pub quality_score: f64,
    /// Latency in milliseconds.
    pub latency_ms: f64,
    /// Memory usage in bytes.
    pub memory_bytes: u64,
    /// Notes or failure reason.
    pub notes: Option<String>,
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
    /// Explicit user consent for remote execution.
    ///
    /// Remote execution requires explicit consent. This field must be `true`
    /// for remote adapters to execute the request.
    pub consent_remote_execution: bool,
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

/// Origin of the geometry recorded in an artifact's provenance.
///
/// Single-image generative output synthesizes plausible unseen surfaces from
/// learned shape priors and must be identified as inferred, never as
/// measurement-grade reconstruction (docs/architecture/SINGLE-IMAGE-TO-3D.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GeometryOrigin {
    /// Geometry recovered from multiple views (SfM/MVS pipeline).
    MultiViewReconstruction,
    /// Geometry synthesized by a single-image generative model; unseen
    /// surfaces are inferred.
    SingleImageInferred,
    /// Deterministic geometry derived from a mask/silhouette (relief extrusion).
    DeterministicRelief,
    /// Origin not recorded.
    #[default]
    Unspecified,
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
    /// User constraints (category, prompt, mask, symmetry, reference hints).
    pub user_constraints: serde_json::Value,
    /// Settings/seed.
    pub settings: serde_json::Value,
    pub seed: Option<u64>,
    /// Timestamp (ISO 8601).
    pub timestamp: String,
    /// App version.
    pub app_version: String,
    /// Origin of the recorded geometry (inferred vs reconstructed).
    #[serde(default)]
    pub geometry_origin: GeometryOrigin,
}

/// User-constraint hint keys extracted from request settings into provenance.
const USER_CONSTRAINT_KEYS: [&str; 5] = ["category", "prompt", "mask", "symmetry", "reference"];

/// Builds the provenance record for a single-image inference execution.
///
/// Records model identity, weights hash and license from the manifest, copies
/// user-constraint hints (`category`, `prompt`, `mask`, `symmetry`,
/// `reference`) from `request.settings` into `user_constraints`, and marks
/// the geometry origin as [`GeometryOrigin::SingleImageInferred`] so inferred
/// output is never confused with measurement-grade reconstruction.
///
/// `request.input` may be an object carrying an `image_id` string, which is
/// recorded as `source_image_id`. `request.preprocessing` and
/// `request.settings` are copied through; `request.seed` is recorded.
///
/// For a manifest that passed [`ModelPackageManifest::validate`], the record
/// is complete. An unvalidated manifest degrades deterministically: a missing
/// weights file yields an empty `weights_hash`, and missing licenses yield an
/// `unspecified` license record.
pub fn build_single_image_provenance(
    request: &ModelExecutionRequest,
    manifest: &ModelPackageManifest,
    precision: &str,
    hardware: serde_json::Value,
    timestamp: String,
    app_version: String,
) -> ModelProvenance {
    let weights_hash = manifest
        .files
        .iter()
        .find(|file| file.role == "weights")
        .map(|file| file.sha256.clone())
        .unwrap_or_default();
    let license = manifest.licenses.first().cloned().unwrap_or(LicenseRecord {
        asset_type: "weights".to_string(),
        license_id: "unspecified".to_string(),
        license_url: String::new(),
        attribution: String::new(),
    });

    let mut user_constraints = serde_json::Map::new();
    if let serde_json::Value::Object(settings) = &request.settings {
        for key in USER_CONSTRAINT_KEYS {
            if let Some(value) = settings.get(key) {
                user_constraints.insert((*key).to_string(), value.clone());
            }
        }
    }

    let source_image_id = request
        .input
        .get("image_id")
        .and_then(|value| value.as_str())
        .map(str::to_string);

    ModelProvenance {
        source_image_id,
        model_id: request.model_id.clone(),
        model_version: manifest.version.clone(),
        weights_hash,
        license,
        provider: request.provider,
        precision: precision.to_string(),
        hardware,
        preprocessing: request.preprocessing.clone(),
        user_constraints: serde_json::Value::Object(user_constraints),
        settings: request.settings.clone(),
        seed: request.seed,
        timestamp,
        app_version,
        geometry_origin: GeometryOrigin::SingleImageInferred,
    }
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
            quantizations: vec![],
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

    #[test]
    fn test_provider_execution_location() {
        assert_eq!(
            InferenceProvider::WebGPU.location(),
            ExecutionLocation::InBrowser
        );
        assert_eq!(
            InferenceProvider::WASM.location(),
            ExecutionLocation::InBrowser
        );
        assert_eq!(
            InferenceProvider::CUDA.location(),
            ExecutionLocation::LocalNative
        );
        assert_eq!(
            InferenceProvider::Vulkan.location(),
            ExecutionLocation::LocalNative
        );
        assert_eq!(
            InferenceProvider::Metal.location(),
            ExecutionLocation::LocalNative
        );
        assert_eq!(
            InferenceProvider::Remote.location(),
            ExecutionLocation::Remote
        );
    }

    #[test]
    fn test_execution_location_serialization() {
        assert_eq!(
            serde_json::to_string(&ExecutionLocation::InBrowser).unwrap(),
            "\"inbrowser\""
        );
        assert_eq!(
            serde_json::to_string(&ExecutionLocation::LocalNative).unwrap(),
            "\"localnative\""
        );
        assert_eq!(
            serde_json::to_string(&ExecutionLocation::Remote).unwrap(),
            "\"remote\""
        );
    }

    fn sample_file(path: &str, bytes: &[u8]) -> ModelPackageFile {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        ModelPackageFile {
            path: path.to_string(),
            byte_length: bytes.len() as u64,
            sha256: format!("{:x}", hasher.finalize()),
            role: "weights".to_string(),
            tensor_inventory: None,
        }
    }

    fn sample_manifest() -> ModelPackageManifest {
        ModelPackageManifest {
            schema_version: SUPPORTED_MODEL_PACKAGE_SCHEMA_VERSION,
            model_id: "triposr-fp16".to_string(),
            family: ModelFamily {
                id: "triposr".to_string(),
                display_name: "TripoSR".to_string(),
                upstream_repository: "https://github.com/VAST-AI-Research/TripoSR".to_string(),
                upstream_revision: "abc123".to_string(),
                task: "single-image-to-3d".to_string(),
            },
            version: "1.0.0".to_string(),
            files: vec![sample_file("weights/model.bin", b"weights-bytes")],
            architecture: serde_json::json!({}),
            preprocessing: serde_json::json!({}),
            supported_providers: vec![InferenceProvider::WebGPU],
            required_operators: vec![],
            licenses: vec![LicenseRecord {
                asset_type: "weights".to_string(),
                license_id: "MIT".to_string(),
                license_url: "https://opensource.org/licenses/MIT".to_string(),
                attribution: "VAST-AI-Research/TripoSR".to_string(),
            }],
            attribution: Attribution {
                source_urls: vec!["https://github.com/VAST-AI-Research/TripoSR".to_string()],
                authorship: "VAST AI Research".to_string(),
                retrieval_date: "2026-12-28".to_string(),
            },
            baselines: vec![],
            quantizations: vec![],
        }
    }

    #[test]
    fn test_valid_manifest_passes() {
        assert_eq!(sample_manifest().validate(), Ok(()));
    }

    #[test]
    fn test_unsupported_schema_version_rejected() {
        let mut manifest = sample_manifest();
        manifest.schema_version = 2;
        assert_eq!(
            manifest.validate(),
            Err(ModelPackageError::UnsupportedSchemaVersion(2))
        );
    }

    #[test]
    fn test_traversal_path_rejected() {
        for path in [
            "../escape.bin",
            "/absolute.bin",
            "a/../../b.bin",
            "a\\b.bin",
        ] {
            let mut manifest = sample_manifest();
            manifest.files[0].path = path.to_string();
            assert_eq!(
                manifest.validate(),
                Err(ModelPackageError::UnsafeEntryPath(path.to_string())),
                "path {path:?} should be rejected"
            );
        }
    }

    #[test]
    fn test_duplicate_paths_rejected() {
        let mut manifest = sample_manifest();
        manifest
            .files
            .push(sample_file("weights/model.bin", b"other"));
        assert_eq!(
            manifest.validate(),
            Err(ModelPackageError::DuplicateEntryPath(
                "weights/model.bin".to_string()
            ))
        );
    }

    #[test]
    fn test_invalid_hash_rejected() {
        let mut manifest = sample_manifest();
        manifest.files[0].sha256 = "not-a-hash".to_string();
        assert!(matches!(
            manifest.validate(),
            Err(ModelPackageError::InvalidHash { .. })
        ));
    }

    #[test]
    fn test_unknown_role_rejected() {
        let mut manifest = sample_manifest();
        manifest.files[0].role = "executable".to_string();
        assert!(matches!(
            manifest.validate(),
            Err(ModelPackageError::UnknownRole { .. })
        ));
    }

    #[test]
    fn test_missing_licenses_rejected() {
        let mut manifest = sample_manifest();
        manifest.licenses.clear();
        assert_eq!(manifest.validate(), Err(ModelPackageError::MissingLicenses));
    }

    #[test]
    fn test_verify_package_files_ok() {
        let manifest = sample_manifest();
        let mut files = std::collections::HashMap::new();
        files.insert("weights/model.bin".to_string(), b"weights-bytes".to_vec());
        assert_eq!(verify_package_files(&manifest, &files, true), Ok(()));
    }

    #[test]
    fn test_verify_package_files_hash_mismatch() {
        let manifest = sample_manifest();
        let mut files = std::collections::HashMap::new();
        // Same length as the declared content so the size check passes and
        // the hash comparison is what fails.
        files.insert("weights/model.bin".to_string(), b"weights-bytex".to_vec());
        assert!(matches!(
            verify_package_files(&manifest, &files, false),
            Err(ModelPackageError::HashMismatch { .. })
        ));
    }

    #[test]
    fn test_verify_package_files_size_mismatch() {
        let manifest = sample_manifest();
        let mut files = std::collections::HashMap::new();
        files.insert("weights/model.bin".to_string(), b"short".to_vec());
        assert!(matches!(
            verify_package_files(&manifest, &files, false),
            Err(ModelPackageError::SizeMismatch { .. })
        ));
    }

    #[test]
    fn test_verify_package_files_missing_file() {
        let manifest = sample_manifest();
        let files = std::collections::HashMap::new();
        assert_eq!(
            verify_package_files(&manifest, &files, false),
            Err(ModelPackageError::MissingFile(
                "weights/model.bin".to_string()
            ))
        );
    }

    #[test]
    fn test_verify_package_files_strict_rejects_unexpected() {
        let manifest = sample_manifest();
        let mut files = std::collections::HashMap::new();
        files.insert("weights/model.bin".to_string(), b"weights-bytes".to_vec());
        files.insert("extra/hidden.bin".to_string(), vec![0u8; 4]);
        assert_eq!(
            verify_package_files(&manifest, &files, true),
            Err(ModelPackageError::UnexpectedFile(
                "extra/hidden.bin".to_string()
            ))
        );
        // Non-strict mode tolerates the extra file.
        assert_eq!(verify_package_files(&manifest, &files, false), Ok(()));
    }

    fn sample_request() -> ModelExecutionRequest {
        ModelExecutionRequest {
            model_id: "triposr-fp16".to_string(),
            input: serde_json::json!({ "image_id": "img-42" }),
            preprocessing: serde_json::json!({ "resize": [512, 512] }),
            provider: InferenceProvider::WebGPU,
            seed: Some(7),
            settings: serde_json::json!({
                "category": "object",
                "prompt": "a red cube",
                "mask": { "width": 16, "height": 16 },
                "symmetry": "bilateral",
                "reference": "front",
                "quality": "high",
            }),
            consent_remote_execution: false,
        }
    }

    #[test]
    fn test_build_single_image_provenance_marks_inferred() {
        let manifest = sample_manifest();
        let provenance = build_single_image_provenance(
            &sample_request(),
            &manifest,
            "fp16",
            serde_json::json!({ "device": "test" }),
            "2026-12-31T00:00:00Z".to_string(),
            "0.1.0".to_string(),
        );
        assert_eq!(
            provenance.geometry_origin,
            GeometryOrigin::SingleImageInferred
        );
        assert_eq!(provenance.source_image_id.as_deref(), Some("img-42"));
        assert_eq!(provenance.model_id, "triposr-fp16");
        assert_eq!(provenance.model_version, "1.0.0");
        assert_eq!(provenance.weights_hash, manifest.files[0].sha256);
        assert_eq!(provenance.license.license_id, "MIT");
        assert_eq!(provenance.provider, InferenceProvider::WebGPU);
        assert_eq!(provenance.precision, "fp16");
        assert_eq!(provenance.seed, Some(7));
        let constraints = provenance.user_constraints.as_object().expect("object");
        for key in ["category", "prompt", "mask", "symmetry", "reference"] {
            assert!(constraints.contains_key(key), "missing constraint {key}");
        }
        assert!(provenance.settings.get("quality").is_some());
    }

    #[test]
    fn test_build_single_image_provenance_without_hints() {
        let manifest = sample_manifest();
        let request = ModelExecutionRequest {
            input: serde_json::json!("raw-bytes"),
            settings: serde_json::json!({ "quality": "high" }),
            ..sample_request()
        };
        let provenance = build_single_image_provenance(
            &request,
            &manifest,
            "fp32",
            serde_json::json!({}),
            "t".to_string(),
            "v".to_string(),
        );
        assert_eq!(provenance.source_image_id, None);
        assert_eq!(provenance.user_constraints, serde_json::json!({}));
        assert_eq!(
            provenance.geometry_origin,
            GeometryOrigin::SingleImageInferred
        );
    }

    #[test]
    fn test_build_single_image_provenance_unvalidated_manifest_degrades() {
        let mut manifest = sample_manifest();
        manifest.files = vec![];
        manifest.licenses = vec![];
        let provenance = build_single_image_provenance(
            &sample_request(),
            &manifest,
            "fp16",
            serde_json::json!({}),
            "t".to_string(),
            "v".to_string(),
        );
        assert_eq!(provenance.weights_hash, "");
        assert_eq!(provenance.license.license_id, "unspecified");
    }

    #[test]
    fn test_geometry_origin_serialization_and_default() {
        assert_eq!(GeometryOrigin::default(), GeometryOrigin::Unspecified);
        assert_eq!(
            serde_json::to_string(&GeometryOrigin::SingleImageInferred).unwrap(),
            "\"single_image_inferred\""
        );
        assert_eq!(
            serde_json::to_string(&GeometryOrigin::MultiViewReconstruction).unwrap(),
            "\"multi_view_reconstruction\""
        );
        assert_eq!(
            serde_json::from_str::<GeometryOrigin>("\"deterministic_relief\"").unwrap(),
            GeometryOrigin::DeterministicRelief
        );
    }
}
