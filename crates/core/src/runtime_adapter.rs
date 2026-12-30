//! Runtime adapter interface for AI model execution.
//!
//! This module defines the backend-neutral inference interface that distinguishes
//! true in-browser WebGPU execution from local/remote execution backends.

use crate::model_package::{
    ExecutionLocation, InferenceProvider, ModelExecutionRequest, ModelExecutionResult,
    RuntimeCapabilities,
};

/// Runtime adapter trait for model execution.
pub trait RuntimeAdapter: Send + Sync {
    /// Get the provider this adapter handles.
    fn provider(&self) -> InferenceProvider;

    /// The execution location this adapter runs in: true in-browser
    /// (WebGPU/WASM), local native process, or remote server. Remote
    /// execution requires explicit user consent.
    fn execution_location(&self) -> ExecutionLocation {
        self.provider().location()
    }

    /// Check if this adapter can execute the given request.
    fn can_execute(&self, request: &ModelExecutionRequest) -> bool;

    /// Get runtime capabilities.
    fn capabilities(&self) -> RuntimeCapabilities;

    /// Execute a model request.
    fn execute(
        &self,
        request: &ModelExecutionRequest,
    ) -> Result<ModelExecutionResult, AdapterError>;

    /// Cancel an ongoing execution (if supported).
    fn cancel(&self, execution_id: &str) -> Result<(), AdapterError>;
}

/// Adapter error types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterError {
    /// Provider not supported.
    ProviderNotSupported,
    /// Insufficient device memory.
    InsufficientMemory,
    /// Required operator not available.
    OperatorNotAvailable,
    /// Model not found.
    ModelNotFound,
    /// Preprocessing failed.
    PreprocessingFailed(String),
    /// Inference failed.
    InferenceFailed(String),
    /// Execution cancelled.
    Cancelled,
    /// Timeout.
    Timeout,
}

/// Browser WebGPU adapter (placeholder for future implementation).
pub struct WebGPUAdapter {
    capabilities: RuntimeCapabilities,
}

impl Default for WebGPUAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl WebGPUAdapter {
    /// Create a new WebGPU adapter.
    pub fn new() -> Self {
        Self {
            capabilities: RuntimeCapabilities {
                supported_providers: vec![InferenceProvider::WebGPU],
                device_memory_bytes: None, // Would be detected at runtime
                system_memory_bytes: None,
                supported_operators: vec![], // Would be detected at runtime
            },
        }
    }
}

impl RuntimeAdapter for WebGPUAdapter {
    fn provider(&self) -> InferenceProvider {
        InferenceProvider::WebGPU
    }

    fn can_execute(&self, _request: &ModelExecutionRequest) -> bool {
        // Would check WebGPU availability and operator support
        true
    }

    fn capabilities(&self) -> RuntimeCapabilities {
        self.capabilities.clone()
    }

    fn execute(
        &self,
        _request: &ModelExecutionRequest,
    ) -> Result<ModelExecutionResult, AdapterError> {
        // Placeholder: actual WebGPU execution would be implemented here
        // This would involve:
        // 1. Loading model weights via ONNX Runtime Web
        // 2. Preprocessing input (image normalization, resizing)
        // 3. Running inference on WebGPU
        // 4. Post-processing output (mesh extraction, etc.)
        // 5. Recording provenance and metrics
        Err(AdapterError::ProviderNotSupported)
    }

    fn cancel(&self, _execution_id: &str) -> Result<(), AdapterError> {
        // WebGPU cancellation would be implemented here
        Err(AdapterError::Cancelled)
    }
}

/// Native CUDA adapter (placeholder for future implementation).
pub struct CUDAAdapter {
    capabilities: RuntimeCapabilities,
}

