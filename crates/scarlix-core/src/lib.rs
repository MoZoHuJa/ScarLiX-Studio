//! ScarLiX Studio core: the universal SUDP project model and its
//! validation. Target-independent by rule (ADR-003): this crate must
//! never import Noctalia, Waybar, Hyprland, Niri, Quickshell or DMS
//! implementation details. Adapters translate; the core owns the model.

pub mod ai;
pub mod ai_agent;
pub mod ai_credentials;
pub mod blueprint;
pub mod builtin_preset;
pub mod canvas;
pub mod capture;
pub mod catalog;
pub mod companion;
pub mod diagnostics;
pub mod display;
pub mod export_formats;
pub mod import_dotfiles;
pub mod kiosk;
pub mod live_data;
pub mod live_preview;
pub mod material;
pub mod migration;
pub mod modes;
pub mod morph;
pub mod package;
pub mod package_source;
pub mod package_trust;
pub mod palette;
pub mod permissions;
pub mod plugin;
pub mod preset;
pub mod profile;
pub mod project;
pub mod registry;
pub mod rice;
pub mod rice_import;
pub mod sanitize;
pub mod shell;
pub mod spatial;
pub mod storage;
pub mod targets;
pub mod theme;
pub mod theme_engine;
pub mod transaction;
pub mod validate;
pub mod wasm_sandbox;
pub mod widget;
pub mod widget_layer;
pub mod widget_sdk;

/// Crate version, reported by the desktop shell diagnostics.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use ai::{
    endpoint_profiles, AiCapabilities, AiEndpointProfile, AiError, AiHealth, AiProvider,
    AiProviderConfig, AiProviderKind, AiRequest, AiRequestPreview, AiResponse,
    OpenAiCompatibleProvider, ThemeProposal,
};
pub use package::{
    InstallPlan, InstallReport, PackageExportOptions, PackageExportReport, PackageInspect,
    PackageManifest, UninstallPlan, UninstallReport,
};
pub use package_source::{
    build_lockfile, check_lockfile, default_sources, namespace_id, plan_component_install,
    read_source_catalog, refresh_source, validate_source, ComponentInstallPlan,
    ComponentInstallReport, LockComponent, LockfileCheck, PackageLockfile, SourceCatalog,
    SourceDefinition, SourcePlugin, SourceRefreshReport,
};
pub use package_trust::{
    assess_trust, doctor_install_root, plan_pre_studio_rollback, InstallDoctorReport,
    PreStudioRollbackPlan, PreStudioRollbackReport, SignatureStatus, TrustAssessment,
};
pub use permissions::PermissionInfo;
pub use plugin::PluginManifest;
pub use project::{ProjectManifest, ProjectMeta, ProjectType};
pub use storage::{ProjectData, ProjectError, ProjectSummary};
pub use theme::ThemeTokens;
pub use theme_engine::{ExportApplyReport, ExportPlan, TokenMetadata};
pub use transaction::{doctor, undo_last_transaction, DoctorReport, UndoReport};
pub use validate::ValidationError;
pub use widget::WidgetDescriptor;

pub use capture::{
    diff_capture, snapshot_capture_to_project, validate_appearance_only, AppearanceVariant,
    CaptureDiff, CapturedAppearance,
};
pub use catalog::{
    catalog_entry_from_package, catalog_entry_from_project, filter_catalog, scan_catalog,
    CatalogEntry, CatalogFilter, CatalogScan, TrustLevel,
};
pub use sanitize::{SanitizationReport, NOT_TRACKED_CHECKLIST};

pub use export_formats::{
    apply_format_export, base16_yaml, colors_json, export_formats, parse_base16_yaml,
    parse_colors_json, parse_presets_json, plan_format_export, ExportFormatInfo, ImportedTheme,
};
pub use palette::{
    contrast_ratio, extract_image_palette, generate_from_image_bytes, generate_from_image_file,
    generate_from_offline, generate_from_seed_colors, generate_palette, offline_palettes,
    palette_modes, specialize_tokens, tokens_variant, variant_pair, ContrastCheck,
    GeneratedPalette, ImagePalette, OfflinePalette, PaletteMode, PaletteModeInfo, SeedColor,
    ThemeVariant, VariantPair,
};

