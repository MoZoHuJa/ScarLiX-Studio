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
pub mod options;
pub mod registry;
pub mod shell_matrix;

pub use capability::{CapabilityReport, CapabilitySupport};
pub use compatibility::{CompatibilityFinding, CompatibilityReport, CompatibilityStatus, Severity};
pub use manifest::AdapterManifest;
pub use options::{
    diff_values, include_wrapper, provenance_header, render_options_json, validate_rendered_config,
    wrap_generated, ConfigFormat, OptionChoice, OptionDiff, OptionField, OptionKind, OptionSchema,
    Provenance,
};
pub use registry::AdapterRegistry;
pub use shell_matrix::{
    assess_plugin_hosts, support_matrix, switchable_shells, PluginCoreNeeds, PluginHostAssessment,
    SupportMatrix,
};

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
    /// `tested` | `untested` | `not-installed` | `unknown`
    /// (Milestone H1). Support is claimed only for tested versions;
    /// anything else carries a warning instead of a guess.
    pub support_status: String,
    /// Human-readable incompatibility warning, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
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

    /// Schema-driven options this adapter declares (Milestone H2).
    /// `None` = the adapter has no user options; Studio then shows
    /// no options form instead of inventing one.
    fn option_schema(&self) -> Option<OptionSchema> {
        None
    }

    /// Validate one rendered config file before a plan is applied
    /// (Milestone H3). The default is the SDK structural check by
    /// file extension; adapters with a verified stricter checker
    /// (e.g. an offline lint) override it.
    fn validate_rendered_config(
        &self,
        relative_path: &str,
        content: &str,
    ) -> Vec<scarlix_core::validate::ValidationError> {
        options::validate_rendered_config(
            ConfigFormat::from_path(relative_path),
            relative_path,
            content,
        )
    }

    /// Shell-switching descriptor for this adapter's target
    /// (Milestone L1). `None` = not a switchable shell, or its
    /// runtime is not verified; the picker then does not offer it.
    fn shell_descriptor(&self) -> Option<scarlix_core::shell::ShellDescriptor> {
        None
    }

    /// Produce an immutable export plan into `dest_dir`.
    fn plan_export(
        &self,
        input: &ProjectInput<'_>,
        dest_dir: &Path,
    ) -> Result<ExportPlan, ProjectError>;
}
