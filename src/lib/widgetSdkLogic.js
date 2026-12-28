/**
 * Pure widget SDK logic for Milestone W: capability vocabulary,
 * service-widget catalog fallback, contract validation mirror,
 * reference layout and the lifecycle state machine. Mirrors
 * crates/scarlix-core/src/widget_sdk.rs; the Rust core is
 * authoritative and re-validates everything in the backend.
 */

export const CAPABILITIES = [
  { id: "render.declarative", permission: null, backendOnly: false },
  { id: "layout.wasm-pure", permission: null, backendOnly: false },
  { id: "data.system-metrics", permission: "system.metrics.read", backendOnly: false },
  { id: "data.weather", permission: "network.http", backendOnly: true },
  { id: "data.docker-containers", permission: "docker.containers.read", backendOnly: true },
  { id: "service.backend-fetch", permission: "network.http", backendOnly: true },
  { id: "settings.read", permission: "filesystem.project.read", backendOnly: false },
];

export const KNOWN_PERMISSIONS = [
  "filesystem.project.read",
  "filesystem.project.write",
  "filesystem.export.write",
  "filesystem.target-config.read",
  "filesystem.target-config.write",
  "system.metrics.read",
  "network.http",
  "docker.containers.read",
  "process.spawn.allowlisted",
  "desktop.target.detect",
  "desktop.target.preview",
];

const PROVIDER_CAPABILITY = (provider) => {
  if (provider.startsWith("weather.")) return "data.weather";
  if (provider.startsWith("docker.")) return "data.docker-containers";
  if (provider === "custom.text") return "settings.read";
  return "data.system-metrics";
};

function contract(slug, name, capabilities, permissions, dataProviders, refreshIntervalMs, service) {
  return {
    contractVersion: "1.0.0",
    id: `org.scarlix.widgets.${slug}`,
    name,
    version: "1.0.0",
    kind: "service",
    capabilities,
    permissions,
    dataProviders,
    lifecycle: {
      activation: "on-visible",
      suspendWhenHidden: true,
      refreshIntervalMs,
      idleTimeoutMs: 300000,
    },
    layout: { mode: "declarative" },
    service,
  };
}

/** Catalog fallback for the browser preview; backend list wins. */
export function serviceCatalog() {
  return [
    {
      id: "weather",
      name: "Weather",
      description:
        "Current temperature and condition from Open-Meteo, fetched by the local backend. No API key; needs your explicit coordinates.",
      category: "service",
      requiresApiKey: false,
      backend: "local",
      status: "needs-location",
      contract: contract(
        "weather",
        "Weather",
        ["render.declarative", "data.weather", "service.backend-fetch"],
        ["network.http"],
        ["weather.temperature", "weather.condition"],
        900000,
        {
          serviceId: "weather",
          backend: "local",
          transport: "https",
          credential: "none",
          endpointHost: "api.open-meteo.com",
        },
      ),
    },
    {
      id: "system",
      name: "System",
      description:
        "CPU, memory and battery from the local machine (/proc + /sys), read by the backend. No network, no key.",
      category: "service",
      requiresApiKey: false,
      backend: "local",
      status: "ready",
      contract: contract(
        "system",
        "System",
        ["render.declarative", "data.system-metrics"],
        ["system.metrics.read"],
        ["cpu.usage", "memory.used", "memory.total", "battery.level", "battery.charging"],
        2000,
        { serviceId: "system", backend: "local", transport: "local-system", credential: "none" },
      ),
    },
    {
      id: "docker",
      name: "Docker",
      description:
        "Running/total containers from the local Docker socket, read-only through the backend. No TCP, no key.",
      category: "service",
      requiresApiKey: false,
      backend: "local",
      status: "needs-docker",
      contract: contract(
        "docker",
        "Docker",
        ["render.declarative", "data.docker-containers"],
        ["docker.containers.read"],
        ["docker.containers.running", "docker.containers.total", "docker.containers.names"],
        10000,
        { serviceId: "docker", backend: "local", transport: "unix-socket", credential: "none" },
      ),
    },
  ];
}

const CONTRACT_KEYS = [
  "contractVersion",
  "id",
  "name",
  "version",
  "kind",
  "capabilities",
  "permissions",
  "dataProviders",
  "lifecycle",
  "layout",
  "service",
];

/**
 * Validate a contract object. Returns a list of "path: message"
 * errors; empty means valid. A bad contract is a hard rejection —
 * callers must not run/fetch anything when errors exist.
 */
