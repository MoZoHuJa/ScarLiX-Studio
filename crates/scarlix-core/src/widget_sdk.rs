//! Widget SDK contracts and service-widget catalog (Milestone W).
//!
//! A widget *contract* sits above the declarative descriptor
//! (`widget.rs`) and the WASM sandbox (`wasm_sandbox.rs`): it declares
//! the widget's capabilities and permissions up front, and the host
//! enforces exactly that declaration — nothing more.
//!
//! Rules that are hard rejections, never warnings:
//!
//! - unknown capability, unknown permission, unknown data provider;
//! - a capability whose required permission is not declared, or a
//!   declared permission no capability justifies (least privilege:
//!   the two sets must match exactly);
//! - a data provider whose capability/permission is not declared;
//! - a lifecycle that runs when the widget is not in use
//!   (`activation: "always"` or `suspendWhenHidden: false`);
//! - a service widget whose data path is not the local backend
//!   (`backend: "frontend"`), an API key value anywhere in the
//!   contract (only a credential *reference* name is allowed), a
//!   non-HTTPS endpoint, or an endpoint host that is an IP literal
//!   or `localhost`;
//! - a WASM layout module importing anything but `scarlix.log`
//!   (layout is a pure function), or returning a non-deterministic
//!   or out-of-range layout.
//!
//! Service widgets (weather, system, Docker first) fetch through the
//! local backend: the frontend only ever receives values, never an
//! API key and never a direct network/socket handle.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ai_credentials::{validate_account, CredentialStore};
use crate::live_data::{LiveSystemData, WeatherReading};
use crate::permissions::is_known_permission;
use crate::storage::ProjectError;
use crate::validate::{
    is_reverse_id, is_safe_relative_path, is_semver, is_supported_sudp_version, scan_secrets,
    ValidationError,
};
use crate::wasm_sandbox::{WasmLimits, MAX_FUEL, MAX_MEMORY_BYTES, MAX_MODULE_BYTES};
use crate::widget::{WidgetDescriptor, DATA_PROVIDERS};

pub const WIDGET_CONTRACT_VERSION: &str = "1.0.0";
pub const LAYOUT_EXPORT: &str = "scarlix_layout";
/// Layout modules get a tighter fuel cap than general plugins: layout
/// is arithmetic over a handful of integers, not a program.
pub const MAX_LAYOUT_FUEL: u64 = 5_000_000;
pub const DEFAULT_LAYOUT_FUEL: u64 = 1_000_000;
pub const DOCKER_SOCKET_PATH: &str = "/var/run/docker.sock";
const MAX_DOCKER_RESPONSE_BYTES: usize = 1024 * 1024;

