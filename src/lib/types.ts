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
    type: "theme" | "widget" | "plugin" | "rice" | "mixed";
    license?: string;
    authors?: { name: string; url?: string }[];
  };
  targets?: { adapterId: string; versionConstraint?: string; required?: boolean }[];
  content?: { theme?: string; rice?: string; widgets?: string[]; plugins?: string[] };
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
  transactionId: string | null;
  backupDir: string | null;
}

/** Result of undoing the last apply transaction in a destination. */
export interface UndoReport {
  destDir: string;
  transactionId: string;
  restored: string[];
  removed: string[];
}

/** One doctor finding; status is one of
 * ok | missing | modified | unmanaged | no-manifest. */
export interface DoctorFinding {
  path: string;
  status: string;
  detail: string;
}

export interface DoctorReport {
  destDir: string;
  healthy: boolean;
  findings: DoctorFinding[];
  lastTransactionId: string | null;
}

/** Noctalia plugin_api assessment; status is one of
 * compatible | incompatible | unknown. plugin_api is the lowest
 * plugin API level a plugin requires — not the shell version. */
export interface PluginApiAssessment {
  requiredApi: number;
  scaffoldApi: number;
  minSupportedApi: number;
  maxSupportedApi: number;
  testedNoctaliaVersion: string;
  targetVersion: string | null;
  status: string;
  message: string;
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
  /** tested | untested | not-installed | unknown (Milestone H1). */
  supportStatus: string;
  warning?: string;
  details: string[];
}

/** Schema-driven adapter options (Milestone H2). The adapter
 * declares fields as data; Studio renders the form and the backend
 * validates values against the same schema. */
export type OptionKind =
  | "boolean"
  | "number"
  | "integer"
  | "text"
  | "color"
  | "choice";

export interface OptionField {
  path: string;
  group: string;
  label: string;
  description: string;
  kind: OptionKind;
  default: unknown;
  required: boolean;
  min?: number;
  max?: number;
  step?: number;
  choices?: { value: string; label: string }[];
  unit?: string;
}

export interface OptionSchema {
  adapterId: string;
  schemaVersion: string;
  title: string;
  fields: OptionField[];
}

export interface OptionDiff {
  path: string;
  label: string;
  default: unknown;
  value: unknown;
}

/** Try-before-save options preview from the backend. */
export interface OptionsPreview {
  valid: boolean;
  errors: ValidationIssue[];
  changed: OptionDiff[];
  rendered: string;
}

/** Detected Noctalia version vs declared support (Milestone H1). */
export interface VersionAssessment {
  detectedVersion: string | null;
  testedVersion: string;
  supportedMinVersion: string;
  supportedMaxVersion: string;
  pluginApiMin: number | null;
  pluginApiMax: number | null;
  status: string;
  warning: string | null;
  message: string;
}

/** Plugin release checklist (Milestone H4). */
export interface ReleaseChecklistInput {
  pluginToml?: string | null;
  catalogToml?: string | null;
  files: string[];
  entryTexts: Record<string, string>;
}

export interface ReleaseChecklist {
  pluginId: string;
  version: string;
  ready: boolean;
  items: {
    id: string;
    label: string;
    status: "pass" | "warn" | "fail" | "unknown";
    detail: string;
  }[];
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
      colorRole?: string;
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
  layer?: { anchor: string; offsetX: number; offsetY: number; layer: string; output?: string };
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
  /** OS credential-store account (primary key source). */
  credentialAccount?: string;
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
  apiKeySource: string | null;
  warnings: string[];
}

export interface AiEndpointProfile {
  id: string;
  name: string;
  tier: "local" | "home-server" | "cloud";
  config: AiProviderConfig;
  note: string;
}

export interface AiHealth {
  providerId: string;
  endpoint: string;
  reachable: boolean;
  models: string[];
  configuredModelListed: boolean;
  latencyMs: number;
  apiKeySource: string | null;
  warnings: string[];
}

export interface AiCredentialStatus {
  account: string;
  storeAvailable: boolean;
  keyPresent: boolean;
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
  /** Hash binding consent to exactly this previewed request. */
  requestHash: string;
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

/** Package manifest (guide section 14.2; Milestone K adds the
 * component lockfile and HMAC-SHA256 signing). */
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
  lockfile?: PackageLockfile;
  signature?: { algorithm: string; signer: string; value: string };
}

