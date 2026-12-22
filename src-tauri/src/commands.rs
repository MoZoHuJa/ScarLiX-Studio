//! Narrow, typed Tauri commands (guide section 17). The frontend gets
//! no generic shell or filesystem access; every command validates its
//! inputs and returns a structured result.

use std::path::PathBuf;

use scarlix_core::project::ProjectType;
use scarlix_core::storage;
use scarlix_core::theme_engine;
use scarlix_core::{
    ExportApplyReport, ExportPlan, ProjectError, ProjectManifest, ProjectMeta, ProjectSummary,
    ThemeTokens, TokenMetadata,
};
use serde::Serialize;

/// Sample project embedded from the repository examples, parsed and
/// validated through scarlix-core so the UI exercises the real model.
const SAMPLE_MANIFEST: &str = include_str!("../../examples/themes/midnight/project.sudp.json");
const SAMPLE_TOKENS: &str = include_str!("../../examples/themes/midnight/theme/tokens.json");

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentInfo {
    pub app_version: String,
    pub core_version: String,
    pub os: String,
    pub arch: String,
    pub session_type: Option<String>,
    pub current_desktop: Option<String>,
    pub wayland_display: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationIssue {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationReport {
    pub valid: bool,
    pub errors: Vec<ValidationIssue>,
}

/// Structured command error with a stable machine-readable code
/// (guide section 17 error envelope).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub code: String,
    pub message: String,
    pub issues: Vec<ValidationIssue>,
}

impl CommandError {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            issues: Vec::new(),
        }
    }
}

impl From<ProjectError> for CommandError {
    fn from(e: ProjectError) -> Self {
        Self {
            code: e.code.to_string(),
            message: e.message,
            issues: e
                .issues
                .into_iter()
                .map(|i| ValidationIssue {
                    path: i.path,
                    message: i.message,
                })
                .collect(),
        }
    }
}

/// A loaded project as the UI sees it: where it lives, its manifest
/// and theme tokens, and a summary. Saving sends manifest+tokens back
/// to `project_save`; the backend re-validates everything.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    pub path: String,
    pub manifest: ProjectManifest,
    pub tokens: Option<ThemeTokens>,
    pub summary: ProjectSummary,
}

fn project_view(path: &str, data: scarlix_core::ProjectData) -> Result<ProjectView, CommandError> {
    let summary = storage::project_summary(&expand_path(path)?)?;
    Ok(ProjectView {
        path: path.to_string(),
        manifest: data.manifest,
        tokens: data.tokens,
        summary,
    })
}

/// The path is chosen by the user in the UI; the backend only expands
/// a leading `~/` and validates that it is non-empty. All filesystem
/// safety (no overwrite, traversal refusal, atomic writes) is
/// enforced in scarlix-core, not by trusting this path.
fn expand_path(path: &str) -> Result<PathBuf, CommandError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(CommandError::new(
            "PATH_EMPTY",
            "project path must not be empty",
        ));
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = env_var("HOME") {
            return Ok(PathBuf::from(home).join(rest));
        }
    }
    Ok(PathBuf::from(trimmed))
}

fn sample_tokens() -> Result<ThemeTokens, CommandError> {
    theme_sample_tokens()
}

#[tauri::command]
pub fn project_create(path: String, name: String, id: String) -> Result<ProjectView, CommandError> {
    let dir = expand_path(&path)?;
    let meta = ProjectMeta {
        id,
        name,
        description: None,
        version: "0.1.0".into(),
        project_type: ProjectType::Theme,
        license: None,
        authors: Vec::new(),
    };
    let data = storage::create_project(&dir, meta, sample_tokens()?)?;
    project_view(&path, data)
}

#[tauri::command]
pub fn project_open(path: String) -> Result<ProjectView, CommandError> {
    let dir = expand_path(&path)?;
    let data = storage::open_project(&dir)?;
    project_view(&path, data)
}

#[tauri::command]
pub fn project_save(
    path: String,
    manifest: ProjectManifest,
    tokens: Option<ThemeTokens>,
) -> Result<ProjectView, CommandError> {
    let dir = expand_path(&path)?;
    let data = storage::save_project(&dir, &manifest, tokens.as_ref())?;
    project_view(&path, data)
}