impl Default for CUDAAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl CUDAAdapter {
    /// Create a new CUDA adapter.
    pub fn new() -> Self {
        Self {
            capabilities: RuntimeCapabilities {
                supported_providers: vec![InferenceProvider::CUDA],
                device_memory_bytes: None, // Would be detected at runtime
                system_memory_bytes: None,
                supported_operators: vec![], // Would be detected at runtime
            },
        }
    }
}

impl RuntimeAdapter for CUDAAdapter {
    fn provider(&self) -> InferenceProvider {
        InferenceProvider::CUDA
    }

    fn can_execute(&self, _request: &ModelExecutionRequest) -> bool {
        // Would check CUDA availability and operator support
        true
    }

    fn capabilities(&self) -> RuntimeCapabilities {
        self.capabilities.clone()
    }

    fn execute(
        &self,
        _request: &ModelExecutionRequest,
    ) -> Result<ModelExecutionResult, AdapterError> {
        // Placeholder: actual CUDA execution would be implemented here
        // This would involve:
        // 1. Loading model weights (ONNX, TensorRT, etc.)
        // 2. Preprocessing input
        // 3. Running inference on CUDA
        // 4. Post-processing output
        // 5. Recording provenance and metrics
        Err(AdapterError::ProviderNotSupported)
    }

    fn cancel(&self, _execution_id: &str) -> Result<(), AdapterError> {
        // CUDA cancellation would be implemented here
        Err(AdapterError::Cancelled)
    }
}

/// Remote API adapter (placeholder for future implementation).
pub struct RemoteAdapter {
    capabilities: RuntimeCapabilities,
    endpoint: String,
}

impl RemoteAdapter {
    /// Create a new remote adapter.
    pub fn new(endpoint: String) -> Self {
        Self {
            capabilities: RuntimeCapabilities {
                supported_providers: vec![InferenceProvider::Remote],
                device_memory_bytes: None,
                system_memory_bytes: None,
                supported_operators: vec![],
            },
            endpoint,
        }
    }

    /// Get the endpoint URL.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }
}

impl RuntimeAdapter for RemoteAdapter {
    fn provider(&self) -> InferenceProvider {
        InferenceProvider::Remote
    }

    fn can_execute(&self, _request: &ModelExecutionRequest) -> bool {
        // Would check endpoint availability and authentication
        true
    }

    fn capabilities(&self) -> RuntimeCapabilities {
        self.capabilities.clone()
    }

    fn execute(
        &self,
        _request: &ModelExecutionRequest,
    ) -> Result<ModelExecutionResult, AdapterError> {
        // Placeholder: actual remote execution would be implemented here
        // This would involve:
        // 1. Uploading input data (with user consent)
        // 2. Submitting job to remote API
        // 3. Polling for job completion
        // 4. Downloading results
        // 5. Recording provenance and metrics
        Err(AdapterError::ProviderNotSupported)
    }

    fn cancel(&self, _execution_id: &str) -> Result<(), AdapterError> {
        // Remote cancellation would be implemented here
        Err(AdapterError::Cancelled)
    }
}

/// Memory probe trait for querying device/system memory capacity.
///
/// Implementations query the actual runtime environment (WebGPU device limits,
/// native CUDA device properties, etc.) and report byte counts to the registry.
pub trait MemoryProbe: Send + Sync {
    /// Query device memory capacity in bytes (e.g. GPU VRAM).
    fn device_capacity_bytes(&self) -> Option<u64>;

    /// Query system memory capacity in bytes (e.g. CPU RAM).
    fn system_capacity_bytes(&self) -> Option<u64>;
}

/// Execution pipeline that selects an adapter, verifies provenance, and executes.
///
/// The pipeline enforces the backend-neutral contract: it distinguishes true
/// in-browser WebGPU execution from local/remote execution, and requires
/// explicit user consent for remote execution.
pub struct ExecutionPipeline {
    registry: AdapterRegistry,
}

impl ExecutionPipeline {
    /// Create a new execution pipeline with the given adapter registry.
    pub fn new(registry: AdapterRegistry) -> Self {
        Self { registry }
    }