export interface SignatureStatus {
  status: "unsigned" | "verified" | "failed" | "no-key" | "unsupported-algorithm";
  algorithm: string | null;
  signer: string | null;
  detail: string;
}

export interface PackageExportOptions {
  lockfile?: PackageLockfile | null;
  signAs?: string | null;
  signingKeyEnv?: string | null;
}

export interface PackageInspect {
  archivePath: string;
  archiveSha256: string;
  archiveSize: number;
  manifest: PackageManifest;
  fileCount: number;
  totalSize: number;
  signatureStatus: SignatureStatus;
  warnings: string[];
}

export interface PackageExportReport {
  archivePath: string;
  archiveSha256: string;
  archiveSize: number;
  manifest: PackageManifest;
  /** What export sanitization removed/rewrote (Milestone I2). */
  sanitization: SanitizationReport;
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
  transactionId: string | null;
  backupDir: string | null;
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
  transactionId: string | null;
  backupDir: string | null;
}

/** Capture / sanitization / catalog (Milestone I). */

export interface CapturedAppearance {
  source: string;
  label: string;
  variant: "dark" | "light" | "unknown";
  colors: Record<string, string>;
  unknownRoles?: string[];
  notes?: string[];
}

export interface CaptureDiffEntry {
  token: string;
  profileValue: string | null;
  capturedValue: string | null;
  status: "same" | "changed" | "only-profile" | "only-captured";
}

export interface CaptureDiff {
  source: string;
  label: string;
  variant: "dark" | "light" | "unknown";
  entries: CaptureDiffEntry[];
  changedCount: number;
  unknownRoles: string[];
  notes: string[];
}

export interface RedactionFinding {
  path: string;
  kind:
    | "personal-path"
    | "secret"
    | "token"
    | "autostart-command"
    | "machine-id"
    | "email";
  action: "removed" | "replaced";
}

export interface ChecklistItem {
  id: string;
  label: string;
  detail: string;
}

export interface SanitizationReport {
  findings: RedactionFinding[];
  checklist: ChecklistItem[];
}

export interface SanitizationPreview {
  cleaned: unknown;
  report: SanitizationReport;
}

export interface CatalogEntry {
  id: string;
  name: string;
  version: string;
  author: string | null;
  license: string | null;
  description: string | null;
  dependencies: string[];
  permissions: string[];
  isDark: boolean | null;
  dominantColor: string | null;
  hueFamily: string | null;
  palette: string[];
  tokens: ThemeTokens | null;
  sourceKind: "local-project" | "local-package" | "bundled-sample";
  sourcePath: string | null;
  trust: "own" | "local-unverified" | "unknown-author";
  warnings: string[];
}

export interface CatalogScan {
  entries: CatalogEntry[];
  warnings: string[];
}

/** Theme Engine runtime + export formats (Milestone J). */

export type ThemeVariant = "dark" | "light";

export interface PaletteModeInfo {
  id: string;
  label: string;
  variant: ThemeVariant;
  description: string;
}

export interface OfflinePalette {
  id: string;
  name: string;
  description: string;
  seedColors: string[];
}

export interface PaletteCatalog {
  modes: PaletteModeInfo[];
  offlinePalettes: OfflinePalette[];
  imageLimits: string;
}

export interface SeedColor {
  hex: string;
  share: number;
}

export interface ContrastCheck {
  pair: string;
  ratio: number;
  passesAa: boolean;
}

export interface GeneratedPalette {
  mode: string;
  modeLabel: string;
  variant: ThemeVariant;
  source: string;
  seedColors: SeedColor[];
  tokens: ThemeTokens;
  contrast: ContrastCheck[];
  notes: string[];
}

export interface VariantPair {
  dark: ThemeTokens;
  light: ThemeTokens;
  sourceVariant: ThemeVariant;
}

export interface ExportFormatInfo {
  id: string;
  label: string;
  status: "supported" | "import-only" | "unknown";
  description: string;
  fileName?: string;
}

export interface ImportedTheme {
  name: string | null;
  variant: ThemeVariant | null;
  tokens: ThemeTokens;
  filledFromFallback: string[];
  warnings: string[];
}

/** Package sources, lockfiles, trust (Milestone K). */

export interface SourceDefinition {
  id: string;
  name: string;
  kind: "git" | "local-directory";
  location: string;
  channel: "stable" | "rolling";
  builtIn?: boolean;
  description?: string | null;
}