#[tauri::command]
pub fn project_validate(path: String) -> Result<ValidationReport, CommandError> {
    let dir = expand_path(&path)?;
    let issues = storage::validate_project(&dir)?;
    Ok(ValidationReport {
        valid: issues.is_empty(),
        errors: issues
            .into_iter()
            .map(|e| ValidationIssue {
                path: e.path,
                message: e.message,
            })
            .collect(),
    })
}

#[tauri::command]
pub fn project_get_summary(path: String) -> Result<ProjectSummary, CommandError> {
    let dir = expand_path(&path)?;
    Ok(storage::project_summary(&dir)?)
}

fn env_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

#[tauri::command]
pub fn app_get_environment() -> EnvironmentInfo {
    EnvironmentInfo {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        core_version: scarlix_core::VERSION.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        session_type: env_var("XDG_SESSION_TYPE"),
        current_desktop: env_var("XDG_CURRENT_DESKTOP"),
        wayland_display: env_var("WAYLAND_DISPLAY"),
    }
}

#[tauri::command]
pub fn sudp_validate_manifest(manifest_json: String) -> Result<ValidationReport, CommandError> {
    if manifest_json.trim().is_empty() {
        return Err(CommandError::new(
            "MANIFEST_EMPTY",
            "manifest JSON must not be empty",
        ));
    }
    let errors = match ProjectManifest::from_json(&manifest_json) {
        Ok(manifest) => manifest.validate(),
        Err(e) => vec![e],
    };
    Ok(ValidationReport {
        valid: errors.is_empty(),
        errors: errors
            .into_iter()
            .map(|e| ValidationIssue {
                path: e.path,
                message: e.message,
            })
            .collect(),
    })
}

#[tauri::command]
pub fn sudp_sample_manifest() -> String {
    SAMPLE_MANIFEST.to_string()
}

#[tauri::command]
pub fn theme_sample_tokens() -> Result<ThemeTokens, CommandError> {
    let tokens = ThemeTokens::from_json(SAMPLE_TOKENS)
        .map_err(|e| CommandError::new("SAMPLE_TOKENS_INVALID", e.to_string()))?;
    let errors = tokens.validate();
    if errors.is_empty() {
        Ok(tokens)
    } else {
        Err(CommandError::new(
            "SAMPLE_TOKENS_INVALID",
            errors
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; "),
        ))
    }
}

#[tauri::command]
pub fn theme_get_token_metadata() -> Vec<TokenMetadata> {
    theme_engine::token_metadata()
}

#[tauri::command]
pub fn theme_validate(tokens: ThemeTokens) -> ValidationReport {
    let errors = tokens.validate();
    ValidationReport {
        valid: errors.is_empty(),
        errors: errors
            .into_iter()
            .map(|e| ValidationIssue {
                path: e.path,
                message: e.message,
            })
            .collect(),
    }
}

/// Plan a universal theme export of the given (possibly unsaved)
/// manifest+tokens into `dest_path`. Planning never writes; the UI
/// shows the plan and diff before `theme_apply_export` is called.
#[tauri::command]
pub fn theme_plan_export(
    manifest: ProjectManifest,
    tokens: ThemeTokens,
    dest_path: String,
) -> Result<ExportPlan, CommandError> {
    let dest = expand_path(&dest_path)?;
    Ok(theme_engine::plan_export(&manifest, &tokens, &dest)?)
}

/// Apply a plan previously returned by `theme_plan_export`.
/// Replacing existing files requires `approve_overwrite`; the core
/// re-validates the plan and refuses stale or altered plans.
#[tauri::command]
pub fn theme_apply_export(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    Ok(theme_engine::apply_export(&plan, approve_overwrite)?)
}

// --- Adapter SDK commands (Milestone D, guide sections 7/17) ---

use scarlix_adapter_sdk::{
    AdapterManifest, AdapterRegistry, CapabilityReport, CompatibilityReport,
    EnvironmentInfo as AdapterEnvironment, ProjectInput,
};

fn adapter_registry() -> AdapterRegistry {
    let mut registry = AdapterRegistry::new();
    registry.register(Box::new(scarlix_adapter_noctalia::NoctaliaAdapter));
    registry.register(Box::new(example_adapter::ExampleAdapter));
    registry
}