pub use profile::{
    apply_appearance_change, compose_profile, merge_keybinds, plan_profile_export, resolve_bundle,
    sample_profile, Aspect, Bundle, ComposedProfile, Keybind, KeybindMergeReport, KeybindOrigin,
    ProfileDomain, ProfileLayer,
};
pub use shell::{
    execute_switch, plan_shell_action, plan_switch, read_running_shell, shell_state_dir,
    ReadinessProbe, ShellAction, ShellActionBinding, ShellDescriptor, ShellLockState,
    ShellProcessControl, ShellRuntimeKind, StopStrategy, SwitchGuard, SwitchOutcome, SwitchPlan,
    SwitchReport, SystemProcessControl,
};

pub use ai_agent::{
    agent_info, apply_approved, validate_agent_request, verify_proposal, verify_tokens, AgentInfo,
    ProposalApproval, VerifiedProposal,
};
pub use display::{
    collisions, diff_profiles, needs_auto_revert, sample_display_profile, snap_position,
    AutoRevert, AutoRevertDecision, DisplayChange, DisplayMode, DisplayProfile, OutputConfig,
    Transform, VrrMode,
};
pub use import_dotfiles::{
    apply_import_plan, plan_import_to_project, scan_import, ImportFile, ImportFormat, ImportReport,
};
pub use modes::{
    builtin_modes, enter_mode, leave_mode, plan_mode_transition, read_active_mode, ActiveModeState,
    ModeGuard, ModeKind, ModePlan, ModeProcessControl, ModeProfile, ModeReport, ProcessAction,
    ProcessActionKind, SystemModeControl,
};
pub use widget_layer::{
    evaluate_widget, perf_class, widget_templates, RenderModel, ThemeWatch, WidgetTemplate,
};

pub use rice::{
    canonical_rice_json, default_keybinds, default_window_rules, diff_rice, is_featured_template,
    keybind_conflicts, merge_rice_keybinds, normalize_chord, plan_rice_export,
    replace_shell_and_theme, rice_from_template, rice_templates, universal_action, ActionArgument,
    AppsLayer, BarForm, BarItem, BarLayout, BarPosition, CenterFocusedColumn, CompositorLayer,
    KeybindConflict, RiceKeybind, RiceProject, RiceWidget, RiceWindowRule, ShellLayer, ThemeLayer,
    UniversalAction, WidgetAnchor, FEATURED_TEMPLATE_IDS, RICE_PATH, RICE_SCHEMA_VERSION,
    UNIVERSAL_ACTIONS, UNIVERSAL_ARGUMENT_ACTIONS,
};

pub use canvas::{
    bento_pack, clamp_to_plate, semantic_zoom, snap_rect, snap_value, CanvasElement,
    CanvasElementKind, CanvasLayer, CanvasMode, Guide, GuideOrientation, Rect, SemanticZoom,
    MAX_CANVAS_ELEMENTS,
};

pub use material::{
    composite_over, contrast_ratio as material_contrast_ratio, glass_presets, motion_presets,
    readability, resolve_material, GlassMaterial, GlassPreset, MaterialLayer, MotionPreset,
    MotionTokens, ReadabilityReport, ResolvedMaterial, AA_CONTRAST,
};

pub use blueprint::{
    apply_blueprint, blueprint_diff, hex_to_oklab, oklab_distance, oklab_to_hex,
    palette_from_samples, Blueprint, BlueprintChange, BlueprintColor, ColorSample, LockedColor,
    Oklab, ResolutionVariant, BLUEPRINT_SCHEMA, BLUEPRINT_VERSION,
};

pub use morph::{
    interpolate_state, surface_templates, MorphLayer, MorphState, MorphSurface, MorphTrigger,
    Scene, SurfaceKind, WidgetSlot,
};

pub use rice_import::{import_rice_from_dotfiles, RiceImportFinding, RiceImportReport};