export interface SourcePlugin {
  id: string;
  namespaceId: string;
  name: string;
  version: string | null;
  author: string | null;
  /** Per-plugin license; null = unknown, never defaulted. */
  license: string | null;
  description: string | null;
  pluginApi: number | null;
  tags: string[];
  dependencies: string[];
  path: string;
  warnings: string[];
}

export interface SourceCatalog {
  sourceId: string;
  sourceName: string;
  channel: string;
  root: string;
  commit: string | null;
  branch: string | null;
  readFrom: string;
  plugins: SourcePlugin[];
  warnings: string[];
}

export interface SourceRefreshReport {
  sourceId: string;
  root: string;
  commit: string | null;
  branch: string | null;
  pluginCount: number;
  networkUsed: boolean;
  warnings: string[];
}

export interface LockComponent {
  namespaceId: string;
  kind: string;
  version: string | null;
  license: string | null;
  sourceId: string;
  sourceLocation: string;
  commit: string;
  path?: string;
  dependencies?: string[];
}

export interface PackageLockfile {
  format: string;
  formatVersion: string;
  channel: "stable" | "rolling";
  components: LockComponent[];
}

export interface LockfileCheck {
  channel: string;
  catalogCommit: string | null;
  entries: { namespaceId: string; status: string; detail: string }[];
  warnings: string[];
}

export interface TrustAssessment {
  hasCode: boolean;
  sandboxAvailable: boolean;
  recommended: string;
  warnings: string[];
}

export interface ComponentInstallPlan {
  sourceId: string;
  sourceRoot: string;
  commit: string | null;
  channel: string;
  plugin: SourcePlugin;
  trustLevel: string;
  installRoot: string;
  installDir: string;
  state: "installed" | "try";
  files: {
    path: string;
    action: "create" | "replace" | "unchanged";
    sha256: string;
    size: number;
    existingSha256?: string;
  }[];
  needsOverwriteApproval: boolean;
  trust: TrustAssessment;
  warnings?: string[];
}

export interface ComponentInstallReport {
  installDir: string;
  namespaceId: string;
  state: string;
  trustLevel: string;
  written: string[];
  unchanged: string[];
  recordPath: string;
  transactionId: string | null;
  backupDir: string | null;
  lockComponent: LockComponent;
}

export interface InstallDoctorReport {
  installRoot: string;
  healthy: boolean;
  components: {
    installDir: string;
    kind: string;
    id: string;
    version: string;
    trustLevel: string | null;
    state: string | null;
    files: { path: string; status: string }[];
  }[];
  unmanaged: string[];
  warnings: string[];
}

export interface PreStudioRollbackPlan {
  installRoot: string;
  components: {
    installDir: string;
    kind: string;
    id: string;
    version: string;
    files: { path: string; status: string }[];
  }[];
  needsModifiedApproval: boolean;
  warnings?: string[];
}

export interface PreStudioRollbackReport {
  installRoot: string;
  removedComponents: string[];
  deletedFiles: number;
  warnings: string[];
}

// --- Shell switching / profiles (Milestone L) ---

export interface ShellActionBinding {
  action: string;
  argv?: string[];
  verified: boolean;
  source: string;
}

export interface ShellDescriptor {
  id: string;
  name: string;
  adapterId: string;
  runtime: string;
  startArgv: string[];
  stop: { kind: string; argv?: string[]; reason?: string };
  readiness: { kind: string; argv?: string[]; reason?: string };
  actions: ShellActionBinding[];
  compositors: string[];
  notes: string;
}

export interface ShellListEntry {
  descriptor: ShellDescriptor;
  installed: boolean | null;
  supportStatus: string;
  warning: string | null;
  recordedRunning: boolean;
}

export interface SwitchStep {
  kind: string;
  description: string;
  argv: string[];
  requiresConfirmation: boolean;
}

export interface SwitchPlan {
  fromShellId: string | null;
  toShellId: string;
  steps: SwitchStep[];
  warnings: string[];
  blockers: string[];
}

export interface SwitchGuard {
  dryRun: boolean;
  confirmedStopCurrent: boolean;
  acceptUnknownReadiness: boolean;
}

export interface SwitchReport {
  outcome: string;
  plan: SwitchPlan;
  executed: string[];
  notes: string[];
  runningShellId?: string;
  runningPid?: number;
}

export interface SupportMatrix {
  adapterIds: string[];
  rows: {
    capabilityId: string;
    cells: { adapterId: string; status: string; note?: string }[];
  }[];
}

