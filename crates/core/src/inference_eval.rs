//! Inference evaluation harness.
//!
//! Evaluates recorded model-package data against the project's quantization,
//! backend-coverage and resolution policies without running any model:
//!
//! - Quantization variants must declare a Q8-family baseline and meet the
//!   minimum quality-parity gate (`MIN_QUALITY_PARITY`), per
//!   `docs/architecture/AI-MODEL-RUNTIME.md` ("Precision and parity") and
//!   `docs/research/LUX3D-TECHNICAL-REVIEW.md` section 3 (per-family parity
//!   gates).
//! - Every GPU backend a manifest claims (CUDA/Vulkan/WebGPU) must carry a
//!   passing per-backend validation record with measured quality, latency and
//!   memory, per Lux3D review section 5 (backends are capabilities with
//!   measured support).
//! - The TRELLIS.2 family is 1024-only: manifests must declare 1024x1024
//!   input dimensions and must not expose a 512 resolution selector.
//!
//! The harness consumes `QuantizationRecord`/`BackendValidation` data from a
//! validated `ModelPackageManifest`. Actual model execution, weight download
//! and benchmarking remain separate concerns (see `docs/planning/ROADMAP.md`).

use serde::{Deserialize, Serialize};

use crate::model_package::{InferenceProvider, ModelPackageManifest, QuantizationRecord};

/// Minimum quality parity (quantized vs baseline) required to enable a
/// quantization variant by default.
pub const MIN_QUALITY_PARITY: f64 = 0.95;

/// GPU backends that require per-backend validation when a manifest claims them.
pub const VALIDATED_BACKENDS: [&str; 3] = ["cuda", "vulkan", "webgpu"];

/// Model family subject to the 1024-only output policy.
pub const TRELLIS2_FAMILY_ID: &str = "trellis2";

/// Required input dimension (width and height) for the TRELLIS.2 family.
pub const TRELLIS2_INPUT_DIMENSION: u32 = 1024;

/// JSON keys whose values act as resolution selectors.
const RESOLUTION_KEYS: [&str; 7] = [
    "resolution",
    "input_dimensions",
    "width",
    "height",
    "output_resolution",
    "resolution_selector",
    "target_resolution",
];

/// Per-backend coverage verdict for one quantization variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackendCoverageVerdict {
    /// Backend identifier ("cuda", "vulkan", "webgpu", ...).
    pub backend: String,
    /// Whether the manifest's claimed providers make this backend mandatory.
    pub required: bool,
    /// Whether a validation record exists for this backend.
    pub present: bool,
    /// Recorded pass flag, when a record exists.
    pub passed: Option<bool>,
    /// Recorded quality score, when a record exists.
    pub quality_score: Option<f64>,
    /// Recorded latency in milliseconds, when a record exists.
    pub latency_ms: Option<f64>,
    /// Recorded memory usage in bytes, when a record exists.
    pub memory_bytes: Option<u64>,
    /// Failure reasons for this backend.
    pub reasons: Vec<String>,
}

/// Verdict for one quantization record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuantizationVerdict {
    /// Quantization method (e.g. "Q4_K_M").
    pub method: String,
    /// Baseline method the record compares against.
    pub baseline_method: String,
    /// Whether the baseline is Q8-family as the policy requires.
    pub baseline_ok: bool,
    /// Recorded quality parity score.
    pub quality_parity: f64,
    /// Whether quality parity meets `MIN_QUALITY_PARITY`.
    pub quality_ok: bool,
    /// Recorded performance ratio (quantized latency / baseline latency).
    pub performance_ratio: f64,
    /// Recorded memory ratio (quantized memory / baseline memory).
    pub memory_ratio: f64,
    /// Per-backend coverage verdicts.
    pub backend_coverage: Vec<BackendCoverageVerdict>,
    /// Whether the whole record passed every gate.
    pub passed: bool,
    /// Failure reasons.
    pub reasons: Vec<String>,
}

