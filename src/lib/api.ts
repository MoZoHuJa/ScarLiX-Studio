import type {
  AdapterEnvironment,
  AdapterManifest,
  CapabilityReport,
  CompatibilityReport,
  EnvironmentInfo,
  ExportApplyReport,
  ExportPlan,
  ProjectManifest,
  ProjectSummary,
  PermissionInfo,
  PluginManifest,
  ProjectView,
  WidgetDescriptor,
  LiveSystemData,
  DoctorDiagnostics,
  TimingEntry,
  ExplainEntry,
  CommandCatalogueEntry,
  BuiltinPreset,
  BuiltinPresetReport,
  LivePreviewStatus,
  WasmRunReport,
  CapabilityInfo,
  LayoutResult,
  ServiceFetchPlan,
  ServiceWidgetCatalogEntry,
  ServiceWidgetData,
  WidgetContract,
  WeatherReading,
  ThemeTokens,
  TokenMetadata,
  ValidationReport,
  AiCapabilities,
  AiCredentialStatus,
  AiEndpointProfile,
  AiHealth,
  AiProviderConfig,
  AiRequestPreview,
  DoctorReport,
  InstallPlan,
  InstallReport,
  PackageExportReport,
  PackageInspect,
  PluginApiAssessment,
  OptionSchema,
  OptionsPreview,
  ReleaseChecklist,
  ReleaseChecklistInput,
  VersionAssessment,
  ThemeProposal,
  UndoReport,
  UninstallPlan,
  UninstallReport,
  CaptureDiff,
  CapturedAppearance,
  CatalogScan,
  ModeListView,
  ModePlanView,
  ModeProfile,
  ModeGuard,
  ModeReport,
  WidgetTemplate,
  RenderModel,
  AgentInfo,
  VerifiedProposal,
  ImportReport,
  DisplayProfile,
  DisplayPlanView,
  RiceCompositorInfo,
  RiceProject,
  PresetMeta,
  PresetExportReport,
  PresetValidation,
  PresetImport,
  PresetGalleryScan,
  DotfilesPlan,
  DotfilesReport,
  RegistryFetch,
  RegistryInstallPlan,
  RegistrySource,
  RiceTemplateInfo,
  RiceTargetInfo,
  RiceImportReport,
  TargetCapabilities,
  Degradation,
  TokenDiff,
  ChecklistItem,
  ComponentInstallPlan,
  ComponentInstallReport,
  InstallDoctorReport,
  LockfileCheck,
  PackageExportOptions,
  PackageLockfile,
  PreStudioRollbackPlan,
  PreStudioRollbackReport,
  SourceCatalog,
  SourceDefinition,
  SourceRefreshReport,
  SanitizationPreview,
  ExportFormatInfo,
  GeneratedPalette,
  ImportedTheme,
  PaletteCatalog,
  ThemeVariant,
  VariantPair,
  ShellListEntry,
  SupportMatrix,
  SwitchPlan,
  SwitchGuard,
  SwitchReport,
  ProfileSampleView,
} from "./types";

/**
 * Narrow typed IPC surface (guide section 17). No generic shell or
 * filesystem access is exposed to the frontend.
 *
 * Outside Tauri (plain `vite dev` in a browser) there is no IPC bridge;
 * every call then rejects with IpcUnavailableError so the UI can show
 * an honest "desktop backend unavailable" state instead of crashing.
 */
export class IpcUnavailableError extends Error {
  readonly code = "IPC_UNAVAILABLE";
  constructor() {
    super("Tauri IPC is unavailable (running outside the desktop shell)");
    this.name = "IpcUnavailableError";
  }
}

export function isTauri(): boolean {
  return (
    typeof window !== "undefined" &&
    "__TAURI_INTERNALS__" in window
  );
}

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    throw new IpcUnavailableError();
  }
  const { invoke: tauriInvoke } = await import("@tauri-apps/api/core");
  return tauriInvoke<T>(command, args);
}

export function appGetEnvironment(): Promise<EnvironmentInfo> {
  return invoke<EnvironmentInfo>("app_get_environment");
}

export function sudpValidateManifest(manifestJson: string): Promise<ValidationReport> {
  return invoke<ValidationReport>("sudp_validate_manifest", { manifestJson });
}

export function sudpSampleManifest(): Promise<string> {
  return invoke<string>("sudp_sample_manifest");
}

export function themeSampleTokens(): Promise<ThemeTokens> {
  return invoke<ThemeTokens>("theme_sample_tokens");
}

export function projectCreate(path: string, name: string, id: string): Promise<ProjectView> {
  return invoke<ProjectView>("project_create", { path, name, id });
}