fn get_adapter<'a>(
    registry: &'a AdapterRegistry,
    adapter_id: &str,
) -> Result<&'a dyn scarlix_adapter_sdk::DesktopAdapter, CommandError> {
    registry.get(adapter_id).ok_or_else(|| {
        CommandError::new(
            "ADAPTER_NOT_FOUND",
            format!("unknown adapter {adapter_id:?}"),
        )
    })
}

#[tauri::command]
pub fn adapter_list() -> Vec<AdapterManifest> {
    adapter_registry().manifests()
}

#[tauri::command]
pub fn adapter_get_manifest(adapter_id: String) -> Result<AdapterManifest, CommandError> {
    let registry = adapter_registry();
    Ok(get_adapter(&registry, &adapter_id)?.manifest())
}

#[tauri::command]
pub fn adapter_detect_environment(adapter_id: String) -> Result<AdapterEnvironment, CommandError> {
    let registry = adapter_registry();
    Ok(get_adapter(&registry, &adapter_id)?.detect_environment())
}

#[tauri::command]
pub fn adapter_get_capabilities(adapter_id: String) -> Result<CapabilityReport, CommandError> {
    let registry = adapter_registry();
    Ok(get_adapter(&registry, &adapter_id)?.capabilities())
}

#[tauri::command]
pub fn adapter_validate_project(
    adapter_id: String,
    manifest: ProjectManifest,
    tokens: Option<ThemeTokens>,
) -> Result<CompatibilityReport, CommandError> {
    let registry = adapter_registry();
    let adapter = get_adapter(&registry, &adapter_id)?;
    Ok(adapter.validate_project(&ProjectInput {
        manifest: &manifest,
        tokens: tokens.as_ref(),
    }))
}

/// Plan an adapter export of the (possibly unsaved) manifest+tokens.
/// Planning never writes and never touches live target configuration.
#[tauri::command]
pub fn adapter_plan_export(
    adapter_id: String,
    manifest: ProjectManifest,
    tokens: ThemeTokens,
    dest_path: String,
) -> Result<ExportPlan, CommandError> {
    let registry = adapter_registry();
    let adapter = get_adapter(&registry, &adapter_id)?;
    let dest = expand_path(&dest_path)?;
    Ok(adapter.plan_export(
        &ProjectInput {
            manifest: &manifest,
            tokens: Some(&tokens),
        },
        &dest,
    )?)
}

/// Apply an adapter plan. The core re-validates paths, hashes and
/// staleness; replacing files requires explicit approval. The
/// adapter's own planned content is re-checked by shape: palette /
/// theme JSON must parse.
#[tauri::command]
pub fn adapter_apply_export(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    Ok(theme_engine::apply_export_plan(
        &plan,
        approve_overwrite,
        &|file| {
            if file.relative_path.ends_with(".json") {
                serde_json::from_str::<serde_json::Value>(&file.content).map_err(|e| {
                    ProjectError::new(
                        "EXPORT_PLAN_INVALID",
                        format!("planned {} is not valid JSON: {e}", file.relative_path),
                    )
                })?;
            }
            Ok(())
        },
    )?)
}

// --- Widget / Plugin commands (Milestone E, guide sections 9/10/17) ---
//
// Validation and export planning only. No command executes plugin
// code, installs a plugin, or touches live target configuration.

use scarlix_core::permissions::known_permissions;
use scarlix_core::widget::plan_widget_export;
use scarlix_core::{PermissionInfo, PluginManifest, WidgetDescriptor};

const SAMPLE_WIDGET: &str = include_str!("../../examples/widgets/system-monitor/widget.json");
const SAMPLE_PLUGIN: &str = include_str!("../../examples/plugins/example-plugin/plugin.json");

fn report_from(errors: Vec<scarlix_core::ValidationError>) -> ValidationReport {
    ValidationReport {
        valid: errors.is_empty(),
        errors: errors
            .into_iter()
            .map(|e| ValidationIssue {
                path: e.path,
                message: e.message,
            })
            .collect(),
    }
}

#[tauri::command]
pub fn widget_sample() -> String {
    SAMPLE_WIDGET.to_string()
}

#[tauri::command]
pub fn plugin_sample() -> String {
    SAMPLE_PLUGIN.to_string()
}

