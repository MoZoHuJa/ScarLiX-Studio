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

/// Run a blocking command body on Tauri's blocking thread pool so
/// filesystem, network and other long operations never block the UI
/// thread (audit S11). Command bodies stay synchronous and testable
/// as `*_blocking` functions; the async wrappers below are the only
/// entry points exposed to the frontend.
async fn blocking<T, F>(work: F) -> T
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(work)
        .await
        .expect("blocking command task panicked")
}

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
    // No silent trimming: a path with leading/trailing spaces is a
    // different path (audit N4). `~` alone means HOME; `~user/...`
    // is not expanded and is refused rather than guessed.
    if path.trim().is_empty() {
        return Err(CommandError::new(
            "PATH_EMPTY",
            "project path must not be empty",
        ));
    }
    if path == "~" {
        if let Some(home) = env_var("HOME") {
            return Ok(PathBuf::from(home));
        }
    }
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = env_var("HOME") {
            return Ok(PathBuf::from(home).join(rest));
        }
    }
    if path.starts_with('~') {
        return Err(CommandError::new(
            "PATH_INVALID",
            "~user paths are not expanded; use an absolute path or ~/...",
        ));
    }
    Ok(PathBuf::from(path))
}

fn sample_tokens() -> Result<ThemeTokens, CommandError> {
    theme_sample_tokens_blocking()
}