export interface ProfileSampleView {
  bundleName: string;
  composed: {
    domains: Record<string, Record<string, unknown>>;
    provenance: Record<string, { layerId: string; priority: number }>;
    conflicts: unknown[];
    contributingLayers: string[];
  };
  keybinds: {
    effective: { chord: string; action: string; origin: string }[];
    preservedUserChords: string[];
    shadowedIncoming: { chord: string; action: string; origin: string }[];
    duplicateUserChords: string[];
  };
}

// --- Milestone M: modes, widget layer, AI agent, import, display ---

export interface ModeEffects {
  animations?: boolean;
  gaps?: number;
  notifications: "keep" | "suppress";
  shell: "keep" | "minimal" | "hidden";
}

export interface ProcessAction {
  label: string;
  pid: number;
  action: "freeze" | "stop";
  confirmed: boolean;
}

export interface ModeProfile {
  id: string;
  name: string;
  kind: "gaming" | "focus" | "presentation" | "custom";
  description: string;
  effects: ModeEffects;
  processActions?: ProcessAction[];
}

export interface ModeStep {
  id: string;
  description: string;
  kind: string;
  binding: string;
  requiresConfirmation: boolean;
  pid?: number;
}

export interface ModePlan {
  fromModeId?: string;
  toModeId: string;
  steps: ModeStep[];
  teardownSteps: ModeStep[];
  blockers: string[];
  warnings: string[];
}

export interface ModeGuard {
  dryRun: boolean;
  confirmedEnter: boolean;
  confirmedStopPids: number[];
}

export interface ModeReport {
  modeId: string;
  dryRun: boolean;
  executed: string[];
  skippedUnknown: string[];
  failures: string[];
  activeModeId?: string;
}

export interface ModeListView {
  modes: ModeProfile[];
  activeModeId?: string;
  overlayPath: string;
  overlayIncludeLine: string;
}

export interface ModePlanView {
  plan: ModePlan;
  overlayKdl: string;
}

export interface WidgetTemplate {
  id: string;
  name: string;
  description: string;
  perfClass: string;
  descriptor: WidgetDescriptor;
}

export interface RenderedComponent {
  type: string;
  label?: string;
  text: string;
  progress?: number;
  colorRole?: string;
  color?: string;
}

export interface RenderModel {
  widgetId: string;
  name: string;
  layout: string;
  anchor?: string;
  layer?: string;
  components: RenderedComponent[];
  missingProviders: string[];
  themeHash: string;
}

export interface AgentParameterBound {
  name: string;
  valueType: string;
  required: boolean;
  min?: number;
  max?: number;
  maxLength?: number;
  description: string;
}

export interface AgentOperation {
  id: string;
  description: string;
  parameters: AgentParameterBound[];
  mutating: boolean;
  requiresApproval: boolean;
}

export interface AgentInfo {
  format: string;
  formatVersion: string;
  studioVersion: string;
  operations: AgentOperation[];
  safetyRules: string[];
  exportFormats: string[];
}

export interface VerifiedProposal {
  valid: boolean;
  issues: ValidationIssue[];
  diff: TokenDiff[];
  proposalHash: string;
  tokens?: ThemeTokens;
}

export interface ImportReport {
  format: string;
  formatEvidence: string[];
  fileCount: number;
  appearanceFiles: string[];
  excludedFiles: string[];
  license: { status: string; spdx?: string; file?: string; note: string };
  highlights: { file: string; kind: string; excerpt: string }[];
  tokens?: ThemeTokens;
  extractedRoles: string[];
  warnings: string[];
}

export interface DisplayMode {
  width: number;
  height: number;
  refreshMhz: number;
}

export interface OutputConfig {
  name: string;
  label?: string;
  enabled: boolean;
  mode: DisplayMode;
  availableModes?: DisplayMode[];
  scaleMilli: number;
  transform: string;
  x: number;
  y: number;
  vrr: "off" | "on" | "on-demand";
  vrrSupported?: boolean;
}

export interface DisplayProfile {
  id: string;
  name: string;
  outputs: OutputConfig[];
}

export interface DisplayChange {
  output: string;
  field: string;
  from: string;
  to: string;
  risky: boolean;
}

export interface DisplayPlanView {
  valid: boolean;
  issues: ValidationIssue[];
  changes: DisplayChange[];
  needsAutoRevert: boolean;
  kdl: string;
  applyArgv: string[][];
  featureStatus: [string, string, string][];
}