export function projectOpen(path: string): Promise<ProjectView> {
  return invoke<ProjectView>("project_open", { path });
}

export function projectSave(
  path: string,
  manifest: ProjectManifest,
  tokens: ThemeTokens | null,
): Promise<ProjectView> {
  return invoke<ProjectView>("project_save", { path, manifest, tokens });
}

export function projectValidate(path: string): Promise<ValidationReport> {
  return invoke<ValidationReport>("project_validate", { path });
}

export function projectGetSummary(path: string): Promise<ProjectSummary> {
  return invoke<ProjectSummary>("project_get_summary", { path });
}

export function themeGetTokenMetadata(): Promise<TokenMetadata[]> {
  return invoke<TokenMetadata[]>("theme_get_token_metadata");
}

export function themeValidate(tokens: ThemeTokens): Promise<ValidationReport> {
  return invoke<ValidationReport>("theme_validate", { tokens });
}

export function themePlanExport(
  manifest: ProjectManifest,
  tokens: ThemeTokens,
  destPath: string,
): Promise<ExportPlan> {
  return invoke<ExportPlan>("theme_plan_export", { manifest, tokens, destPath });
}

export function themeApplyExport(
  plan: ExportPlan,
  approveOverwrite: boolean,
): Promise<ExportApplyReport> {
  return invoke<ExportApplyReport>("theme_apply_export", { plan, approveOverwrite });
}

export function adapterList(): Promise<AdapterManifest[]> {
  return invoke<AdapterManifest[]>("adapter_list");
}

export function adapterGetManifest(adapterId: string): Promise<AdapterManifest> {
  return invoke<AdapterManifest>("adapter_get_manifest", { adapterId });
}

export function adapterDetectEnvironment(
  adapterId: string,
): Promise<AdapterEnvironment> {
  return invoke<AdapterEnvironment>("adapter_detect_environment", { adapterId });
}

export function adapterGetCapabilities(
  adapterId: string,
): Promise<CapabilityReport> {
  return invoke<CapabilityReport>("adapter_get_capabilities", { adapterId });
}

export function adapterValidateProject(
  adapterId: string,
  manifest: ProjectManifest,
  tokens: ThemeTokens | null,
): Promise<CompatibilityReport> {
  return invoke<CompatibilityReport>("adapter_validate_project", {
    adapterId,
    manifest,
    tokens,
  });
}

export function adapterPlanExport(
  adapterId: string,
  manifest: ProjectManifest,
  tokens: ThemeTokens,
  destPath: string,
  options?: Record<string, unknown>,
): Promise<ExportPlan> {
  return invoke<ExportPlan>("adapter_plan_export", {
    adapterId,
    manifest,
    tokens,
    destPath,
    options: options ?? null,
  });
}

// --- Schema-driven adapter options (Milestone H2) ---

export function adapterOptionsSchema(
  adapterId: string,
): Promise<OptionSchema | null> {
  return invoke<OptionSchema | null>("adapter_options_schema", { adapterId });
}

export function adapterOptionsPreview(
  adapterId: string,
  values: Record<string, unknown>,
): Promise<OptionsPreview> {
  return invoke<OptionsPreview>("adapter_options_preview", {
    adapterId,
    values,
  });
}

export function adapterApplyExport(
  plan: ExportPlan,
  approveOverwrite: boolean,
): Promise<ExportApplyReport> {
  return invoke<ExportApplyReport>("adapter_apply_export", {
    plan,
    approveOverwrite,
  });
}


export function widgetSample(): Promise<string> {
  return invoke<string>("widget_sample");
}

export function pluginSample(): Promise<string> {
  return invoke<string>("plugin_sample");
}

export function widgetValidate(widgetJson: string): Promise<ValidationReport> {
  return invoke<ValidationReport>("widget_validate", { widgetJson });
}

export function pluginValidate(pluginJson: string): Promise<ValidationReport> {
  return invoke<ValidationReport>("plugin_validate", { pluginJson });
}

export function permissionsList(): Promise<PermissionInfo[]> {
  return invoke<PermissionInfo[]>("permissions_list");
}

export function widgetPlanExport(
  widget: WidgetDescriptor,
  plugin: PluginManifest | null,
  target: string,
  destPath: string,
  pluginApi: number | null,
): Promise<ExportPlan> {
  return invoke<ExportPlan>("widget_plan_export", {
    widget,
    plugin,
    target,
    destPath,
    pluginApi,
  });
}

export function widgetApplyExport(
  plan: ExportPlan,
  approveOverwrite: boolean,
): Promise<ExportApplyReport> {
  return invoke<ExportApplyReport>("widget_apply_export", {
    plan,
    approveOverwrite,
  });
}