pub use registry::{
    add_registry_source, apply_registry_install, download_registry_artifact, fetch_registry,
    is_allowed_remote_url, load_registry_sources, plan_registry_install,
    registry_entry_for_package, remove_registry_source, sign_registry_entry, sign_registry_index,
    verify_registry_entry_signature, verify_registry_index_signature, RegistryArtifact,
    RegistryEntry, RegistryEntryView, RegistryFetch, RegistryIndex, RegistryInstallPlan,
    RegistrySource, REGISTRY_CHANNELS, REGISTRY_FORMAT, REGISTRY_INDEX_FILE, REGISTRY_KINDS,
    REGISTRY_SOURCES_FORMAT, REGISTRY_VERSION,
};

pub use preset::{
    apply_dotfiles_export, audit_license, dotfiles_readme, export_preset_package,
    import_preset_package, plan_dotfiles_export, scan_preset_gallery, validate_preset_package,
    validate_preset_payload, DotfileFile, DotfilesPlan, DotfilesReport, PresetCard,
    PresetExportReport, PresetGalleryScan, PresetImport, PresetMeta, PresetValidation,
};

pub use builtin_preset::{
    apply_builtin_preset, builtin_preset, builtin_presets, BuiltinPreset, BuiltinPresetReport,
};
pub use diagnostics::{
    command_catalogue, doctor_diagnostics, explain, explain_catalogue, print_config, timings,
    AdapterDiagnostic, CommandCatalogueEntry, DiagnosticFinding, DoctorDiagnostics,
    EffectiveConfig, ExplainEntry, TimingEntry,
};
pub use live_preview::{
    default_preview_dir, live_preview_begin, live_preview_publish, live_preview_revert,
    live_preview_status, LivePreviewPayload, LivePreviewStatus,
};
pub use wasm_sandbox::{
    run_wasm_manifest, run_wasm_plugin, WasmLimits, WasmRunReport, TEST_PLUGIN_WAT,
};

pub use widget_sdk::{
    catalog_entry, credential_present_in_store, docker_service_data, fetch_docker_containers,
    parse_docker_containers, plan_service_fetch, reference_layout, run_wasm_layout,
    service_widget_catalog, system_service_data, validate_contract_against_descriptor,
    weather_service_data, widget_capabilities, CapabilityInfo, DockerContainer, LayoutInput,
    LayoutPolicy, LayoutResult, LifecycleDecision, LifecyclePolicy, LifecycleState,
    ServiceFetchPlan, ServicePolicy, ServiceWidgetCatalogEntry, ServiceWidgetData, WidgetContract,
    WidgetLifecycle, DOCKER_SOCKET_PATH, REFERENCE_LAYOUT_WAT,
};

pub use kiosk::{
    default_kiosk_layer, plan_kiosk_export, privacy_manifest, theme_from_rice, ActionKind,
    ConfirmGesture, DeckPage, DeviceKind, DeviceProfile, KioskExport, KioskLayer, KioskParts,
    KioskTheme, KioskTile, KioskTimeRules, LocalActionBinding, PagePrivacy, PageTemplate,
    PrivacyManifest, PushValue, PushValueType, RegisteredAction, SafeArea, PHONEBOX_PINNED_VERSION,
    PUSH_VALUE_MAX_BYTES,
};

pub use spatial::{
    default_spatial_layer, plan_spatial_export, Ambience, OverviewLayer, OverviewLayout,
    OverviewTrigger, PinScope, SemanticLevel, ShaderKind, ShaderReaction, ShaderState,
    ShaderWallpaper, SpatialExport, SpatialExportFile, SpatialLayer, SpatialPin, TopicSpace,
};

pub use companion::{
    audio_bars, default_companion_layer, plan_companion_export, AudioReactive, AudioSource,
    AudioVisual, CompanionDeck, CompanionExport, CompanionExportFile, CompanionLayer,
    CompanionPage, DeckContext, DeckDevice, DeckTile, EffectState, ElasticDrag, LottieTrigger,
    LottieWidget, TileStateKind, LOTTIE_MAX_BYTES,
};
