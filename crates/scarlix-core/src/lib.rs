//! ScarLiX Studio core: the universal SUDP project model and its
//! validation. Target-independent by rule (ADR-003): this crate must
//! never import Noctalia, Waybar, Hyprland, Niri, Quickshell or DMS
//! implementation details. Adapters translate; the core owns the model.

pub mod ai;
pub mod migration;
pub mod package;
pub mod permissions;
pub mod plugin;
pub mod project;
pub mod storage;
pub mod theme;
pub mod theme_engine;
pub mod validate;
pub mod widget;

/// Crate version, reported by the desktop shell diagnostics.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use ai::{
    AiCapabilities, AiError, AiProvider, AiProviderConfig, AiProviderKind, AiRequest,
    AiRequestPreview, AiResponse, OpenAiCompatibleProvider, ThemeProposal,
};
pub use package::{
    InstallPlan, InstallReport, PackageExportReport, PackageInspect, PackageManifest,
    UninstallPlan, UninstallReport,
};
pub use permissions::PermissionInfo;
pub use plugin::PluginManifest;
pub use project::{ProjectManifest, ProjectMeta, ProjectType};
pub use storage::{ProjectData, ProjectError, ProjectSummary};
pub use theme::ThemeTokens;
pub use theme_engine::{ExportApplyReport, ExportPlan, TokenMetadata};
pub use validate::ValidationError;
pub use widget::WidgetDescriptor;