export function widgetCompatibilityReport(
  widget: WidgetDescriptor,
): Promise<CompatibilityReport> {
  return invoke<CompatibilityReport>("widget_compatibility_report", { widget });
}

// --- AI + Packages (Milestone F, guide sections 13/14/17) ---
// The frontend never holds an API key and gets no generic network or
// filesystem access; consent is an explicit argument, not a default.

export function aiListProviders(
  configs: AiProviderConfig[],
): Promise<AiCapabilities[]> {
  return invoke<AiCapabilities[]>("ai_list_providers", { configs });
}

export function aiValidateProvider(
  config: AiProviderConfig,
  probe: boolean,
): Promise<AiCapabilities> {
  return invoke<AiCapabilities>("ai_validate_provider", { config, probe });
}

export function aiPreviewRequest(
  config: AiProviderConfig,
  brief: string,
  currentTokens: ThemeTokens | null,
): Promise<AiRequestPreview> {
  return invoke<AiRequestPreview>("ai_preview_request", {
    config,
    brief,
    currentTokens,
  });
}

export function aiGenerateProposal(
  config: AiProviderConfig,
  brief: string,
  currentTokens: ThemeTokens | null,
  consent: boolean,
  consentHash: string,
): Promise<ThemeProposal> {
  return invoke<ThemeProposal>("ai_generate_proposal", {
    config,
    brief,
    currentTokens,
    consent,
    consentHash,
  });
}


export function aiEndpointProfiles(): Promise<AiEndpointProfile[]> {
  return invoke<AiEndpointProfile[]>("ai_endpoint_profiles", {});
}

export function aiHealthCheck(config: AiProviderConfig): Promise<AiHealth> {
  return invoke<AiHealth>("ai_health_check", { config });
}

export function aiCredentialStatus(
  account: string,
): Promise<AiCredentialStatus> {
  return invoke<AiCredentialStatus>("ai_credential_status", { account });
}

/** The secret goes once to the OS credential store; it is never
 * read back into the frontend. */
export function aiCredentialSet(
  account: string,
  secret: string,
): Promise<AiCredentialStatus> {
  return invoke<AiCredentialStatus>("ai_credential_set", { account, secret });
}

export function aiCredentialDelete(
  account: string,
): Promise<AiCredentialStatus> {
  return invoke<AiCredentialStatus>("ai_credential_delete", { account });
}

export function packageExport(
  projectPath: string,
  destPath: string,
  permissions: string[],
  approveOverwrite: boolean,
  options?: PackageExportOptions | null,
): Promise<PackageExportReport> {
  return invoke<PackageExportReport>("package_export", {
    projectPath,
    destPath,
    permissions,
    approveOverwrite,
    options: options ?? null,
  });
}

export function packageInspect(archivePath: string): Promise<PackageInspect> {
  return invoke<PackageInspect>("package_inspect", { archivePath });
}

export function packageInstallPlan(
  archivePath: string,
  installRoot: string,
): Promise<InstallPlan> {
  return invoke<InstallPlan>("package_install_plan", {
    archivePath,
    installRoot,
  });
}

export function packageInstallApply(
  plan: InstallPlan,
  approveOverwrite: boolean,
): Promise<InstallReport> {
  return invoke<InstallReport>("package_install_apply", {
    plan,
    approveOverwrite,
  });
}

export function packageUninstallPlan(
  installRoot: string,
  packageId: string,
  version: string,
): Promise<UninstallPlan> {
  return invoke<UninstallPlan>("package_uninstall_plan", {
    installRoot,
    packageId,
    version,
  });
}

export function packageUninstallApply(
  plan: UninstallPlan,
  approveModified: boolean,
): Promise<UninstallReport> {
  return invoke<UninstallReport>("package_uninstall_apply", {
    plan,
    approveModified,
  });
}

// --- Apply transactions: undo / doctor, Noctalia plugin_api (Milestone G) ---
// Every apply (export, install, uninstall) records a transaction with a
// backup; undo restores it and doctor checks a destination against the
// recorded manifest. plugin_api is the lowest plugin API level a plugin
// requires, not the Noctalia shell version.

export function applyUndo(destPath: string): Promise<UndoReport> {
  return invoke<UndoReport>("apply_undo", { destPath });
}

export function applyDoctor(destPath: string): Promise<DoctorReport> {
  return invoke<DoctorReport>("apply_doctor", { destPath });
}

export function noctaliaPluginApi(
  requiredApi: number,
  targetVersion: string | null,
): Promise<PluginApiAssessment> {
  return invoke<PluginApiAssessment>("noctalia_plugin_api", {
    requiredApi,
    targetVersion,
  });
}

