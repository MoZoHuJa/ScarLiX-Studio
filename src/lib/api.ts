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
  ThemeTokens,
  TokenMetadata,
  ValidationReport,
  AiCapabilities,
  AiProviderConfig,
  AiRequestPreview,
  InstallPlan,
  InstallReport,
  PackageExportReport,
  PackageInspect,
  ThemeProposal,
  UninstallPlan,
  UninstallReport,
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
): Promise<ExportPlan> {
  return invoke<ExportPlan>("adapter_plan_export", {
    adapterId,
    manifest,
    tokens,
    destPath,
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
): Promise<ExportPlan> {
  return invoke<ExportPlan>("widget_plan_export", {
    widget,
    plugin,
    target,
    destPath,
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
): Promise<ThemeProposal> {
  return invoke<ThemeProposal>("ai_generate_proposal", {
    config,
    brief,
    currentTokens,
    consent,
  });
}

export function packageExport(
  projectPath: string,
  destPath: string,
  permissions: string[],
  approveOverwrite: boolean,
): Promise<PackageExportReport> {
  return invoke<PackageExportReport>("package_export", {
    projectPath,
    destPath,
    permissions,
    approveOverwrite,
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
