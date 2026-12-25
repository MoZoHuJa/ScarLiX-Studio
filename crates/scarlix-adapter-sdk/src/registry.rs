//! Built-in adapter registry (guide section 7.6). Discovery sources
//! in the MVP: built-ins only. Manifests are data; executable
//! third-party adapters are not loaded (ADR-005).

use crate::manifest::AdapterManifest;
use crate::DesktopAdapter;

#[derive(Default)]
pub struct AdapterRegistry {
    adapters: Vec<Box<dyn DesktopAdapter>>,
}

impl AdapterRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an adapter; a duplicate id is refused (returns
    /// false) so `get` can never silently shadow (audit S7).
    pub fn register(&mut self, adapter: Box<dyn DesktopAdapter>) -> bool {
        let id = adapter.manifest().id;
        if self.adapters.iter().any(|a| a.manifest().id == id) {
            return false;
        }
        self.adapters.push(adapter);
        true
    }

    pub fn manifests(&self) -> Vec<AdapterManifest> {
        self.adapters.iter().map(|a| a.manifest()).collect()
    }

    pub fn get(&self, id: &str) -> Option<&dyn DesktopAdapter> {
        self.adapters
            .iter()
            .find(|a| a.manifest().id == id)
            .map(|a| a.as_ref())
    }

    pub fn adapters(&self) -> Vec<&dyn DesktopAdapter> {
        self.adapters.iter().map(|a| a.as_ref()).collect()
    }

    /// Verified shell-switching descriptors from all adapters (L1).
    pub fn shell_descriptors(&self) -> Vec<scarlix_core::shell::ShellDescriptor> {
        self.adapters
            .iter()
            .filter_map(|a| a.shell_descriptor())
            .collect()
    }

    pub fn len(&self) -> usize {
        self.adapters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.adapters.is_empty()
    }
}