/// Capability vocabulary: (id, description, required permission,
/// host imports the capability may use in the sandbox, backend-only).
/// A backend-only capability never becomes a WASM import; the local
/// backend performs the work and hands the widget plain values.
/// (id, description, required permission, host imports, backend-only)
type CapabilityDef = (
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static [&'static str],
    bool,
);

const CAPABILITIES: &[CapabilityDef] = &[
    (
        "render.declarative",
        "Render declarative descriptor components",
        None,
        &[],
        false,
    ),
    (
        "layout.wasm-pure",
        "Compute layout in a pure WASM function (no data imports)",
        None,
        &["scarlix.log"],
        false,
    ),
    (
        "data.system-metrics",
        "Read system metrics (CPU, memory, GPU, network, battery, clock, media)",
        Some("system.metrics.read"),
        &["scarlix.log", "scarlix.metrics_cpu_permille"],
        false,
    ),
    (
        "data.weather",
        "Read weather values fetched by the local backend",
        Some("network.http"),
        &[],
        true,
    ),
    (
        "data.docker-containers",
        "Read Docker container state via the local backend (read-only socket)",
        Some("docker.containers.read"),
        &[],
        true,
    ),
    (
        "service.backend-fetch",
        "Backend performs HTTPS requests for this widget; API keys stay in the backend",
        Some("network.http"),
        &[],
        true,
    ),
    (
        "settings.read",
        "Read the widget's own settings/custom text from the project",
        Some("filesystem.project.read"),
        &[],
        false,
    ),
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityInfo {
    pub id: String,
    pub description: String,
    pub permission: Option<String>,
    pub host_imports: Vec<String>,
    pub backend_only: bool,
}

pub fn widget_capabilities() -> Vec<CapabilityInfo> {
    CAPABILITIES
        .iter()
        .map(
            |(id, description, permission, imports, backend_only)| CapabilityInfo {
                id: id.to_string(),
                description: description.to_string(),
                permission: permission.map(str::to_string),
                host_imports: imports.iter().map(|i| i.to_string()).collect(),
                backend_only: *backend_only,
            },
        )
        .collect()
}

fn capability(id: &str) -> Option<&'static CapabilityDef> {
    CAPABILITIES.iter().find(|(known, ..)| *known == id)
}

/// Which capability a data provider needs, by provider family.
fn provider_capability(provider: &str) -> Option<&'static str> {
    if provider.starts_with("weather.") {
        Some("data.weather")
    } else if provider.starts_with("docker.") {
        Some("data.docker-containers")
    } else if provider == "custom.text" {
        Some("settings.read")
    } else if DATA_PROVIDERS.iter().any(|(id, ..)| *id == provider) {
        Some("data.system-metrics")
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LifecyclePolicy {
    /// `on-visible` or `on-demand`. `always` is rejected: a widget
    /// runs only while it is in use.
    pub activation: String,
    /// Must be `true`; `false` is rejected.
    pub suspend_when_hidden: bool,
    pub refresh_interval_ms: u64,
    /// Hidden longer than this: suspended -> dormant (state dropped).
    pub idle_timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LayoutPolicy {
    /// `declarative` (host layout) or `wasm-pure` (pure WASM fn).
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entrypoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuel: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_bytes: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServicePolicy {
    /// `weather`, `system` or `docker` (catalog grows by addition).
    pub service_id: String,
    /// Must be `local`: data flows through the local backend, never
    /// from the frontend.
    pub backend: String,
    /// `https`, `unix-socket` (Docker) or `local-system` (metrics).
    pub transport: String,
    /// `none` or `api-key`. The key itself is never in the contract.
    pub credential: String,
    /// Credential-store account name only, e.g. `weather-api-key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_ref: Option<String>,
    /// Bare HTTPS host (no scheme/port/path), required for `https`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint_host: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WidgetContract {
    pub contract_version: String,
    pub id: String,
    pub name: String,
    pub version: String,
    /// `declarative` or `service`.
    pub kind: String,
    pub capabilities: Vec<String>,
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_providers: Vec<String>,
    pub lifecycle: LifecyclePolicy,
    pub layout: LayoutPolicy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<ServicePolicy>,
}

fn err(path: &str, message: impl Into<String>) -> ValidationError {
    ValidationError::new(path, message)
}

fn check_unique(values: &[String], path: &str, errors: &mut Vec<ValidationError>) {
    let mut seen: Vec<&str> = Vec::new();
    for value in values {
        if seen.contains(&value.as_str()) {
            errors.push(err(path, format!("duplicate entry {value:?}")));
        }
        seen.push(value);
    }
}

fn is_valid_endpoint_host(host: &str) -> bool {
    if host.len() > 253 || !host.contains('.') {
        return false;
    }
    if host == "localhost" || host.parse::<std::net::IpAddr>().is_ok() {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

impl WidgetContract {
    pub fn from_json(text: &str) -> Result<Self, ValidationError> {
        // deny_unknown_fields makes an `apiKey` (or any undeclared)
        // field a hard parse rejection, before validation even runs.
        serde_json::from_str(text)
            .map_err(|e| ValidationError::new("contract", format!("invalid contract JSON ({e})")))
    }

    pub fn has_capability(&self, id: &str) -> bool {
        self.capabilities.iter().any(|c| c == id)
    }

    /// Host imports this contract may link in the sandbox, derived
    /// from its capabilities. Backend-only capabilities add none.
    pub fn allowed_host_imports(&self) -> Vec<String> {
        let mut imports: Vec<String> = Vec::new();
        for id in &self.capabilities {
            if let Some((.., allowed, _)) = capability(id) {
                for import in *allowed {
                    if !imports.iter().any(|i| i == import) {
                        imports.push(import.to_string());
                    }
                }
            }
        }
        imports.sort();
        imports
    }

    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if !is_supported_sudp_version(&self.contract_version) {
            errors.push(err(
                "contractVersion",
                format!(
                    "unsupported widget contract version {:?} (major 1 required)",
                    self.contract_version
                ),
            ));
        }
        if !is_reverse_id(&self.id) {
            errors.push(err(
                "id",
                format!("invalid reverse-domain id {:?}", self.id),
            ));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 80 {
            errors.push(err("name", "required, at most 80 characters"));
        }
        if !is_semver(&self.version) {
            errors.push(err("version", format!("invalid semver {:?}", self.version)));
        }
        if !["declarative", "service"].contains(&self.kind.as_str()) {
            errors.push(err("kind", "must be declarative or service"));
        }

        // Capabilities and permissions must justify each other exactly.
        check_unique(&self.capabilities, "capabilities", &mut errors);
        check_unique(&self.permissions, "permissions", &mut errors);
        check_unique(&self.data_providers, "dataProviders", &mut errors);
        if !self.has_capability("render.declarative") {
            errors.push(err(
                "capabilities",
                "render.declarative is required: every widget renders declaratively",
            ));
        }
        let mut required_permissions: Vec<String> = Vec::new();
        for id in &self.capabilities {
            match capability(id) {
                None => errors.push(err(
                    "capabilities",
                    format!(
                        "unknown capability {id:?}; only declared SDK capabilities are allowed"
                    ),
                )),
                Some((.., permission, _, _)) => {
                    if let Some(permission) = permission {
                        if !required_permissions.iter().any(|p| p == permission) {
                            required_permissions.push(permission.to_string());
                        }
                    }
                }
            }
        }
        for permission in &self.permissions {
            if !is_known_permission(permission) {
                errors.push(err(
                    "permissions",
                    format!("unknown permission {permission:?}"),
                ));
            } else if !required_permissions.contains(permission) {
                errors.push(err(
                    "permissions",
                    format!(
                        "permission {permission:?} is not justified by any declared capability"
                    ),
                ));
            }
        }
        for permission in &required_permissions {
            if !self.permissions.contains(permission) {
                errors.push(err(
                    "permissions",
                    format!("capability requires permission {permission:?}, which is not declared"),
                ));
            }
        }

        // Data providers: allowlisted, capability + permission declared.
        for provider in &self.data_providers {
            match DATA_PROVIDERS.iter().find(|(id, ..)| id == provider) {
                None => errors.push(err(
                    "dataProviders",
                    format!("unknown data provider {provider:?}; only allowlisted providers are allowed"),
                )),
                Some((_, _, _, permission)) => {
                    if !self.permissions.iter().any(|p| p == permission) {
                        errors.push(err(
                            "dataProviders",
                            format!("provider {provider:?} requires permission {permission:?}"),
                        ));
                    }
                    if let Some(cap) = provider_capability(provider) {
                        if !self.has_capability(cap) {
                            errors.push(err(
                                "dataProviders",
                                format!("provider {provider:?} requires capability {cap:?}"),
                            ));
                        }
                    }
                }
            }
        }

        // Lifecycle: runs only while in use.
        let lifecycle = &self.lifecycle;
        match lifecycle.activation.as_str() {
            "on-visible" | "on-demand" => {}
            "always" => errors.push(err(
                "lifecycle.activation",
                "always-on widgets are not allowed: a widget runs only while it is in use",
            )),
            other => errors.push(err(
                "lifecycle.activation",
                format!("unknown activation {other:?}; use on-visible or on-demand"),
            )),
        }
        if !lifecycle.suspend_when_hidden {
            errors.push(err(
                "lifecycle.suspendWhenHidden",
                "must be true: a hidden widget must suspend",
            ));
        }
        if !(100..=3_600_000).contains(&lifecycle.refresh_interval_ms) {
            errors.push(err(
                "lifecycle.refreshIntervalMs",
                "must be between 100 and 3600000 ms",
            ));
        }
        if !(1_000..=86_400_000).contains(&lifecycle.idle_timeout_ms) {
            errors.push(err(
                "lifecycle.idleTimeoutMs",
                "must be between 1000 and 86400000 ms",
            ));
        }

        // Layout: declarative host layout, or a pure WASM function.
        let layout = &self.layout;
        match layout.mode.as_str() {
            "declarative" => {
                if self.has_capability("layout.wasm-pure") {
                    errors.push(err(
                        "layout.mode",
                        "layout.wasm-pure capability declared but layout mode is declarative",
                    ));
                }
                if layout.entrypoint.is_some()
                    || layout.fuel.is_some()
                    || layout.memory_bytes.is_some()
                {
                    errors.push(err(
                        "layout",
                        "declarative layout must not declare entrypoint/fuel/memoryBytes",
                    ));
                }
            }
            "wasm-pure" => {
                if !self.has_capability("layout.wasm-pure") {
                    errors.push(err(
                        "capabilities",
                        "wasm-pure layout requires the layout.wasm-pure capability",
                    ));
                }
                match &layout.entrypoint {
                    None => errors.push(err("layout.entrypoint", "required for wasm-pure layout")),
                    Some(path) => {
                        if !is_safe_relative_path(path) || !path.ends_with(".wasm") {
                            errors.push(err(
                                "layout.entrypoint",
                                "must be a project-relative .wasm path without traversal",
                            ));
                        }
                    }
                }
                if let Some(fuel) = layout.fuel {
                    if fuel == 0 || fuel > MAX_LAYOUT_FUEL {
                        errors.push(err(
                            "layout.fuel",
                            format!("must be in 1..={MAX_LAYOUT_FUEL}"),
                        ));
                    }
                }
                if let Some(memory) = layout.memory_bytes {
                    if memory == 0 || memory > MAX_MEMORY_BYTES {
                        errors.push(err(
                            "layout.memoryBytes",
                            format!("must be in 1..={MAX_MEMORY_BYTES}"),
                        ));
                    }
                }
            }
            other => errors.push(err(
                "layout.mode",
                format!("unknown layout mode {other:?}; use declarative or wasm-pure"),
            )),
        }

        // Service block: local backend only, key by reference only.
        match (&self.kind[..], &self.service) {
            ("service", None) => {
                errors.push(err("service", "service widgets require a service block"))
            }
            ("declarative", Some(_)) => errors.push(err(
                "service",
                "declarative widgets must not declare a service block",
            )),
            (_, Some(service)) => self.validate_service(service, &mut errors),
            _ => {}
        }
        if self.kind == "declarative" {
            for cap in [
                "data.weather",
                "data.docker-containers",
                "service.backend-fetch",
            ] {
                if self.has_capability(cap) {
                    errors.push(err(
                        "capabilities",
                        format!("capability {cap:?} is backend-only and requires kind service"),
                    ));
                }
            }
        }

        if let Ok(mut raw) = serde_json::to_value(self) {
            // `service.credential`/`credentialRef` are declared
            // metadata (kind + reference name), validated above; the
            // secret scan covers everything else so a key value
            // cannot hide in another field.
            if let Some(service) = raw.get_mut("service").and_then(|s| s.as_object_mut()) {
                service.remove("credential");
                service.remove("credentialRef");
            }
            scan_secrets(&raw, "contract", &mut errors);
        }
        errors
    }

    fn validate_service(&self, service: &ServicePolicy, errors: &mut Vec<ValidationError>) {
        if service.backend != "local" {
            errors.push(err(
                "service.backend",
                "service data must flow through the local backend, never the frontend",
            ));
        }
        let expected: Option<(&str, &str, &str)> = match service.service_id.as_str() {
            // (transport, capability, provider prefix)
            "weather" => Some(("https", "data.weather", "weather.")),
            "system" => Some(("local-system", "data.system-metrics", "")),
            "docker" => Some(("unix-socket", "data.docker-containers", "docker.")),
            _ => None,
        };
        let Some((transport, cap, prefix)) = expected else {
            errors.push(err(
                "service.serviceId",
                format!(
                    "unknown service {:?}; catalog services: weather, system, docker",
                    service.service_id
                ),
            ));
            return;
        };
        if service.transport != transport {
            errors.push(err(
                "service.transport",
                format!(
                    "service {:?} uses transport {transport:?}, not {:?}",
                    service.service_id, service.transport
                ),
            ));
        }
        if !self.has_capability(cap) {
            errors.push(err(
                "capabilities",
                format!(
                    "service {:?} requires capability {cap:?}",
                    service.service_id
                ),
            ));
        }
        for provider in &self.data_providers {
            let belongs = if service.service_id == "system" {
                provider_capability(provider) == Some("data.system-metrics")
            } else {
                provider.starts_with(prefix)
            };
            if !belongs {
                errors.push(err(
                    "dataProviders",
                    format!(
                        "provider {provider:?} does not belong to service {:?}",
                        service.service_id
                    ),
                ));
            }
        }
        match service.transport.as_str() {
            "https" => {
                if !self.has_capability("service.backend-fetch") {
                    errors.push(err(
                        "capabilities",
                        "HTTPS service widgets require the service.backend-fetch capability",
                    ));
                }
                match &service.endpoint_host {
                    None => errors.push(err("service.endpointHost", "required for https transport")),
                    Some(host) if !is_valid_endpoint_host(host) => errors.push(err(
                        "service.endpointHost",
                        "must be a bare public hostname (no scheme, port, path, IP literal or localhost)",
                    )),
                    Some(_) => {}
                }
            }
            _ => {
                if service.endpoint_host.is_some() {
                    errors.push(err(
                        "service.endpointHost",
                        "only https services declare an endpoint host",
                    ));
                }
                if self.has_capability("service.backend-fetch") {
                    errors.push(err(
                        "capabilities",
                        "service.backend-fetch is only for https services",
                    ));
                }
            }
        }
        match service.credential.as_str() {
            "none" => {
                if service.credential_ref.is_some() {
                    errors.push(err(
                        "service.credentialRef",
                        "credential none must not declare a credential reference",
                    ));
                }
            }
            "api-key" => {
                if service.transport != "https" {
                    errors.push(err(
                        "service.credential",
                        "api-key credentials are only for https services behind the local backend",
                    ));
                }
                match &service.credential_ref {
                    None => errors.push(err(
                        "service.credentialRef",
                        "api-key widgets declare a credential-store reference name (never the key)",
                    )),
                    Some(reference) => {
                        let looks_like_key = ["sk-", "sk_", "ghp_", "github_pat_", "akia", "xox"]
                            .iter()
                            .any(|prefix| reference.to_ascii_lowercase().starts_with(prefix));
                        if looks_like_key {
                            errors.push(err(
                                "service.credentialRef",
                                "looks like an API key value; declare a credential-store reference name, never the key",
                            ));
                        } else if validate_account(reference).is_err() {
                            errors.push(err(
                                "service.credentialRef",
                                "must be a credential-store account name (1-64 chars of [A-Za-z0-9._-]), not a key value",
                            ));
                        }
                    }
                }
            }
            other => errors.push(err(
                "service.credential",
                format!("unknown credential kind {other:?}; use none or api-key"),
            )),
        }
    }

    /// Hard gate used before any execution/fetch: a bad contract is
    /// refused outright, with every issue listed.
    pub fn ensure_valid(&self) -> Result<(), ProjectError> {
        let issues = self.validate();
        if issues.is_empty() {
            Ok(())
        } else {
            Err(ProjectError {
                code: "WIDGET_CONTRACT_INVALID",
                message: format!(
                    "widget contract {:?} rejected ({} issue(s))",
                    self.id,
                    issues.len()
                ),
                issues,
            })
        }
    }
}

/// Cross-check a contract against its declarative descriptor: same
/// widget, and the descriptor must not use providers/permissions the
/// contract did not declare.
pub fn validate_contract_against_descriptor(
    contract: &WidgetContract,
    descriptor: &WidgetDescriptor,
) -> Vec<ValidationError> {
    let mut errors = contract.validate();
    errors.extend(descriptor.validate());
    if contract.id != descriptor.id {
        errors.push(err(
            "id",
            format!(
                "contract id {:?} does not match descriptor id {:?}",
                contract.id, descriptor.id
            ),
        ));
    }
    for source in &descriptor.data {
        if !contract.data_providers.contains(&source.id) {
            errors.push(err(
                "dataProviders",
                format!(
                    "descriptor uses provider {:?} the contract did not declare",
                    source.id
                ),
            ));
        }
    }
    for permission in descriptor.required_permissions() {
        if !contract.permissions.contains(&permission) {
            errors.push(err(
                "permissions",
                format!(
                    "descriptor requires permission {permission:?} the contract did not declare"
                ),
            ));
        }
    }
    errors
}

// --- Service widget catalog (weather, system, Docker first) ---

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceWidgetCatalogEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub requires_api_key: bool,
    /// Always `local`; stated so the UI can show the data path.
    pub backend: String,
    /// `ready`, `needs-location` or `needs-docker`: what the user
    /// still has to provide before first data. Never faked ready.
    pub status: String,
    pub contract: WidgetContract,
}

fn catalog_contract(
    slug: &str,
    name: &str,
    capabilities: &[&str],
    permissions: &[&str],
    providers: &[&str],
    refresh_ms: u64,
    service: ServicePolicy,
) -> WidgetContract {
    WidgetContract {
        contract_version: WIDGET_CONTRACT_VERSION.into(),
        id: format!("org.scarlix.widgets.{slug}"),
        name: name.into(),
        version: "1.0.0".into(),
        kind: "service".into(),
        capabilities: capabilities.iter().map(|c| c.to_string()).collect(),
        permissions: permissions.iter().map(|p| p.to_string()).collect(),
        data_providers: providers.iter().map(|p| p.to_string()).collect(),
        lifecycle: LifecyclePolicy {
            activation: "on-visible".into(),
            suspend_when_hidden: true,
            refresh_interval_ms: refresh_ms,
            idle_timeout_ms: 300_000,
        },
        layout: LayoutPolicy {
            mode: "declarative".into(),
            entrypoint: None,
            fuel: None,
            memory_bytes: None,
        },
        service: Some(service),
    }
}

/// Built-in service widgets. Every catalog contract validates clean
/// (tested); adding a service means adding an entry here plus its
/// backend fetcher, not loosening validation.
pub fn service_widget_catalog() -> Vec<ServiceWidgetCatalogEntry> {
    vec![
        ServiceWidgetCatalogEntry {
            id: "weather".into(),
            name: "Weather".into(),
            description:
                "Current temperature and condition from Open-Meteo, fetched by the local backend. No API key; needs your explicit coordinates."
                    .into(),
            category: "service".into(),
            requires_api_key: false,
            backend: "local".into(),
            status: "needs-location".into(),
            contract: catalog_contract(
                "weather",
                "Weather",
                &["render.declarative", "data.weather", "service.backend-fetch"],
                &["network.http"],
                &["weather.temperature", "weather.condition"],
                900_000,
                ServicePolicy {
                    service_id: "weather".into(),
                    backend: "local".into(),
                    transport: "https".into(),
                    credential: "none".into(),
                    credential_ref: None,
                    endpoint_host: Some("api.open-meteo.com".into()),
                },
            ),
        },
        ServiceWidgetCatalogEntry {
            id: "system".into(),
            name: "System".into(),
            description:
                "CPU, memory and battery from the local machine (/proc + /sys), read by the backend. No network, no key."
                    .into(),
            category: "service".into(),
            requires_api_key: false,
            backend: "local".into(),
            status: "ready".into(),
            contract: catalog_contract(
                "system",
                "System",
                &["render.declarative", "data.system-metrics"],
                &["system.metrics.read"],
                &["cpu.usage", "memory.used", "memory.total", "battery.level", "battery.charging"],
                2_000,
                ServicePolicy {
                    service_id: "system".into(),
                    backend: "local".into(),
                    transport: "local-system".into(),
                    credential: "none".into(),
                    credential_ref: None,
                    endpoint_host: None,
                },
            ),
        },
        ServiceWidgetCatalogEntry {
            id: "docker".into(),
            name: "Docker".into(),
            description:
                "Running/total containers from the local Docker socket, read-only through the backend. No TCP, no key."
                    .into(),
            category: "service".into(),
            requires_api_key: false,
            backend: "local".into(),
            status: "needs-docker".into(),
            contract: catalog_contract(
                "docker",
                "Docker",
                &["render.declarative", "data.docker-containers"],
                &["docker.containers.read"],
                &["docker.containers.running", "docker.containers.total", "docker.containers.names"],
                10_000,
                ServicePolicy {
                    service_id: "docker".into(),
                    backend: "local".into(),
                    transport: "unix-socket".into(),
                    credential: "none".into(),
                    credential_ref: None,
                    endpoint_host: None,
                },
            ),
        },
    ]
}

pub fn catalog_entry(id: &str) -> Option<ServiceWidgetCatalogEntry> {
    service_widget_catalog().into_iter().find(|e| e.id == id)
}

// --- Lifecycle: runs only while in use ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LifecycleState {
    Dormant,
    Active,
    Suspended,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LifecycleDecision {
    pub state: LifecycleState,
    pub should_run: bool,
    pub should_refresh: bool,
    pub reason: String,
}

/// Pure lifecycle state machine; the caller injects time and
/// visibility, so "hidden widgets do no work" is testable without a
/// compositor. Refresh is only ever decided while visible + in use.
#[derive(Debug, Clone, PartialEq)]
pub struct WidgetLifecycle {
    pub state: LifecycleState,
    last_refresh_ms: Option<u64>,
    last_visible_ms: Option<u64>,
    pub refresh_count: u64,
}

impl Default for WidgetLifecycle {
    fn default() -> Self {
        Self::new()
    }
}

impl WidgetLifecycle {
    pub fn new() -> Self {
        Self {
            state: LifecycleState::Dormant,
            last_refresh_ms: None,
            last_visible_ms: None,
            refresh_count: 0,
        }
    }

    pub fn stop(&mut self) {
        self.state = LifecycleState::Dormant;
        self.last_refresh_ms = None;
        self.last_visible_ms = None;
    }

    pub fn tick(
        &mut self,
        policy: &LifecyclePolicy,
        now_ms: u64,
        visible: bool,
        in_use: bool,
    ) -> LifecycleDecision {
        if policy.activation == "always" || !policy.suspend_when_hidden {
            // Defence in depth: even if an invalid policy reaches the
            // runtime, it does not get to run.
            self.state = LifecycleState::Dormant;
            return LifecycleDecision {
                state: self.state,
                should_run: false,
                should_refresh: false,
                reason: "invalid-policy".into(),
            };
        }
        if visible && in_use {
            self.last_visible_ms = Some(now_ms);
            let was = self.state;
            self.state = LifecycleState::Active;
            let due = match self.last_refresh_ms {
                None => true,
                Some(last) => now_ms.saturating_sub(last) >= policy.refresh_interval_ms,
            };
            if due {
                self.last_refresh_ms = Some(now_ms);
                self.refresh_count += 1;
            }
            LifecycleDecision {
                state: self.state,
                should_run: true,
                should_refresh: due,
                reason: if was == LifecycleState::Active {
                    "visible".into()
                } else {
                    "activated".into()
                },
            }
        } else {
            if self.state == LifecycleState::Active {
                self.state = LifecycleState::Suspended;
            }
            let idle_for = self
                .last_visible_ms
                .map(|last| now_ms.saturating_sub(last))
                .unwrap_or(u64::MAX);
            if self.state == LifecycleState::Suspended && idle_for >= policy.idle_timeout_ms {
                self.state = LifecycleState::Dormant;
                self.last_refresh_ms = None;
            }
            LifecycleDecision {
                state: self.state,
                should_run: false,
                should_refresh: false,
                reason: if visible {
                    "not-in-use".into()
                } else {
                    "hidden".into()
                },
            }
        }
    }
}

// --- Layout as a pure WASM function ---

/// Reference layout module: pure arithmetic, no imports at all.
/// `scarlix_layout(width, height, count) -> packed` where packed is
/// columns | rows<<8 | gapPx<<16. Mirrors [`reference_layout`].
pub const REFERENCE_LAYOUT_WAT: &str = r#"
(module
  (func (export "scarlix_layout") (param $w i32) (param $h i32) (param $n i32) (result i32)
    (local $cols i32) (local $rows i32)
    ;; cols = clamp(w / 172, 1, n)
    (local.set $cols (i32.div_u (local.get $w) (i32.const 172)))
    (if (i32.lt_u (local.get $cols) (i32.const 1))
      (then (local.set $cols (i32.const 1))))
    (if (i32.gt_u (local.get $cols) (local.get $n))
      (then (local.set $cols (local.get $n))))
    ;; rows = ceil(n / cols)
    (local.set $rows
      (i32.div_u
        (i32.add (local.get $n) (i32.sub (local.get $cols) (i32.const 1)))
        (local.get $cols)))
    (i32.or
      (local.get $cols)
      (i32.or
        (i32.shl (local.get $rows) (i32.const 8))
        (i32.shl (i32.const 12) (i32.const 16))))))
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutInput {
    pub width_px: i32,
    pub height_px: i32,
    pub component_count: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutResult {
    pub columns: i32,
    pub rows: i32,
    pub gap_px: i32,
    pub cell_width_px: i32,
    pub cell_height_px: i32,
    pub fuel_consumed: u64,
}

fn validate_layout_input(input: LayoutInput) -> Result<(), ProjectError> {
    if !(1..=16_384).contains(&input.width_px)
        || !(1..=16_384).contains(&input.height_px)
        || !(1..=256).contains(&input.component_count)
    {
        return Err(ProjectError::new(
            "WIDGET_LAYOUT_INPUT_INVALID",
            "width/height must be 1..=16384 px and componentCount 1..=256",
        ));
    }
    Ok(())
}

fn finish_layout(
    input: LayoutInput,
    columns: i32,
    rows: i32,
    gap_px: i32,
    fuel_consumed: u64,
) -> Result<LayoutResult, ProjectError> {
    let invalid = |why: &str| {
        ProjectError::new(
            "WIDGET_LAYOUT_RESULT_INVALID",
            format!("layout function returned an invalid layout: {why}"),
        )
    };
    if !(1..=input.component_count).contains(&columns) {
        return Err(invalid("columns out of range"));
    }
    if !(1..=input.component_count).contains(&rows) || columns * rows < input.component_count {
        return Err(invalid("rows do not hold every component"));
    }
    if !(0..=64).contains(&gap_px) {
        return Err(invalid("gap out of range"));
    }
    let cell_width_px = (input.width_px - (columns + 1) * gap_px) / columns;
    let cell_height_px = (input.height_px - (rows + 1) * gap_px) / rows;
    if cell_width_px < 1 || cell_height_px < 1 {
        return Err(invalid("cells do not fit the surface"));
    }
    Ok(LayoutResult {
        columns,
        rows,
        gap_px,
        cell_width_px,
        cell_height_px,
        fuel_consumed,
    })
}

/// Host reference implementation of the reference layout algorithm;
/// the WASM module and the JS mirror must agree with it (tested).
pub fn reference_layout(input: LayoutInput) -> Result<LayoutResult, ProjectError> {
    validate_layout_input(input)?;
    let columns = (input.width_px / 172).clamp(1, input.component_count);
    let rows = (input.component_count + columns - 1) / columns;
    finish_layout(input, columns, rows, 12, 0)
}

/// Run a widget's layout module as a pure function over the existing
/// sandbox limits. Only `scarlix.log` may be imported; any data,
/// filesystem or network import is a hard rejection. The function is
/// called twice and must return the identical packed layout —
/// stateful/non-deterministic layout is rejected, not rendered.
pub fn run_wasm_layout(
    contract: &WidgetContract,
    module_bytes: &[u8],
    input: LayoutInput,
) -> Result<LayoutResult, ProjectError> {
    contract.ensure_valid()?;
    if contract.layout.mode != "wasm-pure" {
        return Err(ProjectError::new(
            "WIDGET_LAYOUT_NOT_WASM",
            "contract layout mode is not wasm-pure",
        ));
    }
    validate_layout_input(input)?;
    if module_bytes.is_empty() || module_bytes.len() > MAX_MODULE_BYTES {
        return Err(ProjectError::new(
            "WASM_MODULE_INVALID",
            format!("module must be 1..={MAX_MODULE_BYTES} bytes"),
        ));
    }
    let limits = WasmLimits {
        fuel: contract.layout.fuel.unwrap_or(DEFAULT_LAYOUT_FUEL),
        memory_bytes: contract
            .layout
            .memory_bytes
            .unwrap_or(crate::wasm_sandbox::DEFAULT_MEMORY_BYTES),
        ..Default::default()
    }
    .validated()?;
    if limits.fuel > MAX_LAYOUT_FUEL || limits.fuel > MAX_FUEL {
        return Err(ProjectError::new(
            "WIDGET_LAYOUT_LIMITS_INVALID",
            format!("layout fuel must be in 1..={MAX_LAYOUT_FUEL}"),
        ));
    }
    let mut config = wasmi::Config::default();
    config.consume_fuel(true);
    config.wasm_multi_memory(false);
    config.wasm_memory64(false);
    let engine = wasmi::Engine::new(&config);
    let module = wasmi::Module::new(&engine, module_bytes).map_err(|e| {
        ProjectError::new("WASM_RUN_FAILED", format!("parsing/validating module: {e}"))
    })?;
    for import in module.imports() {
        let name = format!("{}.{}", import.module(), import.name());
        if name != "scarlix.log" {
            return Err(ProjectError::new(
                "WIDGET_LAYOUT_IMPORT_DENIED",
                format!(
                    "layout is a pure function: import {name:?} is denied \
                     (only scarlix.log may be imported)"
                ),
            ));
        }
    }
    struct LayoutHost {
        limits: wasmi::StoreLimits,
    }
    let store_limits = wasmi::StoreLimitsBuilder::new()
        .memory_size(limits.memory_bytes)
        .table_elements(limits.table_elements)
        .instances(limits.instances)
        .memories(limits.memories)
        .tables(limits.tables)
        .trap_on_grow_failure(true)
        .build();
    let mut store = wasmi::Store::new(
        &engine,
        LayoutHost {
            limits: store_limits,
        },
    );
    store.limiter(|state: &mut LayoutHost| &mut state.limits);
    store
        .set_fuel(limits.fuel)
        .map_err(|e| ProjectError::new("WASM_RUN_FAILED", format!("setting fuel: {e}")))?;
    let mut linker = <wasmi::Linker<LayoutHost>>::new(&engine);
    linker
        .func_wrap(
            "scarlix",
            "log",
            |_: wasmi::Caller<'_, LayoutHost>, _: i32| {},
        )
        .map_err(|e| ProjectError::new("WASM_RUN_FAILED", format!("linking log: {e}")))?;
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| ProjectError::new("WASM_RUN_FAILED", format!("instantiating layout: {e}")))?;
    let layout = instance
        .get_typed_func::<(i32, i32, i32), i32>(&store, LAYOUT_EXPORT)
        .map_err(|e| {
            ProjectError::new(
                "WASM_RUN_FAILED",
                format!("layout module must export {LAYOUT_EXPORT}(i32,i32,i32) -> i32: {e}"),
            )
        })?;
    let args = (input.width_px, input.height_px, input.component_count);
    let first = layout
        .call(&mut store, args)
        .map_err(|e| ProjectError::new("WASM_RUN_FAILED", format!("running layout: {e}")))?;
    let second = layout
        .call(&mut store, args)
        .map_err(|e| ProjectError::new("WASM_RUN_FAILED", format!("running layout: {e}")))?;
    if first != second {
        return Err(ProjectError::new(
            "WIDGET_LAYOUT_NONDETERMINISTIC",
            "layout function returned different results for identical input; \
             layout must be a pure function",
        ));
    }
    let fuel_consumed = limits.fuel.saturating_sub(store.get_fuel().unwrap_or(0));
    finish_layout(
        input,
        first & 0xff,
        (first >> 8) & 0xff,
        (first >> 16) & 0xff,
        fuel_consumed,
    )
}

// --- Backend service data: values only, keys never leave ---

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceWidgetData {
    pub widget_id: String,
    pub service_id: String,
    /// Where the values came from, e.g. `local-system`, `open-meteo`,
    /// `docker-socket`. Shown in the UI; never a credential.
    pub source: String,
    pub values: BTreeMap<String, serde_json::Value>,
    /// Providers with no honest value right now (missing hardware,
    /// first CPU sample). Listed, never invented.
    pub missing_providers: Vec<String>,
}

fn service_data(
    contract: &WidgetContract,
    source: &str,
    available: BTreeMap<String, serde_json::Value>,
) -> Result<ServiceWidgetData, ProjectError> {
    contract.ensure_valid()?;
    let service = contract.service.as_ref().ok_or_else(|| {
        ProjectError::new("WIDGET_SERVICE_MISSING", "contract has no service block")
    })?;
    let mut values = BTreeMap::new();
    let mut missing = Vec::new();
    for provider in &contract.data_providers {
        match available.get(provider) {
            Some(value) => {
                values.insert(provider.clone(), value.clone());
            }
            None => missing.push(provider.clone()),
        }
    }
    Ok(ServiceWidgetData {
        widget_id: contract.id.clone(),
        service_id: service.service_id.clone(),
        source: source.into(),
        values,
        missing_providers: missing,
    })
}

pub fn system_service_data(
    contract: &WidgetContract,
    snapshot: &LiveSystemData,
    cpu_percent: Option<f64>,
) -> Result<ServiceWidgetData, ProjectError> {
    let mut available = BTreeMap::new();
    if let Some(cpu) = cpu_percent {
        available.insert("cpu.usage".into(), serde_json::json!(cpu));
    }
    if let Some(mem) = &snapshot.mem {
        let used_kb = mem.total_kb.saturating_sub(mem.available_kb);
        available.insert("memory.used".into(), serde_json::json!(used_kb * 1024));
        available.insert(
            "memory.total".into(),
            serde_json::json!(mem.total_kb * 1024),
        );
    }
    if let Some(battery) = &snapshot.battery {
        available.insert("battery.level".into(), serde_json::json!(battery.percent));
        available.insert(
            "battery.charging".into(),
            serde_json::json!(battery.state == crate::live_data::BatteryState::Charging),
        );
    }
    service_data(contract, "local-system", available)
}

pub fn weather_service_data(
    contract: &WidgetContract,
    reading: &WeatherReading,
    slovak: bool,
) -> Result<ServiceWidgetData, ProjectError> {
    let mut available = BTreeMap::new();
    available.insert(
        "weather.temperature".into(),
        serde_json::json!(reading.temperature_c),
    );
    if let Some(label) = crate::live_data::weather_code_label(reading.weather_code, slovak) {
        available.insert("weather.condition".into(), serde_json::json!(label));
    }
    service_data(contract, "open-meteo", available)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerContainer {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
}

/// Parse the Docker Engine `GET /containers/json?all=1` shape.
/// Malformed top-level JSON is an error; entries without an id are
/// skipped rather than guessed.
pub fn parse_docker_containers(json: &str) -> Result<Vec<DockerContainer>, ProjectError> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| {
        ProjectError::new(
            "DOCKER_RESPONSE_INVALID",
            format!("Docker response is not JSON: {e}"),
        )
    })?;
    let items = value.as_array().ok_or_else(|| {
        ProjectError::new(
            "DOCKER_RESPONSE_INVALID",
            "Docker response is not a container list",
        )
    })?;
    let mut containers = Vec::new();
    for item in items {
        let Some(id) = item.get("Id").and_then(|v| v.as_str()) else {
            continue;
        };
        let name = item
            .get("Names")
            .and_then(|v| v.as_array())
            .and_then(|names| names.first())
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim_start_matches('/')
            .to_string();
        containers.push(DockerContainer {
            id: id.chars().take(12).collect(),
            name,
            image: item
                .get("Image")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            state: item
                .get("State")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string(),
            status: item
                .get("Status")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        });
    }
    Ok(containers)
}

pub fn docker_service_data(
    contract: &WidgetContract,
    containers: &[DockerContainer],
) -> Result<ServiceWidgetData, ProjectError> {
    let running: Vec<&DockerContainer> =
        containers.iter().filter(|c| c.state == "running").collect();
    let mut available = BTreeMap::new();
    available.insert(
        "docker.containers.running".into(),
        serde_json::json!(running.len()),
    );
    available.insert(
        "docker.containers.total".into(),
        serde_json::json!(containers.len()),
    );
    available.insert(
        "docker.containers.names".into(),
        serde_json::json!(running
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")),
    );
    service_data(contract, "docker-socket", available)
}

/// Extract the body of an HTTP/1.1 response (Content-Length or
/// chunked), refusing non-200 and oversized bodies.
pub fn parse_http_response(raw: &[u8]) -> Result<String, ProjectError> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| ProjectError::new("DOCKER_RESPONSE_INVALID", "no HTTP header terminator"))?;
    let headers = String::from_utf8_lossy(&raw[..split]).into_owned();
    let status_ok = headers
        .lines()
        .next()
        .map(|line| line.contains(" 200 "))
        .unwrap_or(false);
    if !status_ok {
        return Err(ProjectError::new(
            "DOCKER_RESPONSE_INVALID",
            format!(
                "Docker socket answered: {}",
                headers.lines().next().unwrap_or("no status line")
            ),
        ));
    }
    let body = &raw[split + 4..];
    if body.len() > MAX_DOCKER_RESPONSE_BYTES {
        return Err(ProjectError::new(
            "DOCKER_RESPONSE_INVALID",
            "Docker response exceeds the size cap",
        ));
    }
    let chunked = headers
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked");
    let decoded: Vec<u8> = if chunked {
        let mut out = Vec::new();
        let mut rest = body;
        loop {
            let line_end = rest
                .windows(2)
                .position(|w| w == b"\r\n")
                .ok_or_else(|| ProjectError::new("DOCKER_RESPONSE_INVALID", "bad chunk header"))?;
            let size_text = String::from_utf8_lossy(&rest[..line_end]).into_owned();
            let size = usize::from_str_radix(size_text.trim().split(';').next().unwrap_or(""), 16)
                .map_err(|_| ProjectError::new("DOCKER_RESPONSE_INVALID", "bad chunk size"))?;
            if size == 0 {
                break;
            }
            let start = line_end + 2;
            let end = start + size;
            if end > rest.len() {
                return Err(ProjectError::new(
                    "DOCKER_RESPONSE_INVALID",
                    "chunk overruns the response",
                ));
            }
            out.extend_from_slice(&rest[start..end]);
            if out.len() > MAX_DOCKER_RESPONSE_BYTES {
                return Err(ProjectError::new(
                    "DOCKER_RESPONSE_INVALID",
                    "Docker response exceeds the size cap",
                ));
            }
            rest = &rest[end..];
            if rest.starts_with(b"\r\n") {
                rest = &rest[2..];
            }
        }
        out
    } else {
        body.to_vec()
    };
    String::from_utf8(decoded).map_err(|_| {
        ProjectError::new(
            "DOCKER_RESPONSE_INVALID",
            "Docker response is not valid UTF-8",
        )
    })
}

/// Read containers from the local Docker unix socket. Read-only GET,
/// fixed path chosen by the backend (never by the contract), bounded
/// response, short timeouts. No TCP: a remote Docker daemon is out of
/// scope for a desktop widget.
#[cfg(unix)]
pub fn fetch_docker_containers(
    socket_path: &std::path::Path,
) -> Result<Vec<DockerContainer>, ProjectError> {
    use std::io::{Read, Write};
    let mut stream = std::os::unix::net::UnixStream::connect(socket_path).map_err(|e| {
        ProjectError::new(
            "DOCKER_UNAVAILABLE",
            format!(
                "cannot connect to Docker socket {}: {e}",
                socket_path.display()
            ),
        )
    })?;
    let timeout = Some(std::time::Duration::from_secs(5));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);
    stream
        .write_all(
            b"GET /containers/json?all=1 HTTP/1.1\r\nHost: docker\r\nAccept: application/json\r\nConnection: close\r\n\r\n",
        )
        .map_err(|e| ProjectError::new("DOCKER_UNAVAILABLE", format!("Docker request failed: {e}")))?;
    let mut raw = Vec::new();
    stream
        .take((MAX_DOCKER_RESPONSE_BYTES + 64 * 1024) as u64)
        .read_to_end(&mut raw)
        .map_err(|e| {
            ProjectError::new(
                "DOCKER_UNAVAILABLE",
                format!("Docker response unreadable: {e}"),
            )
        })?;
    parse_docker_containers(&parse_http_response(&raw)?)
}

#[cfg(not(unix))]
pub fn fetch_docker_containers(
    _socket_path: &std::path::Path,
) -> Result<Vec<DockerContainer>, ProjectError> {
    Err(ProjectError::new(
        "DOCKER_UNAVAILABLE",
        "Docker socket access requires a Unix platform",
    ))
}

// --- Credential plan: key stays behind the local backend ---

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceFetchPlan {
    pub widget_id: String,
    pub service_id: String,
    pub backend: String,
    pub transport: String,
    pub endpoint_host: Option<String>,
    pub credential_required: bool,
    pub credential_ref: Option<String>,
    pub credential_present: bool,
    /// Always `false`; stated explicitly so the UI/audit can assert it.
    pub key_sent_to_frontend: bool,
    pub ready: bool,
    pub blockers: Vec<String>,
}

/// Plan a backend fetch for a service widget. The plan carries the
/// credential *reference* and whether a key exists — never the key.
pub fn plan_service_fetch(
    contract: &WidgetContract,
    credential_present: bool,
) -> Result<ServiceFetchPlan, ProjectError> {
    contract.ensure_valid()?;
    let service = contract.service.as_ref().ok_or_else(|| {
        ProjectError::new("WIDGET_SERVICE_MISSING", "contract has no service block")
    })?;
    let credential_required = service.credential == "api-key";
    let mut blockers = Vec::new();
    if credential_required && !credential_present {
        blockers.push(format!(
            "API key {:?} is not stored yet; add it in Studio (it stays in the OS credential store)",
            service.credential_ref.clone().unwrap_or_default()
        ));
    }
    Ok(ServiceFetchPlan {
        widget_id: contract.id.clone(),
        service_id: service.service_id.clone(),
        backend: service.backend.clone(),
        transport: service.transport.clone(),
        endpoint_host: service.endpoint_host.clone(),
        credential_required,
        credential_ref: service.credential_ref.clone(),
        credential_present,
        key_sent_to_frontend: false,
        ready: blockers.is_empty(),
        blockers,
    })
}

/// Whether the contract's API key exists in the credential store.
/// The value is read by the backend only to test presence and is
/// dropped immediately; it is never returned, logged or serialized.
pub fn credential_present_in_store(
    contract: &WidgetContract,
    store: &dyn CredentialStore,
) -> Result<bool, ProjectError> {
    contract.ensure_valid()?;
    let Some(service) = &contract.service else {
        return Ok(false);
    };
    if service.credential != "api-key" {
        return Ok(false);
    }
    let reference = service.credential_ref.as_deref().unwrap_or_default();
    store
        .get(reference)
        .map(|value| value.is_some())
        .map_err(|e| ProjectError::new("WIDGET_CREDENTIAL_STORE", e.message))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weather_api_key_contract() -> WidgetContract {
        WidgetContract::from_json(include_str!(
            "../../../examples/widgets/weather-service/contract.json"
        ))
        .unwrap()
    }

    #[test]
    fn catalog_contracts_validate_clean() {
        let catalog = service_widget_catalog();
        let ids: Vec<&str> = catalog.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["weather", "system", "docker"]);
        for entry in &catalog {
            assert_eq!(entry.contract.validate(), vec![], "{}", entry.id);
            assert_eq!(entry.backend, "local");
            assert!(!entry.requires_api_key, "{}", entry.id);
        }
    }

    #[test]
    fn example_api_key_contract_is_valid_and_keyless() {
        let contract = weather_api_key_contract();
        assert_eq!(contract.validate(), vec![]);
        let plan = plan_service_fetch(&contract, false).unwrap();
        assert!(plan.credential_required);
        assert!(!plan.ready);
        assert!(!plan.key_sent_to_frontend);
        assert_eq!(plan.credential_ref.as_deref(), Some("weather-api-key"));
        let plan = plan_service_fetch(&contract, true).unwrap();
        assert!(plan.ready);
        // The serialized plan/contract never contain a key value.
        let text = serde_json::to_string(&plan).unwrap();
        assert!(!text.contains("sk-"));
    }

    #[test]
    fn bad_contracts_are_hard_rejected() {
        let base = catalog_entry("system").unwrap().contract;
        type Mutate = Box<dyn Fn(&mut WidgetContract)>;
        let cases: Vec<Mutate> = vec![
            Box::new(|c| c.capabilities.push("root.everything".into())),
            Box::new(|c| c.permissions.push("network.http".into())), // unjustified
            Box::new(|c| c.permissions.clear()),                     // unjustified capability
            Box::new(|c| c.lifecycle.activation = "always".into()),
            Box::new(|c| c.lifecycle.suspend_when_hidden = false),
            Box::new(|c| c.data_providers.push("shell.output".into())),
            Box::new(|c| c.data_providers.push("weather.temperature".into())), // wrong service
            Box::new(|c| {
                if let Some(s) = &mut c.service {
                    s.backend = "frontend".into();
                }
            }),
            Box::new(|c| {
                if let Some(s) = &mut c.service {
                    s.credential = "api-key".into();
                    s.credential_ref = Some("sk-live-secret-value".into());
                }
            }),
        ];
        for (index, mutate) in cases.iter().enumerate() {
            let mut contract = base.clone();
            mutate(&mut contract);
            assert!(!contract.validate().is_empty(), "case {index}");
            assert_eq!(
                contract.ensure_valid().unwrap_err().code,
                "WIDGET_CONTRACT_INVALID",
                "case {index}"
            );
        }
    }

    #[test]
    fn api_key_field_in_json_is_rejected_at_parse() {
        let text = r#"{"contractVersion":"1.0.0","id":"org.example.w","name":"W",
            "version":"1.0.0","kind":"service","capabilities":["render.declarative"],
            "permissions":[],"lifecycle":{"activation":"on-visible","suspendWhenHidden":true,
            "refreshIntervalMs":1000,"idleTimeoutMs":60000},
            "layout":{"mode":"declarative"},
            "service":{"serviceId":"weather","backend":"local","transport":"https",
            "credential":"api-key","credentialRef":"weather-api-key",
            "endpointHost":"api.example.com","apiKey":"sk-secret"}}"#;
        assert!(WidgetContract::from_json(text).is_err());
    }

    #[test]
    fn endpoint_host_rules() {
        assert!(is_valid_endpoint_host("api.open-meteo.com"));
        for bad in [
            "https://api.example.com",
            "api.example.com:443",
            "api.example.com/path",
            "127.0.0.1",
            "localhost",
            "user@api.example.com",
            "nodot",
        ] {
            assert!(!is_valid_endpoint_host(bad), "{bad}");
        }
    }

    #[test]
    fn lifecycle_runs_only_while_in_use() {
        let policy = catalog_entry("system").unwrap().contract.lifecycle;
        let mut lifecycle = WidgetLifecycle::new();
        // Hidden from the start: no run, no refresh.
        let d = lifecycle.tick(&policy, 0, false, false);
        assert_eq!(d.state, LifecycleState::Dormant);
        assert!(!d.should_run && !d.should_refresh);
        // Visible: activates and refreshes immediately.
        let d = lifecycle.tick(&policy, 1_000, true, true);
        assert_eq!(d.state, LifecycleState::Active);
        assert!(d.should_run && d.should_refresh);
        // Still visible but interval not elapsed: runs, no refresh.
        let d = lifecycle.tick(&policy, 1_500, true, true);
        assert!(d.should_run && !d.should_refresh);
        // Hidden: suspends, does no work even past the interval.
        let d = lifecycle.tick(&policy, 60_000, false, true);
        assert_eq!(d.state, LifecycleState::Suspended);
        assert!(!d.should_run && !d.should_refresh);
        // Idle past the timeout: dormant, state dropped.
        let d = lifecycle.tick(&policy, 60_000 + policy.idle_timeout_ms, false, false);
        assert_eq!(d.state, LifecycleState::Dormant);
        assert_eq!(lifecycle.refresh_count, 1);
        // Back in use: reactivates and refreshes again.
        let d = lifecycle.tick(&policy, 500_000, true, true);
        assert!(d.should_refresh);
        // An always-on policy never runs, even if it reaches runtime.
        let bad = LifecyclePolicy {
            activation: "always".into(),
            ..policy.clone()
        };
        let d = lifecycle.tick(&bad, 600_000, true, true);
        assert!(!d.should_run && !d.should_refresh);
    }

    fn wasm_layout_contract() -> WidgetContract {
        let mut contract = catalog_entry("system").unwrap().contract;
        contract.capabilities.push("layout.wasm-pure".into());
        contract.layout = LayoutPolicy {
            mode: "wasm-pure".into(),
            entrypoint: Some("layout.wasm".into()),
            fuel: Some(100_000),
            memory_bytes: None,
        };
        contract
    }

    #[test]
    fn wasm_layout_matches_reference() {
        let contract = wasm_layout_contract();
        assert_eq!(contract.validate(), vec![]);
        for input in [
            LayoutInput {
                width_px: 800,
                height_px: 400,
                component_count: 6,
            },
            LayoutInput {
                width_px: 200,
                height_px: 600,
                component_count: 4,
            },
            LayoutInput {
                width_px: 1920,
                height_px: 300,
                component_count: 12,
            },
            LayoutInput {
                width_px: 320,
                height_px: 240,
                component_count: 1,
            },
        ] {
            let wasm = run_wasm_layout(&contract, REFERENCE_LAYOUT_WAT.as_bytes(), input).unwrap();
            let reference = reference_layout(input).unwrap();
            assert_eq!(wasm.columns, reference.columns, "{input:?}");
            assert_eq!(wasm.rows, reference.rows, "{input:?}");
            assert_eq!(wasm.gap_px, reference.gap_px, "{input:?}");
            assert_eq!(wasm.cell_width_px, reference.cell_width_px, "{input:?}");
            assert!(wasm.fuel_consumed > 0);
        }
    }

    #[test]
    fn wasm_layout_rejects_impure_and_nondeterministic_modules() {
        let contract = wasm_layout_contract();
        let input = LayoutInput {
            width_px: 800,
            height_px: 400,
            component_count: 4,
        };
        // Data import: layout must be pure.
        let impure = r#"(module
            (import "scarlix" "metrics_cpu_permille" (func $cpu (result i32)))
            (func (export "scarlix_layout") (param i32 i32 i32) (result i32)
              (call $cpu)))"#;
        assert_eq!(
            run_wasm_layout(&contract, impure.as_bytes(), input)
                .unwrap_err()
                .code,
            "WIDGET_LAYOUT_IMPORT_DENIED"
        );
        // Stateful counter: second call differs.
        let stateful = r#"(module
            (global $n (mut i32) (i32.const 0))
            (func (export "scarlix_layout") (param i32 i32 i32) (result i32)
              (global.set $n (i32.add (global.get $n) (i32.const 1)))
              (i32.or (global.get $n)
                (i32.or (i32.shl (i32.const 4) (i32.const 8))
                        (i32.shl (i32.const 12) (i32.const 16))))))"#;
        assert_eq!(
            run_wasm_layout(&contract, stateful.as_bytes(), input)
                .unwrap_err()
                .code,
            "WIDGET_LAYOUT_NONDETERMINISTIC"
        );
        // Out-of-range result.
        let bad = r#"(module (func (export "scarlix_layout") (param i32 i32 i32) (result i32)
            (i32.const 0)))"#;
        assert_eq!(
            run_wasm_layout(&contract, bad.as_bytes(), input)
                .unwrap_err()
                .code,
            "WIDGET_LAYOUT_RESULT_INVALID"
        );
        // Declarative contract cannot run a layout module.
        let declarative = catalog_entry("system").unwrap().contract;
        assert_eq!(
            run_wasm_layout(&declarative, REFERENCE_LAYOUT_WAT.as_bytes(), input)
                .unwrap_err()
                .code,
            "WIDGET_LAYOUT_NOT_WASM"
        );
    }

    #[test]
    fn docker_parsing_and_service_data() {
        let json = r#"[
            {"Id":"abc123def456789","Names":["/web"],"Image":"nginx:latest","State":"running","Status":"Up 2 hours"},
            {"Id":"fedcba987654321","Names":["/db"],"Image":"postgres:16","State":"exited","Status":"Exited (0) 1 hour ago"},
            {"Names":["/no-id"],"State":"running"}
        ]"#;
        let containers = parse_docker_containers(json).unwrap();
        assert_eq!(containers.len(), 2);
        assert_eq!(containers[0].id, "abc123def456");
        assert_eq!(containers[0].name, "web");
        let contract = catalog_entry("docker").unwrap().contract;
        let data = docker_service_data(&contract, &containers).unwrap();
        assert_eq!(
            data.values["docker.containers.running"],
            serde_json::json!(1)
        );
        assert_eq!(data.values["docker.containers.total"], serde_json::json!(2));
        assert_eq!(
            data.values["docker.containers.names"],
            serde_json::json!("web")
        );
        assert!(parse_docker_containers("{}").is_err());
        assert!(parse_docker_containers("not json").is_err());
    }

    #[test]
    fn docker_http_response_parsing() {
        let body =
            r#"[{"Id":"abc","Names":["/web"],"Image":"nginx","State":"running","Status":"Up"}]"#;
        let plain = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        assert_eq!(parse_http_response(plain.as_bytes()).unwrap(), body);
        let chunked = format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{body}\r\n0\r\n\r\n",
            body.len()
        );
        assert_eq!(parse_http_response(chunked.as_bytes()).unwrap(), body);
        let error = "HTTP/1.1 500 Internal Server Error\r\n\r\nnope";
        assert!(parse_http_response(error.as_bytes()).is_err());
    }

    #[test]
    fn system_and_weather_service_data() {
        let contract = catalog_entry("system").unwrap().contract;
        let snapshot = LiveSystemData {
            cpu: None,
            mem: Some(crate::live_data::MemInfo {
                total_kb: 16_000_000,
                available_kb: 4_000_000,
            }),
            battery: None,
            interfaces: Vec::new(),
        };
        let data = system_service_data(&contract, &snapshot, None).unwrap();
        assert_eq!(
            data.values["memory.used"],
            serde_json::json!(12_000_000u64 * 1024)
        );
        // No CPU sample and no battery on a desktop: missing, not faked.
        assert!(data.missing_providers.contains(&"cpu.usage".to_string()));
        assert!(data
            .missing_providers
            .contains(&"battery.level".to_string()));

        let weather = catalog_entry("weather").unwrap().contract;
        let data = weather_service_data(
            &weather,
            &WeatherReading {
                temperature_c: 3.4,
                weather_code: 61,
            },
            true,
        )
        .unwrap();
        assert_eq!(data.values["weather.temperature"], serde_json::json!(3.4));
        assert_eq!(data.values["weather.condition"], serde_json::json!("dážď"));
    }

    #[test]
    fn contract_descriptor_cross_check() {
        let descriptor = WidgetDescriptor::from_json(include_str!(
            "../../../examples/widgets/system-monitor/widget.json"
        ))
        .unwrap();
        let mut contract = catalog_entry("system").unwrap().contract;
        contract.id = descriptor.id.clone();
        assert_eq!(
            validate_contract_against_descriptor(&contract, &descriptor),
            vec![]
        );
        contract.data_providers.retain(|p| p != "memory.used");
        assert!(!validate_contract_against_descriptor(&contract, &descriptor).is_empty());
    }

    #[test]
    fn allowed_imports_come_from_capabilities_only() {
        let system = catalog_entry("system").unwrap().contract;
        assert_eq!(
            system.allowed_host_imports(),
            vec!["scarlix.log", "scarlix.metrics_cpu_permille"]
        );
        // Backend-only capabilities never become sandbox imports.
        let weather = catalog_entry("weather").unwrap().contract;
        assert_eq!(weather.allowed_host_imports(), Vec::<String>::new());
        let docker = catalog_entry("docker").unwrap().contract;
        assert_eq!(docker.allowed_host_imports(), Vec::<String>::new());
    }
}