export function noctaliaVersionAssessment(
  detectedVersion: string | null,
): Promise<VersionAssessment> {
  return invoke<VersionAssessment>("noctalia_version_assessment", {
    detectedVersion,
  });
}

export function pluginReleaseChecklist(
  pluginJson: string,
  input: ReleaseChecklistInput,
): Promise<ReleaseChecklist> {
  return invoke<ReleaseChecklist>("plugin_release_checklist", {
    pluginJson,
    input,
  });
}

// --- Capture, sanitization, catalog (Milestone I) ---
// Capture is read-only over verified Noctalia sources; the catalog
// scans only local sources the user names. Nothing is downloaded.

export function captureNoctaliaLive(): Promise<CapturedAppearance> {
  return invoke<CapturedAppearance>("capture_noctalia_live");
}

export function captureDiff(
  profile: ThemeTokens,
  captured: CapturedAppearance,
): Promise<CaptureDiff> {
  return invoke<CaptureDiff>("capture_diff", { profile, captured });
}

export function captureSnapshot(
  path: string,
  id: string,
  name: string,
  captured: CapturedAppearance,
  fallback: ThemeTokens | null,
): Promise<ProjectView> {
  return invoke<ProjectView>("capture_snapshot", {
    path,
    id,
    name,
    captured,
    fallback,
  });
}

export function captureImportValidate(json: string): Promise<ValidationReport> {
  return invoke<ValidationReport>("capture_import_validate", { json });
}

export function exportChecklist(): Promise<ChecklistItem[]> {
  return invoke<ChecklistItem[]>("export_checklist");
}

export function sanitizePreview(json: string): Promise<SanitizationPreview> {
  return invoke<SanitizationPreview>("sanitize_preview", { json });
}

export function catalogScan(sources: string[]): Promise<CatalogScan> {
  return invoke<CatalogScan>("catalog_scan", { sources });
}

// --- Theme Engine runtime + export formats (Milestone J) ---
// Generation is local computation over user-chosen seeds; applying
// a palette only replaces the draft tokens. Writing still goes
// through project save or the transactional export pipeline.

export function themePaletteCatalog(): Promise<PaletteCatalog> {
  return invoke<PaletteCatalog>("theme_palette_catalog");
}

export function themeGenerateFromImage(
  baseTokens: ThemeTokens,
  imagePath: string,
  mode: string,
): Promise<GeneratedPalette> {
  return invoke<GeneratedPalette>("theme_generate_from_image", {
    baseTokens,
    imagePath,
    mode,
  });
}

export function themeGenerateFromSeeds(
  baseTokens: ThemeTokens,
  seedColors: string[],
  mode: string,
): Promise<GeneratedPalette> {
  return invoke<GeneratedPalette>("theme_generate_from_seeds", {
    baseTokens,
    seedColors,
    mode,
  });
}

export function themeGenerateOffline(
  baseTokens: ThemeTokens,
  paletteId: string,
  mode: string,
): Promise<GeneratedPalette> {
  return invoke<GeneratedPalette>("theme_generate_offline", {
    baseTokens,
    paletteId,
    mode,
  });
}

export function themeSpecializeVariant(
  tokens: ThemeTokens,
  variant: ThemeVariant,
): Promise<ThemeTokens> {
  return invoke<ThemeTokens>("theme_specialize_variant", { tokens, variant });
}

export function themeVariantPair(tokens: ThemeTokens): Promise<VariantPair> {
  return invoke<VariantPair>("theme_variant_pair", { tokens });
}

export function themeExportFormats(): Promise<ExportFormatInfo[]> {
  return invoke<ExportFormatInfo[]>("theme_export_formats");
}

export function themePlanFormatExport(
  manifest: ProjectManifest,
  tokens: ThemeTokens,
  destPath: string,
  format: string,
): Promise<ExportPlan> {
  return invoke<ExportPlan>("theme_plan_format_export", {
    manifest,
    tokens,
    destPath,
    format,
  });
}

export function themeApplyFormatExport(
  plan: ExportPlan,
  approveOverwrite: boolean,
): Promise<ExportApplyReport> {
  return invoke<ExportApplyReport>("theme_apply_format_export", {
    plan,
    approveOverwrite,
  });
}

export function themeImportColors(
  json: string,
  fallbackTokens: ThemeTokens,
): Promise<ImportedTheme> {
  return invoke<ImportedTheme>("theme_import_colors", { json, fallbackTokens });
}

export function themeImportPresets(
  json: string,
  fallbackTokens: ThemeTokens,
): Promise<ImportedTheme[]> {
  return invoke<ImportedTheme[]>("theme_import_presets", { json, fallbackTokens });
}