/// Verdict for the TRELLIS.2 1024-only resolution policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolutionPolicyVerdict {
    /// Model family id.
    pub family_id: String,
    /// Whether the policy applies to this family.
    pub applicable: bool,
    /// Input dimensions declared by the manifest preprocessing, when present.
    pub declared_dimensions: Option<[u32; 2]>,
    /// Whether a 512 resolution selector was found.
    pub has_512_selector: bool,
    /// Whether the manifest complies with the policy.
    pub compliant: bool,
    /// Violation reasons (empty when compliant or not applicable).
    pub reasons: Vec<String>,
}

/// Full evaluation report for one model package manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelEvaluationReport {
    /// Manifest schema version.
    pub schema_version: u32,
    /// Model id.
    pub model_id: String,
    /// Model version.
    pub model_version: String,
    /// Family id.
    pub family_id: String,
    /// Per-quantization verdicts.
    pub quantizations: Vec<QuantizationVerdict>,
    /// Resolution policy verdict.
    pub resolution_policy: ResolutionPolicyVerdict,
    /// Whether every gate passed.
    pub passed: bool,
    /// Failure reasons (empty when passed).
    pub reasons: Vec<String>,
}

/// Maps a provider to its validated backend name.
///
/// WASM (CPU), Metal and Remote are not part of the CUDA/Vulkan/WebGPU
/// per-backend validation policy.
fn provider_backend(provider: &InferenceProvider) -> Option<&'static str> {
    match provider {
        InferenceProvider::CUDA => Some("cuda"),
        InferenceProvider::Vulkan => Some("vulkan"),
        InferenceProvider::WebGPU => Some("webgpu"),
        InferenceProvider::WASM | InferenceProvider::Metal | InferenceProvider::Remote => None,
    }
}

/// Backends a manifest must validate, derived from its claimed providers.
pub fn required_backends(manifest: &ModelPackageManifest) -> Vec<&'static str> {
    VALIDATED_BACKENDS
        .iter()
        .copied()
        .filter(|backend| {
            manifest
                .supported_providers
                .iter()
                .any(|provider| provider_backend(provider) == Some(*backend))
        })
        .collect()
}