pub fn project_create_blocking(
    path: String,
    name: String,
    id: String,
) -> Result<ProjectView, CommandError> {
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

pub fn project_open_blocking(path: String) -> Result<ProjectView, CommandError> {
    let dir = expand_path(&path)?;
    let data = storage::open_project(&dir)?;
    project_view(&path, data)
}

pub fn project_save_blocking(
    path: String,
    manifest: ProjectManifest,
    tokens: Option<ThemeTokens>,
) -> Result<ProjectView, CommandError> {
    let dir = expand_path(&path)?;
    let data = storage::save_project(&dir, &manifest, tokens.as_ref())?;
    project_view(&path, data)
}

pub fn project_validate_blocking(path: String) -> Result<ValidationReport, CommandError> {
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

pub fn project_get_summary_blocking(path: String) -> Result<ProjectSummary, CommandError> {
    let dir = expand_path(&path)?;
    Ok(storage::project_summary(&dir)?)
}

fn env_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub fn app_get_environment_blocking() -> EnvironmentInfo {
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

pub fn sudp_validate_manifest_blocking(
    manifest_json: String,
) -> Result<ValidationReport, CommandError> {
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

pub fn sudp_sample_manifest_blocking() -> String {
    SAMPLE_MANIFEST.to_string()
}

pub fn theme_sample_tokens_blocking() -> Result<ThemeTokens, CommandError> {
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

pub fn theme_get_token_metadata_blocking() -> Vec<TokenMetadata> {
    theme_engine::token_metadata()
}

pub fn theme_validate_blocking(tokens: ThemeTokens) -> ValidationReport {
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
pub fn theme_plan_export_blocking(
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
pub fn theme_apply_export_blocking(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    Ok(theme_engine::apply_export(&plan, approve_overwrite)?)
}

// --- Theme Engine runtime + export formats (Milestone J) ---
//
// Palette generation is pure core computation over seeds the user
// chose (wallpaper file, offline palette, hand-entered dominant
// colors). Nothing is downloaded, the wallpaper is read-only and
// never copied, and applying a generated palette only replaces the
// draft tokens in the UI — writing still goes through project save
// or the ADR-004/006 export plan/apply pipeline.

use scarlix_core::export_formats;
use scarlix_core::palette::{self, PaletteMode, ThemeVariant};
use scarlix_core::{
    ExportFormatInfo, GeneratedPalette, ImportedTheme, OfflinePalette, PaletteModeInfo, VariantPair,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteCatalog {
    pub modes: Vec<PaletteModeInfo>,
    pub offline_palettes: Vec<OfflinePalette>,
    /// Honest decoder limits, shown in the UI next to the picker.
    pub image_limits: String,
}

pub fn theme_palette_catalog_blocking() -> PaletteCatalog {
    PaletteCatalog {
        modes: palette::palette_modes(),
        offline_palettes: palette::offline_palettes(),
        image_limits: "Wallpaper decoding: PNG (non-interlaced), PPM and BMP. JPEG/WebP are not decoded (no decoder dependency) — enter dominant colors instead.".into(),
    }
}

fn parse_mode(mode: &str) -> Result<PaletteMode, CommandError> {
    Ok(PaletteMode::parse(mode)?)
}

pub fn theme_generate_from_image_blocking(
    base_tokens: ThemeTokens,
    image_path: String,
    mode: String,
) -> Result<GeneratedPalette, CommandError> {
    let path = expand_path(&image_path)?;
    Ok(palette::generate_from_image_file(
        &base_tokens,
        &path,
        parse_mode(&mode)?,
    )?)
}

pub fn theme_generate_from_seeds_blocking(
    base_tokens: ThemeTokens,
    seed_colors: Vec<String>,
    mode: String,
) -> Result<GeneratedPalette, CommandError> {
    Ok(palette::generate_from_seed_colors(
        &base_tokens,
        &seed_colors,
        parse_mode(&mode)?,
    )?)
}

pub fn theme_generate_offline_blocking(
    base_tokens: ThemeTokens,
    palette_id: String,
    mode: String,
) -> Result<GeneratedPalette, CommandError> {
    Ok(palette::generate_from_offline(
        &base_tokens,
        &palette_id,
        parse_mode(&mode)?,
    )?)
}

/// Atomically specialise the whole token set to dark or light
/// (J3). Same-variant is a verbatim no-op in the core.
pub fn theme_specialize_variant_blocking(
    tokens: ThemeTokens,
    variant: String,
) -> Result<ThemeTokens, CommandError> {
    Ok(palette::specialize_tokens(
        &tokens,
        ThemeVariant::parse(&variant)?,
    )?)
}

pub fn theme_variant_pair_blocking(tokens: ThemeTokens) -> Result<VariantPair, CommandError> {
    Ok(palette::variant_pair(&tokens)?)
}

pub fn theme_export_formats_blocking() -> Vec<ExportFormatInfo> {
    export_formats::export_formats()
}

pub fn theme_plan_format_export_blocking(
    manifest: ProjectManifest,
    tokens: ThemeTokens,
    dest_path: String,
    format: String,
) -> Result<ExportPlan, CommandError> {
    let dest = expand_path(&dest_path)?;
    Ok(export_formats::plan_format_export(
        &manifest, &tokens, &dest, &format,
    )?)
}

pub fn theme_apply_format_export_blocking(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    Ok(export_formats::apply_format_export(
        &plan,
        approve_overwrite,
    )?)
}

pub fn theme_import_colors_blocking(
    json: String,
    fallback_tokens: ThemeTokens,
) -> Result<ImportedTheme, CommandError> {
    Ok(export_formats::parse_colors_json(&json, &fallback_tokens)?)
}

pub fn theme_import_presets_blocking(
    json: String,
    fallback_tokens: ThemeTokens,
) -> Result<Vec<ImportedTheme>, CommandError> {
    Ok(export_formats::parse_presets_json(&json, &fallback_tokens)?)
}

pub fn theme_import_base16_blocking(
    yaml: String,
    fallback_tokens: ThemeTokens,
) -> Result<ImportedTheme, CommandError> {
    Ok(export_formats::parse_base16_yaml(&yaml, &fallback_tokens)?)
}

// --- Adapter SDK commands (Milestone D, guide sections 7/17) ---

use scarlix_adapter_sdk::{
    AdapterManifest, AdapterRegistry, CapabilityReport, CompatibilityReport,
    EnvironmentInfo as AdapterEnvironment, ProjectInput,
};

fn adapter_registry() -> AdapterRegistry {
    let mut registry = AdapterRegistry::new();
    registry.register(Box::new(scarlix_adapter_noctalia::NoctaliaAdapter));
    registry.register(Box::new(scarlix_adapter_caelestia::CaelestiaAdapter));
    registry.register(Box::new(scarlix_adapter_dms::DmsAdapter));
    registry.register(Box::new(scarlix_adapter_waybar::WaybarAdapter));
    registry.register(Box::new(scarlix_adapter_quickshell::QuickshellAdapter));
    registry.register(Box::new(scarlix_adapter_cosmic::CosmicAdapter));
    registry.register(Box::new(scarlix_adapter_driftwm::DriftwmAdapter));
    registry.register(Box::new(scarlix_adapter_mandara::MandaraAdapter));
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

pub fn adapter_list_blocking() -> Vec<AdapterManifest> {
    adapter_registry().manifests()
}

pub fn adapter_get_manifest_blocking(adapter_id: String) -> Result<AdapterManifest, CommandError> {
    let registry = adapter_registry();
    Ok(get_adapter(&registry, &adapter_id)?.manifest())
}

pub fn adapter_detect_environment_blocking(
    adapter_id: String,
) -> Result<AdapterEnvironment, CommandError> {
    let registry = adapter_registry();
    Ok(get_adapter(&registry, &adapter_id)?.detect_environment())
}

pub fn adapter_get_capabilities_blocking(
    adapter_id: String,
) -> Result<CapabilityReport, CommandError> {
    let registry = adapter_registry();
    Ok(get_adapter(&registry, &adapter_id)?.capabilities())
}

pub fn adapter_validate_project_blocking(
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
pub fn adapter_plan_export_blocking(
    adapter_id: String,
    manifest: ProjectManifest,
    tokens: ThemeTokens,
    dest_path: String,
    options: Option<serde_json::Map<String, serde_json::Value>>,
) -> Result<ExportPlan, CommandError> {
    let registry = adapter_registry();
    let adapter = get_adapter(&registry, &adapter_id)?;
    let dest = expand_path(&dest_path)?;
    let input = ProjectInput {
        manifest: &manifest,
        tokens: Some(&tokens),
    };
    // Schema-driven options (Milestone H2): validated against the
    // adapter's declared schema before planning. Adapters with an
    // options-aware planner (Noctalia) receive the values; others
    // must not silently ignore chosen options.
    if let Some(values) = options.filter(|v| !v.is_empty()) {
        if adapter_id == scarlix_adapter_caelestia::ADAPTER_ID {
            return Ok(scarlix_adapter_caelestia::CaelestiaAdapter
                .plan_export_with_options(&input, &dest, &values)?);
        }
        if adapter_id == scarlix_adapter_noctalia::ADAPTER_ID {
            return Ok(scarlix_adapter_noctalia::NoctaliaAdapter
                .plan_export_with_options(&input, &dest, &values)?);
        }
        return Err(CommandError::new(
            "ADAPTER_OPTIONS_UNSUPPORTED",
            format!("adapter {adapter_id:?} does not accept export options yet"),
        ));
    }
    Ok(adapter.plan_export(&input, &dest)?)
}

/// Declared option schema of an adapter (Milestone H2), or null when
/// the adapter declares no user options.
pub fn adapter_options_schema_blocking(
    adapter_id: String,
) -> Result<Option<scarlix_adapter_sdk::OptionSchema>, CommandError> {
    let registry = adapter_registry();
    Ok(get_adapter(&registry, &adapter_id)?.option_schema())
}

/// Try-before-save preview of option values: backend validation,
/// the changed-only diff against defaults, and the deterministic
/// rendered record. Nothing is written.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionsPreview {
    pub valid: bool,
    pub errors: Vec<ValidationIssue>,
    pub changed: Vec<scarlix_adapter_sdk::OptionDiff>,
    pub rendered: String,
}

pub fn adapter_options_preview_blocking(
    adapter_id: String,
    values: serde_json::Map<String, serde_json::Value>,
) -> Result<OptionsPreview, CommandError> {
    let registry = adapter_registry();
    let adapter = get_adapter(&registry, &adapter_id)?;
    let schema = adapter.option_schema().ok_or_else(|| {
        CommandError::new(
            "ADAPTER_OPTIONS_UNSUPPORTED",
            format!("adapter {adapter_id:?} declares no options"),
        )
    })?;
    let errors = schema.validate_values(&values);
    Ok(OptionsPreview {
        valid: errors.is_empty(),
        errors: errors
            .into_iter()
            .map(|e| ValidationIssue {
                path: e.path,
                message: e.message,
            })
            .collect(),
        changed: schema.changed_values(&values),
        rendered: scarlix_adapter_sdk::render_options_json(&schema, &values),
    })
}

/// Apply an adapter plan. The core re-validates paths, hashes and
/// staleness; replacing files requires explicit approval. The
/// adapter's own planned content is re-checked by shape: palette /
/// theme JSON must parse.
pub fn adapter_apply_export_blocking(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    Ok(theme_engine::apply_export_plan(
        &plan,
        approve_overwrite,
        &|file| {
            // H3: rendered configs are validated before writing,
            // by format (JSON fully parsed, TOML structurally).
            let issues = scarlix_adapter_sdk::validate_rendered_config(
                scarlix_adapter_sdk::ConfigFormat::from_path(&file.relative_path),
                &file.relative_path,
                &file.content,
            );
            if issues.is_empty() {
                Ok(())
            } else {
                Err(ProjectError::invalid(issues))
            }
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

pub fn widget_sample_blocking() -> String {
    SAMPLE_WIDGET.to_string()
}

pub fn plugin_sample_blocking() -> String {
    SAMPLE_PLUGIN.to_string()
}

pub fn widget_validate_blocking(widget_json: String) -> Result<ValidationReport, CommandError> {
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

pub fn plugin_validate_blocking(plugin_json: String) -> Result<ValidationReport, CommandError> {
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
pub fn permissions_list_blocking() -> Vec<PermissionInfo> {
    known_permissions()
}

/// Plan a widget export. `target` is `universal` (canonical SUDP
/// descriptor) or `scarlix.noctalia` (verified plugin scaffold;
/// requires the universal plugin manifest). Planning never writes
/// and never executes generated code.
pub fn widget_plan_export_blocking(
    widget: WidgetDescriptor,
    plugin: Option<PluginManifest>,
    target: String,
    dest_path: String,
    plugin_api: Option<u32>,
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
                scarlix_adapter_noctalia::plugin_scaffold::plan_noctalia_widget_export_with_api(
                    &plugin,
                    &widget,
                    &dest,
                    plugin_api.unwrap_or(scarlix_adapter_noctalia::plugin_api::SCAFFOLD_PLUGIN_API),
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
pub fn widget_apply_export_blocking(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    Ok(theme_engine::apply_export_plan(
        &plan,
        approve_overwrite,
        &|file| {
            // H3: rendered configs are validated before writing,
            // by format (JSON fully parsed, TOML structurally).
            let issues = scarlix_adapter_sdk::validate_rendered_config(
                scarlix_adapter_sdk::ConfigFormat::from_path(&file.relative_path),
                &file.relative_path,
                &file.content,
            );
            if issues.is_empty() {
                Ok(())
            } else {
                Err(ProjectError::invalid(issues))
            }
        },
    )?)
}

/// Per-feature compatibility of a widget descriptor with the
/// Noctalia scaffold (honest statuses, no single percentage).
pub fn widget_compatibility_report_blocking(
    widget: WidgetDescriptor,
) -> Result<CompatibilityReport, CommandError> {
    let issues = widget.validate();
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues).into());
    }
    Ok(scarlix_adapter_noctalia::plugin_scaffold::widget_compatibility_report(&widget))
}

/// Assess a required Noctalia plugin API level against a target
/// version (Milestone G). Only the tested version has a verified
/// range; other versions report `unknown`, never a guess.
pub fn noctalia_plugin_api_blocking(
    required_api: u32,
    target_version: Option<String>,
) -> scarlix_adapter_noctalia::plugin_api::PluginApiAssessment {
    scarlix_adapter_noctalia::plugin_api::assess_plugin_api(required_api, target_version.as_deref())
}

/// Assess a detected Noctalia version against the adapter's
/// declared support range (Milestone H1). Only the tested version
/// is claimed compatible.
pub fn noctalia_version_assessment_blocking(
    detected_version: Option<String>,
) -> scarlix_adapter_noctalia::version::VersionAssessment {
    scarlix_adapter_noctalia::version::assess_detected_version(detected_version.as_deref())
}

/// Plugin release checklist (Milestone H4): version sync between
/// plugin.toml/catalog.toml, thumbnail/README/translations,
/// declared dependencies and review rules over entry text. Pure
/// checking — nothing is executed, installed or written.
pub fn plugin_release_checklist_blocking(
    plugin_json: String,
    input: scarlix_adapter_noctalia::release::ReleaseChecklistInput,
) -> Result<scarlix_adapter_noctalia::release::ReleaseChecklist, CommandError> {
    let plugin =
        PluginManifest::from_json(&plugin_json).map_err(|e| ProjectError::invalid(vec![e]))?;
    Ok(scarlix_adapter_noctalia::release::release_checklist(
        &plugin, &input,
    ))
}

// --- Transaction commands (Milestone G, ADR-006) ---
//
// Undo reverses the last committed apply transaction in a
// destination directory (refusing when files changed since apply);
// doctor is a read-only consistency check of the managed-path
// manifest against the disk.

pub fn apply_undo_blocking(
    dest_path: String,
) -> Result<scarlix_core::transaction::UndoReport, CommandError> {
    let dest = expand_path(&dest_path)?;
    Ok(scarlix_core::transaction::undo_last_transaction(&dest)?)
}

pub fn apply_doctor_blocking(
    dest_path: String,
) -> Result<scarlix_core::transaction::DoctorReport, CommandError> {
    let dest = expand_path(&dest_path)?;
    Ok(scarlix_core::transaction::doctor(&dest))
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
use scarlix_core::ai_credentials::{CredentialStore, SecretServiceStore};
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
pub fn ai_list_providers_blocking(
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
pub fn ai_validate_provider_blocking(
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
pub fn ai_preview_request_blocking(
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
pub fn ai_generate_proposal_blocking(
    config: AiProviderConfig,
    brief: String,
    current_tokens: Option<ThemeTokens>,
    consent: bool,
    consent_hash: String,
) -> Result<ThemeProposal, CommandError> {
    // Consent is bound to the previewed request hash (audit V3):
    // a changed brief/tokens/endpoint/model refuses before sending.
    let provider = scarlix_core::OpenAiCompatibleProvider::new(config.clone())?;
    Ok(ai::generate_theme_proposal_consented(
        &provider,
        Some(&config),
        &brief,
        current_tokens.as_ref(),
        consent,
        Some(&consent_hash),
    )?)
}

/// Built-in endpoint profiles (local / home server / cloud opt-in).
pub fn ai_endpoint_profiles_blocking() -> Vec<scarlix_core::AiEndpointProfile> {
    scarlix_core::endpoint_profiles()
}

/// Health check: `GET /models`, model list and latency. No project
/// data is sent. The model may be empty (the built-in profiles
/// ship without one); discovering the offered models is the point.
pub fn ai_health_check_blocking(
    config: AiProviderConfig,
) -> Result<scarlix_core::AiHealth, CommandError> {
    let provider = scarlix_core::OpenAiCompatibleProvider::for_health_check(config)?;
    Ok(provider.health()?)
}

/// Credential status for an account: existence and store
/// availability only, never the key value.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCredentialStatus {
    pub account: String,
    pub store_available: bool,
    pub key_present: bool,
}

pub fn ai_credential_status_blocking(account: String) -> Result<AiCredentialStatus, CommandError> {
    let store = SecretServiceStore;
    Ok(AiCredentialStatus {
        key_present: store.get(&account)?.is_some(),
        store_available: store.available(),
        account,
    })
}

/// Store a key in the OS credential store. The value arrives once
/// from the UI password field and is never returned or logged.
pub fn ai_credential_set_blocking(
    account: String,
    secret: String,
) -> Result<AiCredentialStatus, CommandError> {
    SecretServiceStore.set(&account, &secret)?;
    ai_credential_status_blocking(account)
}

pub fn ai_credential_delete_blocking(account: String) -> Result<AiCredentialStatus, CommandError> {
    SecretServiceStore.delete(&account)?;
    ai_credential_status_blocking(account)
}

/// Export the project at `project_path` as a deterministic package
/// archive at `dest_path`. Replacing an existing archive needs
/// explicit approval.
pub fn package_export_blocking(
    project_path: String,
    dest_path: String,
    permissions: Vec<String>,
    approve_overwrite: bool,
    options: Option<scarlix_core::PackageExportOptions>,
) -> Result<PackageExportReport, CommandError> {
    let project = expand_path(&project_path)?;
    let dest = expand_path(&dest_path)?;
    Ok(package::export_project_package_with_options(
        &project,
        &dest,
        &permissions,
        approve_overwrite,
        &options.unwrap_or_default(),
    )?)
}

/// Inspect a package archive: manifest, checksums, warnings.
/// Extracts and executes nothing.
pub fn package_inspect_blocking(archive_path: String) -> Result<PackageInspect, CommandError> {
    let archive = expand_path(&archive_path)?;
    Ok(package::inspect_package(&archive)?)
}

pub fn package_install_plan_blocking(
    archive_path: String,
    install_root: String,
) -> Result<InstallPlan, CommandError> {
    let archive = expand_path(&archive_path)?;
    let root = expand_path(&install_root)?;
    Ok(package::plan_install(&archive, &root)?)
}

pub fn package_install_apply_blocking(
    plan: InstallPlan,
    approve_overwrite: bool,
) -> Result<InstallReport, CommandError> {
    Ok(package::apply_install(&plan, approve_overwrite)?)
}

pub fn package_uninstall_plan_blocking(
    install_root: String,
    package_id: String,
    version: String,
) -> Result<UninstallPlan, CommandError> {
    let root = expand_path(&install_root)?;
    Ok(package::plan_uninstall(&root, &package_id, &version)?)
}

pub fn package_uninstall_apply_blocking(
    plan: UninstallPlan,
    approve_modified: bool,
) -> Result<UninstallReport, CommandError> {
    Ok(package::apply_uninstall(&plan, approve_modified)?)
}

// --- Package sources, lockfiles, trust (Milestone K) ---
//
// Sources are definitions until the user explicitly refreshes one
// (the only network step, gated by `approve_network`). Catalog
// reading is offline over a local checkout. Component install is
// plan/apply into the Studio library; Studio never enables a
// plugin in Noctalia and never executes plugin code.

use scarlix_core::package_source;
use scarlix_core::{
    ComponentInstallPlan, ComponentInstallReport, InstallDoctorReport, LockfileCheck,
    PackageLockfile, PreStudioRollbackPlan, PreStudioRollbackReport, SourceCatalog,
    SourceDefinition, SourceRefreshReport,
};

/// Built-in source definitions (community-plugins). Metadata only:
/// nothing has been downloaded.
pub fn source_list_default_blocking() -> Vec<SourceDefinition> {
    package_source::default_sources()
}

pub fn source_validate_blocking(source: SourceDefinition) -> ValidationReport {
    report_from(package_source::validate_source(&source))
}

/// Read a source catalog from a local directory / checkout.
/// Offline, read-only.
pub fn source_read_catalog_blocking(
    source: SourceDefinition,
    root_path: String,
) -> Result<SourceCatalog, CommandError> {
    let root = expand_path(&root_path)?;
    Ok(package_source::read_source_catalog(&source, &root)?)
}

/// Refresh a git source into `<cache_root>/<source-id>`. Refused
/// without explicit network approval from the UI.
pub fn source_refresh_blocking(
    source: SourceDefinition,
    cache_root: String,
    approve_network: bool,
) -> Result<SourceRefreshReport, CommandError> {
    let cache = expand_path(&cache_root)?;
    Ok(package_source::refresh_source(
        &source,
        &cache,
        approve_network,
    )?)
}

pub fn source_build_lockfile_blocking(
    source: SourceDefinition,
    catalog: SourceCatalog,
    namespace_ids: Vec<String>,
    channel: String,
) -> Result<PackageLockfile, CommandError> {
    Ok(package_source::build_lockfile(
        &source,
        &catalog,
        &namespace_ids,
        &channel,
    )?)
}

pub fn source_check_lockfile_blocking(
    lockfile: PackageLockfile,
    catalog: SourceCatalog,
) -> LockfileCheck {
    package_source::check_lockfile(&lockfile, &catalog)
}

pub fn component_install_plan_blocking(
    source: SourceDefinition,
    catalog: SourceCatalog,
    namespace_id: String,
    install_root: String,
    trust_level: String,
) -> Result<ComponentInstallPlan, CommandError> {
    let root = expand_path(&install_root)?;
    Ok(package_source::plan_component_install(
        &source,
        &catalog,
        &namespace_id,
        &root,
        &trust_level,
    )?)
}

pub fn component_install_apply_blocking(
    plan: ComponentInstallPlan,
    approve_overwrite: bool,
    acknowledge_unsandboxed: bool,
) -> Result<ComponentInstallReport, CommandError> {
    Ok(package_source::apply_component_install(
        &plan,
        approve_overwrite,
        acknowledge_unsandboxed,
    )?)
}

pub fn component_promote_blocking(
    install_root: String,
    namespace_id: String,
    version: String,
    approve_overwrite: bool,
    acknowledge_unsandboxed: bool,
) -> Result<ComponentInstallReport, CommandError> {
    let root = expand_path(&install_root)?;
    Ok(package_source::promote_component(
        &root,
        &namespace_id,
        &version,
        approve_overwrite,
        acknowledge_unsandboxed,
    )?)
}

pub fn component_discard_blocking(
    install_root: String,
    namespace_id: String,
    version: String,
    approve_modified: bool,
) -> Result<Vec<String>, CommandError> {
    let root = expand_path(&install_root)?;
    Ok(package_source::discard_component(
        &root,
        &namespace_id,
        &version,
        approve_modified,
    )?)
}

/// Read-only doctor over everything Studio installed under a root.
pub fn package_doctor_blocking(install_root: String) -> Result<InstallDoctorReport, CommandError> {
    let root = expand_path(&install_root)?;
    Ok(scarlix_core::doctor_install_root(&root))
}

pub fn package_rollback_plan_blocking(
    install_root: String,
) -> Result<PreStudioRollbackPlan, CommandError> {
    let root = expand_path(&install_root)?;
    Ok(scarlix_core::plan_pre_studio_rollback(&root))
}

pub fn package_rollback_apply_blocking(
    plan: PreStudioRollbackPlan,
    approve_modified: bool,
) -> Result<PreStudioRollbackReport, CommandError> {
    Ok(scarlix_core::package_trust::apply_pre_studio_rollback(
        &plan,
        approve_modified,
    )?)
}

// --- Capture, sanitization checklist, catalog (Milestone I) ---
//
// Capture reads only verified Noctalia sources (config dir +
// custom palette file) and is read-only; unknown appearance is
// reported as unknown. The catalog scans only local sources the
// user names — nothing is downloaded. Try/preview happens in the
// frontend over the tokens returned here; install stays the
// existing package plan/apply flow.

use scarlix_core::capture::CapturedAppearance;
use scarlix_core::catalog::CatalogScan;

pub fn capture_noctalia_live_blocking() -> Result<CapturedAppearance, CommandError> {
    Ok(scarlix_adapter_noctalia::capture::capture_live()?)
}

/// Diff a capture against the open profile's tokens: manual desktop
/// changes show up as proposals, uncaptured tokens as unknown.
pub fn capture_diff_blocking(
    profile: ThemeTokens,
    captured: CapturedAppearance,
) -> scarlix_core::CaptureDiff {
    scarlix_core::diff_capture(&profile, &captured)
}

/// Snapshot a capture into a new SUDP project ("theme from my
/// desktop"). Refuses a non-empty directory; license stays unset
/// until the user decides.
pub fn capture_snapshot_blocking(
    path: String,
    id: String,
    name: String,
    captured: CapturedAppearance,
    fallback: Option<ThemeTokens>,
) -> Result<ProjectView, CommandError> {
    let dir = expand_path(&path)?;
    let data =
        scarlix_core::snapshot_capture_to_project(&dir, &id, &name, &captured, fallback.as_ref())?;
    project_view(&path, data)
}

/// Appearance-only import gate: command/exec/script/autostart keys
/// and secrets anywhere in the document are rejected.
pub fn capture_import_validate_blocking(json: String) -> Result<ValidationReport, CommandError> {
    let value: serde_json::Value = serde_json::from_str(&json).map_err(|e| {
        CommandError::new(
            "IMPORT_INVALID_JSON",
            format!("import is not valid JSON ({e})"),
        )
    })?;
    let issues = scarlix_core::validate_appearance_only(&value);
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

/// The "what is never tracked/exported" checklist (Milestone I2).
pub fn export_checklist_blocking() -> Vec<scarlix_core::sanitize::ChecklistItem> {
    scarlix_core::NOT_TRACKED_CHECKLIST.to_vec()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SanitizationPreview {
    pub cleaned: serde_json::Value,
    pub report: scarlix_core::SanitizationReport,
}

/// Preview exactly what export sanitization would remove from a
/// JSON document, without writing anything.
pub fn sanitize_preview_blocking(json: String) -> Result<SanitizationPreview, CommandError> {
    let value: serde_json::Value = serde_json::from_str(&json).map_err(|e| {
        CommandError::new(
            "IMPORT_INVALID_JSON",
            format!("document is not valid JSON ({e})"),
        )
    })?;
    let (cleaned, findings) = scarlix_core::sanitize::sanitize_value(&value, "document");
    Ok(SanitizationPreview {
        cleaned,
        report: scarlix_core::SanitizationReport::new(findings),
    })
}

/// Scan local catalog sources (project dirs, library dirs, package
/// files) and prepend the bundled Midnight sample. Local only:
/// nothing is fetched, extracted or executed.
pub fn catalog_scan_blocking(sources: Vec<String>) -> Result<CatalogScan, CommandError> {
    let paths: Vec<std::path::PathBuf> = sources
        .iter()
        .map(|s| expand_path(s))
        .collect::<Result<_, _>>()?;
    let mut scan = scarlix_core::scan_catalog(&paths);
    if let Ok(tokens) = sample_tokens() {
        let manifest: ProjectManifest =
            serde_json::from_str(SAMPLE_MANIFEST).expect("sample manifest parses");
        let author = manifest.project.authors.first().map(|a| a.name.clone());
        let (trust, warnings) = scarlix_core::catalog::assess_trust(
            scarlix_core::catalog::CatalogSourceKind::BundledSample,
            author.as_deref(),
            manifest.project.license.as_deref(),
        );
        let dominant = scarlix_core::catalog::dominant_color(&tokens);
        scan.entries.insert(
            0,
            scarlix_core::CatalogEntry {
                id: manifest.project.id.clone(),
                name: manifest.project.name.clone(),
                version: manifest.project.version.clone(),
                author,
                license: manifest.project.license.clone(),
                description: manifest.project.description.clone(),
                dependencies: manifest
                    .targets
                    .iter()
                    .map(|t| t.adapter_id.clone())
                    .collect(),
                permissions: Vec::new(),
                is_dark: scarlix_core::catalog::is_dark_tokens(&tokens),
                hue_family: dominant
                    .as_deref()
                    .and_then(scarlix_core::catalog::hue_family)
                    .map(str::to_string),
                dominant_color: dominant,
                palette: [
                    "background",
                    "surface",
                    "surfaceElevated",
                    "primary",
                    "secondary",
                    "accent",
                    "text",
                ]
                .iter()
                .filter_map(|name| tokens.colors.get(*name).cloned())
                .collect(),
                tokens: Some(tokens),
                source_kind: scarlix_core::catalog::CatalogSourceKind::BundledSample,
                source_path: None,
                trust,
                warnings,
            },
        );
    }
    Ok(scan)
}

// --- Shell switching / profiles (Milestone L) ---

use scarlix_core::profile::{
    compose_profile, merge_keybinds, resolve_bundle, sample_profile, ComposedProfile,
    KeybindMergeReport,
};
use scarlix_core::shell::{
    execute_switch, plan_shell_action, plan_switch, read_running_shell, shell_state_dir,
    ShellAction, ShellDescriptor, SwitchGuard, SwitchPlan, SwitchReport, SystemProcessControl,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellListEntry {
    pub descriptor: ShellDescriptor,
    pub installed: Option<bool>,
    pub support_status: String,
    pub warning: Option<String>,
    /// True only for the shell Studio itself recorded as running
    /// (exact PID in the state file, still alive).
    pub recorded_running: bool,
}

fn shell_state_base() -> Result<PathBuf, CommandError> {
    // XDG spec: relative XDG_STATE_HOME is ignored (audit N4).
    if let Some(state) = env_var("XDG_STATE_HOME").filter(|s| PathBuf::from(s).is_absolute()) {
        return Ok(shell_state_dir(
            &PathBuf::from(state).join("scarlix-studio"),
        ));
    }
    let home = env_var("HOME").ok_or_else(|| {
        CommandError::new("SHELL_STATE", "HOME is not set; cannot locate shell state")
    })?;
    Ok(shell_state_dir(
        &PathBuf::from(home).join(".local/state/scarlix-studio"),
    ))
}

fn recorded_running() -> Option<(ShellDescriptor, u32)> {
    let state_dir = shell_state_base().ok()?;
    let state = read_running_shell(&state_dir)?;
    let registry = adapter_registry();
    let descriptor = registry
        .shell_descriptors()
        .into_iter()
        .find(|d| d.id == state.shell_id)?;
    // Identity must match the recording: a recycled PID is not the
    // shell Studio started and is never signalled (audit K1).
    if scarlix_core::shell::recorded_process_matches(&state) {
        Some((descriptor, state.pid))
    } else {
        None
    }
}

pub fn shell_list_blocking() -> Vec<ShellListEntry> {
    let registry = adapter_registry();
    let running_id = recorded_running().map(|(d, _)| d.id);
    registry
        .adapters()
        .into_iter()
        .filter_map(|adapter| {
            let descriptor = adapter.shell_descriptor()?;
            let env = adapter.detect_environment();
            Some(ShellListEntry {
                recorded_running: running_id.as_deref() == Some(descriptor.id.as_str()),
                descriptor,
                installed: env.installed,
                support_status: env.support_status,
                warning: env.warning,
            })
        })
        .collect()
}

pub fn shell_support_matrix_blocking() -> scarlix_adapter_sdk::SupportMatrix {
    let registry = adapter_registry();
    scarlix_adapter_sdk::support_matrix(&registry.adapters())
}

fn get_shell(shell_id: &str) -> Result<ShellDescriptor, CommandError> {
    adapter_registry()
        .shell_descriptors()
        .into_iter()
        .find(|d| d.id == shell_id)
        .ok_or_else(|| CommandError::new("SHELL_NOT_FOUND", format!("unknown shell {shell_id:?}")))
}

/// Dry-run plan only. Never starts or stops anything.
pub fn shell_plan_switch_blocking(to_shell_id: String) -> Result<SwitchPlan, CommandError> {
    let to = get_shell(&to_shell_id)?;
    let current = recorded_running();
    Ok(plan_switch(current.as_ref().map(|(d, _)| d), &to))
}

/// Execute a switch under the guard. The frontend may set
/// `confirmed_stop_current` only from an explicit confirmation UI;
/// the core re-checks every guard rule before touching a process,
/// and only ever signals the exact PID Studio recorded.
pub fn shell_execute_switch_blocking(
    to_shell_id: String,
    guard: SwitchGuard,
) -> Result<SwitchReport, CommandError> {
    let to = get_shell(&to_shell_id)?;
    let current = recorded_running();
    let state_dir = shell_state_base()?;
    // Unpredictable per-switch token (audit V8).
    let token = {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        std::process::id().hash(&mut hasher);
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
            .hash(&mut hasher);
        format!("studio-{:016x}", hasher.finish())
    };
    let mut control = SystemProcessControl::new();
    Ok(execute_switch(
        current.as_ref().map(|(d, pid)| (d, *pid)),
        &to,
        guard,
        &state_dir,
        &token,
        10,
        &mut control,
        &mut || std::thread::sleep(std::time::Duration::from_millis(300)),
    ))
}

/// Resolve a shell-agnostic action to its verified argv (preview).
/// Unverified bindings are refused with the reason named.
pub fn shell_plan_action_blocking(
    shell_id: String,
    action_id: String,
) -> Result<Vec<String>, CommandError> {
    let descriptor = get_shell(&shell_id)?;
    let action = ShellAction::from_id(&action_id).ok_or_else(|| {
        CommandError::new(
            "SHELL_ACTION_UNKNOWN",
            format!("unknown action {action_id:?}"),
        )
    })?;
    Ok(plan_shell_action(&descriptor, action)?)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSampleView {
    pub bundle_name: String,
    pub composed: ComposedProfile,
    pub keybinds: KeybindMergeReport,
}

/// Compose the sample bundle and merge sample keybinds (L3 demo data,
/// real core logic). User keybinds win over shell defaults.
pub fn profile_sample_compose_blocking() -> Result<ProfileSampleView, CommandError> {
    let (layers, aspects, bundles, user_keybinds, shell_defaults) = sample_profile();
    let resolved = resolve_bundle(&bundles[0], &aspects, &layers)?;
    Ok(ProfileSampleView {
        bundle_name: bundles[0].name.clone(),
        composed: compose_profile(&resolved),
        keybinds: merge_keybinds(&user_keybinds, &shell_defaults),
    })
}

// --- Milestone M: modes, widget layer, AI agent, import, display ---

use scarlix_core::ai_agent::{
    agent_info, apply_approved, validate_agent_request, verify_tokens, AgentInfo, ProposalApproval,
    VerifiedProposal,
};
use scarlix_core::display::{
    diff_profiles, needs_auto_revert, sample_display_profile, DisplayChange, DisplayProfile,
};
use scarlix_core::import_dotfiles::{
    plan_import_to_project, scan_import, ImportFile, ImportReport,
};
use scarlix_core::modes::{
    builtin_modes, enter_mode, leave_mode, plan_mode_transition, read_active_mode, ModeGuard,
    ModePlan, ModeProfile, ModeReport, SystemModeControl,
};
use scarlix_core::widget::WidgetDescriptor as CoreWidgetDescriptor;
use scarlix_core::widget_layer::{evaluate_widget, widget_templates, RenderModel, WidgetTemplate};

fn mode_state_base() -> Result<PathBuf, CommandError> {
    if let Some(state) = env_var("XDG_STATE_HOME") {
        return Ok(PathBuf::from(state).join("scarlix-studio/modes"));
    }
    let home = env_var("HOME").ok_or_else(|| {
        CommandError::new("MODE_STATE", "HOME is not set; cannot locate mode state")
    })?;
    Ok(PathBuf::from(home).join(".local/state/scarlix-studio/modes"))
}

/// Default overlay location next to the user's niri config. Studio
/// writes only this file (transactionally); the include line in the
/// main config is a one-time manual step, shown in the UI.
fn default_overlay_path() -> Result<PathBuf, CommandError> {
    if let Some(config) = env_var("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(config)
            .join("niri")
            .join(scarlix_adapter_noctalia::niri_overlay::OVERLAY_FILE_NAME));
    }
    let home = env_var("HOME").ok_or_else(|| {
        CommandError::new(
            "MODE_OVERLAY",
            "HOME is not set; cannot locate the overlay file",
        )
    })?;
    Ok(PathBuf::from(home)
        .join(".config/niri")
        .join(scarlix_adapter_noctalia::niri_overlay::OVERLAY_FILE_NAME))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeListView {
    pub modes: Vec<ModeProfile>,
    pub active_mode_id: Option<String>,
    pub overlay_path: String,
    pub overlay_include_line: String,
}

pub fn mode_list_blocking() -> Result<ModeListView, CommandError> {
    let state_dir = mode_state_base()?;
    Ok(ModeListView {
        modes: builtin_modes(),
        active_mode_id: read_active_mode(&state_dir).map(|s| s.mode_id),
        overlay_path: default_overlay_path()?.display().to_string(),
        overlay_include_line: scarlix_adapter_noctalia::niri_overlay::OVERLAY_INCLUDE_LINE
            .to_string(),
    })
}

/// Dry-run plan + rendered overlay preview. Touches nothing.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModePlanView {
    pub plan: ModePlan,
    pub overlay_kdl: String,
}

pub fn mode_plan_blocking(mode: ModeProfile) -> Result<ModePlanView, CommandError> {
    let state_dir = mode_state_base()?;
    let from = read_active_mode(&state_dir)
        .and_then(|s| builtin_modes().into_iter().find(|m| m.id == s.mode_id));
    Ok(ModePlanView {
        plan: plan_mode_transition(from.as_ref(), &mode),
        overlay_kdl: scarlix_adapter_noctalia::niri_overlay::mode_overlay_kdl(&mode),
    })
}

/// Enter a mode under the guard. The core re-checks confirmations;
/// stop actions need per-PID confirmation in the guard.
pub fn mode_enter_blocking(
    mode: ModeProfile,
    guard: ModeGuard,
) -> Result<ModeReport, CommandError> {
    let state_dir = mode_state_base()?;
    let overlay_path = default_overlay_path()?;
    let overlay_kdl = scarlix_adapter_noctalia::niri_overlay::mode_overlay_kdl(&mode);
    let mut control = SystemModeControl;
    Ok(enter_mode(
        &mut control,
        &state_dir,
        &mode,
        Some((&overlay_path, &overlay_kdl)),
        &guard,
    )?)
}

/// Leave the active mode: thaw, empty overlay, clear state.
pub fn mode_leave_blocking() -> Result<ModeReport, CommandError> {
    let state_dir = mode_state_base()?;
    let mut control = SystemModeControl;
    Ok(leave_mode(&mut control, &state_dir)?)
}

pub fn widget_templates_list_blocking() -> Vec<WidgetTemplate> {
    widget_templates()
}

/// Evaluate widget logic into a render model (preview values are
/// supplied by the UI; missing providers render as dashes).
pub fn widget_evaluate_blocking(
    descriptor: CoreWidgetDescriptor,
    values: std::collections::BTreeMap<String, serde_json::Value>,
    tokens: ThemeTokens,
) -> Result<RenderModel, CommandError> {
    let issues = descriptor.validate();
    if !issues.is_empty() {
        return Err(scarlix_core::ProjectError::invalid(issues).into());
    }
    Ok(evaluate_widget(&descriptor, &values, &tokens))
}

pub fn ai_agent_info_blocking() -> AgentInfo {
    agent_info()
}

pub fn ai_agent_validate_blocking(
    operation_id: String,
    params: serde_json::Value,
) -> ValidationReport {
    let errors = validate_agent_request(&operation_id, &params);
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

/// Verify candidate tokens + diff (step 1–2 of the AI pipeline).
pub fn ai_verify_tokens_blocking(
    candidate: ThemeTokens,
    current: Option<ThemeTokens>,
) -> VerifiedProposal {
    verify_tokens(&candidate, current.as_ref())
}

/// Apply an approved proposal (steps 3–4). Returns tokens for the
/// normal save flow; writes nothing itself.
pub fn ai_apply_approved_blocking(
    verified: VerifiedProposal,
    approval: ProposalApproval,
) -> Result<ThemeTokens, CommandError> {
    apply_approved(&verified, &approval).map_err(|e| CommandError {
        code: "AI_APPROVAL".into(),
        message: e.message,
        issues: vec![ValidationIssue {
            path: e.path,
            message: String::new(),
        }],
    })
}

/// Read a user-chosen dotfiles directory (bounded) and scan it.
/// Reading only; nothing is written or executed.
pub fn import_scan_blocking(path: String) -> Result<ImportReport, CommandError> {
    let root = expand_path(&path)?;
    if !root.is_dir() {
        return Err(CommandError::new(
            "IMPORT_NOT_A_DIRECTORY",
            format!("{} is not a directory", root.display()),
        ));
    }
    let mut files = Vec::new();
    let mut stats = ImportScanStats::default();
    collect_import_files(
        &root,
        &root,
        0,
        &mut files,
        &ImportScanLimits::default(),
        &mut stats,
    )?;
    let mut report = scan_import(&files, &sample_tokens()?);
    report.warnings.extend(stats.warnings());
    Ok(report)
}

/// Bounded import scan (audit V14): file count, total bytes and
/// depth are capped, and truncation is reported, never silent.
#[derive(Debug, Clone, Copy)]
struct ImportScanLimits {
    max_files: usize,
    max_total_bytes: u64,
    max_file_bytes: u64,
    max_depth: usize,
}

impl Default for ImportScanLimits {
    fn default() -> Self {
        Self {
            max_files: 2000,
            max_total_bytes: 16 * 1024 * 1024,
            max_file_bytes: 256 * 1024,
            max_depth: 6,
        }
    }
}

#[derive(Debug, Default)]
struct ImportScanStats {
    total_bytes: u64,
    truncated_files: bool,
    truncated_bytes: bool,
    truncated_depth: bool,
    entry_errors: usize,
    oversized_files: usize,
}

impl ImportScanStats {
    fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.truncated_files {
            out.push("import scan truncated at the file-count limit; the report is partial".into());
        }
        if self.truncated_bytes {
            out.push("import scan truncated at the total-size limit; the report is partial".into());
        }
        if self.truncated_depth {
            out.push("import scan skipped directories deeper than the depth limit".into());
        }
        if self.entry_errors > 0 {
            out.push(format!(
                "import scan could not read {} directory entr(ies)",
                self.entry_errors
            ));
        }
        if self.oversized_files > 0 {
            out.push(format!(
                "{} file(s) exceeded the per-file size limit and were listed without content",
                self.oversized_files
            ));
        }
        out
    }
}

fn collect_import_files(
    root: &std::path::Path,
    dir: &std::path::Path,
    depth: usize,
    out: &mut Vec<ImportFile>,
    limits: &ImportScanLimits,
    stats: &mut ImportScanStats,
) -> Result<(), CommandError> {
    if depth > limits.max_depth {
        stats.truncated_depth = true;
        return Ok(());
    }
    if out.len() >= limits.max_files {
        stats.truncated_files = true;
        return Ok(());
    }
    let entries = std::fs::read_dir(dir)
        .map_err(|e| CommandError::new("IMPORT_READ", format!("reading {}: {e}", dir.display())))?;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                stats.entry_errors += 1;
                continue;
            }
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".git" || name == "node_modules" || name == "target" {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            stats.entry_errors += 1;
            continue;
        };
        if file_type.is_symlink() {
            continue; // never follow symlinks out of the chosen root
        }
        if file_type.is_dir() {
            collect_import_files(root, &path, depth + 1, out, limits, stats)?;
        } else if file_type.is_file() {
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string();
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            if size > limits.max_file_bytes {
                stats.oversized_files += 1;
            }
            if stats.total_bytes.saturating_add(size) > limits.max_total_bytes {
                stats.truncated_bytes = true;
                return Ok(());
            }
            stats.total_bytes = stats.total_bytes.saturating_add(size);
            let content = if size <= limits.max_file_bytes {
                std::fs::read_to_string(&path).ok()
            } else {
                None
            };
            out.push(ImportFile {
                path: relative,
                content,
            });
            if out.len() >= limits.max_files {
                stats.truncated_files = true;
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Plan importing a scanned report into a project directory.
pub fn import_plan_blocking(
    report: ImportReport,
    dest_dir: String,
) -> Result<ExportPlan, CommandError> {
    Ok(plan_import_to_project(&report, &expand_path(&dest_dir)?)?)
}

pub fn import_apply_blocking(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    Ok(scarlix_core::apply_import_plan(&plan, approve_overwrite)?)
}

pub fn display_sample_blocking() -> DisplayProfile {
    sample_display_profile()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayPlanView {
    pub valid: bool,
    pub issues: Vec<ValidationIssue>,
    pub changes: Vec<DisplayChange>,
    pub needs_auto_revert: bool,
    pub kdl: String,
    pub apply_argv: Vec<Vec<String>>,
    pub feature_status: Vec<(String, String, String)>,
}

/// Validate + diff + render a display profile. Planning only: real
/// displays are never changed by this command.
pub fn display_plan_blocking(current: DisplayProfile, target: DisplayProfile) -> DisplayPlanView {
    let issues = target.validate();
    let changes = diff_profiles(&current, &target);
    DisplayPlanView {
        valid: issues.is_empty(),
        issues: issues
            .into_iter()
            .map(|e| ValidationIssue {
                path: e.path,
                message: e.message,
            })
            .collect(),
        needs_auto_revert: needs_auto_revert(&changes),
        changes,
        kdl: scarlix_adapter_noctalia::niri_overlay::display_profile_kdl(&target),
        apply_argv: scarlix_adapter_noctalia::niri_overlay::display_apply_argv(&target),
        feature_status: scarlix_adapter_noctalia::niri_overlay::display_feature_status(),
    }
}

// --- Shell/Rice Studio commands (Milestones N/O) ---
//
// Draft editing and export planning only. Apply goes through the
// transactional apply into a user-chosen directory; the live
// Noctalia configuration is never written by Studio.

use scarlix_core::rice::{diff_rice, plan_rice_export, rice_from_template, RiceProject};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RiceTemplateInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub featured: bool,
    pub shell: String,
    pub compositor: String,
    pub bar_position: String,
    pub bar_form: String,
    pub palette_id: String,
    pub seed_colors: Vec<String>,
    pub highlights: Vec<String>,
}

pub fn rice_template_list_blocking() -> Vec<RiceTemplateInfo> {
    // Preview metadata comes from the same built-in preset data
    // the one-click preset system applies, so a card can never
    // promise a different environment than creation produces.
    scarlix_core::builtin_presets()
        .into_iter()
        .filter(|preset| preset.id == preset.template_id)
        .map(|preset| RiceTemplateInfo {
            id: preset.id,
            name: preset.name,
            description: preset.description,
            featured: preset.featured,
            shell: preset.shell,
            compositor: preset.compositor,
            bar_position: preset.bar_position,
            bar_form: preset.bar_form,
            palette_id: preset.palette_id,
            seed_colors: preset.seed_colors,
            highlights: preset.highlights,
        })
        .collect()
}

pub fn rice_create_from_template_blocking(
    template_id: String,
    name: String,
    tokens: ThemeTokens,
) -> Result<RiceProject, CommandError> {
    // Featured environments are ready-made: their own palette is
    // part of the template, generated deterministically from the
    // caller's token structure. Plain layout templates keep the
    // caller's current theme.
    let tokens = match scarlix_core::builtin_preset(&template_id) {
        Some(preset) if preset.featured => {
            scarlix_core::generate_from_offline(&tokens, &preset.palette_id, PaletteMode::Midnight)?
                .tokens
        }
        _ => tokens,
    };
    Ok(rice_from_template(&template_id, &name, tokens)?)
}

pub fn rice_validate_blocking(rice: RiceProject) -> ValidationReport {
    // Core model validation plus the shell target's vocabulary
    // check (Milestone R dispatch), so the editor never drafts a
    // layout the chosen adapter would refuse. Targets that omit
    // unknown kinds with a warning (Waybar/Caelestia/Quickshell)
    // only run the model check; DMS stays unknown and is reported
    // by the target matrix, not as a draft error.
    let mut errors = rice.validate();
    let target_check = match rice.shell.target.as_str() {
        "noctalia" => scarlix_adapter_noctalia::rice_layout::validate_rice_for_noctalia(&rice),
        "waybar" => scarlix_adapter_waybar::validate_rice_for_waybar(&rice),
        "caelestia" => scarlix_adapter_caelestia::rice_layout::validate_rice_for_caelestia(&rice),
        "quickshell" => scarlix_adapter_quickshell::validate_rice_for_quickshell(&rice),
        "dms" => Ok(()),
        other => Err(ProjectError::new(
            "RICE_TARGET_UNKNOWN",
            format!("unknown shell target {other:?} (unknown)"),
        )),
    };
    if let Err(e) = target_check {
        if e.issues.is_empty() {
            // Never report valid=false with no reason (audit S12).
            errors.push(scarlix_core::ValidationError::new(
                "shell.target",
                format!("[{}] {}", e.code, e.message),
            ));
        }
        for issue in e.issues {
            if !errors.contains(&issue) {
                errors.push(issue);
            }
        }
    }
    // Compositor layer against the verified niri vocabulary
    // (Milestone P), so conflicts/unknown actions surface in the
    // editor before any export plan.
    let compositor_check = match rice.compositor.target.as_str() {
        "niri" => scarlix_adapter_niri::validate_rice_for_niri(&rice),
        "hyprland" => scarlix_adapter_hyprland::validate_rice_for_hyprland(&rice),
        _ => Ok(()),
    };
    if true {
        if let Err(e) = compositor_check {
            for issue in e.issues {
                if !errors.contains(&issue) {
                    errors.push(issue);
                }
            }
        }
    }
    report_from(errors)
}

pub fn rice_diff_blocking(
    base: RiceProject,
    draft: RiceProject,
) -> Vec<scarlix_core::theme_engine::TokenDiff> {
    diff_rice(&base, &draft)
}

pub fn rice_plan_export_blocking(
    manifest: ProjectManifest,
    rice: RiceProject,
    dest_dir: String,
    target: String,
) -> Result<ExportPlan, CommandError> {
    let dest = expand_path(&dest_dir)?;
    Ok(match target.as_str() {
        "noctalia" => scarlix_adapter_noctalia::rice_layout::plan_noctalia_rice_export(
            &manifest, &rice, &dest,
        )?,
        "niri" => scarlix_adapter_niri::plan_niri_rice_export(&manifest, &rice, &dest)?,
        "hyprland" => {
            scarlix_adapter_hyprland::plan_hyprland_rice_export(&manifest, &rice, &dest)?
        }
        "caelestia" => {
            scarlix_adapter_caelestia::rice_layout::plan_caelestia_rice_export(
                &manifest, &rice, &dest,
            )?
        }
        "waybar" => {
            scarlix_adapter_waybar::plan_waybar_rice_export(&manifest, &rice, &dest)?
        }
        "quickshell" => {
            scarlix_adapter_quickshell::plan_quickshell_rice_export(&manifest, &rice, &dest)?
        }
        "dms" => scarlix_adapter_dms::plan_dms_rice_export(&manifest, &rice, &dest)?,
        "driftwm" => {
            scarlix_adapter_driftwm::plan_driftwm_rice_export(&manifest, &rice, &dest)?
        }
        "mandara" => {
            scarlix_adapter_mandara::plan_mandara_rice_export(&manifest, &rice, &dest)?
        }
        "cosmic" => scarlix_adapter_cosmic::plan_cosmic_rice_export(&manifest, &rice, &dest)?,
        "universal" => plan_rice_export(&manifest, &rice, &dest)?,
        other => {
            return Err(CommandError::new(
                "RICE_TARGET_UNKNOWN",
                format!(
                    "unknown rice export target {other:?} (expected noctalia, niri, hyprland, caelestia, waybar, quickshell, dms, cosmic, driftwm, mandara or universal)"
                ),
            ))
        }
    })
}

pub fn rice_apply_export_blocking(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    // Same re-validation shape as adapter_apply_export, plus the
    // rice model itself must parse and validate before any write.
    Ok(theme_engine::apply_export_plan(
        &plan,
        approve_overwrite,
        &|file| {
            if file.relative_path == scarlix_core::rice::RICE_PATH {
                let rice = RiceProject::from_json(&file.content).map_err(|e| {
                    ProjectError::new("EXPORT_PLAN_INVALID", format!("planned rice: {e}"))
                })?;
                let issues = rice.validate();
                if !issues.is_empty() {
                    return Err(ProjectError::invalid(issues));
                }
            }
            let issues = scarlix_adapter_sdk::validate_rendered_config(
                scarlix_adapter_sdk::ConfigFormat::from_path(&file.relative_path),
                &file.relative_path,
                &file.content,
            );
            if issues.is_empty() {
                Ok(())
            } else {
                Err(ProjectError::invalid(issues))
            }
        },
    )?)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RiceActionInfo {
    pub id: String,
    pub label: String,
    pub argument: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RiceCompositorInfo {
    pub tested_niri_version: String,
    pub tested_hyprland_version: String,
    pub hyprland_include_line: String,
    pub hyprland_lua_path: String,
    pub include_line: String,
    pub kdl_path: String,
    pub actions: Vec<RiceActionInfo>,
    pub capabilities: Vec<scarlix_adapter_niri::CompositorCapability>,
}

/// Verified compositor vocabulary + capability matrix for the
/// Compositor chapter (Milestone P + point 6). The editor offers
/// only these actions; Hyprland cells are pinned to 0.57.2.
pub fn rice_compositor_info_blocking() -> RiceCompositorInfo {
    let actions = scarlix_core::rice::UNIVERSAL_ACTIONS
        .iter()
        .chain(scarlix_core::rice::UNIVERSAL_ARGUMENT_ACTIONS.iter())
        .filter(|a| scarlix_adapter_niri::niri_action_name(a.id).is_some())
        .map(|a| RiceActionInfo {
            id: a.id.to_string(),
            label: a.label.to_string(),
            argument: serde_json::to_value(a.argument)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_else(|| "none".into()),
        })
        .collect();
    RiceCompositorInfo {
        tested_niri_version: scarlix_adapter_niri::TESTED_NIRI_VERSION.into(),
        tested_hyprland_version: scarlix_adapter_hyprland::TESTED_HYPRLAND_VERSION.into(),
        hyprland_include_line: scarlix_adapter_hyprland::INCLUDE_LINE.into(),
        hyprland_lua_path: scarlix_adapter_hyprland::RICE_LUA_PATH.into(),
        include_line: scarlix_adapter_niri::INCLUDE_LINE.into(),
        kdl_path: scarlix_adapter_niri::RICE_KDL_PATH.into(),
        actions,
        capabilities: scarlix_adapter_niri::compositor_capability_matrix(),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RiceTargetInfo {
    pub id: String,
    pub label: String,
    /// `supported`, `partial` or `unknown` for rice export.
    pub status: String,
    pub note: String,
}

/// Rice export targets with honest status (Milestone R). The UI
/// renders this as the target picker + capability matrix; unknown
/// targets are labeled, never hidden or oversold.
pub fn rice_targets_info_blocking() -> Vec<RiceTargetInfo> {
    let info = |id: &str, label: &str, status: &str, note: &str| RiceTargetInfo {
        id: id.into(),
        label: label.into(),
        status: status.into(),
        note: note.into(),
    };
    vec![
        info(
            "noctalia",
            "Noctalia 5.8.0 (shell)",
            "supported",
            "Bar + desktop/lock widgets + palette, verified against the installed 5.8.0.",
        ),
        info(
            "niri",
            "niri 26.04 (compositor)",
            "supported",
            "Keybinds, window rules and layout as a KDL include, verified offline.",
        ),
        info(
            "hyprland",
            "Hyprland 0.57.2 (compositor)",
            "partial",
            "Lua module (decoration/blur/animations, keybinds, window/workspace rules, layouts, autostart allowlist, gaming preset), offline --verify-config verified; live session owner-verified only. niri stays primary.",
        ),
        info(
            "caelestia",
            "Caelestia (shell)",
            "partial",
            "Bar entries/status icons/appearance scales from the official example config; colors dynamic upstream, no version tested yet.",
        ),
        info(
            "waybar",
            "Waybar 0.16.0 (bar)",
            "partial",
            "Bar only: config.jsonc + style.css with verified modules; kinds without a module are omitted with a warning.",
        ),
        info(
            "quickshell",
            "ScarLiX Shell (own Quickshell)",
            "partial",
            "Studio-generated shell.qml (bar/launcher/notifications), lint-verified; live session owner-verified only.",
        ),
        info(
            "dms",
            "DMS / Dux Shell",
            "partial",
            "Custom theme JSON + sparse config.d drop-in from official docs; barConfigs is internal and never generated, no version tested on hugox.",
        ),
        info(
            "cosmic",
            "COSMIC 1.12.0 (theme)",
            "partial",
            "Importable ThemeBuilder .ron verified from 1.12.0 sources; panel/shortcuts not generated, live import owner-verified only.",
        ),
        info(
            "driftwm",
            "driftwm (canvas compositor)",
            "partial",
            "Canvas compositor config from the verified format only; the only target with real desktop zoom. Live test in a separate session only.",
        ),
        info(
            "mandara",
            "Mandara (shell)",
            "partial",
            "TOML merge fragment ([bars]/[style]/[typography]/desktop widgets) from the verified documented format; theme seed serialization undocumented, never guessed, no version tested.",
        ),
        info(
            "universal",
            "Universal rice",
            "supported",
            "The rice model + theme tokens, target-independent.",
        ),
    ]
}

/// Capability / degradation matrix for all targets (Milestone X).
pub fn targets_matrix_blocking() -> Vec<scarlix_core::targets::TargetCapabilities> {
    scarlix_core::targets::target_capabilities()
}

/// Per-rice degradation list for one target (Milestone X).
pub fn targets_degradation_blocking(
    target: String,
    rice: RiceProject,
) -> Vec<scarlix_core::targets::Degradation> {
    scarlix_core::targets::degradation_for(&target, &rice)
}

/// Import/rebuild a rice draft from a dotfiles directory
/// (Milestone R). Read-only; declarative parts are rebuilt,
/// programmable parts are reported unknown and never executed.
pub fn rice_import_dotfiles_blocking(
    dir: String,
    name: String,
    tokens: ThemeTokens,
) -> Result<scarlix_core::rice_import::RiceImportReport, CommandError> {
    let path = expand_path(&dir)?;
    Ok(scarlix_core::rice_import::import_rice_from_dotfiles(
        &path,
        if name.trim().is_empty() {
            "Imported Rice"
        } else {
            name.trim()
        },
        tokens,
    )?)
}

// --- Preset package, gallery and dotfiles export (Milestone Q) ---
//
// Presets are appearance data only: export sanitizes and must pass
// the allowlist validator, import produces a draft (Try), install
// validates first and then uses the package plan/apply. Dotfiles
// export renders adapter files here (core stays target-free) and
// applies transactionally; git init is explicit, never a push.

use scarlix_core::preset::{
    apply_dotfiles_export, dotfiles_readme, export_preset_package, import_preset_package,
    plan_dotfiles_export, scan_preset_gallery, validate_preset_package, DotfileFile, DotfilesPlan,
    DotfilesReport, PresetExportReport, PresetGalleryScan, PresetImport, PresetMeta,
    PresetValidation,
};

pub fn preset_export_blocking(
    meta: PresetMeta,
    rice: RiceProject,
    tokens: ThemeTokens,
    dest_file: String,
    approve_overwrite: bool,
    sign_as: Option<String>,
) -> Result<PresetExportReport, CommandError> {
    let dest = expand_path(&dest_file)?;
    Ok(export_preset_package(
        meta,
        &rice,
        &tokens,
        &dest,
        approve_overwrite,
        sign_as.as_deref().filter(|s| !s.trim().is_empty()),
    )?)
}

pub fn preset_validate_blocking(archive_path: String) -> Result<PresetValidation, CommandError> {
    Ok(validate_preset_package(&expand_path(&archive_path)?)?)
}

pub fn preset_import_blocking(archive_path: String) -> Result<PresetImport, CommandError> {
    Ok(import_preset_package(&expand_path(&archive_path)?)?)
}

pub fn preset_gallery_scan_blocking(
    sources: Vec<String>,
) -> Result<PresetGalleryScan, CommandError> {
    let mut paths = Vec::new();
    for source in &sources {
        paths.push(expand_path(source)?);
    }
    Ok(scan_preset_gallery(&paths))
}

pub fn preset_install_plan_blocking(
    archive_path: String,
    install_root: String,
) -> Result<scarlix_core::InstallPlan, CommandError> {
    let archive = expand_path(&archive_path)?;
    let validation = validate_preset_package(&archive)?;
    if !validation.valid {
        return Err(CommandError::new(
            "PRESET_VALIDATION_FAILED",
            "preset refused by the allowlist validator; see gallery findings",
        ));
    }
    Ok(scarlix_core::package::plan_install(
        &archive,
        &expand_path(&install_root)?,
    )?)
}

pub fn preset_install_apply_blocking(
    plan: scarlix_core::InstallPlan,
    approve_overwrite: bool,
) -> Result<scarlix_core::InstallReport, CommandError> {
    // Revalidate the archive against the preset allowlist at apply
    // time, not only when the plan was made (audit V2): a swapped
    // archive or fabricated plan cannot install non-preset files.
    let validation = validate_preset_package(std::path::Path::new(&plan.archive_path))?;
    if !validation.valid {
        return Err(CommandError::new(
            "PRESET_VALIDATION_FAILED",
            "preset refused by the allowlist validator at apply time",
        ));
    }
    Ok(scarlix_core::package::apply_install(
        &plan,
        approve_overwrite,
    )?)
}

// --- Registry / marketplace (point 9) ---
//
// Sources are user-added definitions persisted in a JSON file the
// UI names. Fetching a remote index and downloading an artifact
// are the only network steps and both need explicit approval;
// local sources are offline. Install is plan/apply over the
// transactional package install; nothing is enabled or executed.

use scarlix_core::{RegistryFetch, RegistryInstallPlan, RegistrySource};

pub fn registry_sources_list_blocking(
    sources_path: String,
) -> Result<Vec<RegistrySource>, CommandError> {
    Ok(scarlix_core::load_registry_sources(&expand_path(
        &sources_path,
    )?)?)
}

pub fn registry_source_add_blocking(
    sources_path: String,
    mut source: RegistrySource,
) -> Result<Vec<RegistrySource>, CommandError> {
    // Expand a local ~/ location once, at add time; remote URLs
    // are stored verbatim.
    if !source.is_remote() {
        source.location = expand_path(&source.location)?.display().to_string();
    }
    Ok(scarlix_core::add_registry_source(
        &expand_path(&sources_path)?,
        source,
    )?)
}

pub fn registry_source_remove_blocking(
    sources_path: String,
    source_id: String,
) -> Result<Vec<RegistrySource>, CommandError> {
    Ok(scarlix_core::remove_registry_source(
        &expand_path(&sources_path)?,
        &source_id,
    )?)
}

pub fn registry_fetch_blocking(
    source: RegistrySource,
    approve_network: bool,
) -> Result<RegistryFetch, CommandError> {
    Ok(scarlix_core::fetch_registry(&source, approve_network)?)
}

pub fn registry_install_plan_blocking(
    source: RegistrySource,
    entry_id: String,
    version: String,
    cache_dir: String,
    install_root: String,
    approve_network: bool,
) -> Result<RegistryInstallPlan, CommandError> {
    Ok(scarlix_core::plan_registry_install(
        &source,
        &entry_id,
        &version,
        &expand_path(&cache_dir)?,
        &expand_path(&install_root)?,
        approve_network,
    )?)
}

pub fn registry_install_apply_blocking(
    plan: RegistryInstallPlan,
    approve_overwrite: bool,
    acknowledge_unsandboxed: bool,
) -> Result<scarlix_core::InstallReport, CommandError> {
    Ok(scarlix_core::apply_registry_install(
        &plan,
        approve_overwrite,
        acknowledge_unsandboxed,
    )?)
}

fn dotfiles_files(
    meta: &PresetMeta,
    rice: &RiceProject,
    tokens: &ThemeTokens,
) -> Result<Vec<DotfileFile>, CommandError> {
    let mut meta = meta.clone();
    meta.format = scarlix_core::preset::PRESET_FORMAT.into();
    meta.format_version = scarlix_core::preset::PRESET_FORMAT_VERSION.into();
    meta.is_dark = scarlix_core::catalog::is_dark_tokens(tokens);
    meta.dominant_color = scarlix_core::catalog::dominant_color(tokens);
    let noctalia_toml = scarlix_adapter_noctalia::rice_layout::render_noctalia_rice_toml(rice)?;
    let (compositor_path, compositor_content, compositor_include) =
        if rice.compositor.target == "hyprland" {
            (
                scarlix_adapter_hyprland::RICE_LUA_PATH.to_string(),
                scarlix_adapter_hyprland::render_hyprland_rice_lua(rice)?,
                (
                    "Hyprland (~/.config/hypr/hyprland.lua, last line)".to_string(),
                    scarlix_adapter_hyprland::INCLUDE_LINE.to_string(),
                ),
            )
        } else {
            (
                scarlix_adapter_niri::RICE_KDL_PATH.to_string(),
                scarlix_adapter_niri::render_niri_rice_kdl(rice)?,
                (
                    "niri (~/.config/niri/config.kdl, last line)".to_string(),
                    scarlix_adapter_niri::INCLUDE_LINE.to_string(),
                ),
            )
        };
    let includes = vec![
        compositor_include,
        (
            "Noctalia (copy noctalia/scarlix-rice.toml into ~/.config/noctalia/)".to_string(),
            "no include needed; every *.toml there is loaded".to_string(),
        ),
    ];
    let mut tokens_json = serde_json::to_string_pretty(tokens)
        .map_err(|e| CommandError::new("PRESET_INVALID", format!("theme tokens: {e}")))?;
    tokens_json.push('\n');
    let mut meta_json = serde_json::to_string_pretty(&meta)
        .map_err(|e| CommandError::new("PRESET_INVALID", format!("preset metadata: {e}")))?;
    meta_json.push('\n');
    Ok(vec![
        DotfileFile {
            path: "README.md".into(),
            content: dotfiles_readme(&meta, &includes),
        },
        DotfileFile {
            path: scarlix_core::preset::PRESET_META_FILE.into(),
            content: meta_json,
        },
        DotfileFile {
            path: scarlix_core::preset::PRESET_RICE_FILE.into(),
            content: scarlix_core::rice::canonical_rice_json(rice),
        },
        DotfileFile {
            path: scarlix_core::preset::PRESET_TOKENS_FILE.into(),
            content: tokens_json,
        },
        DotfileFile {
            path: scarlix_adapter_noctalia::rice_layout::RICE_CONFIG_PATH.into(),
            content: noctalia_toml,
        },
        DotfileFile {
            path: compositor_path,
            content: compositor_content,
        },
    ])
}

pub fn dotfiles_plan_blocking(
    meta: PresetMeta,
    rice: RiceProject,
    tokens: ThemeTokens,
    dest_dir: String,
    approve_overwrite: bool,
) -> Result<DotfilesPlan, CommandError> {
    let files = dotfiles_files(&meta, &rice, &tokens)?;
    Ok(plan_dotfiles_export(
        &files,
        &expand_path(&dest_dir)?,
        approve_overwrite,
    )?)
}

pub fn dotfiles_apply_blocking(
    meta: PresetMeta,
    rice: RiceProject,
    tokens: ThemeTokens,
    dest_dir: String,
    approve_overwrite: bool,
    git_init: bool,
) -> Result<DotfilesReport, CommandError> {
    let files = dotfiles_files(&meta, &rice, &tokens)?;
    Ok(apply_dotfiles_export(
        &files,
        &expand_path(&dest_dir)?,
        approve_overwrite,
        git_init,
    )?)
}

// Async Tauri command wrappers (audit S11): every command runs its
// synchronous body via `blocking`, so long operations stay off the
// UI thread. Signatures mirror the `*_blocking` bodies exactly.

#[tauri::command]
pub async fn project_create(
    path: String,
    name: String,
    id: String,
) -> Result<ProjectView, CommandError> {
    blocking(move || project_create_blocking(path, name, id)).await
}

#[tauri::command]
pub async fn project_open(path: String) -> Result<ProjectView, CommandError> {
    blocking(move || project_open_blocking(path)).await
}

#[tauri::command]
pub async fn project_save(
    path: String,
    manifest: ProjectManifest,
    tokens: Option<ThemeTokens>,
) -> Result<ProjectView, CommandError> {
    blocking(move || project_save_blocking(path, manifest, tokens)).await
}

#[tauri::command]
pub async fn project_validate(path: String) -> Result<ValidationReport, CommandError> {
    blocking(move || project_validate_blocking(path)).await
}

#[tauri::command]
pub async fn project_get_summary(path: String) -> Result<ProjectSummary, CommandError> {
    blocking(move || project_get_summary_blocking(path)).await
}

#[tauri::command]
pub async fn app_get_environment() -> EnvironmentInfo {
    blocking(app_get_environment_blocking).await
}

#[tauri::command]
pub async fn sudp_validate_manifest(
    manifest_json: String,
) -> Result<ValidationReport, CommandError> {
    blocking(move || sudp_validate_manifest_blocking(manifest_json)).await
}

#[tauri::command]
pub async fn sudp_sample_manifest() -> String {
    blocking(sudp_sample_manifest_blocking).await
}

#[tauri::command]
pub async fn theme_sample_tokens() -> Result<ThemeTokens, CommandError> {
    blocking(theme_sample_tokens_blocking).await
}

#[tauri::command]
pub async fn theme_get_token_metadata() -> Vec<TokenMetadata> {
    blocking(theme_get_token_metadata_blocking).await
}

#[tauri::command]
pub async fn theme_validate(tokens: ThemeTokens) -> ValidationReport {
    blocking(move || theme_validate_blocking(tokens)).await
}

#[tauri::command]
pub async fn theme_plan_export(
    manifest: ProjectManifest,
    tokens: ThemeTokens,
    dest_path: String,
) -> Result<ExportPlan, CommandError> {
    blocking(move || theme_plan_export_blocking(manifest, tokens, dest_path)).await
}

#[tauri::command]
pub async fn theme_apply_export(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    blocking(move || theme_apply_export_blocking(plan, approve_overwrite)).await
}

#[tauri::command]
pub async fn theme_palette_catalog() -> PaletteCatalog {
    blocking(theme_palette_catalog_blocking).await
}

#[tauri::command]
pub async fn theme_generate_from_image(
    base_tokens: ThemeTokens,
    image_path: String,
    mode: String,
) -> Result<GeneratedPalette, CommandError> {
    blocking(move || theme_generate_from_image_blocking(base_tokens, image_path, mode)).await
}

#[tauri::command]
pub async fn theme_generate_from_seeds(
    base_tokens: ThemeTokens,
    seed_colors: Vec<String>,
    mode: String,
) -> Result<GeneratedPalette, CommandError> {
    blocking(move || theme_generate_from_seeds_blocking(base_tokens, seed_colors, mode)).await
}

#[tauri::command]
pub async fn theme_generate_offline(
    base_tokens: ThemeTokens,
    palette_id: String,
    mode: String,
) -> Result<GeneratedPalette, CommandError> {
    blocking(move || theme_generate_offline_blocking(base_tokens, palette_id, mode)).await
}

#[tauri::command]
pub async fn theme_specialize_variant(
    tokens: ThemeTokens,
    variant: String,
) -> Result<ThemeTokens, CommandError> {
    blocking(move || theme_specialize_variant_blocking(tokens, variant)).await
}

#[tauri::command]
pub async fn theme_variant_pair(tokens: ThemeTokens) -> Result<VariantPair, CommandError> {
    blocking(move || theme_variant_pair_blocking(tokens)).await
}

#[tauri::command]
pub async fn theme_export_formats() -> Vec<ExportFormatInfo> {
    blocking(theme_export_formats_blocking).await
}

#[tauri::command]
pub async fn theme_plan_format_export(
    manifest: ProjectManifest,
    tokens: ThemeTokens,
    dest_path: String,
    format: String,
) -> Result<ExportPlan, CommandError> {
    blocking(move || theme_plan_format_export_blocking(manifest, tokens, dest_path, format)).await
}

#[tauri::command]
pub async fn theme_apply_format_export(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    blocking(move || theme_apply_format_export_blocking(plan, approve_overwrite)).await
}

#[tauri::command]
pub async fn theme_import_colors(
    json: String,
    fallback_tokens: ThemeTokens,
) -> Result<ImportedTheme, CommandError> {
    blocking(move || theme_import_colors_blocking(json, fallback_tokens)).await
}

#[tauri::command]
pub async fn theme_import_presets(
    json: String,
    fallback_tokens: ThemeTokens,
) -> Result<Vec<ImportedTheme>, CommandError> {
    blocking(move || theme_import_presets_blocking(json, fallback_tokens)).await
}

#[tauri::command]
pub async fn theme_import_base16(
    yaml: String,
    fallback_tokens: ThemeTokens,
) -> Result<ImportedTheme, CommandError> {
    blocking(move || theme_import_base16_blocking(yaml, fallback_tokens)).await
}

#[tauri::command]
pub async fn adapter_list() -> Vec<AdapterManifest> {
    blocking(adapter_list_blocking).await
}

#[tauri::command]
pub async fn adapter_get_manifest(adapter_id: String) -> Result<AdapterManifest, CommandError> {
    blocking(move || adapter_get_manifest_blocking(adapter_id)).await
}

#[tauri::command]
pub async fn adapter_detect_environment(
    adapter_id: String,
) -> Result<AdapterEnvironment, CommandError> {
    blocking(move || adapter_detect_environment_blocking(adapter_id)).await
}

#[tauri::command]
pub async fn adapter_get_capabilities(
    adapter_id: String,
) -> Result<CapabilityReport, CommandError> {
    blocking(move || adapter_get_capabilities_blocking(adapter_id)).await
}

#[tauri::command]
pub async fn adapter_validate_project(
    adapter_id: String,
    manifest: ProjectManifest,
    tokens: Option<ThemeTokens>,
) -> Result<CompatibilityReport, CommandError> {
    blocking(move || adapter_validate_project_blocking(adapter_id, manifest, tokens)).await
}

#[tauri::command]
pub async fn adapter_plan_export(
    adapter_id: String,
    manifest: ProjectManifest,
    tokens: ThemeTokens,
    dest_path: String,
    options: Option<serde_json::Map<String, serde_json::Value>>,
) -> Result<ExportPlan, CommandError> {
    blocking(move || adapter_plan_export_blocking(adapter_id, manifest, tokens, dest_path, options))
        .await
}

#[tauri::command]
pub async fn adapter_options_schema(
    adapter_id: String,
) -> Result<Option<scarlix_adapter_sdk::OptionSchema>, CommandError> {
    blocking(move || adapter_options_schema_blocking(adapter_id)).await
}

#[tauri::command]
pub async fn adapter_options_preview(
    adapter_id: String,
    values: serde_json::Map<String, serde_json::Value>,
) -> Result<OptionsPreview, CommandError> {
    blocking(move || adapter_options_preview_blocking(adapter_id, values)).await
}

#[tauri::command]
pub async fn adapter_apply_export(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    blocking(move || adapter_apply_export_blocking(plan, approve_overwrite)).await
}

#[tauri::command]
pub async fn widget_sample() -> String {
    blocking(widget_sample_blocking).await
}

#[tauri::command]
pub async fn plugin_sample() -> String {
    blocking(plugin_sample_blocking).await
}

#[tauri::command]
pub async fn widget_validate(widget_json: String) -> Result<ValidationReport, CommandError> {
    blocking(move || widget_validate_blocking(widget_json)).await
}

#[tauri::command]
pub async fn plugin_validate(plugin_json: String) -> Result<ValidationReport, CommandError> {
    blocking(move || plugin_validate_blocking(plugin_json)).await
}

#[tauri::command]
pub async fn permissions_list() -> Vec<PermissionInfo> {
    blocking(permissions_list_blocking).await
}

#[tauri::command]
pub async fn widget_plan_export(
    widget: WidgetDescriptor,
    plugin: Option<PluginManifest>,
    target: String,
    dest_path: String,
    plugin_api: Option<u32>,
) -> Result<ExportPlan, CommandError> {
    blocking(move || widget_plan_export_blocking(widget, plugin, target, dest_path, plugin_api))
        .await
}

#[tauri::command]
pub async fn widget_apply_export(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    blocking(move || widget_apply_export_blocking(plan, approve_overwrite)).await
}

#[tauri::command]
pub async fn widget_compatibility_report(
    widget: WidgetDescriptor,
) -> Result<CompatibilityReport, CommandError> {
    blocking(move || widget_compatibility_report_blocking(widget)).await
}

#[tauri::command]
pub async fn noctalia_plugin_api(
    required_api: u32,
    target_version: Option<String>,
) -> scarlix_adapter_noctalia::plugin_api::PluginApiAssessment {
    blocking(move || noctalia_plugin_api_blocking(required_api, target_version)).await
}

#[tauri::command]
pub async fn noctalia_version_assessment(
    detected_version: Option<String>,
) -> scarlix_adapter_noctalia::version::VersionAssessment {
    blocking(move || noctalia_version_assessment_blocking(detected_version)).await
}

#[tauri::command]
pub async fn plugin_release_checklist(
    plugin_json: String,
    input: scarlix_adapter_noctalia::release::ReleaseChecklistInput,
) -> Result<scarlix_adapter_noctalia::release::ReleaseChecklist, CommandError> {
    blocking(move || plugin_release_checklist_blocking(plugin_json, input)).await
}

#[tauri::command]
pub async fn apply_undo(
    dest_path: String,
) -> Result<scarlix_core::transaction::UndoReport, CommandError> {
    blocking(move || apply_undo_blocking(dest_path)).await
}

#[tauri::command]
pub async fn apply_doctor(
    dest_path: String,
) -> Result<scarlix_core::transaction::DoctorReport, CommandError> {
    blocking(move || apply_doctor_blocking(dest_path)).await
}

#[tauri::command]
pub async fn ai_list_providers(
    configs: Vec<AiProviderConfig>,
) -> Result<Vec<AiCapabilities>, CommandError> {
    blocking(move || ai_list_providers_blocking(configs)).await
}

#[tauri::command]
pub async fn ai_validate_provider(
    config: AiProviderConfig,
    probe: bool,
) -> Result<AiCapabilities, CommandError> {
    blocking(move || ai_validate_provider_blocking(config, probe)).await
}

#[tauri::command]
pub async fn ai_preview_request(
    config: AiProviderConfig,
    brief: String,
    current_tokens: Option<ThemeTokens>,
) -> Result<AiRequestPreview, CommandError> {
    blocking(move || ai_preview_request_blocking(config, brief, current_tokens)).await
}

#[tauri::command]
pub async fn ai_generate_proposal(
    config: AiProviderConfig,
    brief: String,
    current_tokens: Option<ThemeTokens>,
    consent: bool,
    consent_hash: String,
) -> Result<ThemeProposal, CommandError> {
    blocking(move || {
        ai_generate_proposal_blocking(config, brief, current_tokens, consent, consent_hash)
    })
    .await
}

#[tauri::command]
pub async fn ai_endpoint_profiles() -> Vec<scarlix_core::AiEndpointProfile> {
    blocking(ai_endpoint_profiles_blocking).await
}

#[tauri::command]
pub async fn ai_health_check(
    config: AiProviderConfig,
) -> Result<scarlix_core::AiHealth, CommandError> {
    blocking(move || ai_health_check_blocking(config)).await
}

#[tauri::command]
pub async fn ai_credential_status(account: String) -> Result<AiCredentialStatus, CommandError> {
    blocking(move || ai_credential_status_blocking(account)).await
}

#[tauri::command]
pub async fn ai_credential_set(
    account: String,
    secret: String,
) -> Result<AiCredentialStatus, CommandError> {
    blocking(move || ai_credential_set_blocking(account, secret)).await
}

#[tauri::command]
pub async fn ai_credential_delete(account: String) -> Result<AiCredentialStatus, CommandError> {
    blocking(move || ai_credential_delete_blocking(account)).await
}

#[tauri::command]
pub async fn package_export(
    project_path: String,
    dest_path: String,
    permissions: Vec<String>,
    approve_overwrite: bool,
    options: Option<scarlix_core::PackageExportOptions>,
) -> Result<PackageExportReport, CommandError> {
    blocking(move || {
        package_export_blocking(
            project_path,
            dest_path,
            permissions,
            approve_overwrite,
            options,
        )
    })
    .await
}

#[tauri::command]
pub async fn package_inspect(archive_path: String) -> Result<PackageInspect, CommandError> {
    blocking(move || package_inspect_blocking(archive_path)).await
}

#[tauri::command]
pub async fn package_install_plan(
    archive_path: String,
    install_root: String,
) -> Result<InstallPlan, CommandError> {
    blocking(move || package_install_plan_blocking(archive_path, install_root)).await
}

#[tauri::command]
pub async fn package_install_apply(
    plan: InstallPlan,
    approve_overwrite: bool,
) -> Result<InstallReport, CommandError> {
    blocking(move || package_install_apply_blocking(plan, approve_overwrite)).await
}

#[tauri::command]
pub async fn package_uninstall_plan(
    install_root: String,
    package_id: String,
    version: String,
) -> Result<UninstallPlan, CommandError> {
    blocking(move || package_uninstall_plan_blocking(install_root, package_id, version)).await
}

#[tauri::command]
pub async fn package_uninstall_apply(
    plan: UninstallPlan,
    approve_modified: bool,
) -> Result<UninstallReport, CommandError> {
    blocking(move || package_uninstall_apply_blocking(plan, approve_modified)).await
}

#[tauri::command]
pub async fn source_list_default() -> Vec<SourceDefinition> {
    blocking(source_list_default_blocking).await
}

#[tauri::command]
pub async fn source_validate(source: SourceDefinition) -> ValidationReport {
    blocking(move || source_validate_blocking(source)).await
}

#[tauri::command]
pub async fn source_read_catalog(
    source: SourceDefinition,
    root_path: String,
) -> Result<SourceCatalog, CommandError> {
    blocking(move || source_read_catalog_blocking(source, root_path)).await
}

#[tauri::command]
pub async fn source_refresh(
    source: SourceDefinition,
    cache_root: String,
    approve_network: bool,
) -> Result<SourceRefreshReport, CommandError> {
    blocking(move || source_refresh_blocking(source, cache_root, approve_network)).await
}

#[tauri::command]
pub async fn source_build_lockfile(
    source: SourceDefinition,
    catalog: SourceCatalog,
    namespace_ids: Vec<String>,
    channel: String,
) -> Result<PackageLockfile, CommandError> {
    blocking(move || source_build_lockfile_blocking(source, catalog, namespace_ids, channel)).await
}

#[tauri::command]
pub async fn source_check_lockfile(
    lockfile: PackageLockfile,
    catalog: SourceCatalog,
) -> LockfileCheck {
    blocking(move || source_check_lockfile_blocking(lockfile, catalog)).await
}

#[tauri::command]
pub async fn component_install_plan(
    source: SourceDefinition,
    catalog: SourceCatalog,
    namespace_id: String,
    install_root: String,
    trust_level: String,
) -> Result<ComponentInstallPlan, CommandError> {
    blocking(move || {
        component_install_plan_blocking(source, catalog, namespace_id, install_root, trust_level)
    })
    .await
}

#[tauri::command]
pub async fn component_install_apply(
    plan: ComponentInstallPlan,
    approve_overwrite: bool,
    acknowledge_unsandboxed: bool,
) -> Result<ComponentInstallReport, CommandError> {
    blocking(move || {
        component_install_apply_blocking(plan, approve_overwrite, acknowledge_unsandboxed)
    })
    .await
}

#[tauri::command]
pub async fn component_promote(
    install_root: String,
    namespace_id: String,
    version: String,
    approve_overwrite: bool,
    acknowledge_unsandboxed: bool,
) -> Result<ComponentInstallReport, CommandError> {
    blocking(move || {
        component_promote_blocking(
            install_root,
            namespace_id,
            version,
            approve_overwrite,
            acknowledge_unsandboxed,
        )
    })
    .await
}

#[tauri::command]
pub async fn component_discard(
    install_root: String,
    namespace_id: String,
    version: String,
    approve_modified: bool,
) -> Result<Vec<String>, CommandError> {
    blocking(move || {
        component_discard_blocking(install_root, namespace_id, version, approve_modified)
    })
    .await
}

#[tauri::command]
pub async fn package_doctor(install_root: String) -> Result<InstallDoctorReport, CommandError> {
    blocking(move || package_doctor_blocking(install_root)).await
}

#[tauri::command]
pub async fn package_rollback_plan(
    install_root: String,
) -> Result<PreStudioRollbackPlan, CommandError> {
    blocking(move || package_rollback_plan_blocking(install_root)).await
}

#[tauri::command]
pub async fn package_rollback_apply(
    plan: PreStudioRollbackPlan,
    approve_modified: bool,
) -> Result<PreStudioRollbackReport, CommandError> {
    blocking(move || package_rollback_apply_blocking(plan, approve_modified)).await
}

#[tauri::command]
pub async fn capture_noctalia_live() -> Result<CapturedAppearance, CommandError> {
    blocking(capture_noctalia_live_blocking).await
}

#[tauri::command]
pub async fn capture_diff(
    profile: ThemeTokens,
    captured: CapturedAppearance,
) -> scarlix_core::CaptureDiff {
    blocking(move || capture_diff_blocking(profile, captured)).await
}

#[tauri::command]
pub async fn capture_snapshot(
    path: String,
    id: String,
    name: String,
    captured: CapturedAppearance,
    fallback: Option<ThemeTokens>,
) -> Result<ProjectView, CommandError> {
    blocking(move || capture_snapshot_blocking(path, id, name, captured, fallback)).await
}

#[tauri::command]
pub async fn capture_import_validate(json: String) -> Result<ValidationReport, CommandError> {
    blocking(move || capture_import_validate_blocking(json)).await
}

#[tauri::command]
pub async fn export_checklist() -> Vec<scarlix_core::sanitize::ChecklistItem> {
    blocking(export_checklist_blocking).await
}

#[tauri::command]
pub async fn sanitize_preview(json: String) -> Result<SanitizationPreview, CommandError> {
    blocking(move || sanitize_preview_blocking(json)).await
}

#[tauri::command]
pub async fn catalog_scan(sources: Vec<String>) -> Result<CatalogScan, CommandError> {
    blocking(move || catalog_scan_blocking(sources)).await
}

#[tauri::command]
pub async fn shell_list() -> Vec<ShellListEntry> {
    blocking(shell_list_blocking).await
}

#[tauri::command]
pub async fn shell_support_matrix() -> scarlix_adapter_sdk::SupportMatrix {
    blocking(shell_support_matrix_blocking).await
}

#[tauri::command]
pub async fn shell_plan_switch(to_shell_id: String) -> Result<SwitchPlan, CommandError> {
    blocking(move || shell_plan_switch_blocking(to_shell_id)).await
}

#[tauri::command]
pub async fn shell_execute_switch(
    to_shell_id: String,
    guard: SwitchGuard,
) -> Result<SwitchReport, CommandError> {
    blocking(move || shell_execute_switch_blocking(to_shell_id, guard)).await
}

#[tauri::command]
pub async fn shell_plan_action(
    shell_id: String,
    action_id: String,
) -> Result<Vec<String>, CommandError> {
    blocking(move || shell_plan_action_blocking(shell_id, action_id)).await
}

#[tauri::command]
pub async fn profile_sample_compose() -> Result<ProfileSampleView, CommandError> {
    blocking(profile_sample_compose_blocking).await
}

#[tauri::command]
pub async fn mode_list() -> Result<ModeListView, CommandError> {
    blocking(mode_list_blocking).await
}

#[tauri::command]
pub async fn mode_plan(mode: ModeProfile) -> Result<ModePlanView, CommandError> {
    blocking(move || mode_plan_blocking(mode)).await
}

#[tauri::command]
pub async fn mode_enter(mode: ModeProfile, guard: ModeGuard) -> Result<ModeReport, CommandError> {
    blocking(move || mode_enter_blocking(mode, guard)).await
}

#[tauri::command]
pub async fn mode_leave() -> Result<ModeReport, CommandError> {
    blocking(mode_leave_blocking).await
}

#[tauri::command]
pub async fn widget_templates_list() -> Vec<WidgetTemplate> {
    blocking(widget_templates_list_blocking).await
}

#[tauri::command]
pub async fn widget_evaluate(
    descriptor: CoreWidgetDescriptor,
    values: std::collections::BTreeMap<String, serde_json::Value>,
    tokens: ThemeTokens,
) -> Result<RenderModel, CommandError> {
    blocking(move || widget_evaluate_blocking(descriptor, values, tokens)).await
}

#[tauri::command]
pub async fn ai_agent_info() -> AgentInfo {
    blocking(ai_agent_info_blocking).await
}

#[tauri::command]
pub async fn ai_agent_validate(
    operation_id: String,
    params: serde_json::Value,
) -> ValidationReport {
    blocking(move || ai_agent_validate_blocking(operation_id, params)).await
}

#[tauri::command]
pub async fn ai_verify_tokens(
    candidate: ThemeTokens,
    current: Option<ThemeTokens>,
) -> VerifiedProposal {
    blocking(move || ai_verify_tokens_blocking(candidate, current)).await
}

#[tauri::command]
pub async fn ai_apply_approved(
    verified: VerifiedProposal,
    approval: ProposalApproval,
) -> Result<ThemeTokens, CommandError> {
    blocking(move || ai_apply_approved_blocking(verified, approval)).await
}

#[tauri::command]
pub async fn import_scan(path: String) -> Result<ImportReport, CommandError> {
    blocking(move || import_scan_blocking(path)).await
}

#[tauri::command]
pub async fn import_plan(
    report: ImportReport,
    dest_dir: String,
) -> Result<ExportPlan, CommandError> {
    blocking(move || import_plan_blocking(report, dest_dir)).await
}

#[tauri::command]
pub async fn import_apply(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    blocking(move || import_apply_blocking(plan, approve_overwrite)).await
}

#[tauri::command]
pub async fn display_sample() -> DisplayProfile {
    blocking(display_sample_blocking).await
}

#[tauri::command]
pub async fn display_plan(current: DisplayProfile, target: DisplayProfile) -> DisplayPlanView {
    blocking(move || display_plan_blocking(current, target)).await
}

#[tauri::command]
pub async fn rice_template_list() -> Vec<RiceTemplateInfo> {
    blocking(rice_template_list_blocking).await
}

#[tauri::command]
pub async fn rice_create_from_template(
    template_id: String,
    name: String,
    tokens: ThemeTokens,
) -> Result<RiceProject, CommandError> {
    blocking(move || rice_create_from_template_blocking(template_id, name, tokens)).await
}

#[tauri::command]
pub async fn rice_validate(rice: RiceProject) -> ValidationReport {
    blocking(move || rice_validate_blocking(rice)).await
}

#[tauri::command]
pub async fn rice_diff(
    base: RiceProject,
    draft: RiceProject,
) -> Vec<scarlix_core::theme_engine::TokenDiff> {
    blocking(move || rice_diff_blocking(base, draft)).await
}

#[tauri::command]
pub async fn rice_plan_export(
    manifest: ProjectManifest,
    rice: RiceProject,
    dest_dir: String,
    target: String,
) -> Result<ExportPlan, CommandError> {
    blocking(move || rice_plan_export_blocking(manifest, rice, dest_dir, target)).await
}

#[tauri::command]
pub async fn rice_apply_export(
    plan: ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, CommandError> {
    blocking(move || rice_apply_export_blocking(plan, approve_overwrite)).await
}

#[tauri::command]
pub async fn rice_compositor_info() -> RiceCompositorInfo {
    blocking(rice_compositor_info_blocking).await
}

#[tauri::command]
pub async fn rice_targets_info() -> Vec<RiceTargetInfo> {
    blocking(rice_targets_info_blocking).await
}

#[tauri::command]
pub async fn targets_matrix() -> Vec<scarlix_core::targets::TargetCapabilities> {
    blocking(targets_matrix_blocking).await
}

#[tauri::command]
pub async fn targets_degradation(
    target: String,
    rice: RiceProject,
) -> Vec<scarlix_core::targets::Degradation> {
    blocking(move || targets_degradation_blocking(target, rice)).await
}

#[tauri::command]
pub async fn rice_import_dotfiles(
    dir: String,
    name: String,
    tokens: ThemeTokens,
) -> Result<scarlix_core::rice_import::RiceImportReport, CommandError> {
    blocking(move || rice_import_dotfiles_blocking(dir, name, tokens)).await
}

#[tauri::command]
pub async fn preset_export(
    meta: PresetMeta,
    rice: RiceProject,
    tokens: ThemeTokens,
    dest_file: String,
    approve_overwrite: bool,
    sign_as: Option<String>,
) -> Result<PresetExportReport, CommandError> {
    blocking(move || {
        preset_export_blocking(meta, rice, tokens, dest_file, approve_overwrite, sign_as)
    })
    .await
}

#[tauri::command]
pub async fn preset_validate(archive_path: String) -> Result<PresetValidation, CommandError> {
    blocking(move || preset_validate_blocking(archive_path)).await
}

#[tauri::command]
pub async fn preset_import(archive_path: String) -> Result<PresetImport, CommandError> {
    blocking(move || preset_import_blocking(archive_path)).await
}

#[tauri::command]
pub async fn preset_gallery_scan(sources: Vec<String>) -> Result<PresetGalleryScan, CommandError> {
    blocking(move || preset_gallery_scan_blocking(sources)).await
}

#[tauri::command]
pub async fn preset_install_plan(
    archive_path: String,
    install_root: String,
) -> Result<scarlix_core::InstallPlan, CommandError> {
    blocking(move || preset_install_plan_blocking(archive_path, install_root)).await
}

#[tauri::command]
pub async fn preset_install_apply(
    plan: scarlix_core::InstallPlan,
    approve_overwrite: bool,
) -> Result<scarlix_core::InstallReport, CommandError> {
    blocking(move || preset_install_apply_blocking(plan, approve_overwrite)).await
}

#[tauri::command]
pub async fn dotfiles_plan(
    meta: PresetMeta,
    rice: RiceProject,
    tokens: ThemeTokens,
    dest_dir: String,
    approve_overwrite: bool,
) -> Result<DotfilesPlan, CommandError> {
    blocking(move || dotfiles_plan_blocking(meta, rice, tokens, dest_dir, approve_overwrite)).await
}

#[tauri::command]
pub async fn dotfiles_apply(
    meta: PresetMeta,
    rice: RiceProject,
    tokens: ThemeTokens,
    dest_dir: String,
    approve_overwrite: bool,
    git_init: bool,
) -> Result<DotfilesReport, CommandError> {
    blocking(move || {
        dotfiles_apply_blocking(meta, rice, tokens, dest_dir, approve_overwrite, git_init)
    })
    .await
}

#[tauri::command]
pub async fn registry_sources_list(
    sources_path: String,
) -> Result<Vec<RegistrySource>, CommandError> {
    blocking(move || registry_sources_list_blocking(sources_path)).await
}

#[tauri::command]
pub async fn registry_source_add(
    sources_path: String,
    source: RegistrySource,
) -> Result<Vec<RegistrySource>, CommandError> {
    blocking(move || registry_source_add_blocking(sources_path, source)).await
}

#[tauri::command]
pub async fn registry_source_remove(
    sources_path: String,
    source_id: String,
) -> Result<Vec<RegistrySource>, CommandError> {
    blocking(move || registry_source_remove_blocking(sources_path, source_id)).await
}

#[tauri::command]
pub async fn registry_fetch(
    source: RegistrySource,
    approve_network: bool,
) -> Result<RegistryFetch, CommandError> {
    blocking(move || registry_fetch_blocking(source, approve_network)).await
}

#[tauri::command]
pub async fn registry_install_plan(
    source: RegistrySource,
    entry_id: String,
    version: String,
    cache_dir: String,
    install_root: String,
    approve_network: bool,
) -> Result<RegistryInstallPlan, CommandError> {
    blocking(move || {
        registry_install_plan_blocking(
            source,
            entry_id,
            version,
            cache_dir,
            install_root,
            approve_network,
        )
    })
    .await
}

#[tauri::command]
pub async fn registry_install_apply(
    plan: RegistryInstallPlan,
    approve_overwrite: bool,
    acknowledge_unsandboxed: bool,
) -> Result<scarlix_core::InstallReport, CommandError> {
    blocking(move || {
        registry_install_apply_blocking(plan, approve_overwrite, acknowledge_unsandboxed)
    })
    .await
}

/// Live system snapshot for the rice bar preview (point 12):
/// read-only `/proc` + `/sys`, no network, no subprocess. Missing
/// hardware (e.g. no battery on a desktop) stays `None`.
pub fn live_system_data_blocking() -> scarlix_core::live_data::LiveSystemData {
    scarlix_core::live_data::read_live_system_data()
}

#[tauri::command]
pub async fn live_system_data() -> scarlix_core::live_data::LiveSystemData {
    blocking(live_system_data_blocking).await
}

/// Explicit weather fetch (point 12): only ever called from the
/// preview's button with the coordinates the user configured on
/// the weather widget. Validates the opt-in configuration again
/// in the core; there is no background or silent fetching.
pub fn fetch_weather_blocking(
    latitude: f64,
    longitude: f64,
) -> Result<scarlix_core::live_data::WeatherReading, CommandError> {
    let mut settings = std::collections::BTreeMap::new();
    settings.insert(
        "weatherSource".to_string(),
        serde_json::json!(scarlix_core::live_data::WEATHER_SOURCE_OPEN_METEO),
    );
    settings.insert("latitude".to_string(), serde_json::json!(latitude));
    settings.insert("longitude".to_string(), serde_json::json!(longitude));
    let config =
        scarlix_core::live_data::WeatherConfig::from_settings(&settings).ok_or_else(|| {
            CommandError::new(
                "WEATHER_CONFIG_INVALID",
                "latitude must be in [-90, 90] and longitude in [-180, 180]",
            )
        })?;
    scarlix_core::live_data::fetch_open_meteo(&config)
        .map_err(|e| CommandError::new("WEATHER_FETCH_FAILED", e))
}

#[tauri::command]
pub async fn fetch_weather(
    latitude: f64,
    longitude: f64,
) -> Result<scarlix_core::live_data::WeatherReading, CommandError> {
    blocking(move || fetch_weather_blocking(latitude, longitude)).await
}

// --- Diagnostics CLI / preset / live preview / WASM sandbox ---
// (Starship/Mandara-inspired, own code; see docs/diagnostics-cli.md)

/// Adapter diagnostics shared by the CLI and the GUI doctor.
pub fn adapter_diagnostics() -> Vec<scarlix_core::AdapterDiagnostic> {
    let registry = adapter_registry();
    registry
        .manifests()
        .into_iter()
        .map(|manifest| {
            let detected = registry
                .get(&manifest.id)
                .map(|adapter| adapter.detect_environment());
            scarlix_core::AdapterDiagnostic {
                id: manifest.id.clone(),
                name: manifest.name.clone(),
                version: manifest.version.clone(),
                detected_version: detected.as_ref().and_then(|env| env.version.clone()),
                tested_versions: manifest
                    .targets
                    .iter()
                    .flat_map(|target| target.version.tested.clone())
                    .collect(),
            }
        })
        .collect()
}

pub fn diagnostics_doctor_blocking(
    dest_path: Option<String>,
) -> Result<scarlix_core::DoctorDiagnostics, CommandError> {
    let dest = match dest_path.filter(|p| !p.trim().is_empty()) {
        Some(path) => Some(expand_path(&path)?),
        None => None,
    };
    Ok(scarlix_core::doctor_diagnostics(
        adapter_diagnostics(),
        dest.as_deref(),
    ))
}

#[tauri::command]
pub async fn diagnostics_doctor(
    dest_path: Option<String>,
) -> Result<scarlix_core::DoctorDiagnostics, CommandError> {
    blocking(move || diagnostics_doctor_blocking(dest_path)).await
}

#[tauri::command]
pub async fn diagnostics_timings() -> Vec<scarlix_core::TimingEntry> {
    blocking(scarlix_core::timings).await
}

#[tauri::command]
pub async fn diagnostics_explain(topic: Option<String>) -> Vec<scarlix_core::ExplainEntry> {
    blocking(move || scarlix_core::explain(topic.as_deref())).await
}

#[tauri::command]
pub async fn diagnostics_print_config() -> scarlix_core::EffectiveConfig {
    blocking(|| scarlix_core::print_config(adapter_diagnostics())).await
}

#[tauri::command]
pub async fn diagnostics_commands() -> Vec<scarlix_core::CommandCatalogueEntry> {
    blocking(scarlix_core::command_catalogue).await
}

#[tauri::command]
pub async fn builtin_preset_list() -> Vec<scarlix_core::BuiltinPreset> {
    blocking(scarlix_core::builtin_presets).await
}

pub fn builtin_preset_apply_blocking(
    preset_id: String,
    dest_path: String,
    approve_overwrite: bool,
) -> Result<scarlix_core::BuiltinPresetReport, CommandError> {
    let dest = expand_path(&dest_path)?;
    Ok(scarlix_core::apply_builtin_preset(
        &preset_id,
        &dest,
        approve_overwrite,
    )?)
}

#[tauri::command]
pub async fn builtin_preset_apply(
    preset_id: String,
    dest_path: String,
    approve_overwrite: bool,
) -> Result<scarlix_core::BuiltinPresetReport, CommandError> {
    blocking(move || builtin_preset_apply_blocking(preset_id, dest_path, approve_overwrite)).await
}

#[tauri::command]
pub async fn live_preview_status() -> scarlix_core::LivePreviewStatus {
    blocking(|| scarlix_core::live_preview_status(&scarlix_core::default_preview_dir())).await
}

pub fn live_preview_publish_blocking(
    tokens: ThemeTokens,
    rice: Option<scarlix_core::RiceProject>,
    label: String,
) -> Result<scarlix_core::LivePreviewStatus, CommandError> {
    Ok(scarlix_core::live_preview_publish(
        &scarlix_core::default_preview_dir(),
        &tokens,
        rice.as_ref(),
        &label,
    )?)
}

#[tauri::command]
pub async fn live_preview_publish(
    tokens: ThemeTokens,
    rice: Option<scarlix_core::RiceProject>,
    label: String,
) -> Result<scarlix_core::LivePreviewStatus, CommandError> {
    blocking(move || live_preview_publish_blocking(tokens, rice, label)).await
}

#[tauri::command]
pub async fn live_preview_revert() -> Result<scarlix_core::LivePreviewStatus, CommandError> {
    blocking(|| {
        scarlix_core::live_preview_revert(&scarlix_core::default_preview_dir())
            .map_err(CommandError::from)
    })
    .await
}

#[tauri::command]
pub async fn wasm_test_plugin() -> Result<scarlix_core::WasmRunReport, CommandError> {
    blocking(|| {
        scarlix_core::run_wasm_plugin(
            "org.scarlix.test-plugin",
            scarlix_core::TEST_PLUGIN_WAT.as_bytes(),
            &[],
            scarlix_core::WasmLimits::default(),
            0,
        )
        .map_err(CommandError::from)
    })
    .await
}

/// Run a user-chosen `.wasm` plugin file in the sandbox. The file
/// is read bounded (8 MiB cap in the core); permissions are the
/// declared list from the UI, re-validated in the core.
pub fn wasm_run_plugin_blocking(
    plugin_path: String,
    permissions: Vec<String>,
) -> Result<scarlix_core::WasmRunReport, CommandError> {
    let path = expand_path(&plugin_path)?;
    let bytes = std::fs::read(&path).map_err(|e| {
        CommandError::new(
            "WASM_READ_FAILED",
            format!("reading {}: {e}", path.display()),
        )
    })?;
    let plugin_id = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "plugin".into());
    Ok(scarlix_core::run_wasm_plugin(
        &plugin_id,
        &bytes,
        &permissions,
        scarlix_core::WasmLimits::default(),
        0,
    )?)
}

#[tauri::command]
pub async fn wasm_run_plugin(
    plugin_path: String,
    permissions: Vec<String>,
) -> Result<scarlix_core::WasmRunReport, CommandError> {
    blocking(move || wasm_run_plugin_blocking(plugin_path, permissions)).await
}

// --- Milestone W: widget SDK contracts + service catalog ---
//
// Contracts are validated hard in the core; service data flows
// through this local backend only. An API key is read from the OS
// credential store solely to report presence and is never returned
// to the frontend.

// --- Milestone Z1: kiosk / companion deck editor ---
//
// The portable layer carries registered action ids only. Local
// payloads reach the export plan solely for explicitly confirmed
// action ids; Studio opens no server and no LAN listener.

pub fn kiosk_default_blocking() -> scarlix_core::KioskLayer {
    scarlix_core::default_kiosk_layer()
}

#[tauri::command]
pub async fn kiosk_default() -> scarlix_core::KioskLayer {
    blocking(kiosk_default_blocking).await
}

pub fn kiosk_validate_blocking(layer: scarlix_core::KioskLayer) -> ValidationReport {
    report_from(layer.validate())
}

#[tauri::command]
pub async fn kiosk_validate(layer: scarlix_core::KioskLayer) -> ValidationReport {
    blocking(move || kiosk_validate_blocking(layer)).await
}

pub fn kiosk_privacy_blocking(layer: scarlix_core::KioskLayer) -> scarlix_core::PrivacyManifest {
    scarlix_core::privacy_manifest(&layer)
}

#[tauri::command]
pub async fn kiosk_privacy(layer: scarlix_core::KioskLayer) -> scarlix_core::PrivacyManifest {
    blocking(move || kiosk_privacy_blocking(layer)).await
}

pub fn kiosk_export_plan_blocking(
    layer: scarlix_core::KioskLayer,
    theme: scarlix_core::KioskTheme,
    bindings: Vec<scarlix_core::LocalActionBinding>,
    confirmed_action_ids: Vec<String>,
) -> Result<scarlix_core::KioskExport, CommandError> {
    scarlix_core::plan_kiosk_export(&layer, &theme, &bindings, &confirmed_action_ids).map_err(
        |errors| {
            CommandError::new(
                "KIOSK_INVALID",
                errors
                    .iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("; "),
            )
        },
    )
}

#[tauri::command]
pub async fn kiosk_export_plan(
    layer: scarlix_core::KioskLayer,
    theme: scarlix_core::KioskTheme,
    bindings: Vec<scarlix_core::LocalActionBinding>,
    confirmed_action_ids: Vec<String>,
) -> Result<scarlix_core::KioskExport, CommandError> {
    blocking(move || kiosk_export_plan_blocking(layer, theme, bindings, confirmed_action_ids)).await
}

// --- Milestone Y: spatial desktop runtime ---
//
// Overview overlay (cards, not live windows), topic spaces,
// pins and a shader wallpaper that sleeps to 0 fps at rest.

pub fn spatial_default_blocking() -> scarlix_core::SpatialLayer {
    scarlix_core::default_spatial_layer()
}

#[tauri::command]
pub async fn spatial_default() -> scarlix_core::SpatialLayer {
    blocking(spatial_default_blocking).await
}

pub fn spatial_validate_blocking(layer: scarlix_core::SpatialLayer) -> ValidationReport {
    report_from(layer.validate())
}

#[tauri::command]
pub async fn spatial_validate(layer: scarlix_core::SpatialLayer) -> ValidationReport {
    blocking(move || spatial_validate_blocking(layer)).await
}

pub fn spatial_export_plan_blocking(
    layer: scarlix_core::SpatialLayer,
) -> Result<scarlix_core::SpatialExport, CommandError> {
    scarlix_core::plan_spatial_export(&layer).map_err(|errors| {
        CommandError::new(
            "SPATIAL_INVALID",
            errors
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; "),
        )
    })
}

#[tauri::command]
pub async fn spatial_export_plan(
    layer: scarlix_core::SpatialLayer,
) -> Result<scarlix_core::SpatialExport, CommandError> {
    blocking(move || spatial_export_plan_blocking(layer)).await
}

// --- Milestone Z: companion deck and advanced effects ---
//
// Phone/tablet deck design + export only (no LAN server),
// audio-reactive widgets, elastic drag, Lottie widgets.

pub fn companion_default_blocking() -> scarlix_core::CompanionLayer {
    scarlix_core::default_companion_layer()
}

#[tauri::command]
pub async fn companion_default() -> scarlix_core::CompanionLayer {
    blocking(companion_default_blocking).await
}

pub fn companion_validate_blocking(layer: scarlix_core::CompanionLayer) -> ValidationReport {
    report_from(layer.validate())
}

#[tauri::command]
pub async fn companion_validate(layer: scarlix_core::CompanionLayer) -> ValidationReport {
    blocking(move || companion_validate_blocking(layer)).await
}

pub fn companion_export_plan_blocking(
    layer: scarlix_core::CompanionLayer,
) -> Result<scarlix_core::CompanionExport, CommandError> {
    scarlix_core::plan_companion_export(&layer).map_err(|errors| {
        CommandError::new(
            "COMPANION_INVALID",
            errors
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; "),
        )
    })
}

#[tauri::command]
pub async fn companion_export_plan(
    layer: scarlix_core::CompanionLayer,
) -> Result<scarlix_core::CompanionExport, CommandError> {
    blocking(move || companion_export_plan_blocking(layer)).await
}

pub fn widget_sdk_capabilities_blocking() -> Vec<scarlix_core::CapabilityInfo> {
    scarlix_core::widget_capabilities()
}

#[tauri::command]
pub async fn widget_sdk_capabilities() -> Vec<scarlix_core::CapabilityInfo> {
    blocking(widget_sdk_capabilities_blocking).await
}

pub fn widget_sdk_catalog_blocking() -> Vec<scarlix_core::ServiceWidgetCatalogEntry> {
    scarlix_core::service_widget_catalog()
}

#[tauri::command]
pub async fn widget_sdk_catalog() -> Vec<scarlix_core::ServiceWidgetCatalogEntry> {
    blocking(widget_sdk_catalog_blocking).await
}

pub fn widget_sdk_validate_blocking(
    contract_json: String,
) -> Result<ValidationReport, CommandError> {
    if contract_json.trim().is_empty() {
        return Err(CommandError::new(
            "WIDGET_CONTRACT_EMPTY",
            "widget contract JSON must not be empty",
        ));
    }
    let errors = match scarlix_core::WidgetContract::from_json(&contract_json) {
        Ok(contract) => contract.validate(),
        Err(e) => vec![e],
    };
    Ok(report_from(errors))
}

#[tauri::command]
pub async fn widget_sdk_validate(contract_json: String) -> Result<ValidationReport, CommandError> {
    blocking(move || widget_sdk_validate_blocking(contract_json)).await
}

/// Run the built-in reference layout module as a pure WASM function
/// under the contract's declared limits. The contract must declare
/// the wasm-pure layout; anything else is rejected in the core.
pub fn widget_sdk_layout_test_blocking(
    contract: scarlix_core::WidgetContract,
    width_px: i32,
    height_px: i32,
    component_count: i32,
) -> Result<scarlix_core::LayoutResult, CommandError> {
    Ok(scarlix_core::run_wasm_layout(
        &contract,
        scarlix_core::REFERENCE_LAYOUT_WAT.as_bytes(),
        scarlix_core::LayoutInput {
            width_px,
            height_px,
            component_count,
        },
    )?)
}

#[tauri::command]
pub async fn widget_sdk_layout_test(
    contract: scarlix_core::WidgetContract,
    width_px: i32,
    height_px: i32,
    component_count: i32,
) -> Result<scarlix_core::LayoutResult, CommandError> {
    blocking(move || {
        widget_sdk_layout_test_blocking(contract, width_px, height_px, component_count)
    })
    .await
}

/// Service data for a catalog widget, fetched/read by this backend.
/// Weather requires the explicit coordinates from the UI click;
/// Docker reads the local unix socket read-only; system reads
/// /proc + /sys. Values only — never a key.
pub fn widget_sdk_service_data_blocking(
    catalog_id: String,
    latitude: Option<f64>,
    longitude: Option<f64>,
) -> Result<scarlix_core::ServiceWidgetData, CommandError> {
    let entry = scarlix_core::catalog_entry(&catalog_id).ok_or_else(|| {
        CommandError::new(
            "WIDGET_CATALOG_UNKNOWN",
            format!("unknown service widget {catalog_id:?}"),
        )
    })?;
    match entry.id.as_str() {
        "system" => {
            let first = scarlix_core::live_data::read_live_system_data();
            std::thread::sleep(std::time::Duration::from_millis(200));
            let snapshot = scarlix_core::live_data::read_live_system_data();
            let cpu = match (first.cpu, snapshot.cpu) {
                (Some(prev), Some(cur)) => scarlix_core::live_data::cpu_percent(prev, cur),
                _ => None,
            };
            Ok(scarlix_core::system_service_data(
                &entry.contract,
                &snapshot,
                cpu,
            )?)
        }
        "weather" => {
            let (latitude, longitude) =
                match (latitude, longitude) {
                    (Some(lat), Some(lon)) => (lat, lon),
                    _ => return Err(CommandError::new(
                        "WEATHER_CONFIG_INVALID",
                        "weather needs your explicit latitude and longitude; nothing is geolocated",
                    )),
                };
            let reading = fetch_weather_blocking(latitude, longitude)?;
            Ok(scarlix_core::weather_service_data(
                &entry.contract,
                &reading,
                false,
            )?)
        }
        "docker" => {
            let containers = scarlix_core::fetch_docker_containers(std::path::Path::new(
                scarlix_core::DOCKER_SOCKET_PATH,
            ))?;
            Ok(scarlix_core::docker_service_data(
                &entry.contract,
                &containers,
            )?)
        }
        other => Err(CommandError::new(
            "WIDGET_CATALOG_UNKNOWN",
            format!("service widget {other:?} has no backend fetcher yet"),
        )),
    }
}

#[tauri::command]
pub async fn widget_sdk_service_data(
    catalog_id: String,
    latitude: Option<f64>,
    longitude: Option<f64>,
) -> Result<scarlix_core::ServiceWidgetData, CommandError> {
    blocking(move || widget_sdk_service_data_blocking(catalog_id, latitude, longitude)).await
}

/// Fetch plan for a contract: credential reference + presence only.
pub fn widget_sdk_fetch_plan_blocking(
    contract: scarlix_core::WidgetContract,
) -> Result<scarlix_core::ServiceFetchPlan, CommandError> {
    let store = scarlix_core::ai_credentials::SecretServiceStore;
    let present = scarlix_core::credential_present_in_store(&contract, &store)?;
    Ok(scarlix_core::plan_service_fetch(&contract, present)?)
}

#[tauri::command]
pub async fn widget_sdk_fetch_plan(
    contract: scarlix_core::WidgetContract,
) -> Result<scarlix_core::ServiceFetchPlan, CommandError> {
    blocking(move || widget_sdk_fetch_plan_blocking(contract)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_reports_versions() {
        let env = app_get_environment_blocking();
        assert_eq!(env.app_version, env!("CARGO_PKG_VERSION"));
        assert!(!env.os.is_empty());
        assert!(!env.arch.is_empty());
    }

    #[test]
    fn async_wrappers_run_blocking_bodies() {
        // Audit S11: the frontend-facing commands are async wrappers
        // over the synchronous bodies via spawn_blocking.
        let env = tauri::async_runtime::block_on(app_get_environment());
        assert_eq!(env.app_version, env!("CARGO_PKG_VERSION"));
        let report =
            tauri::async_runtime::block_on(sudp_validate_manifest(sudp_sample_manifest_blocking()))
                .unwrap();
        assert!(report.valid);
        let err = tauri::async_runtime::block_on(project_open("   ".into())).unwrap_err();
        assert_eq!(err.code, "PATH_EMPTY");
    }

    #[test]
    fn sample_manifest_validates() {
        let report = sudp_validate_manifest_blocking(sudp_sample_manifest_blocking()).unwrap();
        assert!(report.valid, "errors: {:?}", report.errors.len());
    }

    #[test]
    fn empty_manifest_is_structured_error() {
        let err = sudp_validate_manifest_blocking("  ".into()).unwrap_err();
        assert_eq!(err.code, "MANIFEST_EMPTY");
    }

    #[test]
    fn invalid_manifest_reports_issues() {
        let report = sudp_validate_manifest_blocking("{}".into()).unwrap();
        assert!(!report.valid);
        assert!(!report.errors.is_empty());
    }

    #[test]
    fn sample_tokens_parse_and_validate() {
        let tokens = theme_sample_tokens_blocking().unwrap();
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
            project_create_blocking(path.clone(), "Test".into(), "org.example.test-theme".into())
                .unwrap();
        assert_eq!(created.summary.name, "Test");
        assert_eq!(created.summary.color_count, 12);

        // Creating again over the same directory must refuse, not overwrite.
        let err = project_create_blocking(path.clone(), "Again".into(), "org.example.again".into())
            .unwrap_err();
        assert_eq!(err.code, "PROJECT_DIR_NOT_EMPTY");

        let opened = project_open_blocking(path.clone()).unwrap();
        let mut manifest = opened.manifest.clone();
        manifest.project.name = "Renamed".into();
        let saved = project_save_blocking(path.clone(), manifest, opened.tokens.clone()).unwrap();
        assert_eq!(saved.summary.name, "Renamed");

        assert!(project_validate_blocking(path.clone()).unwrap().valid);
        assert_eq!(
            project_get_summary_blocking(path.clone()).unwrap().name,
            "Renamed"
        );
        let _ = std::fs::remove_dir_all(&path);
    }

    #[test]
    fn project_open_missing_is_structured_error() {
        let path = temp_project_path("missing");
        let err = project_open_blocking(path).unwrap_err();
        assert_eq!(err.code, "MANIFEST_NOT_FOUND");
        let err = project_open_blocking("   ".into()).unwrap_err();
        assert_eq!(err.code, "PATH_EMPTY");
    }

    #[test]
    fn project_create_invalid_id_reports_issues() {
        let path = temp_project_path("badid");
        let err =
            project_create_blocking(path.clone(), "Bad".into(), "Not An Id!".into()).unwrap_err();
        assert_eq!(err.code, "PROJECT_INVALID");
        assert!(!err.issues.is_empty());
        let _ = std::fs::remove_dir_all(&path);
    }

    #[test]
    fn theme_metadata_and_validation() {
        let metadata = theme_get_token_metadata_blocking();
        assert_eq!(metadata.len(), 29);
        assert!(metadata
            .iter()
            .any(|m| m.path == "colors.primary" && m.kind == "color"));
        let tokens = theme_sample_tokens_blocking().unwrap();
        assert!(theme_validate_blocking(tokens.clone()).valid);
        let mut bad = tokens;
        bad.colors.insert("primary".into(), "purple".into());
        let report = theme_validate_blocking(bad);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.path == "colors.primary"));
    }

    #[test]
    fn theme_export_plan_and_apply() {
        let path = temp_project_path("export-src");
        let created =
            project_create_blocking(path.clone(), "Test".into(), "org.example.test-theme".into())
                .unwrap();
        let dest = temp_project_path("export-dest");
        let plan = theme_plan_export_blocking(
            created.manifest.clone(),
            created.tokens.clone().unwrap(),
            dest.clone(),
        )
        .unwrap();
        assert!(plan.files.iter().all(|f| f.action == "create"));
        let report = theme_apply_export_blocking(plan, false).unwrap();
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
        let plan =
            theme_plan_export_blocking(created.manifest.clone(), changed, dest.clone()).unwrap();
        assert!(plan.files.iter().any(|f| f.action == "replace"));
        let err = theme_apply_export_blocking(plan.clone(), false).unwrap_err();
        assert_eq!(err.code, "EXPORT_OVERWRITE_NOT_APPROVED");
        assert_eq!(
            theme_apply_export_blocking(plan, true)
                .unwrap()
                .written
                .len(),
            2
        );
        let _ = std::fs::remove_dir_all(&path);
        let _ = std::fs::remove_dir_all(&dest);
    }
    #[test]
    fn adapter_list_and_manifest() {
        let manifests = adapter_list_blocking();
        // Noctalia + Caelestia + DMS (L2) + Waybar + Quickshell (R)
        // + COSMIC (point 7) + driftwm + Mandara (X) + example adapter.
        assert_eq!(manifests.len(), 9);
        let ids: Vec<&str> = manifests.iter().map(|m| m.id.as_str()).collect();
        assert!(ids.contains(&"scarlix.caelestia"));
        assert!(ids.contains(&"scarlix.dms"));
        assert!(ids.contains(&"scarlix.waybar"));
        assert!(ids.contains(&"scarlix.quickshell"));
        assert!(ids.contains(&"scarlix.cosmic"));
        // Neither new adapter claims a tested version yet.
        for id in ["scarlix.caelestia", "scarlix.dms"] {
            let manifest = adapter_get_manifest_blocking(id.into()).unwrap();
            assert!(manifest.targets[0].version.tested.is_empty(), "{id}");
        }
        // Shell list + matrix + dry-run plan (L1/L2): planning only.
        let shells = shell_list_blocking();
        assert_eq!(shells.len(), 5);
        let matrix = shell_support_matrix_blocking();
        assert_eq!(matrix.adapter_ids.len(), 9);
        let plan = shell_plan_switch_blocking("caelestia".into()).unwrap();
        assert_eq!(plan.to_shell_id, "caelestia");
        // Dry-run guard executes nothing and reports DryRun.
        let report = shell_execute_switch_blocking("dms".into(), SwitchGuard::default()).unwrap();
        assert_eq!(report.outcome, scarlix_core::shell::SwitchOutcome::DryRun);
        assert!(report.executed.is_empty());
        // Verified DMS action resolves; unverified Noctalia one refuses.
        assert_eq!(
            shell_plan_action_blocking("dms".into(), "volume-up".into()).unwrap(),
            vec!["dms", "ipc", "call", "audio", "increment", "5"]
        );
        assert!(shell_plan_action_blocking("noctalia".into(), "toggle-launcher".into()).is_err());
        // Profile composition sample (L3): user keybind preserved.
        let profile = profile_sample_compose_blocking().unwrap();
        assert_eq!(profile.keybinds.preserved_user_chords, vec!["Mod+Space"]);
        let noctalia = adapter_get_manifest_blocking("scarlix.noctalia".into()).unwrap();
        assert_eq!(noctalia.targets[0].version.tested, vec!["5.8.0"]);
        assert!(noctalia.capabilities.theme.export);
        let err = adapter_get_manifest_blocking("nope.nope".into()).unwrap_err();
        assert_eq!(err.code, "ADAPTER_NOT_FOUND");
    }

    #[test]
    fn adapter_capabilities_and_compatibility() {
        let caps = adapter_get_capabilities_blocking("scarlix.noctalia".into()).unwrap();
        assert!(caps.capabilities.iter().any(|c| c.id == "theme.colors"));
        let path = temp_project_path("adapter-compat");
        let created =
            project_create_blocking(path.clone(), "Test".into(), "org.example.test-theme".into())
                .unwrap();
        let report = adapter_validate_project_blocking(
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
        let created = project_create_blocking(
            path.clone(),
            "Midnight".into(),
            "org.example.midnight".into(),
        )
        .unwrap();
        let dest = temp_project_path("adapter-export-dest");
        let plan = adapter_plan_export_blocking(
            "scarlix.noctalia".into(),
            created.manifest.clone(),
            created.tokens.clone().unwrap(),
            dest.clone(),
            None,
        )
        .unwrap();
        assert_eq!(plan.adapter_id, "scarlix.noctalia");
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == "palettes/Midnight.json"));
        let report = adapter_apply_export_blocking(plan, false).unwrap();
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
        assert!(
            widget_validate_blocking(widget_sample_blocking())
                .unwrap()
                .valid
        );
        assert!(
            plugin_validate_blocking(plugin_sample_blocking())
                .unwrap()
                .valid
        );
        assert_eq!(
            widget_validate_blocking(" ".into()).unwrap_err().code,
            "WIDGET_EMPTY"
        );
        assert_eq!(
            plugin_validate_blocking(" ".into()).unwrap_err().code,
            "PLUGIN_EMPTY"
        );
        let bad = widget_validate_blocking(r#"{"schemaVersion":"1.0.0"}"#.into()).unwrap();
        assert!(!bad.valid);
        assert_eq!(permissions_list_blocking().len(), 11);
    }

    #[test]
    fn widget_universal_and_noctalia_export() {
        let widget = WidgetDescriptor::from_json(&widget_sample_blocking()).unwrap();
        let plugin = PluginManifest::from_json(&plugin_sample_blocking()).unwrap();

        let dest = temp_project_path("widget-universal");
        let plan = widget_plan_export_blocking(
            widget.clone(),
            None,
            "universal".into(),
            dest.clone(),
            None,
        )
        .unwrap();
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == "widgets/system-monitor/widget.json"));
        assert_eq!(
            widget_apply_export_blocking(plan, false)
                .unwrap()
                .written
                .len(),
            2
        );
        let _ = std::fs::remove_dir_all(&dest);

        // Noctalia scaffold requires the plugin manifest.
        let dest = temp_project_path("widget-noctalia");
        let err = widget_plan_export_blocking(
            widget.clone(),
            None,
            "scarlix.noctalia".into(),
            dest.clone(),
            None,
        )
        .unwrap_err();
        assert_eq!(err.code, "PLUGIN_MANIFEST_REQUIRED");
        let plan = widget_plan_export_blocking(
            widget.clone(),
            Some(plugin),
            "scarlix.noctalia".into(),
            dest.clone(),
            Some(42),
        )
        .unwrap();
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == "example-plugin/plugin.toml"));
        assert_eq!(
            widget_apply_export_blocking(plan, false)
                .unwrap()
                .written
                .len(),
            4
        );
        let toml =
            std::fs::read_to_string(std::path::Path::new(&dest).join("example-plugin/plugin.toml"))
                .unwrap();
        assert!(toml.contains("plugin_api = 42"));
        let _ = std::fs::remove_dir_all(&dest);

        let err =
            widget_plan_export_blocking(widget, None, "waybar".into(), dest, None).unwrap_err();
        assert_eq!(err.code, "EXPORT_TARGET_UNKNOWN");
    }

    #[test]
    fn widget_compatibility_report_command() {
        let widget = WidgetDescriptor::from_json(&widget_sample_blocking()).unwrap();
        let report = widget_compatibility_report_blocking(widget).unwrap();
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
            credential_account: None,
            timeout_secs: 10,
            max_response_bytes: 64 * 1024,
        }
    }

    #[test]
    fn ai_provider_listing_validation_and_preview() {
        let listed = ai_list_providers_blocking(vec![ai_config()]).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(!listed[0].requires_consent);
        assert!(!listed[0].api_key_configured);

        let caps = ai_validate_provider_blocking(ai_config(), false).unwrap();
        assert_eq!(caps.model, "test-model");

        let mut cloud = ai_config();
        cloud.kind = scarlix_core::AiProviderKind::Cloud;
        assert_eq!(
            ai_validate_provider_blocking(cloud, false)
                .unwrap_err()
                .code,
            "AI_CONFIG_INVALID"
        );

        let tokens = theme_sample_tokens_blocking().unwrap();
        let preview =
            ai_preview_request_blocking(ai_config(), "dark forest".into(), Some(tokens)).unwrap();
        assert!(preview.sends_project_data);
        assert!(preview.prompt.contains("dark forest"));

        // No consent, no network call, structured refusal.
        let err =
            ai_generate_proposal_blocking(ai_config(), "dark".into(), None, false, String::new())
                .unwrap_err();
        assert_eq!(err.code, "AI_CONSENT_REQUIRED");
    }

    #[test]
    fn package_export_inspect_install_uninstall_commands() {
        let path = temp_project_path("package-src");
        let created = project_create_blocking(
            path.clone(),
            "Midnight".into(),
            "org.example.midnight".into(),
        )
        .unwrap();
        // Created projects have no license yet; packaging must refuse.
        let archive = format!("{path}-pkg.tar.gz");
        let err = package_export_blocking(path.clone(), archive.clone(), vec![], false, None)
            .unwrap_err();
        assert_eq!(err.code, "PACKAGE_LICENSE_MISSING");

        let mut manifest = created.manifest.clone();
        manifest.project.license = Some("MIT".into());
        project_save_blocking(path.clone(), manifest, created.tokens.clone()).unwrap();

        let report =
            package_export_blocking(path.clone(), archive.clone(), vec![], false, None).unwrap();
        assert_eq!(report.manifest.id, "org.example.midnight");
        let inspect = package_inspect_blocking(archive.clone()).unwrap();
        assert_eq!(inspect.file_count, 2);

        let root = temp_project_path("package-root");
        let plan = package_install_plan_blocking(archive.clone(), root.clone()).unwrap();
        assert!(!plan.needs_overwrite_approval);
        let installed = package_install_apply_blocking(plan, false).unwrap();
        assert_eq!(installed.written.len(), 2);

        let uninstall = package_uninstall_plan_blocking(
            root.clone(),
            "org.example.midnight".into(),
            "0.1.0".into(),
        )
        .unwrap();
        let removed = package_uninstall_apply_blocking(uninstall, false).unwrap();
        assert_eq!(removed.deleted.len(), 2);

        let _ = std::fs::remove_dir_all(&path);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&archive);
    }
    #[test]
    fn source_catalog_lockfile_and_trust_commands() {
        // Default source is a definition; refresh without network
        // approval is refused, catalog read before fetch is honest.
        let sources = source_list_default_blocking();
        assert_eq!(sources.len(), 1);
        assert!(source_validate_blocking(sources[0].clone()).valid);
        let cache = temp_project_path("source-cache");
        let err = source_refresh_blocking(sources[0].clone(), cache.clone(), false).unwrap_err();
        assert_eq!(err.code, "SOURCE_NETWORK_NOT_APPROVED");
        let err = source_read_catalog_blocking(sources[0].clone(), cache.clone()).unwrap_err();
        assert_eq!(err.code, "SOURCE_NOT_FETCHED");

        // Local fixture source: catalog -> lockfile -> try -> promote
        // -> doctor -> pre-Studio rollback, all offline.
        let root = temp_project_path("source-fixture");
        let plugin_dir = format!("{root}/clock-widget");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(
            format!("{plugin_dir}/plugin.toml"),
            "id = \"alice/clock-widget\"\nname = \"Clock\"\nversion = \"1.0.0\"\nplugin_api = 19\nlicense = \"MIT\"\n",
        )
        .unwrap();
        std::fs::write(format!("{plugin_dir}/widget.luau"), "-- clock\n").unwrap();
        let source = SourceDefinition {
            id: "fixture".into(),
            name: "Fixture".into(),
            kind: "local-directory".into(),
            location: root.clone(),
            channel: "stable".into(),
            built_in: false,
            description: None,
        };
        let catalog = source_read_catalog_blocking(source.clone(), root.clone()).unwrap();
        assert_eq!(catalog.plugins.len(), 1);
        assert_eq!(catalog.plugins[0].namespace_id, "alice.clock-widget");
        // No git checkout -> no exact commit to pin.
        let err = source_build_lockfile_blocking(
            source.clone(),
            catalog.clone(),
            vec!["alice.clock-widget".into()],
            "stable".into(),
        )
        .unwrap_err();
        assert_eq!(err.code, "LOCKFILE_NO_COMMIT");

        let library = temp_project_path("source-library");
        let plan = component_install_plan_blocking(
            source.clone(),
            catalog,
            "alice.clock-widget".into(),
            library.clone(),
            "try-then-promote".into(),
        )
        .unwrap();
        assert_eq!(plan.state, "try");
        let staged = component_install_apply_blocking(plan, false, false).unwrap();
        assert_eq!(staged.state, "try");
        // Promotion of code needs the unsandboxed acknowledgement.
        let err = component_promote_blocking(
            library.clone(),
            "alice.clock-widget".into(),
            "1.0.0".into(),
            false,
            false,
        )
        .unwrap_err();
        assert_eq!(err.code, "TRUST_ACKNOWLEDGEMENT_REQUIRED");
        let promoted = component_promote_blocking(
            library.clone(),
            "alice.clock-widget".into(),
            "1.0.0".into(),
            false,
            true,
        )
        .unwrap();
        assert_eq!(promoted.state, "installed");
        let doctor = package_doctor_blocking(library.clone()).unwrap();
        assert!(doctor.healthy);
        assert_eq!(doctor.components.len(), 1);
        let rollback = package_rollback_plan_blocking(library.clone()).unwrap();
        let report = package_rollback_apply_blocking(rollback, false).unwrap();
        assert_eq!(report.removed_components.len(), 1);
        assert!(package_doctor_blocking(library.clone())
            .unwrap()
            .components
            .is_empty());

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&library);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn capture_catalog_and_checklist_commands() {
        // Appearance-only gate rejects commands, accepts colors.
        let evil = capture_import_validate_blocking(
            r##"{"colors":{"primary":"#FF0000"},"command":"rm -rf /"}"##.into(),
        )
        .unwrap();
        assert!(!evil.valid);
        let clean =
            capture_import_validate_blocking(r##"{"colors":{"primary":"#FF0000"}}"##.into())
                .unwrap();
        assert!(clean.valid);
        // Checklist is the I2 contract.
        assert!(export_checklist_blocking()
            .iter()
            .any(|i| i.id == "autostart"));
        // Sanitization preview redacts without writing.
        let preview =
            sanitize_preview_blocking(r#"{"note":"/home/morena/x","autostart":"evil"}"#.into())
                .unwrap();
        assert_eq!(preview.report.findings.len(), 2);
        assert!(!preview.cleaned.to_string().contains("morena"));
        // Catalog always contains the bundled sample, local only.
        let scan = catalog_scan_blocking(vec![]).unwrap();
        assert_eq!(scan.entries.len(), 1);
        assert_eq!(scan.entries[0].name, "Midnight");
        assert_eq!(scan.entries[0].is_dark, Some(true));
        // Snapshot a capture into a project and reopen it.
        let captured = CapturedAppearance {
            source: "scarlix.noctalia".into(),
            label: "Midnight".into(),
            variant: scarlix_core::AppearanceVariant::Dark,
            colors: sample_tokens().unwrap().colors.clone(),
            unknown_roles: vec!["hover".into()],
            notes: vec![],
        };
        let diff = capture_diff_blocking(sample_tokens().unwrap(), captured.clone());
        assert_eq!(diff.changed_count, 0);
        let path = temp_project_path("capture-snapshot");
        let view = capture_snapshot_blocking(
            path.clone(),
            "org.example.my-desktop".into(),
            "My Desktop".into(),
            captured,
            None,
        )
        .unwrap();
        assert_eq!(view.summary.name, "My Desktop");
        assert!(view.manifest.project.license.is_none());
        let _ = std::fs::remove_dir_all(&path);
    }
    #[test]
    fn milestone_m_commands_plan_without_touching_hardware() {
        // Modes: list + dry plan only (no enter in tests).
        let view = mode_list_blocking().unwrap();
        assert_eq!(view.modes.len(), 3);
        assert!(view.modes.iter().all(|m| m.process_actions.is_empty()));
        let plan = mode_plan_blocking(view.modes[0].clone()).unwrap();
        assert!(plan.plan.blockers.is_empty());
        assert!(plan.overlay_kdl.contains("animations"));

        // Widget gallery + evaluation.
        let templates = widget_templates_list_blocking();
        assert_eq!(templates.len(), 6);
        let mut values = std::collections::BTreeMap::new();
        values.insert("clock.time".to_string(), serde_json::json!("21:47"));
        let model = widget_evaluate_blocking(
            templates[0].descriptor.clone(),
            values,
            sample_tokens().unwrap(),
        )
        .unwrap();
        assert_eq!(model.components[0].text, "21:47");

        // AI agent interface.
        assert_eq!(ai_agent_info_blocking().format, "scarlix.agent-info");
        assert!(
            ai_agent_validate_blocking(
                "theme.propose".into(),
                serde_json::json!({"brief": "calm"})
            )
            .valid
        );
        assert!(
            !ai_agent_validate_blocking(
                "theme.propose".into(),
                serde_json::json!({"brief": "calm", "temperature": 9})
            )
            .valid
        );
        let current = sample_tokens().unwrap();
        let verified = ai_verify_tokens_blocking(current.clone(), Some(current));
        assert!(verified.valid);
        let applied = ai_apply_approved_blocking(
            verified.clone(),
            ProposalApproval {
                proposal_hash: verified.proposal_hash.clone(),
                approved: true,
            },
        )
        .unwrap();
        assert_eq!(
            applied.colors["primary"],
            sample_tokens().unwrap().colors["primary"]
        );

        // Display: plan only, sample valid, KDL + argv rendered.
        let sample = display_sample_blocking();
        let plan = display_plan_blocking(sample.clone(), sample);
        assert!(plan.valid);
        assert!(plan.changes.is_empty());
        assert!(!plan.needs_auto_revert);
        assert!(plan.kdl.contains("output \"DP-1\""));
        assert!(plan.apply_argv.iter().all(|c| c[0] == "niri"));
        assert!(plan
            .feature_status
            .iter()
            .any(|(id, status, _)| id == "identify-overlay" && status == "unknown"));
    }

    #[test]
    fn import_scan_reads_directory_without_writing() {
        let root = temp_project_path("import-src");
        std::fs::create_dir_all(format!("{root}/dot_config/app")).unwrap();
        std::fs::write(
            format!("{root}/dot_config/app/theme.toml"),
            "background = \"#10131C\"\nprimary = \"#9B87FF\"\n",
        )
        .unwrap();
        std::fs::write(format!("{root}/run_once_setup.sh"), "#!/bin/sh\necho hi\n").unwrap();
        let report = import_scan_blocking(root.clone()).unwrap();
        assert_eq!(report.format, scarlix_core::ImportFormat::Chezmoi);
        assert!(report.excluded_files.iter().any(|p| p.contains("run_once")));
        assert_eq!(report.tokens.unwrap().colors["background"], "#10131C");
        let dest = temp_project_path("import-dest");
        let plan = import_plan_blocking(import_scan_blocking(root.clone()).unwrap(), dest.clone())
            .unwrap();
        assert!(!std::path::Path::new(&dest).exists());
        assert_eq!(import_apply_blocking(plan, false).unwrap().written.len(), 2);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&dest);
    }
    #[test]
    fn milestone_no_rice_commands_draft_plan_apply() {
        let templates = rice_template_list_blocking();
        assert_eq!(templates.len(), 6);
        assert_eq!(
            templates
                .iter()
                .take(3)
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            vec!["scarlix-dev", "scarlix-gaming", "scarlix-family-focus"]
        );
        assert!(templates
            .iter()
            .take(3)
            .all(|t| t.featured && t.seed_colors.len() == 4));
        let gaming = rice_create_from_template_blocking(
            "scarlix-gaming".into(),
            "ScarLiX Gaming".into(),
            sample_tokens().unwrap(),
        )
        .unwrap();
        assert_eq!(gaming.compositor.target, "hyprland");
        assert!(gaming.compositor.gaming);
        assert_eq!(gaming.theme.palette_name, "Ember Dusk");
        let rice = rice_create_from_template_blocking(
            "cozy-top".into(),
            "Midnight Cozy".into(),
            sample_tokens().unwrap(),
        )
        .unwrap();
        assert!(rice_validate_blocking(rice.clone()).valid);
        let mut draft = rice.clone();
        draft.shell.bar.thickness = 44.0;
        assert!(rice_diff_blocking(rice.clone(), draft.clone())
            .iter()
            .any(|d| d.path == "rice.shell.bar.thickness"));
        let manifest: ProjectManifest =
            serde_json::from_str(&sudp_sample_manifest_blocking()).unwrap();
        let dest = temp_project_path("rice-export");
        let plan =
            rice_plan_export_blocking(manifest, draft, dest.clone(), "noctalia".into()).unwrap();
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == "noctalia/scarlix-rice.toml"));
        assert!(!std::path::Path::new(&dest).exists());
        let report = rice_apply_export_blocking(plan, false).unwrap();
        assert_eq!(report.written.len(), 4);
        assert!(report.transaction_id.is_some());
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn milestone_p_compositor_commands() {
        let info = rice_compositor_info_blocking();
        assert_eq!(info.tested_niri_version, "26.04");
        assert!(info.actions.iter().any(|a| a.id == "launch-app"));
        assert!(!info.actions.iter().any(|a| a.id.contains("spawn")));
        assert_eq!(info.tested_hyprland_version, "0.57.2");
        assert!(info
            .capabilities
            .iter()
            .any(|c| c.feature == "hyprland-generation" && c.hyprland == "supported"));
        let rice = rice_create_from_template_blocking(
            "cozy-top".into(),
            "Midnight Cozy".into(),
            sample_tokens().unwrap(),
        )
        .unwrap();
        assert!(rice_validate_blocking(rice.clone()).valid);
        let mut conflict = rice.clone();
        conflict.compositor.keybinds[1].chord = conflict.compositor.keybinds[0].chord.clone();
        let report = rice_validate_blocking(conflict);
        assert!(!report.valid);
        assert!(report
            .errors
            .iter()
            .any(|e| e.message.contains("keybind conflict")));
        let manifest: ProjectManifest =
            serde_json::from_str(&sudp_sample_manifest_blocking()).unwrap();
        let dest = temp_project_path("rice-niri-export");
        let plan = rice_plan_export_blocking(manifest, rice, dest.clone(), "niri".into()).unwrap();
        let kdl = plan
            .files
            .iter()
            .find(|f| f.relative_path == "niri/scarlix-rice.kdl")
            .expect("kdl file planned");
        assert!(kdl.content.contains("binds {"));
        assert!(plan
            .warnings
            .iter()
            .any(|w| w.contains("include optional=true")));
        let report = rice_apply_export_blocking(plan, false).unwrap();
        // Rice KDL + toast KDL + toast script (X) + rice.json + manifest.
        assert_eq!(report.written.len(), 5);
        assert!(report.transaction_id.is_some());
        let _ = std::fs::remove_dir_all(&dest);

        // Point 6: Hyprland Lua target (niri stays primary).
        let mut hypr = rice_create_from_template_blocking(
            "cozy-top".into(),
            "Midnight Cozy".into(),
            sample_tokens().unwrap(),
        )
        .unwrap();
        hypr.compositor.target = "hyprland".into();
        assert!(rice_validate_blocking(hypr.clone()).valid);
        let manifest: ProjectManifest =
            serde_json::from_str(&sudp_sample_manifest_blocking()).unwrap();
        let dest = temp_project_path("rice-hyprland-export");
        let plan =
            rice_plan_export_blocking(manifest, hypr, dest.clone(), "hyprland".into()).unwrap();
        let lua = plan
            .files
            .iter()
            .find(|f| f.relative_path == "hyprland/scarlix-studio.lua")
            .expect("lua file planned");
        assert!(lua.content.contains("hl.config({"));
        assert!(lua.content.contains("hl.bind(\"SUPER + Q\""));
        assert!(plan.warnings.iter().any(|w| w.contains("pcall(require")));
        let report = rice_apply_export_blocking(plan, false).unwrap();
        assert_eq!(report.written.len(), 3);
        assert!(report.transaction_id.is_some());
        let _ = std::fs::remove_dir_all(&dest);
    }
    #[test]
    fn milestone_q_preset_gallery_dotfiles_commands() {
        let tokens = sample_tokens().unwrap();
        let rice =
            rice_create_from_template_blocking("cozy-top".into(), "Cozy".into(), tokens.clone())
                .unwrap();
        let meta = PresetMeta {
            format: "scarlix.preset".into(),
            format_version: "1.0.0".into(),
            id: "org.example.cozy".into(),
            name: "Cozy".into(),
            version: "1.0.0".into(),
            author: "Example Author".into(),
            license: "MIT".into(),
            description: None,
            dependencies: vec!["scarlix.noctalia".into(), "scarlix.niri".into()],
            is_dark: None,
            dominant_color: None,
        };
        let root = temp_project_path("preset-q");
        std::fs::create_dir_all(&root).unwrap();
        let archive = format!("{root}/cozy.tar.gz");
        let report = preset_export_blocking(
            meta.clone(),
            rice.clone(),
            tokens.clone(),
            archive.clone(),
            false,
            None,
        )
        .unwrap();
        assert!(report.validation.valid);
        assert!(preset_validate_blocking(archive.clone()).unwrap().valid);
        let scan = preset_gallery_scan_blocking(vec![root.clone()]).unwrap();
        assert_eq!(scan.cards.len(), 1);
        assert!(scan.cards[0].valid);
        let imported = preset_import_blocking(archive.clone()).unwrap();
        assert_eq!(imported.rice.name, "Cozy");
        let library = format!("{root}/library");
        let plan = preset_install_plan_blocking(archive.clone(), library).unwrap();
        assert!(!plan.files.is_empty());
        let installed = preset_install_apply_blocking(plan, false).unwrap();
        assert!(!installed.written.is_empty());

        let dot_dest = format!("{root}/dotfiles");
        let dot_plan = dotfiles_plan_blocking(
            meta.clone(),
            rice.clone(),
            tokens.clone(),
            dot_dest.clone(),
            false,
        )
        .unwrap();
        assert_eq!(dot_plan.entries.len(), 6);
        assert!(dot_plan
            .entries
            .iter()
            .any(|e| e.path == "noctalia/scarlix-rice.toml"));
        assert!(dot_plan
            .entries
            .iter()
            .any(|e| e.path == "niri/scarlix-rice.kdl"));
        assert!(!std::path::Path::new(&dot_dest).exists());
        let dot_report =
            dotfiles_apply_blocking(meta, rice, tokens, dot_dest.clone(), false, false).unwrap();
        assert_eq!(dot_report.written.len(), 6);
        assert!(dot_report.transaction_id.is_some());
        assert!(!std::path::Path::new(&format!("{dot_dest}/.git")).exists());
        let readme = std::fs::read_to_string(format!("{dot_dest}/README.md")).unwrap();
        assert!(readme.contains("include optional=true"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn milestone_r_targets_and_import_commands() {
        let targets = rice_targets_info_blocking();
        // 9 from Milestone R/point 7 + driftwm + Mandara (X).
        assert_eq!(targets.len(), 11);
        assert_eq!(
            targets.iter().find(|t| t.id == "driftwm").unwrap().status,
            "partial"
        );
        assert_eq!(
            targets.iter().find(|t| t.id == "mandara").unwrap().status,
            "partial"
        );
        // Matrix (X): only driftwm + universal zoom live windows.
        let matrix = targets_matrix_blocking();
        assert_eq!(matrix.len(), 11);
        let zoom: Vec<&str> = matrix
            .iter()
            .filter(|t| {
                t.cell("canvas.zoom").unwrap().support == scarlix_core::targets::Support::Supported
            })
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(zoom, ["driftwm", "universal"]);
        assert_eq!(
            targets.iter().find(|t| t.id == "dms").unwrap().status,
            "partial"
        );
        assert_eq!(
            targets.iter().find(|t| t.id == "cosmic").unwrap().status,
            "partial"
        );
        assert_eq!(
            targets.iter().find(|t| t.id == "waybar").unwrap().status,
            "partial"
        );
        let tokens = sample_tokens().unwrap();
        let rice =
            rice_create_from_template_blocking("cozy-top".into(), "Cozy".into(), tokens.clone())
                .unwrap();
        let manifest: ProjectManifest =
            serde_json::from_str(&sudp_sample_manifest_blocking()).unwrap();
        for (target, file) in [
            ("caelestia", "caelestia/shell.json"),
            ("waybar", "waybar/config.jsonc"),
            ("quickshell", "quickshell/scarlix/shell.qml"),
            ("dms", "dms/themes/scarlix-theme.json"),
            ("cosmic", "cosmic/scarlix-theme.ron"),
        ] {
            let dest = temp_project_path(&format!("rice-r-{target}"));
            let plan = rice_plan_export_blocking(
                manifest.clone(),
                rice.clone(),
                dest.clone(),
                target.into(),
            )
            .unwrap();
            assert!(
                plan.files.iter().any(|f| f.relative_path == file),
                "{target} plans {file}"
            );
            let report = rice_apply_export_blocking(plan, false).unwrap();
            assert!(report.transaction_id.is_some());
            let _ = std::fs::remove_dir_all(&dest);
        }

        // Import rebuilds a Waybar rice and reports QML as unknown.
        let root = temp_project_path("rice-r-import");
        std::fs::create_dir_all(format!("{root}/waybar")).unwrap();
        std::fs::write(
            format!("{root}/waybar/config.jsonc"),
            r#"{ "position": "top", "height": 36, "modules-left": ["niri/workspaces"], "modules-center": ["clock"], "modules-right": ["battery"] }"#,
        )
        .unwrap();
        std::fs::create_dir_all(format!("{root}/quickshell/mine")).unwrap();
        std::fs::write(format!("{root}/quickshell/mine/shell.qml"), "ShellRoot {}").unwrap();
        let report =
            rice_import_dotfiles_blocking(root.clone(), "Imported".into(), tokens).unwrap();
        assert_eq!(report.detected_target, "waybar");
        assert_eq!(report.rice.shell.bar.thickness, 36.0);
        assert!(report
            .findings
            .iter()
            .any(|f| f.path == "quickshell/" && f.status == "unknown"));
        assert!(rice_validate_blocking(report.rice).valid);
        let _ = std::fs::remove_dir_all(&root);
    }
}
