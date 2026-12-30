//! Component-aware model registry.
//!
//! Tracks model components (weights, decoders, configs) independently so a
//! runtime can load and release them on demand and report device/system
//! memory pressure. The registry is pure domain state: it never performs
//! I/O or executes model code. Callers (browser, native, remote adapters)
//! own the actual loading and report byte counts back.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Errors produced by registry operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    /// No component with the given id is registered.
    #[error("model component not found: {0}")]
    NotFound(String),
    /// The component is already loaded.
    #[error("model component already loaded: {0}")]
    AlreadyLoaded(String),
    /// The component is not loaded and cannot be released.
    #[error("model component not loaded: {0}")]
    NotLoaded(String),
    /// Loading the component would exceed the configured memory budget.
    #[error("memory budget exceeded: requested {requested} bytes, available {available} bytes")]
    BudgetExceeded { requested: u64, available: u64 },
    /// A component id is already registered.
    #[error("model component already registered: {0}")]
    Duplicate(String),
    /// A component declares zero resident bytes.
    #[error("model component {0} declares zero bytes")]
    ZeroSize(String),
}

/// Load state of a registered component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ComponentState {
    /// Registered but not resident in memory.
    Unloaded,
    /// Resident in device memory (e.g. GPU VRAM).
    LoadedDevice,
    /// Resident in system memory (e.g. CPU RAM).
    LoadedSystem,
}

/// A single model component tracked by the registry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelComponent {
    /// Unique component id within its model.
    pub id: String,
    /// Owning model id.
    pub model_id: String,
    /// Role: weights, decoder, config, tokenizer, auxiliary.
    pub role: String,
    /// Resident size in bytes once loaded.
    pub size_bytes: u64,
    /// Current load state.
    pub state: ComponentState,
    /// Where the component is resident, when loaded.
    pub residency: Option<Residency>,
}

/// Where a loaded component resides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Residency {
    /// Device memory (GPU VRAM).
    Device,
    /// System memory (CPU RAM).
    System,
}

/// Memory accounting snapshot reported by the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryReport {
    /// Bytes resident in device memory.
    pub device_bytes: u64,
    /// Bytes resident in system memory.
    pub system_bytes: u64,
    /// Configured device memory budget, if any.
    pub device_budget_bytes: Option<u64>,
    /// Configured system memory budget, if any.
    pub system_budget_bytes: Option<u64>,
    /// Total device memory capacity (e.g. GPU VRAM), if known.
    pub device_capacity_bytes: Option<u64>,
    /// Total system memory capacity (e.g. CPU RAM), if known.
    pub system_capacity_bytes: Option<u64>,
    /// Number of loaded components.
    pub loaded_components: usize,
}

impl MemoryReport {
    /// Total resident bytes across device and system memory.
    pub fn total_bytes(&self) -> u64 {
        self.device_bytes + self.system_bytes
    }

    /// Remaining device budget, if a budget is configured.
    pub fn device_remaining(&self) -> Option<u64> {
        self.device_budget_bytes?.checked_sub(self.device_bytes)
    }

    /// Remaining system budget, if a budget is configured.
    pub fn system_remaining(&self) -> Option<u64> {
        self.system_budget_bytes?.checked_sub(self.system_bytes)
    }
}

/// Component-aware registry of model components.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelRegistry {
    components: HashMap<String, ModelComponent>,
    device_budget_bytes: Option<u64>,
    system_budget_bytes: Option<u64>,
    device_capacity_bytes: Option<u64>,
    system_capacity_bytes: Option<u64>,
}

impl Default for ModelRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ModelRegistry {
    /// Create an empty registry with no budgets.
    pub fn new() -> Self {
        Self {
            components: HashMap::new(),
            device_budget_bytes: None,
            system_budget_bytes: None,
            device_capacity_bytes: None,
            system_capacity_bytes: None,
        }
    }

    /// Create a registry with memory budgets in bytes.
    pub fn with_budgets(
        device_budget_bytes: Option<u64>,
        system_budget_bytes: Option<u64>,
    ) -> Self {
        Self {
            components: HashMap::new(),
            device_budget_bytes,
            system_budget_bytes,
            device_capacity_bytes: None,
            system_capacity_bytes: None,
        }
    }

    /// Register a component. Fails if the id is already registered or the
    /// component declares zero bytes.
    pub fn register(&mut self, component: ModelComponent) -> Result<(), RegistryError> {
        if component.size_bytes == 0 {
            return Err(RegistryError::ZeroSize(component.id));
        }
        if self.components.contains_key(&component.id) {
            return Err(RegistryError::Duplicate(component.id.clone()));
        }
        if component.state != ComponentState::Unloaded {
            return Err(RegistryError::AlreadyLoaded(component.id.clone()));
        }
        self.components.insert(component.id.clone(), component);
        Ok(())
    }