export function themeImportBase16(
  yaml: string,
  fallbackTokens: ThemeTokens,
): Promise<ImportedTheme> {
  return invoke<ImportedTheme>("theme_import_base16", { yaml, fallbackTokens });
}

// --- Package sources, lockfiles, trust (Milestone K) ---
// Sources are definitions until explicitly refreshed (the only
// network step). Catalog reading is offline. Component install is
// plan/apply into the Studio library; nothing is enabled or run.

export function sourceListDefault(): Promise<SourceDefinition[]> {
  return invoke<SourceDefinition[]>("source_list_default");
}

export function sourceValidate(
  source: SourceDefinition,
): Promise<ValidationReport> {
  return invoke<ValidationReport>("source_validate", { source });
}

export function sourceReadCatalog(
  source: SourceDefinition,
  rootPath: string,
): Promise<SourceCatalog> {
  return invoke<SourceCatalog>("source_read_catalog", { source, rootPath });
}

export function sourceRefresh(
  source: SourceDefinition,
  cacheRoot: string,
  approveNetwork: boolean,
): Promise<SourceRefreshReport> {
  return invoke<SourceRefreshReport>("source_refresh", {
    source,
    cacheRoot,
    approveNetwork,
  });
}

export function sourceBuildLockfile(
  source: SourceDefinition,
  catalog: SourceCatalog,
  namespaceIds: string[],
  channel: string,
): Promise<PackageLockfile> {
  return invoke<PackageLockfile>("source_build_lockfile", {
    source,
    catalog,
    namespaceIds,
    channel,
  });
}

export function sourceCheckLockfile(
  lockfile: PackageLockfile,
  catalog: SourceCatalog,
): Promise<LockfileCheck> {
  return invoke<LockfileCheck>("source_check_lockfile", { lockfile, catalog });
}

export function componentInstallPlan(
  source: SourceDefinition,
  catalog: SourceCatalog,
  namespaceId: string,
  installRoot: string,
  trustLevel: string,
): Promise<ComponentInstallPlan> {
  return invoke<ComponentInstallPlan>("component_install_plan", {
    source,
    catalog,
    namespaceId,
    installRoot,
    trustLevel,
  });
}

export function componentInstallApply(
  plan: ComponentInstallPlan,
  approveOverwrite: boolean,
  acknowledgeUnsandboxed: boolean,
): Promise<ComponentInstallReport> {
  return invoke<ComponentInstallReport>("component_install_apply", {
    plan,
    approveOverwrite,
    acknowledgeUnsandboxed,
  });
}

export function componentPromote(
  installRoot: string,
  namespaceId: string,
  version: string,
  approveOverwrite: boolean,
  acknowledgeUnsandboxed: boolean,
): Promise<ComponentInstallReport> {
  return invoke<ComponentInstallReport>("component_promote", {
    installRoot,
    namespaceId,
    version,
    approveOverwrite,
    acknowledgeUnsandboxed,
  });
}

export function componentDiscard(
  installRoot: string,
  namespaceId: string,
  version: string,
  approveModified: boolean,
): Promise<string[]> {
  return invoke<string[]>("component_discard", {
    installRoot,
    namespaceId,
    version,
    approveModified,
  });
}

export function packageDoctor(
  installRoot: string,
): Promise<InstallDoctorReport> {
  return invoke<InstallDoctorReport>("package_doctor", { installRoot });
}

export function packageRollbackPlan(
  installRoot: string,
): Promise<PreStudioRollbackPlan> {
  return invoke<PreStudioRollbackPlan>("package_rollback_plan", {
    installRoot,
  });
}

export function packageRollbackApply(
  plan: PreStudioRollbackPlan,
  approveModified: boolean,
): Promise<PreStudioRollbackReport> {
  return invoke<PreStudioRollbackReport>("package_rollback_apply", {
    plan,
    approveModified,
  });
}

// --- Shell switching / profiles (Milestone L) ---

export function shellList(): Promise<ShellListEntry[]> {
  return invoke<ShellListEntry[]>("shell_list");
}

export function shellSupportMatrix(): Promise<SupportMatrix> {
  return invoke<SupportMatrix>("shell_support_matrix");
}

export function shellPlanSwitch(toShellId: string): Promise<SwitchPlan> {
  return invoke<SwitchPlan>("shell_plan_switch", { toShellId });
}

export function shellExecuteSwitch(
  toShellId: string,
  guard: SwitchGuard,
): Promise<SwitchReport> {
  return invoke<SwitchReport>("shell_execute_switch", { toShellId, guard });
}

export function shellPlanAction(
  shellId: string,
  actionId: string,
): Promise<string[]> {
  return invoke<string[]>("shell_plan_action", { shellId, actionId });
}