// --- Shell/Rice Studio (Milestones N/O) ---

export type BarPosition = "top" | "bottom" | "left" | "right";
export type BarForm = "strip" | "floating" | "pills" | "framed";
export type WidgetAnchor =
  | "top-left" | "top-center" | "top-right"
  | "center-left" | "center" | "center-right"
  | "bottom-left" | "bottom-center" | "bottom-right";

export interface BarItem {
  id: string;
  kind: string;
  label: string;
  enabled: boolean;
  /** Adapter-checked settings, e.g. opt-in weather location. */
  settings?: Record<string, unknown>;
}

/** Live system snapshot for the bar preview (point 12). */
export interface LiveSystemData {
  cpu: { total: number; idle: number } | null;
  mem: { totalKb: number; availableKb: number } | null;
  battery: {
    percent: number;
    state: "charging" | "discharging" | "full" | "not-charging" | "unknown";
  } | null;
  interfaces: { name: string; up: boolean; wireless: boolean }[];
}

export interface WeatherReading {
  temperatureC: number;
  weatherCode: number;
}

export interface BarLayout {
  enabled: boolean;
  position: BarPosition;
  form: BarForm;
  thickness: number;
  marginEnds: number;
  marginEdge: number;
  padding: number;
  widgetSpacing: number;
  radius: number;
  backgroundOpacity: number;
  capsule: boolean;
  start: BarItem[];
  center: BarItem[];
  end: BarItem[];
}

export interface RiceWidget {
  id: string;
  kind: string;
  label: string;
  anchor: WidgetAnchor;
  cx: number;
  cy: number;
  boxWidth: number;
  boxHeight: number;
  rotationDegrees: number;
  enabled: boolean;
  settings?: Record<string, unknown>;
}

export interface RiceProject {
  schemaVersion: string;
  name: string;
  plateWidth: number;
  plateHeight: number;
  shell: {
    target: string;
    bar: BarLayout;
    desktopWidgets: RiceWidget[];
    lockWidgets: RiceWidget[];
  };
  compositor: {
    target: string;
    gaps: number;
    borderWidth: number;
    cornerRadius: number;
    blur: boolean;
    focusRingWidth: number;
    centerFocusedColumn: "never" | "always" | "on-overflow";
    defaultColumnProportion?: number;
    layout: string;
    animations: boolean;
    autostartApps?: string[];
    gaming: boolean;
    keybinds: RiceKeybind[];
    windowRules: RiceWindowRule[];
  };
  theme: { tokens: ThemeTokens; variant: string; paletteName: string };
  apps: { terminal?: string; launcher?: string; fontFamily?: string };
  canvas?: unknown;
  material?: unknown;
  morph?: unknown;
  /** Kiosk deck (Z1): registered action ids only, never payloads. */
  kiosk?: KioskLayer;
}

export interface KioskLayer {
  devices: unknown[];
  pages: unknown[];
  actions: { id: string; label: string; kind: string; destructive: boolean }[];
  pushValues: unknown[];
  timeRules: Record<string, unknown>;
  parts: Record<string, boolean>;
  locale: string;
}
export interface KioskExport {
  files: [string, string][];
  includedActions: string[];
  excludedActions: string[];
  warnings: string[];
  privacy: unknown;
}

export interface RiceKeybind {
  id: string;
  chord: string;
  action: string;
  argument?: string;
  app?: string;
  enabled: boolean;
  origin: "user" | "theme" | "shell-default";
}

export interface RiceWindowRule {
  id: string;
  label: string;
  matchAppId?: string;
  matchTitle?: string;
  openFloating?: boolean;
  openOnWorkspace?: string;
  openMaximized?: boolean;
  openFullscreen?: boolean;
  opacity?: number;
  cornerRadius?: number;
  clipToGeometry?: boolean;
  enabled: boolean;
}

export interface RiceActionInfo {
  id: string;
  label: string;
  argument: "none" | "workspace" | "percent" | "layout-direction" | "app";
}

export interface CompositorCapability {
  feature: string;
  label: string;
  niri: string;
  hyprland: string;
  other: string;
  note: string;
}

export interface RiceCompositorInfo {
  testedNiriVersion: string;
  testedHyprlandVersion: string;
  hyprlandIncludeLine: string;
  hyprlandLuaPath: string;
  includeLine: string;
  kdlPath: string;
  actions: RiceActionInfo[];
  capabilities: CompositorCapability[];
}