    /// Load a component on demand into the requested residency.
    ///
    /// Enforces the configured budget for the target residency. Returns the
    /// component's size on success.
    pub fn load(&mut self, id: &str, residency: Residency) -> Result<u64, RegistryError> {
        match self.components.get(id) {
            None => return Err(RegistryError::NotFound(id.to_string())),
            Some(component) if component.state != ComponentState::Unloaded => {
                return Err(RegistryError::AlreadyLoaded(id.to_string()));
            }
            Some(_) => {}
        }
        let size = self.components[id].size_bytes;
        let (budget, resident) = match residency {
            Residency::Device => (self.device_budget_bytes, self.device_bytes()),
            Residency::System => (self.system_budget_bytes, self.system_bytes()),
        };
        if let Some(budget) = budget
            && resident.saturating_add(size) > budget
        {
            return Err(RegistryError::BudgetExceeded {
                requested: size,
                available: budget.saturating_sub(resident),
            });
        }
        let component = self
            .components
            .get_mut(id)
            .expect("component existence checked above");
        component.state = match residency {
            Residency::Device => ComponentState::LoadedDevice,
            Residency::System => ComponentState::LoadedSystem,
        };
        component.residency = Some(residency);
        Ok(size)
    }

    /// Release a loaded component, freeing its resident bytes.
    pub fn release(&mut self, id: &str) -> Result<u64, RegistryError> {
        let component = self
            .components
            .get_mut(id)
            .ok_or_else(|| RegistryError::NotFound(id.to_string()))?;
        if component.state == ComponentState::Unloaded {
            return Err(RegistryError::NotLoaded(id.to_string()));
        }
        component.state = ComponentState::Unloaded;
        component.residency = None;
        Ok(component.size_bytes)
    }

    /// Release all loaded components; returns freed bytes per residency.
    pub fn release_all(&mut self) -> (u64, u64) {
        let mut device = 0u64;
        let mut system = 0u64;
        for component in self.components.values_mut() {
            match component.state {
                ComponentState::LoadedDevice => device += component.size_bytes,
                ComponentState::LoadedSystem => system += component.size_bytes,
                ComponentState::Unloaded => {}
            }
            component.state = ComponentState::Unloaded;
            component.residency = None;
        }
        (device, system)
    }

    /// Look up a registered component.
    pub fn get(&self, id: &str) -> Option<&ModelComponent> {
        self.components.get(id)
    }

    /// List all registered components, sorted by id.
    pub fn list(&self) -> Vec<&ModelComponent> {
        let mut ids: Vec<&String> = self.components.keys().collect();
        ids.sort();
        ids.into_iter().map(|id| &self.components[id]).collect()
    }

    /// List components belonging to a model, sorted by id.
    pub fn list_for_model(&self, model_id: &str) -> Vec<&ModelComponent> {
        let mut found: Vec<&ModelComponent> = self
            .components
            .values()
            .filter(|c| c.model_id == model_id)
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found
    }

    /// Bytes currently resident in device memory.
    pub fn device_bytes(&self) -> u64 {
        self.components
            .values()
            .filter(|c| c.state == ComponentState::LoadedDevice)
            .map(|c| c.size_bytes)
            .sum()
    }

    /// Bytes currently resident in system memory.
    pub fn system_bytes(&self) -> u64 {
        self.components
            .values()
            .filter(|c| c.state == ComponentState::LoadedSystem)
            .map(|c| c.size_bytes)
            .sum()
    }

    /// Snapshot of current memory accounting.
    pub fn memory_report(&self) -> MemoryReport {
        MemoryReport {
            device_bytes: self.device_bytes(),
            system_bytes: self.system_bytes(),
            device_budget_bytes: self.device_budget_bytes,
            system_budget_bytes: self.system_budget_bytes,
            device_capacity_bytes: self.device_capacity_bytes,
            system_capacity_bytes: self.system_capacity_bytes,
            loaded_components: self
                .components
                .values()
                .filter(|c| c.state != ComponentState::Unloaded)
                .count(),
        }
    }

    /// Set the device memory capacity (e.g. GPU VRAM) in bytes.
    pub fn set_device_capacity(&mut self, bytes: Option<u64>) {
        self.device_capacity_bytes = bytes;
    }