export function profileSampleCompose(): Promise<ProfileSampleView> {
  return invoke<ProfileSampleView>("profile_sample_compose");
}

// --- Milestone M ---

export function modeList(): Promise<ModeListView> {
  return invoke<ModeListView>("mode_list");
}
export function modePlan(mode: ModeProfile): Promise<ModePlanView> {
  return invoke<ModePlanView>("mode_plan", { mode });
}
export function modeEnter(mode: ModeProfile, guard: ModeGuard): Promise<ModeReport> {
  return invoke<ModeReport>("mode_enter", { mode, guard });
}
export function modeLeave(): Promise<ModeReport> {
  return invoke<ModeReport>("mode_leave");
}
export function widgetTemplatesList(): Promise<WidgetTemplate[]> {
  return invoke<WidgetTemplate[]>("widget_templates_list");
}
export function widgetEvaluate(
  descriptor: WidgetDescriptor,
  values: Record<string, unknown>,
  tokens: ThemeTokens,
): Promise<RenderModel> {
  return invoke<RenderModel>("widget_evaluate", { descriptor, values, tokens });
}
export function aiAgentInfo(): Promise<AgentInfo> {
  return invoke<AgentInfo>("ai_agent_info");
}
export function aiAgentValidate(
  operationId: string,
  params: Record<string, unknown>,
): Promise<ValidationReport> {
  return invoke<ValidationReport>("ai_agent_validate", { operationId, params });
}
export function aiVerifyTokens(
  candidate: ThemeTokens,
  current: ThemeTokens | null,
): Promise<VerifiedProposal> {
  return invoke<VerifiedProposal>("ai_verify_tokens", { candidate, current });
}
export function aiApplyApproved(
  verified: VerifiedProposal,
  approval: { proposalHash: string; approved: boolean },
): Promise<ThemeTokens> {
  return invoke<ThemeTokens>("ai_apply_approved", { verified, approval });
}
export function importScan(path: string): Promise<ImportReport> {
  return invoke<ImportReport>("import_scan", { path });
}
export function importPlan(report: ImportReport, destDir: string): Promise<ExportPlan> {
  return invoke<ExportPlan>("import_plan", { report, destDir });
}
export function importApply(
  plan: ExportPlan,
  approveOverwrite: boolean,
): Promise<ExportApplyReport> {
  return invoke<ExportApplyReport>("import_apply", { plan, approveOverwrite });
}
export function displaySample(): Promise<DisplayProfile> {
  return invoke<DisplayProfile>("display_sample");
}
export function displayPlan(
  current: DisplayProfile,
  target: DisplayProfile,
): Promise<DisplayPlanView> {
  return invoke<DisplayPlanView>("display_plan", { current, target });
}

export function riceTemplateList(): Promise<RiceTemplateInfo[]> {
  return invoke<RiceTemplateInfo[]>("rice_template_list");
}
export function riceCreateFromTemplate(
  templateId: string,
  name: string,
  tokens: ThemeTokens,
): Promise<RiceProject> {
  return invoke<RiceProject>("rice_create_from_template", { templateId, name, tokens });
}
export function riceValidate(rice: RiceProject): Promise<ValidationReport> {
  return invoke<ValidationReport>("rice_validate", { rice });
}
export function riceDiff(base: RiceProject, draft: RiceProject): Promise<TokenDiff[]> {
  return invoke<TokenDiff[]>("rice_diff", { base, draft });
}
export function ricePlanExport(
  manifest: ProjectManifest,
  rice: RiceProject,
  destDir: string,
  target: string,
): Promise<ExportPlan> {
  return invoke<ExportPlan>("rice_plan_export", { manifest, rice, destDir, target });
}
export function riceCompositorInfo(): Promise<RiceCompositorInfo> {
  return invoke<RiceCompositorInfo>("rice_compositor_info");
}
export function riceTargetsInfo(): Promise<RiceTargetInfo[]> {
  return invoke<RiceTargetInfo[]>("rice_targets_info");
}
export function targetsMatrix(): Promise<TargetCapabilities[]> {
  return invoke<TargetCapabilities[]>("targets_matrix");
}
export function targetsDegradation(
  target: string,
  rice: RiceProject,
): Promise<Degradation[]> {
  return invoke<Degradation[]>("targets_degradation", { target, rice });
}
export function riceImportDotfiles(
  dir: string,
  name: string,
  tokens: ThemeTokens,
): Promise<RiceImportReport> {
  return invoke<RiceImportReport>("rice_import_dotfiles", { dir, name, tokens });
}
export function riceApplyExport(
  plan: ExportPlan,
  approveOverwrite: boolean,
): Promise<ExportApplyReport> {
  return invoke<ExportApplyReport>("rice_apply_export", { plan, approveOverwrite });
}