    /// Get a reference to the adapter registry.
    pub fn registry(&self) -> &AdapterRegistry {
        &self.registry
    }

    /// Get a mutable reference to the adapter registry.
    pub fn registry_mut(&mut self) -> &mut AdapterRegistry {
        &mut self.registry
    }

    /// Execute a model request through the pipeline.
    ///
    /// Selects an adapter that can execute the request, verifies provenance,
    /// and executes. Returns an error if no adapter is available or if
    /// execution fails.
    pub fn execute(
        &self,
        request: &ModelExecutionRequest,
    ) -> Result<ModelExecutionResult, AdapterError> {
        let adapter = self
            .registry
            .find_adapter(request)
            .ok_or(AdapterError::ProviderNotSupported)?;

        // Verify provenance: remote execution requires explicit consent.
        if adapter.execution_location() == ExecutionLocation::Remote
            && !request.consent_remote_execution
        {
            return Err(AdapterError::ProviderNotSupported);
        }

        adapter.execute(request)
    }

    /// Apply memory probe results to a model registry.
    ///
    /// Queries the probe for device/system capacity and updates the registry.
    pub fn apply_memory_probe(
        &self,
        probe: &dyn MemoryProbe,
        model_registry: &mut crate::model_registry::ModelRegistry,
    ) {
        model_registry.set_device_capacity(probe.device_capacity_bytes());
        model_registry.set_system_capacity(probe.system_capacity_bytes());
    }
}

/// Adapter registry for managing multiple runtime adapters.
pub struct AdapterRegistry {
    adapters: Vec<Box<dyn RuntimeAdapter>>,
}

impl Default for AdapterRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl AdapterRegistry {
    /// Create a new empty registry.
    pub fn new() -> Self {
        Self {
            adapters: Vec::new(),
        }
    }

    /// Register an adapter.
    pub fn register(&mut self, adapter: Box<dyn RuntimeAdapter>) {
        self.adapters.push(adapter);
    }

    /// Find an adapter that can execute the given request.
    pub fn find_adapter(&self, request: &ModelExecutionRequest) -> Option<&dyn RuntimeAdapter> {
        self.adapters
            .iter()
            .find(|adapter| adapter.can_execute(request))
            .map(|adapter| adapter.as_ref())
    }

    /// Get all registered adapters.
    pub fn adapters(&self) -> &[Box<dyn RuntimeAdapter>] {
        &self.adapters
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adapter_registry() {
        let mut registry = AdapterRegistry::new();
        registry.register(Box::new(WebGPUAdapter::new()));
        registry.register(Box::new(CUDAAdapter::new()));
        registry.register(Box::new(RemoteAdapter::new(
            "https://api.example.com".to_string(),
        )));

        assert_eq!(registry.adapters().len(), 3);
    }

    #[test]
    fn test_webgpu_adapter_provider() {
        let adapter = WebGPUAdapter::new();
        assert_eq!(adapter.provider(), InferenceProvider::WebGPU);
    }

    #[test]
    fn test_cuda_adapter_provider() {
        let adapter = CUDAAdapter::new();
        assert_eq!(adapter.provider(), InferenceProvider::CUDA);
    }

    #[test]
    fn test_remote_adapter_provider() {
        let adapter = RemoteAdapter::new("https://api.example.com".to_string());
        assert_eq!(adapter.provider(), InferenceProvider::Remote);
        assert_eq!(adapter.endpoint(), "https://api.example.com");
    }

    #[test]
    fn test_adapter_execution_locations() {
        assert_eq!(
            WebGPUAdapter::new().execution_location(),
            ExecutionLocation::InBrowser
        );
        assert_eq!(
            CUDAAdapter::new().execution_location(),
            ExecutionLocation::LocalNative
        );
        assert_eq!(
            RemoteAdapter::new("https://api.example.com".to_string()).execution_location(),
            ExecutionLocation::Remote
        );
    }
}
