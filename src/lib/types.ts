/** Mirrors the serde (camelCase) shapes returned by src-tauri commands. */

export interface EnvironmentInfo {
  appVersion: string;
  coreVersion: string;
  os: string;
  arch: string;
  sessionType: string | null;
  currentDesktop: string | null;
  waylandDisplay: string | null;
}

export interface ValidationIssue {
  path: string;
  message: string;
}

export interface ValidationReport {
  valid: boolean;
  errors: ValidationIssue[];
}

export interface ProjectManifest {
  $schema?: string;
  format: string;
  formatVersion: string;
  project: {
    id: string;
    name: string;
    description?: string;
    version: string;
    type: "theme" | "widget" | "plugin" | "mixed";
    license?: string;
    authors?: { name: string; url?: string }[];
  };
  targets?: { adapterId: string; versionConstraint?: string; required?: boolean }[];
  content?: { theme?: string; widgets?: string[]; plugins?: string[] };
  assets?: string[];
  extensions?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface ProjectSummary {
  path: string;
  id: string;
  name: string;
  version: string;
  type: string;
  formatVersion: string;
  targets: string[];
  hasTheme: boolean;
  colorCount: number;
}

export interface ProjectView {
  path: string;
  manifest: ProjectManifest;
  tokens: ThemeTokens | null;
  summary: ProjectSummary;
}

/** Structured backend error (stable code + optional validation issues). */
export interface CommandError {
  code: string;
  message: string;
  issues: ValidationIssue[];
}

export interface ThemeTokens {
  schemaVersion: string;
  colors: Record<string, string>;
  typography?: {
    family?: string;
    sizeBase?: number;
    weightRegular?: number;
    weightMedium?: number;
    weightBold?: number;
    lineHeight?: number;
    [key: string]: string | number | undefined;
  };
  shape?: Record<string, number>;
  spacing?: Record<string, number>;
  effects?: {
    panelOpacity?: number;
    blurIntent?: number;
    [key: string]: number | undefined;
  };
}

/** Editor metadata for one token, from scarlix-core (single source of truth). */
export interface TokenMetadata {
  path: string;
  group: string;
  label: string;
  kind: "color" | "number" | "text";
  required: boolean;
  min?: number;
  max?: number;
  step?: number;
}

export interface TokenDiff {
  path: string;
  change: "changed" | "added" | "removed";
  oldValue?: string;
  newValue?: string;
}

export interface ExportFilePlan {
  relativePath: string;
  action: "create" | "replace" | "unchanged";
  content: string;
  contentHash: string;
  existingHash?: string;
  diff?: TokenDiff[];
}

export interface ExportPlan {
  adapterId: string;
  adapterVersion: string;
  projectId: string;
  projectName: string;
  projectVersion: string;
  formatVersion: string;
  destDir: string;
  files: ExportFilePlan[];
  warnings?: string[];
}

export interface ExportApplyReport {
  destDir: string;
  written: string[];
  unchanged: string[];
}

/** Adapter manifest (guide section 7.2), from scarlix-adapter-sdk. */
export interface AdapterManifest {
  manifestVersion: string;
  id: string;
  name: string;
  version: string;
  sdkCompatibility: string;
  description: string;
  license: string;
  entrypoint: { kind: string; module: string };
  capabilities: {
    environmentDetection: boolean;
    theme: { validate: boolean; export: boolean; preview: boolean };
    widget: { validate: boolean; export: boolean; preview: boolean };
    plugin: { validate: boolean; export: boolean; preview: boolean };
    installation: { plan: boolean; apply: boolean; uninstallPlan: boolean };
  };
  targets: {
    id: string;
    version: { minimum?: string; maximum?: string; tested: string[] };
  }[];
  permissions: string[];
}

export type CompatibilityStatus =
  | "native"
  | "adapted"
  | "partial"
  | "unsupported"
  | "unknown";

export interface CapabilityReport {
  adapterId: string;
  capabilities: { id: string; status: CompatibilityStatus; note?: string }[];
}

export interface AdapterEnvironment {
  adapterId: string;
  targetId: string;
  installed: boolean | null;
  version: string | null;
  versionTested: boolean;
  details: string[];
}

export interface CompatibilityReport {
  adapterId: string;
  targetId: string;
  targetVersion?: string;
  findings: {
    id: string;
    featurePath: string;
    status: CompatibilityStatus;
    severity: "info" | "warning" | "error" | "security";
    explanation: string;
    suggestedFallback?: string;
    userActionRequired: boolean;
  }[];
}

/** Universal widget descriptor (guide section 9.2), from scarlix-core. */
export interface WidgetDescriptor {
  schemaVersion: string;
  id: string;
  name: string;
  version: string;
  author?: string;
  description?: string;
  refresh: { minimumIntervalMs: number; defaultIntervalMs: number };
  data: { id: string; type: string; unit?: string; permission: string }[];
  presentation: {
    layout: string;
    components: {
      type: string;
      label?: string;
      valueBinding?: string;
      format?: string;
      asset?: string;
    }[];
  };
  settings?: {
    key: string;
    type: string;
    label: string;
    default?: unknown;
    options?: string[];
  }[];
  accessibility?: { label?: string; description?: string };
  targets?: Record<string, unknown>;
  [key: string]: unknown;
}

/** Universal plugin manifest (guide section 10.2), from scarlix-core. */
export interface PluginManifest {
  manifestVersion: string;
  id: string;
  name: string;
  version: string;
  description?: string;
  author?: string;
  license?: string;
  runtime: { kind: string; apiConstraint?: string };
  entrypoint: string;
  permissions?: string[];
  targets: string[];
  [key: string]: unknown;
}

export interface PermissionInfo {
  id: string;
  description: string;
}

/** AI provider config (guide section 13). Never contains a key:
 * only the name of the environment variable holding it. */
export interface AiProviderConfig {
  id: string;
  kind: "local" | "cloud";
  endpoint: string;
  model: string;
  apiKeyEnv?: string;
  timeoutSecs: number;
  maxResponseBytes: number;
}

export interface AiCapabilities {
  providerId: string;
  kind: "local" | "cloud";
  endpoint: string;
  model: string;
  streaming: boolean;
  structuredJson: boolean;
  requiresConsent: boolean;
  apiKeyConfigured: boolean;
  warnings: string[];
}

/** Exact request preview shown before consent (guide section 13.3). */
export interface AiRequestPreview {
  providerId: string;
  kind: "local" | "cloud";
  endpoint: string;
  model: string;
  system: string;
  prompt: string;
  sendsProjectData: boolean;
  requiresConsent: boolean;
}

export interface ThemeProposal {
  providerId: string;
  model: string;
  valid: boolean;
  tokens?: ThemeTokens;
  issues: ValidationIssue[];
  diff: TokenDiff[];
  rawExcerpt: string;
}

/** Package manifest (guide section 14.2). Signature metadata is
 * reported, not verified, by this version. */
export interface PackageManifest {
  manifestVersion: string;
  format: string;
  id: string;
  name: string;
  version: string;
  description?: string;
  license: string;
  author: string;
  publisher?: string;
  sudpCompatibility: string;
  sdkCompatibility: string;
  targets?: { adapterId: string; versionConstraint?: string }[];
  permissions?: string[];
  files: { path: string; sha256: string; size: number }[];
  signature?: { algorithm: string; signer: string; value: string };
}

export interface PackageInspect {
  archivePath: string;
  archiveSha256: string;
  archiveSize: number;
  manifest: PackageManifest;
  fileCount: number;
  totalSize: number;
  warnings: string[];
}

export interface PackageExportReport {
  archivePath: string;
  archiveSha256: string;
  archiveSize: number;
  manifest: PackageManifest;
}

export interface InstallPlan {
  archivePath: string;
  archiveSha256: string;
  installRoot: string;
  installDir: string;
  manifest: PackageManifest;
  files: {
    path: string;
    action: "create" | "replace" | "unchanged";
    sha256: string;
    size: number;
    existingSha256?: string;
  }[];
  needsOverwriteApproval: boolean;
  warnings?: string[];
}

export interface InstallReport {
  installDir: string;
  written: string[];
  unchanged: string[];
  recordPath: string;
}

export interface UninstallPlan {
  installRoot: string;
  installDir: string;
  packageId: string;
  version: string;
  files: {
    path: string;
    action: "delete" | "missing" | "modified";
    recordedSha256: string;
    currentSha256?: string;
  }[];
  needsModifiedApproval: boolean;
  warnings?: string[];
}

export interface UninstallReport {
  installDir: string;
  deleted: string[];
  missing: string[];
  warnings: string[];
}