#[tauri::command]
pub fn widget_validate(widget_json: String) -> Result<ValidationReport, CommandError> {
    if widget_json.trim().is_empty() {
        return Err(CommandError::new(
            "WIDGET_EMPTY",
            "widget descriptor JSON must not be empty",
        ));
    }
    let errors = match WidgetDescriptor::from_json(&widget_json) {
        Ok(descriptor) => descriptor.validate(),
        Err(e) => vec![e],
    };
    Ok(report_from(errors))
}

#[tauri::command]
pub fn plugin_validate(plugin_json: String) -> Result<ValidationReport, CommandError> {
    if plugin_json.trim().is_empty() {
        return Err(CommandError::new(
            "PLUGIN_EMPTY",
            "plugin manifest JSON must not be empty",
        ));
    }
    let errors = match PluginManifest::from_json(&plugin_json) {
        Ok(manifest) => manifest.validate(),
        Err(e) => vec![e],
    };
    Ok(report_from(errors))
}

/// Permission vocabulary with descriptions, for the permissions
/// viewer. Single source of truth lives in scarlix-core.
#[tauri::command]
pub fn permissions_list() -> Vec<PermissionInfo> {
    known_permissions()
}

/// Plan a widget export. `target` is `universal` (canonical SUDP
/// descriptor) or `scarlix.noctalia` (verified plugin scaffold;
/// requires the universal plugin manifest). Planning never writes
/// and never executes generated code.
#[tauri::command]
pub fn widget_plan_export(
    widget: WidgetDescriptor,
    plugin: Option<PluginManifest>,
    target: String,
    dest_path: String,
) -> Result<ExportPlan, CommandError> {
    let dest = expand_path(&dest_path)?;
    match target.as_str() {
        "universal" => Ok(plan_widget_export(&widget, &dest)?),
        "scarlix.noctalia" => {
            let plugin = plugin.ok_or_else(|| {
                CommandError::new(
                    "PLUGIN_MANIFEST_REQUIRED",
                    "Noctalia scaffold export requires a universal plugin manifest",
                )
            })?;
            Ok(
                scarlix_adapter_noctalia::plugin_scaffold::plan_noctalia_widget_export(
                    &plugin, &widget, &dest,
                )?,
            )
        }
        other => Err(CommandError::new(
            "EXPORT_TARGET_UNKNOWN",
            format!("unknown widget export target {other:?}"),
        )),
    }
}

/// Apply a widget export plan. Replacing files requires explicit
/// approval; the core re-validates paths, hashes and staleness.
#[tauri::command]
pub fn widget_apply_export(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    Ok(theme_engine::apply_export_plan(
        &plan,
        approve_overwrite,
        &|file| {
            if file.relative_path.ends_with(".json") {
                serde_json::from_str::<serde_json::Value>(&file.content).map_err(|e| {
                    ProjectError::new(
                        "EXPORT_PLAN_INVALID",
                        format!("planned {} is not valid JSON: {e}", file.relative_path),
                    )
                })?;
            }
            Ok(())
        },
    )?)
}

/// Per-feature compatibility of a widget descriptor with the
/// Noctalia scaffold (honest statuses, no single percentage).
#[tauri::command]
pub fn widget_compatibility_report(
    widget: WidgetDescriptor,
) -> Result<CompatibilityReport, CommandError> {
    let issues = widget.validate();
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues).into());
    }
    Ok(scarlix_adapter_noctalia::plugin_scaffold::widget_compatibility_report(&widget))
}

// --- AI + Package commands (Milestone F, guide sections 13/14/17) ---
//
// AI: the frontend holds provider configuration (never a key — only
// the name of an environment variable), must preview the exact
// request, and must pass explicit consent before anything is sent.
// Proposals are validated in core and applied only by the user
// through the existing save flow. Packages: inspect/plan never
// extract or execute; apply re-verifies in core.

use scarlix_core::ai;
use scarlix_core::package;
use scarlix_core::{
    AiCapabilities, AiError, AiProviderConfig, AiRequestPreview, InstallPlan, InstallReport,
    PackageExportReport, PackageInspect, ThemeProposal, UninstallPlan, UninstallReport,
};

impl From<AiError> for CommandError {
    fn from(e: AiError) -> Self {
        Self {
            code: e.code.to_string(),
            message: e.message,
            issues: Vec::new(),
        }
    }
}