export interface RiceTemplateInfo {
  id: string;
  name: string;
  description: string;
  featured: boolean;
  shell: string;
  compositor: string;
  barPosition: string;
  barForm: string;
  paletteId: string;
  seedColors: string[];
  highlights: string[];
}

/** Capability / degradation matrix (Milestone X). */
export type SupportLevel = "supported" | "partial" | "unsupported" | "unknown";

export interface CapabilityCell {
  capability: string;
  support: SupportLevel;
  degradation: string;
}

export interface TargetCapabilities {
  id: string;
  label: string;
  kind: string;
  status: string;
  note: string;
  cells: CapabilityCell[];
}

export interface Degradation {
  capability: string;
  support: SupportLevel;
  message: string;
}

/** Rice export targets + dotfiles import (Milestone R). */
export interface RiceTargetInfo {
  id: string;
  label: string;
  status: "supported" | "partial" | "unknown";
  note: string;
}

export interface RiceImportFinding {
  path: string;
  status: "imported" | "partial" | "unknown" | "skipped";
  message: string;
}

export interface RiceImportReport {
  rice: RiceProject;
  findings: RiceImportFinding[];
  detectedTarget: string;
}

/** Preset package, gallery and dotfiles export (Milestone Q). */
export interface PresetMeta {
  format: string;
  formatVersion: string;
  id: string;
  name: string;
  version: string;
  author: string;
  license: string;
  description?: string | null;
  dependencies: string[];
  isDark?: boolean | null;
  dominantColor?: string | null;
}

export interface PresetFinding {
  severity: "fail" | "warn" | "info";
  path: string;
  message: string;
}

export interface PresetValidation {
  valid: boolean;
  meta: PresetMeta | null;
  trust: "own" | "local-unverified" | "unknown-author";
  licenseAudit: string;
  findings: PresetFinding[];
}

export interface PresetExportReport {
  archivePath: string;
  archiveSha256: string;
  archiveSize: number;
  meta: PresetMeta;
  validation: PresetValidation;
}

export interface PresetImport {
  meta: PresetMeta;
  rice: RiceProject;
  tokens: ThemeTokens;
  validation: PresetValidation;
}

export interface PresetCard {
  meta: PresetMeta;
  palette: string[];
  hueFamily: string | null;
  barPosition: string;
  barForm: string;
  widgetCount: number;
  keybindCount: number;
  sourcePath: string;
  trust: "own" | "local-unverified" | "unknown-author";
  licenseAudit: string;
  valid: boolean;
  findings: PresetFinding[];
}

export interface PresetGalleryScan {
  cards: PresetCard[];
  warnings: string[];
}

export interface DotfilePlanEntry {
  path: string;
  action: "create" | "unchanged" | "replace" | "conflict-new";
  size: number;
  sha256: string;
  existingSha256: string | null;
}

export interface DotfilesPlan {
  destDir: string;
  entries: DotfilePlanEntry[];
  warnings: string[];
}

export interface DotfilesReport {
  destDir: string;
  written: string[];
  unchanged: string[];
  transactionId: string | null;
  backupDir: string | null;
  gitInitialized: boolean;
  warnings: string[];
}

// --- Registry / marketplace (point 9) ---

export interface RegistrySource {
  id: string;
  name: string;
  /** Local directory/index file, or HTTPS index URL (HTTP loopback only). */
  location: string;
  channel: "stable" | "beta" | "rolling";
  requireSignature: boolean;
  signingKeyEnv?: string | null;
  description?: string | null;
}

export interface RegistryArtifact {
  url: string;
  sha256: string;
  size: number;
}

export interface RegistryEntry {
  id: string;
  kind: "preset" | "plugin" | "theme" | "widget";
  name: string;
  version: string;
  channel: "stable" | "beta" | "rolling";
  license: string;
  author: string;
  description?: string | null;
  tags?: string[];
  trust: "native" | "sandboxed" | "try-then-promote";
  artifact: RegistryArtifact;
  signature?: { algorithm: string; signer: string; value: string } | null;
}

export interface RegistryEntryView {
  entry: RegistryEntry;
  signatureStatus: SignatureStatus;
  installable: boolean;
  warnings: string[];
}

export interface RegistryFetch {
  source: RegistrySource;
  indexName: string;
  indexSha256: string;
  signatureStatus: SignatureStatus;
  entries: RegistryEntryView[];
  warnings: string[];
}