/// Evaluates one quantization record against the Q8-baseline, quality-parity
/// and backend-coverage gates.
pub fn evaluate_quantization(
    manifest: &ModelPackageManifest,
    record: &QuantizationRecord,
) -> QuantizationVerdict {
    let mut reasons = Vec::new();

    let baseline_ok = record.baseline_method.starts_with("Q8");
    if !baseline_ok {
        reasons.push(format!(
            "baseline method '{}' is not Q8-family; policy requires a Q8 baseline",
            record.baseline_method
        ));
    }

    let quality_in_range =
        record.quality_parity.is_finite() && (0.0..=1.0).contains(&record.quality_parity);
    let quality_ok = quality_in_range && record.quality_parity >= MIN_QUALITY_PARITY;
    if !quality_in_range {
        reasons.push(format!(
            "quality parity {} is not a finite score in [0, 1]",
            record.quality_parity
        ));
    } else if !quality_ok {
        reasons.push(format!(
            "quality parity {} is below the minimum gate {MIN_QUALITY_PARITY}",
            record.quality_parity
        ));
    }

    if !record.performance_ratio.is_finite() || record.performance_ratio <= 0.0 {
        reasons.push(format!(
            "performance ratio {} must be a positive finite measurement",
            record.performance_ratio
        ));
    }
    if !record.memory_ratio.is_finite() || record.memory_ratio <= 0.0 {
        reasons.push(format!(
            "memory ratio {} must be a positive finite measurement",
            record.memory_ratio
        ));
    }

    let required = required_backends(manifest);
    let mut backend_coverage = Vec::new();
    for backend in &required {
        let validation = record
            .backend_validations
            .iter()
            .find(|entry| entry.backend.eq_ignore_ascii_case(backend));
        let mut backend_reasons = Vec::new();
        let (present, passed, quality_score, latency_ms, memory_bytes) = match validation {
            Some(entry) => (
                true,
                Some(entry.passed),
                Some(entry.quality_score),
                Some(entry.latency_ms),
                Some(entry.memory_bytes),
            ),
            None => (false, None, None, None, None),
        };
        if let Some(entry) = validation {
            if !entry.passed {
                let mut reason = format!("backend validation failed for '{backend}'");
                if let Some(notes) = &entry.notes {
                    reason.push_str(": ");
                    reason.push_str(notes);
                }
                backend_reasons.push(reason);
            }
            if !entry.quality_score.is_finite() || !(0.0..=1.0).contains(&entry.quality_score) {
                backend_reasons.push(format!(
                    "backend quality score {} is not a finite score in [0, 1]",
                    entry.quality_score
                ));
            }
            if !entry.latency_ms.is_finite() || entry.latency_ms <= 0.0 {
                backend_reasons.push(format!(
                    "backend latency {} ms is not a positive finite measurement",
                    entry.latency_ms
                ));
            }
            if entry.memory_bytes == 0 {
                backend_reasons.push(format!(
                    "backend '{backend}' memory usage is zero; no measurement recorded"
                ));
            }
        } else {
            backend_reasons.push(format!(
                "no validation record for required backend '{backend}'"
            ));
        }
        backend_coverage.push(BackendCoverageVerdict {
            backend: (*backend).to_string(),
            required: true,
            present,
            passed,
            quality_score,
            latency_ms,
            memory_bytes,
            reasons: backend_reasons.clone(),
        });
        reasons.extend(backend_reasons);
    }
    // Informational: validation records for backends the manifest does not claim.
    for entry in &record.backend_validations {
        if required
            .iter()
            .any(|backend| backend.eq_ignore_ascii_case(&entry.backend))
        {
            continue;
        }
        backend_coverage.push(BackendCoverageVerdict {
            backend: entry.backend.clone(),
            required: false,
            present: true,
            passed: Some(entry.passed),
            quality_score: Some(entry.quality_score),
            latency_ms: Some(entry.latency_ms),
            memory_bytes: Some(entry.memory_bytes),
            reasons: Vec::new(),
        });
    }

    QuantizationVerdict {
        method: record.method.clone(),
        baseline_method: record.baseline_method.clone(),
        baseline_ok,
        quality_parity: record.quality_parity,
        quality_ok,
        performance_ratio: record.performance_ratio,
        memory_ratio: record.memory_ratio,
        backend_coverage,
        passed: reasons.is_empty(),
        reasons,
    }
}

/// Reads `input_dimensions` as [width, height] from a JSON object, when present.
fn read_input_dimensions(value: &serde_json::Value) -> Option<[u32; 2]> {
    let items = value.get("input_dimensions")?.as_array()?;
    if items.len() != 2 {
        return None;
    }
    let width = u32::try_from(items[0].as_u64()?).ok()?;
    let height = u32::try_from(items[1].as_u64()?).ok()?;
    Some([width, height])
}

/// Whether a JSON value is the number 512 or an array containing 512.
fn is_512(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Number(number) => number.as_u64() == Some(512),
        serde_json::Value::Array(items) => items.iter().any(|item| item.as_u64() == Some(512)),
        _ => false,
    }
}

/// Scans a JSON value for resolution-selector keys carrying the value 512.
fn contains_512_selector(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(map) => map.iter().any(|(key, entry)| {
            if RESOLUTION_KEYS.contains(&key.as_str()) {
                is_512(entry)
            } else {
                contains_512_selector(entry)
            }
        }),
        serde_json::Value::Array(items) => items.iter().any(contains_512_selector),
        _ => false,
    }
}