/// Capabilities for the providers the UI has configured. Stateless:
/// configuration (without any key) lives in the frontend.
#[tauri::command]
pub fn ai_list_providers(
    configs: Vec<AiProviderConfig>,
) -> Result<Vec<AiCapabilities>, CommandError> {
    configs
        .into_iter()
        .map(|config| {
            let provider = scarlix_core::OpenAiCompatibleProvider::new(config)?;
            Ok(scarlix_core::AiProvider::capabilities(&provider))
        })
        .collect()
}

/// Validate a provider configuration. With `probe`, also contacts
/// `GET /models` on the endpoint (no project data is sent) and
/// reports whether the configured model is listed.
#[tauri::command]
pub fn ai_validate_provider(
    config: AiProviderConfig,
    probe: bool,
) -> Result<AiCapabilities, CommandError> {
    let provider = scarlix_core::OpenAiCompatibleProvider::new(config)?;
    let mut capabilities = scarlix_core::AiProvider::capabilities(&provider);
    if probe {
        capabilities.warnings.extend(provider.probe()?);
    }
    Ok(capabilities)
}

/// Exact request preview for the consent gate: provider, endpoint,
/// model and the verbatim system/prompt that would be sent.
#[tauri::command]
pub fn ai_preview_request(
    config: AiProviderConfig,
    brief: String,
    current_tokens: Option<ThemeTokens>,
) -> Result<AiRequestPreview, CommandError> {
    Ok(ai::preview_theme_request(
        &config,
        &brief,
        current_tokens.as_ref(),
    )?)
}

/// Generate a validated theme proposal. Refuses without explicit
/// consent; the proposal is never applied here.
#[tauri::command]
pub fn ai_generate_proposal(
    config: AiProviderConfig,
    brief: String,
    current_tokens: Option<ThemeTokens>,
    consent: bool,
) -> Result<ThemeProposal, CommandError> {
    let provider = scarlix_core::OpenAiCompatibleProvider::new(config)?;
    Ok(ai::generate_theme_proposal(
        &provider,
        &brief,
        current_tokens.as_ref(),
        consent,
    )?)
}

/// Export the project at `project_path` as a deterministic package
/// archive at `dest_path`. Replacing an existing archive needs
/// explicit approval.
#[tauri::command]
pub fn package_export(
    project_path: String,
    dest_path: String,
    permissions: Vec<String>,
    approve_overwrite: bool,
) -> Result<PackageExportReport, CommandError> {
    let project = expand_path(&project_path)?;
    let dest = expand_path(&dest_path)?;
    Ok(package::export_project_package(
        &project,
        &dest,
        &permissions,
        approve_overwrite,
    )?)
}

/// Inspect a package archive: manifest, checksums, warnings.
/// Extracts and executes nothing.
#[tauri::command]
pub fn package_inspect(archive_path: String) -> Result<PackageInspect, CommandError> {
    let archive = expand_path(&archive_path)?;
    Ok(package::inspect_package(&archive)?)
}

#[tauri::command]
pub fn package_install_plan(
    archive_path: String,
    install_root: String,
) -> Result<InstallPlan, CommandError> {
    let archive = expand_path(&archive_path)?;
    let root = expand_path(&install_root)?;
    Ok(package::plan_install(&archive, &root)?)
}

#[tauri::command]
pub fn package_install_apply(
    plan: InstallPlan,
    approve_overwrite: bool,
) -> Result<InstallReport, CommandError> {
    Ok(package::apply_install(&plan, approve_overwrite)?)
}

#[tauri::command]
pub fn package_uninstall_plan(
    install_root: String,
    package_id: String,
    version: String,
) -> Result<UninstallPlan, CommandError> {
    let root = expand_path(&install_root)?;
    Ok(package::plan_uninstall(&root, &package_id, &version)?)
}

