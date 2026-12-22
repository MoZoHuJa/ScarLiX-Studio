//! ScarLiX Studio Adapter SDK (guide section 7, Milestone D).
//!
//! The SDK is a separate crate from `scarlix-core` so third parties
//! depend only on the public contract (manifest, capabilities,
//! compatibility, [`DesktopAdapter`]) plus the core project model —
//! never on application internals. Built-in adapters are compiled in
//! (ADR-005: no native dynamic libraries); external-process or WASM
//! adapters are future options behind this same contract.
//!
//! The trait is synchronous: planning and validation are pure,
//! local, CPU-bound work in the MVP, so async would add a runtime
//! dependency to every adapter for no benefit. If a future adapter
//! needs network I/O, the host will run it on a worker thread.
//! MSRV is the workspace `rust-version` (1.77).

pub mod capability;
pub mod compatibility;
pub mod contract;
pub mod manifest;
pub mod registry;

pub use capability::{CapabilityReport, CapabilitySupport};
pub use compatibility::{CompatibilityFinding, CompatibilityReport, CompatibilityStatus, Severity};
pub use manifest::AdapterManifest;
pub use registry::AdapterRegistry;

use std::path::Path;

use scarlix_core::theme_engine::ExportPlan;
use scarlix_core::{ProjectError, ProjectManifest, ThemeTokens};
use serde::Serialize;

/// SDK contract version. Adapters declare compatibility against this
/// in their manifest (`sdkCompatibility`, e.g. `>=1.0.0 <2.0.0`).
pub const SDK_VERSION: &str = env!("CARGO_PKG_VERSION");

/// What an adapter is asked to work on: the universal project model.
#[derive(Debug, Clone)]
pub struct ProjectInput<'a> {
    pub manifest: &'a ProjectManifest,
    pub tokens: Option<&'a ThemeTokens>,
}

/// Read-only environment detection result. `installed: None` means
/// the adapter cannot tell; it must never guess.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentInfo {
    pub adapter_id: String,
    pub target_id: String,
    pub installed: Option<bool>,
    pub version: Option<String>,
    /// Whether the detected version is in the manifest's tested list.
    pub version_tested: bool,
    pub details: Vec<String>,
}

/// The adapter contract (guide section 7.4). Planning never writes
/// and never mutates live target configuration; the core applies
/// plans after user approval (ADR-004).
pub trait DesktopAdapter: Send + Sync {
    fn manifest(&self) -> AdapterManifest;

    fn detect_environment(&self) -> EnvironmentInfo;

    fn capabilities(&self) -> CapabilityReport;

    /// Per-feature compatibility findings for this project.
    fn validate_project(&self, input: &ProjectInput<'_>) -> CompatibilityReport;

    /// Produce an immutable export plan into `dest_dir`.
    fn plan_export(
        &self,
        input: &ProjectInput<'_>,
        dest_dir: &Path,
    ) -> Result<ExportPlan, ProjectError>;
}