    /// Set the system memory capacity (e.g. CPU RAM) in bytes.
    pub fn set_system_capacity(&mut self, bytes: Option<u64>) {
        self.system_capacity_bytes = bytes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn component(id: &str, size: u64) -> ModelComponent {
        ModelComponent {
            id: id.to_string(),
            model_id: "triposr-fp16".to_string(),
            role: "weights".to_string(),
            size_bytes: size,
            state: ComponentState::Unloaded,
            residency: None,
        }
    }

    #[test]
    fn test_register_and_load() {
        let mut registry = ModelRegistry::new();
        registry.register(component("weights", 1024)).unwrap();
        assert_eq!(registry.load("weights", Residency::Device).unwrap(), 1024);
        let report = registry.memory_report();
        assert_eq!(report.device_bytes, 1024);
        assert_eq!(report.system_bytes, 0);
        assert_eq!(report.loaded_components, 1);
        assert_eq!(
            registry.get("weights").unwrap().state,
            ComponentState::LoadedDevice
        );
    }

    #[test]
    fn test_duplicate_register_rejected() {
        let mut registry = ModelRegistry::new();
        registry.register(component("weights", 1024)).unwrap();
        assert_eq!(
            registry.register(component("weights", 2048)),
            Err(RegistryError::Duplicate("weights".to_string()))
        );
    }

    #[test]
    fn test_load_unknown_rejected() {
        let mut registry = ModelRegistry::new();
        assert_eq!(
            registry.load("missing", Residency::Device),
            Err(RegistryError::NotFound("missing".to_string()))
        );
    }

    #[test]
    fn test_double_load_rejected() {
        let mut registry = ModelRegistry::new();
        registry.register(component("weights", 1024)).unwrap();
        registry.load("weights", Residency::Device).unwrap();
        assert_eq!(
            registry.load("weights", Residency::Device),
            Err(RegistryError::AlreadyLoaded("weights".to_string()))
        );
    }

    #[test]
    fn test_release_frees_bytes() {
        let mut registry = ModelRegistry::new();
        registry.register(component("weights", 1024)).unwrap();
        registry.load("weights", Residency::System).unwrap();
        assert_eq!(registry.release("weights").unwrap(), 1024);
        assert_eq!(registry.memory_report().system_bytes, 0);
        assert_eq!(
            registry.release("weights"),
            Err(RegistryError::NotLoaded("weights".to_string()))
        );
    }

    #[test]
    fn test_device_budget_enforced() {
        let mut registry = ModelRegistry::with_budgets(Some(1500), None);
        registry.register(component("a", 1000)).unwrap();
        registry.register(component("b", 1000)).unwrap();
        registry.load("a", Residency::Device).unwrap();
        assert_eq!(
            registry.load("b", Residency::Device),
            Err(RegistryError::BudgetExceeded {
                requested: 1000,
                available: 500
            })
        );
        // System residency is unaffected by the device budget.
        registry.load("b", Residency::System).unwrap();
        assert_eq!(registry.memory_report().system_bytes, 1000);
    }

    #[test]
    fn test_system_budget_enforced() {
        let mut registry = ModelRegistry::with_budgets(None, Some(500));
        registry.register(component("a", 600)).unwrap();
        assert_eq!(
            registry.load("a", Residency::System),
            Err(RegistryError::BudgetExceeded {
                requested: 600,
                available: 500
            })
        );
    }

    #[test]
    fn test_release_all() {
        let mut registry = ModelRegistry::new();
        registry.register(component("a", 100)).unwrap();
        registry.register(component("b", 200)).unwrap();
        registry.register(component("c", 300)).unwrap();
        registry.load("a", Residency::Device).unwrap();
        registry.load("b", Residency::System).unwrap();
        let (device, system) = registry.release_all();
        assert_eq!((device, system), (100, 200));
        assert_eq!(registry.memory_report().loaded_components, 0);
        // Component c was never loaded; release_all is a no-op for it.
        assert_eq!(registry.get("c").unwrap().state, ComponentState::Unloaded);
    }

    #[test]
    fn test_list_for_model() {
        let mut registry = ModelRegistry::new();
        let mut other = component("z", 10);
        other.model_id = "other-model".to_string();
        registry.register(component("b", 20)).unwrap();
        registry.register(component("a", 30)).unwrap();
        registry.register(other).unwrap();
        let ids: Vec<&str> = registry
            .list_for_model("triposr-fp16")
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(ids, vec!["a", "b"]);
    }

    #[test]
    fn test_memory_report_remaining() {
        let mut registry = ModelRegistry::with_budgets(Some(2048), Some(4096));
        registry.register(component("a", 1024)).unwrap();
        registry.load("a", Residency::Device).unwrap();
        let report = registry.memory_report();
        assert_eq!(report.device_remaining(), Some(1024));
        assert_eq!(report.system_remaining(), Some(4096));
        assert_eq!(report.total_bytes(), 1024);
    }

    #[test]
    fn test_zero_size_component_rejected() {
        let mut registry = ModelRegistry::new();
        assert_eq!(
            registry.register(component("empty", 0)),
            Err(RegistryError::ZeroSize("empty".to_string()))
        );
    }
}