#[tauri::command]
pub fn package_uninstall_apply(
    plan: UninstallPlan,
    approve_modified: bool,
) -> Result<UninstallReport, CommandError> {
    Ok(package::apply_uninstall(&plan, approve_modified)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_reports_versions() {
        let env = app_get_environment();
        assert_eq!(env.app_version, env!("CARGO_PKG_VERSION"));
        assert!(!env.os.is_empty());
        assert!(!env.arch.is_empty());
    }

    #[test]
    fn sample_manifest_validates() {
        let report = sudp_validate_manifest(sudp_sample_manifest()).unwrap();
        assert!(report.valid, "errors: {:?}", report.errors.len());
    }

    #[test]
    fn empty_manifest_is_structured_error() {
        let err = sudp_validate_manifest("  ".into()).unwrap_err();
        assert_eq!(err.code, "MANIFEST_EMPTY");
    }

    #[test]
    fn invalid_manifest_reports_issues() {
        let report = sudp_validate_manifest("{}".into()).unwrap();
        assert!(!report.valid);
        assert!(!report.errors.is_empty());
    }

    #[test]
    fn sample_tokens_parse_and_validate() {
        let tokens = theme_sample_tokens().unwrap();
        assert_eq!(tokens.colors.len(), 12);
    }

    fn temp_project_path(label: &str) -> String {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "scarlix-commands-test-{label}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.display().to_string()
    }

    #[test]
    fn project_create_open_save_validate_summary() {
        let path = temp_project_path("roundtrip");
        let created =
            project_create(path.clone(), "Test".into(), "org.example.test-theme".into()).unwrap();
        assert_eq!(created.summary.name, "Test");
        assert_eq!(created.summary.color_count, 12);

        // Creating again over the same directory must refuse, not overwrite.
        let err =
            project_create(path.clone(), "Again".into(), "org.example.again".into()).unwrap_err();
        assert_eq!(err.code, "PROJECT_DIR_NOT_EMPTY");

        let opened = project_open(path.clone()).unwrap();
        let mut manifest = opened.manifest.clone();
        manifest.project.name = "Renamed".into();
        let saved = project_save(path.clone(), manifest, opened.tokens.clone()).unwrap();
        assert_eq!(saved.summary.name, "Renamed");

        assert!(project_validate(path.clone()).unwrap().valid);
        assert_eq!(project_get_summary(path.clone()).unwrap().name, "Renamed");
        let _ = std::fs::remove_dir_all(&path);
    }

    #[test]
    fn project_open_missing_is_structured_error() {
        let path = temp_project_path("missing");
        let err = project_open(path).unwrap_err();
        assert_eq!(err.code, "MANIFEST_NOT_FOUND");
        let err = project_open("   ".into()).unwrap_err();
        assert_eq!(err.code, "PATH_EMPTY");
    }

    #[test]
    fn project_create_invalid_id_reports_issues() {
        let path = temp_project_path("badid");
        let err = project_create(path.clone(), "Bad".into(), "Not An Id!".into()).unwrap_err();
        assert_eq!(err.code, "PROJECT_INVALID");
        assert!(!err.issues.is_empty());
        let _ = std::fs::remove_dir_all(&path);
    }

    #[test]
    fn theme_metadata_and_validation() {
        let metadata = theme_get_token_metadata();
        assert_eq!(metadata.len(), 29);
        assert!(metadata
            .iter()
            .any(|m| m.path == "colors.primary" && m.kind == "color"));
        let tokens = theme_sample_tokens().unwrap();
        assert!(theme_validate(tokens.clone()).valid);
        let mut bad = tokens;
        bad.colors.insert("primary".into(), "purple".into());
        let report = theme_validate(bad);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.path == "colors.primary"));
    }

    #[test]
    fn theme_export_plan_and_apply() {
        let path = temp_project_path("export-src");
        let created =
            project_create(path.clone(), "Test".into(), "org.example.test-theme".into()).unwrap();
        let dest = temp_project_path("export-dest");
        let plan = theme_plan_export(
            created.manifest.clone(),
            created.tokens.clone().unwrap(),
            dest.clone(),
        )
        .unwrap();
        assert!(plan.files.iter().all(|f| f.action == "create"));
        let report = theme_apply_export(plan, false).unwrap();
        assert_eq!(report.written.len(), 2);
        assert!(std::path::Path::new(&dest)
            .join("theme/tokens.json")
            .is_file());
        assert!(std::path::Path::new(&dest)
            .join("scarlix-export.json")
            .is_file());

        // Second export with a changed color needs approval to replace.
        let mut changed = created.tokens.clone().unwrap();
        changed.colors.insert("primary".into(), "#FF0000".into());
        let plan = theme_plan_export(created.manifest.clone(), changed, dest.clone()).unwrap();
        assert!(plan.files.iter().any(|f| f.action == "replace"));
        let err = theme_apply_export(plan.clone(), false).unwrap_err();
        assert_eq!(err.code, "EXPORT_OVERWRITE_NOT_APPROVED");
        assert_eq!(theme_apply_export(plan, true).unwrap().written.len(), 2);
        let _ = std::fs::remove_dir_all(&path);
        let _ = std::fs::remove_dir_all(&dest);
    }
    #[test]
    fn adapter_list_and_manifest() {
        let manifests = adapter_list();
        assert_eq!(manifests.len(), 2);
        let noctalia = adapter_get_manifest("scarlix.noctalia".into()).unwrap();
        assert_eq!(noctalia.targets[0].version.tested, vec!["5.8.0"]);
        assert!(noctalia.capabilities.theme.export);
        let err = adapter_get_manifest("nope.nope".into()).unwrap_err();
        assert_eq!(err.code, "ADAPTER_NOT_FOUND");
    }

    #[test]
    fn adapter_capabilities_and_compatibility() {
        let caps = adapter_get_capabilities("scarlix.noctalia".into()).unwrap();
        assert!(caps.capabilities.iter().any(|c| c.id == "theme.colors"));
        let path = temp_project_path("adapter-compat");
        let created =
            project_create(path.clone(), "Test".into(), "org.example.test-theme".into()).unwrap();
        let report = adapter_validate_project(
            "scarlix.noctalia".into(),
            created.manifest.clone(),
            created.tokens.clone(),
        )
        .unwrap();
        assert!(!report.findings.is_empty());
        let _ = std::fs::remove_dir_all(&path);
    }

    #[test]
    fn adapter_noctalia_export_plan_and_apply() {
        let path = temp_project_path("adapter-export-src");
        let created = project_create(
            path.clone(),
            "Midnight".into(),
            "org.example.midnight".into(),
        )
        .unwrap();
        let dest = temp_project_path("adapter-export-dest");
        let plan = adapter_plan_export(
            "scarlix.noctalia".into(),
            created.manifest.clone(),
            created.tokens.clone().unwrap(),
            dest.clone(),
        )
        .unwrap();
        assert_eq!(plan.adapter_id, "scarlix.noctalia");
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == "palettes/Midnight.json"));
        let report = adapter_apply_export(plan, false).unwrap();
        assert_eq!(report.written.len(), 2);
        let palette =
            std::fs::read_to_string(std::path::Path::new(&dest).join("palettes/Midnight.json"))
                .unwrap();
        let value: serde_json::Value = serde_json::from_str(&palette).unwrap();
        assert_eq!(value["version"], 2);
        assert_eq!(value["dark"]["primary"], "#9B87FF");
        let _ = std::fs::remove_dir_all(&path);
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn widget_and_plugin_samples_validate() {
        assert!(widget_validate(widget_sample()).unwrap().valid);
        assert!(plugin_validate(plugin_sample()).unwrap().valid);
        assert_eq!(
            widget_validate(" ".into()).unwrap_err().code,
            "WIDGET_EMPTY"
        );
        assert_eq!(
            plugin_validate(" ".into()).unwrap_err().code,
            "PLUGIN_EMPTY"
        );
        let bad = widget_validate(r#"{"schemaVersion":"1.0.0"}"#.into()).unwrap();
        assert!(!bad.valid);
        assert_eq!(permissions_list().len(), 10);
    }

    #[test]
    fn widget_universal_and_noctalia_export() {
        let widget = WidgetDescriptor::from_json(&widget_sample()).unwrap();
        let plugin = PluginManifest::from_json(&plugin_sample()).unwrap();

        let dest = temp_project_path("widget-universal");
        let plan =
            widget_plan_export(widget.clone(), None, "universal".into(), dest.clone()).unwrap();
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == "widgets/system-monitor/widget.json"));
        assert_eq!(widget_apply_export(plan, false).unwrap().written.len(), 2);
        let _ = std::fs::remove_dir_all(&dest);

        // Noctalia scaffold requires the plugin manifest.
        let dest = temp_project_path("widget-noctalia");
        let err = widget_plan_export(
            widget.clone(),
            None,
            "scarlix.noctalia".into(),
            dest.clone(),
        )
        .unwrap_err();
        assert_eq!(err.code, "PLUGIN_MANIFEST_REQUIRED");
        let plan = widget_plan_export(
            widget.clone(),
            Some(plugin),
            "scarlix.noctalia".into(),
            dest.clone(),
        )
        .unwrap();
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == "example-plugin/plugin.toml"));
        assert_eq!(widget_apply_export(plan, false).unwrap().written.len(), 4);
        let toml =
            std::fs::read_to_string(std::path::Path::new(&dest).join("example-plugin/plugin.toml"))
                .unwrap();
        assert!(toml.contains("plugin_api = 3"));
        let _ = std::fs::remove_dir_all(&dest);

        let err = widget_plan_export(widget, None, "waybar".into(), dest).unwrap_err();
        assert_eq!(err.code, "EXPORT_TARGET_UNKNOWN");
    }

    #[test]
    fn widget_compatibility_report_command() {
        let widget = WidgetDescriptor::from_json(&widget_sample()).unwrap();
        let report = widget_compatibility_report(widget).unwrap();
        assert_eq!(report.adapter_id, "scarlix.noctalia");
        assert!(!report.findings.is_empty());
    }

    fn ai_config() -> AiProviderConfig {
        AiProviderConfig {
            id: "local".into(),
            kind: scarlix_core::AiProviderKind::Local,
            endpoint: "http://127.0.0.1:1234/v1".into(),
            model: "test-model".into(),
            api_key_env: None,
            timeout_secs: 10,
            max_response_bytes: 64 * 1024,
        }
    }

    #[test]
    fn ai_provider_listing_validation_and_preview() {
        let listed = ai_list_providers(vec![ai_config()]).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(!listed[0].requires_consent);
        assert!(!listed[0].api_key_configured);

        let caps = ai_validate_provider(ai_config(), false).unwrap();
        assert_eq!(caps.model, "test-model");

        let mut cloud = ai_config();
        cloud.kind = scarlix_core::AiProviderKind::Cloud;
        assert_eq!(
            ai_validate_provider(cloud, false).unwrap_err().code,
            "AI_CONFIG_INVALID"
        );

        let tokens = theme_sample_tokens().unwrap();
        let preview = ai_preview_request(ai_config(), "dark forest".into(), Some(tokens)).unwrap();
        assert!(preview.sends_project_data);
        assert!(preview.prompt.contains("dark forest"));

        // No consent, no network call, structured refusal.
        let err = ai_generate_proposal(ai_config(), "dark".into(), None, false).unwrap_err();
        assert_eq!(err.code, "AI_CONSENT_REQUIRED");
    }

    #[test]
    fn package_export_inspect_install_uninstall_commands() {
        let path = temp_project_path("package-src");
        let created = project_create(
            path.clone(),
            "Midnight".into(),
            "org.example.midnight".into(),
        )
        .unwrap();
        // Created projects have no license yet; packaging must refuse.
        let archive = format!("{path}-pkg.tar.gz");
        let err = package_export(path.clone(), archive.clone(), vec![], false).unwrap_err();
        assert_eq!(err.code, "PACKAGE_LICENSE_MISSING");

        let mut manifest = created.manifest.clone();
        manifest.project.license = Some("MIT".into());
        project_save(path.clone(), manifest, created.tokens.clone()).unwrap();

        let report = package_export(path.clone(), archive.clone(), vec![], false).unwrap();
        assert_eq!(report.manifest.id, "org.example.midnight");
        let inspect = package_inspect(archive.clone()).unwrap();
        assert_eq!(inspect.file_count, 2);

        let root = temp_project_path("package-root");
        let plan = package_install_plan(archive.clone(), root.clone()).unwrap();
        assert!(!plan.needs_overwrite_approval);
        let installed = package_install_apply(plan, false).unwrap();
        assert_eq!(installed.written.len(), 2);

        let uninstall =
            package_uninstall_plan(root.clone(), "org.example.midnight".into(), "0.1.0".into())
                .unwrap();
        let removed = package_uninstall_apply(uninstall, false).unwrap();
        assert_eq!(removed.deleted.len(), 2);

        let _ = std::fs::remove_dir_all(&path);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&archive);
    }
}