export interface RegistryInstallPlan {
  source: RegistrySource;
  entry: RegistryEntry;
  indexSha256: string;
  indexSignatureStatus: SignatureStatus;
  entrySignatureStatus: SignatureStatus;
  artifactPath: string;
  artifactSha256: string;
  trustAssessment: TrustAssessment;
  installPlan: InstallPlan;
  warnings?: string[];
}


// --- Diagnostics CLI / builtin preset / live preview / WASM ---
export interface AdapterDiagnostic {
  id: string;
  name: string;
  version: string;
  detectedVersion: string | null;
  testedVersions: string[];
}
export interface DiagnosticFinding {
  id: string;
  status: "ok" | "warn" | "info";
  detail: string;
}
export interface DoctorDiagnostics {
  appVersion: string;
  coreVersion: string;
  os: string;
  arch: string;
  sessionType: string | null;
  currentDesktop: string | null;
  waylandDisplay: string | null;
  adapters: AdapterDiagnostic[];
  findings: DiagnosticFinding[];
  livePreview: LivePreviewStatus;
  managed: DoctorReport | null;
}
export interface TimingEntry {
  id: string;
  label: string;
  iterations: number;
  totalMicros: number;
  averageMicros: number;
}
export interface ExplainEntry {
  id: string;
  title: string;
  summary: string;
  details: string;
  mutating: boolean;
}
export interface CommandCatalogueEntry {
  id: string;
  usage: string;
  summary: string;
  mutating: boolean;
  risk: string;
}
export interface BuiltinPreset {
  id: string;
  name: string;
  description: string;
  templateId: string;
  paletteId: string;
  seedColors: string[];
  featured: boolean;
  shell: string;
  compositor: string;
  barPosition: string;
  barForm: string;
  highlights: string[];
}
export interface BuiltinPresetReport {
  presetId: string;
  destDir: string;
  files: string[];
  transactionId: string;
  overwritten: string[];
}
export interface LivePreviewStatus {
  channelDir: string;
  active: boolean;
  sessionActive: boolean;
  revision: number | null;
  label: string | null;
  payloadHash: string | null;
}
export interface WasmRunReport {
  pluginId: string;
  result: number;
  fuelConsumed: number;
  fuelLimit: number;
  memoryLimitBytes: number;
  logCodes: number[];
  grantedPermissions: string[];
  unsupportedPermissions: string[];
  imports: string[];
  exports: string[];
}

// --- Milestone W: widget SDK contracts + service catalog ---
export interface LifecyclePolicy {
  activation: string;
  suspendWhenHidden: boolean;
  refreshIntervalMs: number;
  idleTimeoutMs: number;
}
export interface LayoutPolicy {
  mode: string;
  entrypoint?: string;
  fuel?: number;
  memoryBytes?: number;
}
export interface ServicePolicy {
  serviceId: string;
  backend: string;
  transport: string;
  credential: string;
  credentialRef?: string;
  endpointHost?: string;
}
export interface WidgetContract {
  contractVersion: string;
  id: string;
  name: string;
  version: string;
  kind: string;
  capabilities: string[];
  permissions: string[];
  dataProviders?: string[];
  lifecycle: LifecyclePolicy;
  layout: LayoutPolicy;
  service?: ServicePolicy;
}
export interface CapabilityInfo {
  id: string;
  description: string;
  permission: string | null;
  hostImports: string[];
  backendOnly: boolean;
}
export interface ServiceWidgetCatalogEntry {
  id: string;
  name: string;
  description: string;
  category: string;
  requiresApiKey: boolean;
  backend: string;
  status: string;
  contract: WidgetContract;
}
export interface LayoutResult {
  columns: number;
  rows: number;
  gapPx: number;
  cellWidthPx: number;
  cellHeightPx: number;
  fuelConsumed: number;
}
export interface ServiceWidgetData {
  widgetId: string;
  serviceId: string;
  source: string;
  values: Record<string, unknown>;
  missingProviders: string[];
}
export interface ServiceFetchPlan {
  widgetId: string;
  serviceId: string;
  backend: string;
  transport: string;
  endpointHost: string | null;
  credentialRequired: boolean;
  credentialRef: string | null;
  credentialPresent: boolean;
  keySentToFrontend: boolean;
  ready: boolean;
  blockers: string[];
}