export function validateContract(value) {
  const errors = [];
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return ["contract: must be a JSON object"];
  }
  for (const key of Object.keys(value)) {
    if (!CONTRACT_KEYS.includes(key)) {
      errors.push(`contract.${key}: unknown field (an API key value never belongs in a contract)`);
    }
  }
  const capabilities = Array.isArray(value.capabilities) ? value.capabilities : [];
  const permissions = Array.isArray(value.permissions) ? value.permissions : [];
  const providers = Array.isArray(value.dataProviders) ? value.dataProviders : [];
  if (!capabilities.includes("render.declarative")) {
    errors.push("capabilities: render.declarative is required");
  }
  const required = new Set();
  for (const id of capabilities) {
    const known = CAPABILITIES.find((c) => c.id === id);
    if (!known) errors.push(`capabilities: unknown capability ${JSON.stringify(id)}`);
    else if (known.permission) required.add(known.permission);
  }
  for (const permission of permissions) {
    if (!KNOWN_PERMISSIONS.includes(permission)) {
      errors.push(`permissions: unknown permission ${JSON.stringify(permission)}`);
    } else if (!required.has(permission)) {
      errors.push(`permissions: ${JSON.stringify(permission)} is not justified by any capability`);
    }
  }
  for (const permission of required) {
    if (!permissions.includes(permission)) {
      errors.push(`permissions: capability requires ${JSON.stringify(permission)}, not declared`);
    }
  }
  for (const provider of providers) {
    const cap = PROVIDER_CAPABILITY(String(provider));
    if (!capabilities.includes(cap)) {
      errors.push(`dataProviders: provider ${JSON.stringify(provider)} requires capability ${cap}`);
    }
  }
  const lifecycle = value.lifecycle ?? {};
  if (lifecycle.activation === "always") {
    errors.push("lifecycle.activation: always-on widgets are not allowed; a widget runs only while in use");
  } else if (!["on-visible", "on-demand"].includes(lifecycle.activation)) {
    errors.push("lifecycle.activation: use on-visible or on-demand");
  }
  if (lifecycle.suspendWhenHidden !== true) {
    errors.push("lifecycle.suspendWhenHidden: must be true");
  }
  const layout = value.layout ?? {};
  if (layout.mode === "wasm-pure") {
    if (!capabilities.includes("layout.wasm-pure")) {
      errors.push("capabilities: wasm-pure layout requires the layout.wasm-pure capability");
    }
    if (!layout.entrypoint || !String(layout.entrypoint).endsWith(".wasm")) {
      errors.push("layout.entrypoint: required project-relative .wasm path");
    }
  } else if (layout.mode !== "declarative") {
    errors.push("layout.mode: use declarative or wasm-pure");
  }
  if (value.kind === "service") {
    const service = value.service;
    if (!service) {
      errors.push("service: service widgets require a service block");
    } else {
      if (service.backend !== "local") {
        errors.push("service.backend: service data must flow through the local backend, never the frontend");
      }
      if (service.credential === "api-key") {
        if (service.transport !== "https") {
          errors.push("service.credential: api-key is only for https services behind the local backend");
        }
        if (!service.credentialRef) {
          errors.push("service.credentialRef: declare a credential-store reference name (never the key)");
        } else if (/^(sk[-_]|ghp_|github_pat_|akia|xox)/i.test(service.credentialRef)) {
          errors.push("service.credentialRef: looks like an API key value, not a reference name");
        }
      }
      if (service.transport === "https" && !capabilities.includes("service.backend-fetch")) {
        errors.push("capabilities: HTTPS service widgets require service.backend-fetch");
      }
    }
  } else if (value.kind === "declarative") {
    if (value.service) errors.push("service: declarative widgets must not declare a service block");
    for (const cap of ["data.weather", "data.docker-containers", "service.backend-fetch"]) {
      if (capabilities.includes(cap)) {
        errors.push(`capabilities: ${cap} is backend-only and requires kind service`);
      }
    }
  } else {
    errors.push("kind: must be declarative or service");
  }
  return errors;
}

/** Reference layout; must agree with the Rust/WASM implementation. */
export function referenceLayout(widthPx, heightPx, componentCount) {
  const width = Math.trunc(widthPx);
  const height = Math.trunc(heightPx);
  const count = Math.trunc(componentCount);
  if (!(width >= 1 && width <= 16384 && height >= 1 && height <= 16384 && count >= 1 && count <= 256)) {
    return null;
  }
  const columns = Math.min(count, Math.max(1, Math.floor(width / 172)));
  const rows = Math.ceil(count / columns);
  const gapPx = 12;
  const cellWidthPx = Math.floor((width - (columns + 1) * gapPx) / columns);
  const cellHeightPx = Math.floor((height - (rows + 1) * gapPx) / rows);
  if (cellWidthPx < 1 || cellHeightPx < 1) return null;
  return { columns, rows, gapPx, cellWidthPx, cellHeightPx, fuelConsumed: 0 };
}

/** Clone a contract switched to the pure-WASM layout demo. */
export function withWasmLayout(value) {
  const next = JSON.parse(JSON.stringify(value));
  if (!next.capabilities.includes("layout.wasm-pure")) {
    next.capabilities.push("layout.wasm-pure");
  }
  next.layout = { mode: "wasm-pure", entrypoint: "layout.wasm", fuel: 100000 };
  return next;
}

/**
 * Lifecycle tick mirror. State is a plain object the caller keeps;
 * returns { state, decision }. Hidden/not-in-use never refreshes.
 */
export function lifecycleTick(state, policy, nowMs, visible, inUse) {
  const next = { ...state };
  if (policy.activation === "always" || policy.suspendWhenHidden !== true) {
    next.state = "dormant";
    return { state: next, decision: { state: "dormant", shouldRun: false, shouldRefresh: false, reason: "invalid-policy" } };
  }
  if (visible && inUse) {
    const was = next.state;
    next.state = "active";
    next.lastVisibleMs = nowMs;
    const due =
      next.lastRefreshMs == null || nowMs - next.lastRefreshMs >= policy.refreshIntervalMs;
    if (due) {
      next.lastRefreshMs = nowMs;
      next.refreshCount = (next.refreshCount ?? 0) + 1;
    }
    return {
      state: next,
      decision: {
        state: "active",
        shouldRun: true,
        shouldRefresh: due,
        reason: was === "active" ? "visible" : "activated",
      },
    };
  }
  if (next.state === "active") next.state = "suspended";
  const idleFor = next.lastVisibleMs == null ? Infinity : nowMs - next.lastVisibleMs;
  if (next.state === "suspended" && idleFor >= policy.idleTimeoutMs) {
    next.state = "dormant";
    next.lastRefreshMs = null;
  }
  return {
    state: next,
    decision: {
      state: next.state,
      shouldRun: false,
      shouldRefresh: false,
      reason: visible ? "not-in-use" : "hidden",
    },
  };
}

export function initialLifecycleState() {
  return { state: "dormant", lastRefreshMs: null, lastVisibleMs: null, refreshCount: 0 };
}