/// Evaluates the TRELLIS.2 1024-only resolution policy for a manifest.
pub fn evaluate_resolution_policy(manifest: &ModelPackageManifest) -> ResolutionPolicyVerdict {
    let family_id = manifest.family.id.clone();
    if !family_id.eq_ignore_ascii_case(TRELLIS2_FAMILY_ID) {
        return ResolutionPolicyVerdict {
            family_id,
            applicable: false,
            declared_dimensions: None,
            has_512_selector: false,
            compliant: true,
            reasons: Vec::new(),
        };
    }

    let mut reasons = Vec::new();
    let declared_dimensions = read_input_dimensions(&manifest.preprocessing);
    match declared_dimensions {
        Some([width, height])
            if width == TRELLIS2_INPUT_DIMENSION && height == TRELLIS2_INPUT_DIMENSION => {}
        Some([width, height]) => reasons.push(format!(
            "preprocessing declares input dimensions [{width}, {height}]; \
             trellis2 requires [{TRELLIS2_INPUT_DIMENSION}, {TRELLIS2_INPUT_DIMENSION}]"
        )),
        None => reasons.push(format!(
            "preprocessing must declare input_dimensions \
             [{TRELLIS2_INPUT_DIMENSION}, {TRELLIS2_INPUT_DIMENSION}] for the trellis2 family"
        )),
    }
    let has_512_selector = contains_512_selector(&manifest.preprocessing)
        || contains_512_selector(&manifest.architecture);
    if has_512_selector {
        reasons.push("a 512 resolution selector was found; trellis2 is 1024-only".to_string());
    }

    ResolutionPolicyVerdict {
        family_id,
        applicable: true,
        declared_dimensions,
        has_512_selector,
        compliant: reasons.is_empty(),
        reasons,
    }
}