// --- Preset package, gallery, dotfiles export (Milestone Q) ---
// Presets are data only: Try imports a draft, Install validates
// first; dotfiles export is transactional with .new conflicts.
export function presetExport(
  meta: PresetMeta,
  rice: RiceProject,
  tokens: ThemeTokens,
  destFile: string,
  approveOverwrite: boolean,
  signAs: string | null,
): Promise<PresetExportReport> {
  return invoke<PresetExportReport>("preset_export", {
    meta, rice, tokens, destFile, approveOverwrite, signAs,
  });
}
export function presetValidate(archivePath: string): Promise<PresetValidation> {
  return invoke<PresetValidation>("preset_validate", { archivePath });
}
export function presetImport(archivePath: string): Promise<PresetImport> {
  return invoke<PresetImport>("preset_import", { archivePath });
}
export function presetGalleryScan(sources: string[]): Promise<PresetGalleryScan> {
  return invoke<PresetGalleryScan>("preset_gallery_scan", { sources });
}
export function presetInstallPlan(
  archivePath: string,
  installRoot: string,
): Promise<InstallPlan> {
  return invoke<InstallPlan>("preset_install_plan", { archivePath, installRoot });
}
export function presetInstallApply(
  plan: InstallPlan,
  approveOverwrite: boolean,
): Promise<InstallReport> {
  return invoke<InstallReport>("preset_install_apply", { plan, approveOverwrite });
}
export function dotfilesPlan(
  meta: PresetMeta,
  rice: RiceProject,
  tokens: ThemeTokens,
  destDir: string,
  approveOverwrite: boolean,
): Promise<DotfilesPlan> {
  return invoke<DotfilesPlan>("dotfiles_plan", {
    meta, rice, tokens, destDir, approveOverwrite,
  });
}
export function dotfilesApply(
  meta: PresetMeta,
  rice: RiceProject,
  tokens: ThemeTokens,
  destDir: string,
  approveOverwrite: boolean,
  gitInit: boolean,
): Promise<DotfilesReport> {
  return invoke<DotfilesReport>("dotfiles_apply", {
    meta, rice, tokens, destDir, approveOverwrite, gitInit,
  });
}

// --- Registry / marketplace (point 9) ---
// Sources are user-added definitions; remote fetch/download need
// explicit network approval. Install is plan/apply; nothing is
// enabled or executed.

export function registrySourcesList(
  sourcesPath: string,
): Promise<RegistrySource[]> {
  return invoke<RegistrySource[]>("registry_sources_list", { sourcesPath });
}

export function registrySourceAdd(
  sourcesPath: string,
  source: RegistrySource,
): Promise<RegistrySource[]> {
  return invoke<RegistrySource[]>("registry_source_add", {
    sourcesPath,
    source,
  });
}

export function registrySourceRemove(
  sourcesPath: string,
  sourceId: string,
): Promise<RegistrySource[]> {
  return invoke<RegistrySource[]>("registry_source_remove", {
    sourcesPath,
    sourceId,
  });
}

export function registryFetch(
  source: RegistrySource,
  approveNetwork: boolean,
): Promise<RegistryFetch> {
  return invoke<RegistryFetch>("registry_fetch", { source, approveNetwork });
}

export function registryInstallPlan(
  source: RegistrySource,
  entryId: string,
  version: string,
  cacheDir: string,
  installRoot: string,
  approveNetwork: boolean,
): Promise<RegistryInstallPlan> {
  return invoke<RegistryInstallPlan>("registry_install_plan", {
    source,
    entryId,
    version,
    cacheDir,
    installRoot,
    approveNetwork,
  });
}

export function registryInstallApply(
  plan: RegistryInstallPlan,
  approveOverwrite: boolean,
  acknowledgeUnsandboxed: boolean,
): Promise<InstallReport> {
  return invoke<InstallReport>("registry_install_apply", {
    plan,
    approveOverwrite,
    acknowledgeUnsandboxed,
  });
}

/** Live /proc + /sys snapshot for the rice bar preview (point 12). */
export function liveSystemData(): Promise<LiveSystemData> {
  return invoke<LiveSystemData>("live_system_data");
}

/**
 * Explicit weather fetch (point 12): call only from a user click
 * with the coordinates configured on the weather widget.
 */
export function fetchWeather(
  latitude: number,
  longitude: number,
): Promise<WeatherReading> {
  return invoke<WeatherReading>("fetch_weather", { latitude, longitude });
}