/// Evaluates a validated model package manifest against the quantization,
/// backend-coverage and resolution policies.
///
/// A manifest with no quantization records passes vacuously: the report shows
/// zero records and the CLI summary states that nothing was evaluated.
pub fn evaluate_model_package(manifest: &ModelPackageManifest) -> ModelEvaluationReport {
    let quantizations: Vec<QuantizationVerdict> = manifest
        .quantizations
        .iter()
        .map(|record| evaluate_quantization(manifest, record))
        .collect();
    let resolution_policy = evaluate_resolution_policy(manifest);

    let mut reasons = Vec::new();
    for verdict in &quantizations {
        if !verdict.passed {
            reasons.push(format!(
                "quantization '{}' failed: {}",
                verdict.method,
                verdict.reasons.join("; ")
            ));
        }
    }
    if !resolution_policy.compliant {
        reasons.push(format!(
            "resolution policy violated: {}",
            resolution_policy.reasons.join("; ")
        ));
    }

    ModelEvaluationReport {
        schema_version: manifest.schema_version,
        model_id: manifest.model_id.clone(),
        model_version: manifest.version.clone(),
        family_id: manifest.family.id.clone(),
        quantizations,
        resolution_policy,
        passed: reasons.is_empty(),
        reasons,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_package::{
        Attribution, LicenseRecord, ModelFamily, ModelPackageFile,
        SUPPORTED_MODEL_PACKAGE_SCHEMA_VERSION,
    };
    use sha2::{Digest, Sha256};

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

    fn sample_manifest(family_id: &str, providers: Vec<InferenceProvider>) -> ModelPackageManifest {
        ModelPackageManifest {
            schema_version: SUPPORTED_MODEL_PACKAGE_SCHEMA_VERSION,
            model_id: "eval-fixture".to_string(),
            family: ModelFamily {
                id: family_id.to_string(),
                display_name: family_id.to_string(),
                upstream_repository: "https://example.invalid/repo".to_string(),
                upstream_revision: "abc123".to_string(),
                task: "single-image-to-3d".to_string(),
            },
            version: "1.0.0".to_string(),
            files: vec![sample_file("weights/model.bin", b"weights-bytes")],
            architecture: serde_json::json!({}),
            preprocessing: serde_json::json!({}),
            supported_providers: providers,
            required_operators: vec![],
            licenses: vec![LicenseRecord {
                asset_type: "weights".to_string(),
                license_id: "MIT".to_string(),
                license_url: "https://opensource.org/licenses/MIT".to_string(),
                attribution: "Fixture Author".to_string(),
            }],
            attribution: Attribution {
                source_urls: vec!["https://example.invalid/repo".to_string()],
                authorship: "Fixture Author".to_string(),
                retrieval_date: "2026-12-31".to_string(),
            },
            baselines: vec![],
            quantizations: vec![],
        }
    }

    fn backend(name: &str, passed: bool) -> crate::model_package::BackendValidation {
        crate::model_package::BackendValidation {
            backend: name.to_string(),
            passed,
            quality_score: 0.98,
            latency_ms: 120.0,
            memory_bytes: 512 * 1024 * 1024,
            notes: None,
        }
    }

    fn sample_quantization(method: &str) -> QuantizationRecord {
        QuantizationRecord {
            method: method.to_string(),
            baseline_method: "Q8_0".to_string(),
            quality_parity: 0.97,
            performance_ratio: 0.8,
            memory_ratio: 0.6,
            backend_validations: vec![
                backend("cuda", true),
                backend("vulkan", true),
                backend("webgpu", true),
            ],
        }
    }

    fn trellis2_manifest() -> ModelPackageManifest {
        let mut manifest = sample_manifest(
            TRELLIS2_FAMILY_ID,
            vec![
                InferenceProvider::WebGPU,
                InferenceProvider::CUDA,
                InferenceProvider::Vulkan,
            ],
        );
        manifest.preprocessing = serde_json::json!({
            "input_dimensions": [1024, 1024],
            "normalization": "fixture",
        });
        manifest.quantizations = vec![sample_quantization("Q4_K_M")];
        manifest
    }

    #[test]
    fn test_compliant_trellis2_manifest_passes() {
        let report = evaluate_model_package(&trellis2_manifest());
        assert!(report.passed, "reasons: {:?}", report.reasons);
        assert_eq!(report.quantizations.len(), 1);
        assert!(report.quantizations[0].passed);
        assert!(report.resolution_policy.applicable);
        assert!(report.resolution_policy.compliant);
        assert_eq!(
            report.resolution_policy.declared_dimensions,
            Some([1024, 1024])
        );
        assert!(!report.resolution_policy.has_512_selector);
    }

    #[test]
    fn test_512_selector_rejected() {
        let mut manifest = trellis2_manifest();
        manifest.preprocessing = serde_json::json!({
            "input_dimensions": [512, 512],
        });
        let report = evaluate_model_package(&manifest);
        assert!(!report.passed);
        assert!(report.resolution_policy.has_512_selector);
        assert!(!report.resolution_policy.compliant);
        assert!(
            report
                .reasons
                .iter()
                .any(|reason| reason.contains("512 resolution selector"))
        );
    }

    #[test]
    fn test_512_selector_in_architecture_rejected() {
        let mut manifest = trellis2_manifest();
        manifest.architecture = serde_json::json!({
            "resolution_selector": 512,
        });
        let report = evaluate_model_package(&manifest);
        assert!(!report.passed);
        assert!(report.resolution_policy.has_512_selector);
    }

    #[test]
    fn test_missing_1024_declaration_rejected() {
        let mut manifest = trellis2_manifest();
        manifest.preprocessing = serde_json::json!({});
        let report = evaluate_model_package(&manifest);
        assert!(!report.passed);
        assert_eq!(report.resolution_policy.declared_dimensions, None);
        assert!(
            report
                .reasons
                .iter()
                .any(|reason| reason.contains("must declare input_dimensions"))
        );
    }

    #[test]
    fn test_quality_parity_below_threshold_fails() {
        let mut manifest = trellis2_manifest();
        manifest.quantizations[0].quality_parity = 0.9;
        let report = evaluate_model_package(&manifest);
        assert!(!report.passed);
        let verdict = &report.quantizations[0];
        assert!(!verdict.passed);
        assert!(!verdict.quality_ok);
        assert!(
            verdict
                .reasons
                .iter()
                .any(|reason| reason.contains("below the minimum gate"))
        );
    }

    #[test]
    fn test_non_q8_baseline_fails() {
        let mut manifest = trellis2_manifest();
        manifest.quantizations[0].baseline_method = "Q4_K_M".to_string();
        let report = evaluate_model_package(&manifest);
        assert!(!report.passed);
        let verdict = &report.quantizations[0];
        assert!(!verdict.baseline_ok);
        assert!(
            verdict
                .reasons
                .iter()
                .any(|reason| reason.contains("not Q8-family"))
        );
    }

    #[test]
    fn test_missing_backend_coverage_fails() {
        let mut manifest = trellis2_manifest();
        manifest.quantizations[0].backend_validations = vec![backend("cuda", true)];
        let report = evaluate_model_package(&manifest);
        assert!(!report.passed);
        let verdict = &report.quantizations[0];
        let vulkan = verdict
            .backend_coverage
            .iter()
            .find(|entry| entry.backend == "vulkan")
            .expect("vulkan coverage");
        assert!(vulkan.required);
        assert!(!vulkan.present);
        assert!(verdict
            .reasons
            .iter()
            .any(|reason| reason.contains("no validation record for required backend 'vulkan'")));
    }

    #[test]
    fn test_failed_backend_validation_fails() {
        let mut manifest = trellis2_manifest();
        manifest.quantizations[0].backend_validations = vec![
            backend("cuda", true),
            backend("vulkan", false),
            backend("webgpu", true),
        ];
        let report = evaluate_model_package(&manifest);
        assert!(!report.passed);
        assert!(
            report.quantizations[0]
                .reasons
                .iter()
                .any(|reason| reason.contains("backend validation failed for 'vulkan'"))
        );
    }

    #[test]
    fn test_backend_quality_score_out_of_range_fails() {
        let mut manifest = trellis2_manifest();
        manifest.quantizations[0].backend_validations[0].quality_score = 1.5;
        let report = evaluate_model_package(&manifest);
        assert!(!report.passed);
        assert!(
            report.quantizations[0]
                .reasons
                .iter()
                .any(|reason| reason.contains("not a finite score in [0, 1]"))
        );
    }

    #[test]
    fn test_invalid_ratios_rejected() {
        let mut manifest = trellis2_manifest();
        manifest.quantizations[0].performance_ratio = 0.0;
        manifest.quantizations[0].memory_ratio = f64::NAN;
        let report = evaluate_model_package(&manifest);
        assert!(!report.passed);
        let verdict = &report.quantizations[0];
        assert!(
            verdict
                .reasons
                .iter()
                .any(|reason| reason.contains("performance ratio"))
        );
        assert!(
            verdict
                .reasons
                .iter()
                .any(|reason| reason.contains("memory ratio"))
        );
    }

    #[test]
    fn test_non_trellis2_family_skips_resolution_policy() {
        let mut manifest = sample_manifest("triposr", vec![InferenceProvider::WebGPU]);
        manifest.quantizations = vec![sample_quantization("Q5_K_M")];
        let report = evaluate_model_package(&manifest);
        assert!(report.passed, "reasons: {:?}", report.reasons);
        assert!(!report.resolution_policy.applicable);
        assert!(report.resolution_policy.compliant);
    }

    #[test]
    fn test_unclaimed_backend_record_is_informational() {
        let mut manifest = trellis2_manifest();
        manifest.quantizations[0]
            .backend_validations
            .push(backend("metal", true));
        let report = evaluate_model_package(&manifest);
        assert!(report.passed, "reasons: {:?}", report.reasons);
        let metal = report.quantizations[0]
            .backend_coverage
            .iter()
            .find(|entry| entry.backend == "metal")
            .expect("metal coverage");
        assert!(!metal.required);
    }

    #[test]
    fn test_empty_quantizations_pass_vacuously() {
        let mut manifest = trellis2_manifest();
        manifest.quantizations = vec![];
        let report = evaluate_model_package(&manifest);
        assert!(report.passed);
        assert!(report.quantizations.is_empty());
    }

    #[test]
    fn test_required_backends_derived_from_providers() {
        let manifest = sample_manifest(
            "triposr",
            vec![InferenceProvider::CUDA, InferenceProvider::WASM],
        );
        assert_eq!(required_backends(&manifest), vec!["cuda"]);
        let manifest = sample_manifest("triposr", vec![InferenceProvider::Remote]);
        assert!(required_backends(&manifest).is_empty());
    }
}