// --- Diagnostics / builtin preset / live preview / WASM sandbox ---
export function diagnosticsDoctor(
  destPath: string | null,
): Promise<DoctorDiagnostics> {
  return invoke<DoctorDiagnostics>("diagnostics_doctor", { destPath });
}
export function diagnosticsTimings(): Promise<TimingEntry[]> {
  return invoke<TimingEntry[]>("diagnostics_timings");
}
export function diagnosticsExplain(
  topic: string | null,
): Promise<ExplainEntry[]> {
  return invoke<ExplainEntry[]>("diagnostics_explain", { topic });
}
export function diagnosticsCommands(): Promise<CommandCatalogueEntry[]> {
  return invoke<CommandCatalogueEntry[]>("diagnostics_commands");
}
export function builtinPresetList(): Promise<BuiltinPreset[]> {
  return invoke<BuiltinPreset[]>("builtin_preset_list");
}
export function builtinPresetApply(
  presetId: string,
  destPath: string,
  approveOverwrite: boolean,
): Promise<BuiltinPresetReport> {
  return invoke<BuiltinPresetReport>("builtin_preset_apply", {
    presetId,
    destPath,
    approveOverwrite,
  });
}
export function livePreviewStatus(): Promise<LivePreviewStatus> {
  return invoke<LivePreviewStatus>("live_preview_status");
}
export function livePreviewPublish(
  tokens: ThemeTokens,
  rice: RiceProject | null,
  label: string,
): Promise<LivePreviewStatus> {
  return invoke<LivePreviewStatus>("live_preview_publish", {
    tokens,
    rice,
    label,
  });
}
export function livePreviewRevert(): Promise<LivePreviewStatus> {
  return invoke<LivePreviewStatus>("live_preview_revert");
}
export function wasmTestPlugin(): Promise<WasmRunReport> {
  return invoke<WasmRunReport>("wasm_test_plugin");
}
export function wasmRunPlugin(
  pluginPath: string,
  permissions: string[],
): Promise<WasmRunReport> {
  return invoke<WasmRunReport>("wasm_run_plugin", { pluginPath, permissions });
}

// --- Milestone W: widget SDK contracts + service catalog ---
export function widgetSdkCapabilities(): Promise<CapabilityInfo[]> {
  return invoke<CapabilityInfo[]>("widget_sdk_capabilities");
}
export function widgetSdkCatalog(): Promise<ServiceWidgetCatalogEntry[]> {
  return invoke<ServiceWidgetCatalogEntry[]>("widget_sdk_catalog");
}
/** Hard validation in the backend; a bad contract is rejected. */
export function widgetSdkValidate(
  contractJson: string,
): Promise<ValidationReport> {
  return invoke<ValidationReport>("widget_sdk_validate", { contractJson });
}
/** Pure WASM layout (reference module) run in the backend sandbox. */
export function widgetSdkLayoutTest(
  contract: WidgetContract,
  widthPx: number,
  heightPx: number,
  componentCount: number,
): Promise<LayoutResult> {
  return invoke<LayoutResult>("widget_sdk_layout_test", {
    contract,
    widthPx,
    heightPx,
    componentCount,
  });
}
/**
 * Service data from the local backend. Values only — an API key
 * never crosses to the frontend. Weather needs explicit coordinates.
 */
export function widgetSdkServiceData(
  catalogId: string,
  latitude: number | null,
  longitude: number | null,
): Promise<ServiceWidgetData> {
  return invoke<ServiceWidgetData>("widget_sdk_service_data", {
    catalogId,
    latitude,
    longitude,
  });
}
/** Fetch plan + credential presence; never contains the key. */
export function widgetSdkFetchPlan(
  contract: WidgetContract,
): Promise<ServiceFetchPlan> {
  return invoke<ServiceFetchPlan>("widget_sdk_fetch_plan", { contract });
}

/** Kiosk deck (Z1): default layer, hard validation, privacy
 * manifest and a deterministic Dekko export plan. Local payloads
 * are sent only for explicitly confirmed action ids. */
export function kioskDefault(): Promise<unknown> {
  return invoke<unknown>("kiosk_default");
}
export function kioskValidate(layer: unknown): Promise<ValidationReport> {
  return invoke<ValidationReport>("kiosk_validate", { layer });
}
export function kioskPrivacy(layer: unknown): Promise<unknown> {
  return invoke<unknown>("kiosk_privacy", { layer });
}
export function kioskExportPlan(
  layer: unknown,
  theme: unknown,
  bindings: { actionId: string; payload: string }[],
  confirmedActionIds: string[],
): Promise<unknown> {
  return invoke<unknown>("kiosk_export_plan", {
    layer,
    theme,
    bindings,
    confirmedActionIds,
  });
}
