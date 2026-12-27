//! WASM plugin sandbox (Starship/Mandara-inspired, own code).
//!
//! Plugins run in the wasmi interpreter (MIT/Apache-2.0) with fuel
//! metering (time bound), store limits (memory/tables/instances),
//! and *no* host imports unless the manifest declares the matching
//! permission. There is no filesystem or network import at all in
//! this version: declaring `network.http` or filesystem permissions
//! does not create an import, it is reported as unsupported so the
//! claim is never silently honoured. The only host functions are
//! `scarlix.log(i32)` (always available, bounded count) and
//! `scarlix.metrics_cpu_permille() -> i32` gated by
//! `system.metrics.read`.
//!
//! A plugin is a `.wasm` (or `.wat` for tests) module exporting
//! `scarlix_run() -> i32`. Opening/validating a project never runs
//! it; only an explicit run call does.

use serde::{Deserialize, Serialize};

use crate::plugin::PluginManifest;
use crate::storage::ProjectError;

pub const WASM_RUNTIME_KIND: &str = "wasm";
pub const DEFAULT_FUEL: u64 = 1_000_000;
pub const MAX_FUEL: u64 = 50_000_000;
pub const DEFAULT_MEMORY_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_MEMORY_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_MODULE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_LOG_LINES: usize = 64;

/// Built-in test plugin: logs once and returns 42, or the CPU
/// permille when the metrics import is linked (separate module so
/// the no-permission case still instantiates).
pub const TEST_PLUGIN_WAT: &str = r#"
(module
  (import "scarlix" "log" (func $log (param i32)))
  (memory (export "memory") 1)
  (func (export "scarlix_run") (result i32)
    (call $log (i32.const 7))
    (i32.const 42)))
"#;

pub const METRICS_PLUGIN_WAT: &str = r#"
(module
  (import "scarlix" "metrics_cpu_permille" (func $cpu (result i32)))
  (func (export "scarlix_run") (result i32)
    (call $cpu)))
"#;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmLimits {
    pub fuel: u64,
    pub memory_bytes: usize,
    pub table_elements: usize,
    pub instances: usize,
    pub memories: usize,
    pub tables: usize,
}

impl Default for WasmLimits {
    fn default() -> Self {
        Self {
            fuel: DEFAULT_FUEL,
            memory_bytes: DEFAULT_MEMORY_BYTES,
            table_elements: 10_000,
            instances: 1,
            memories: 1,
            tables: 4,
        }
    }
}

impl WasmLimits {
    pub fn validated(mut self) -> Result<Self, ProjectError> {
        if self.fuel == 0 || self.fuel > MAX_FUEL {
            return Err(ProjectError::new(
                "WASM_LIMITS_INVALID",
                format!("fuel must be in 1..={MAX_FUEL}"),
            ));
        }
        if self.memory_bytes == 0 || self.memory_bytes > MAX_MEMORY_BYTES {
            return Err(ProjectError::new(
                "WASM_LIMITS_INVALID",
                format!("memoryBytes must be in 1..={MAX_MEMORY_BYTES}"),
            ));
        }
        self.instances = self.instances.clamp(1, 4);
        self.memories = self.memories.clamp(1, 4);
        self.tables = self.tables.clamp(1, 16);
        self.table_elements = self.table_elements.clamp(1, 100_000);
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WasmRunReport {
    pub plugin_id: String,
    pub result: i32,
    pub fuel_consumed: u64,
    pub fuel_limit: u64,
    pub memory_limit_bytes: usize,
    pub log_codes: Vec<i32>,
    pub granted_permissions: Vec<String>,
    pub unsupported_permissions: Vec<String>,
    pub imports: Vec<String>,
    pub exports: Vec<String>,
}

struct HostState {
    limits: wasmi::StoreLimits,
    log_codes: Vec<i32>,
    cpu_permille: i32,
}

fn wasm_err(context: &str, e: impl std::fmt::Display) -> ProjectError {
    ProjectError::new("WASM_RUN_FAILED", format!("{context}: {e}"))
}

/// Run a WASM plugin module under the sandbox. `permissions` come
/// from the validated manifest; unknown permissions are refused by
/// manifest validation before this is called from the app layer,
/// and re-checked here.
pub fn run_wasm_plugin(
    plugin_id: &str,
    module_bytes: &[u8],
    permissions: &[String],
    limits: WasmLimits,
    cpu_permille: i32,
) -> Result<WasmRunReport, ProjectError> {
    if module_bytes.is_empty() || module_bytes.len() > MAX_MODULE_BYTES {
        return Err(ProjectError::new(
            "WASM_MODULE_INVALID",
            format!("module must be 1..={MAX_MODULE_BYTES} bytes"),
        ));
    }
    for permission in permissions {
        if !crate::permissions::is_known_permission(permission) {
            return Err(ProjectError::new(
                "WASM_PERMISSION_UNKNOWN",
                format!("unknown permission {permission:?}"),
            ));
        }
    }
    let limits = limits.validated()?;
    let mut config = wasmi::Config::default();
    config.consume_fuel(true);
    config.wasm_multi_memory(false);
    config.wasm_memory64(false);
    let engine = wasmi::Engine::new(&config);
    let module = wasmi::Module::new(&engine, module_bytes)
        .map_err(|e| wasm_err("parsing/validating module", e))?;
    let imports: Vec<String> = module
        .imports()
        .map(|i| format!("{}.{}", i.module(), i.name()))
        .collect();
    let exports: Vec<String> = module.exports().map(|e| e.name().to_string()).collect();
    // Refuse any import we do not explicitly provide. This is the
    // filesystem/network boundary: WASI and friends never link.
    let metrics_granted = permissions.iter().any(|p| p == "system.metrics.read");
    for import in &imports {
        let allowed = import == "scarlix.log"
            || (import == "scarlix.metrics_cpu_permille" && metrics_granted);
        if !allowed {
            return Err(ProjectError::new(
                "WASM_IMPORT_DENIED",
                format!(
                    "import {import:?} is not provided by the sandbox \
                     (no filesystem, network or WASI imports exist)"
                ),
            ));
        }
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
        HostState {
            limits: store_limits,
            log_codes: Vec::new(),
            cpu_permille: cpu_permille.clamp(0, 1000),
        },
    );
    store.limiter(|state: &mut HostState| &mut state.limits);
    store
        .set_fuel(limits.fuel)
        .map_err(|e| wasm_err("setting fuel", e))?;
    let mut linker = <wasmi::Linker<HostState>>::new(&engine);
    linker
        .func_wrap(
            "scarlix",
            "log",
            |mut caller: wasmi::Caller<'_, HostState>, code: i32| {
                let state = caller.data_mut();
                if state.log_codes.len() < MAX_LOG_LINES {
                    state.log_codes.push(code);
                }
            },
        )
        .map_err(|e| wasm_err("linking log", e))?;
    if metrics_granted {
        linker
            .func_wrap(
                "scarlix",
                "metrics_cpu_permille",
                |caller: wasmi::Caller<'_, HostState>| caller.data().cpu_permille,
            )
            .map_err(|e| wasm_err("linking metrics", e))?;
    }
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| wasm_err("instantiating plugin", e))?;
    let run = instance
        .get_typed_func::<(), i32>(&store, "scarlix_run")
        .map_err(|e| wasm_err("plugin must export scarlix_run() -> i32", e))?;
    let result = run
        .call(&mut store, ())
        .map_err(|e| wasm_err("running plugin (fuel/memory limits apply)", e))?;
    let remaining = store.get_fuel().unwrap_or(0);
    let unsupported: Vec<String> = permissions
        .iter()
        .filter(|p| p.as_str() != "system.metrics.read")
        .cloned()
        .collect();
    Ok(WasmRunReport {
        plugin_id: plugin_id.to_string(),
        result,
        fuel_consumed: limits.fuel.saturating_sub(remaining),
        fuel_limit: limits.fuel,
        memory_limit_bytes: limits.memory_bytes,
        log_codes: store.data().log_codes.clone(),
        granted_permissions: if metrics_granted {
            vec!["system.metrics.read".into()]
        } else {
            Vec::new()
        },
        unsupported_permissions: unsupported,
        imports,
        exports,
    })
}

/// Validate a manifest for the WASM runtime and run its entrypoint
/// bytes. The caller reads the entrypoint file (bounded); this
/// function never touches the filesystem.
pub fn run_wasm_manifest(
    manifest: &PluginManifest,
    module_bytes: &[u8],
    limits: WasmLimits,
    cpu_permille: i32,
) -> Result<WasmRunReport, ProjectError> {
    let errors = manifest.validate();
    if !errors.is_empty() {
        return Err(ProjectError::invalid(errors));
    }
    if manifest.runtime.kind != WASM_RUNTIME_KIND {
        return Err(ProjectError::new(
            "WASM_RUNTIME_MISMATCH",
            format!(
                "runtime kind {:?} is not {WASM_RUNTIME_KIND:?}; only WASM plugins run in the sandbox",
                manifest.runtime.kind
            ),
        ));
    }
    run_wasm_plugin(
        &manifest.id,
        module_bytes,
        &manifest.permissions,
        limits,
        cpu_permille,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plugin_runs_with_fuel_and_log() {
        let report = run_wasm_plugin(
            "org.example.test",
            TEST_PLUGIN_WAT.as_bytes(),
            &[],
            WasmLimits::default(),
            250,
        )
        .unwrap();
        assert_eq!(report.result, 42);
        assert_eq!(report.log_codes, vec![7]);
        assert!(report.fuel_consumed > 0);
        assert!(report.fuel_consumed < report.fuel_limit);
    }

    #[test]
    fn infinite_loop_traps_on_fuel() {
        let wat = r#"(module (func (export "scarlix_run") (result i32)
            (loop (br 0)) (i32.const 0)))"#;
        let err = run_wasm_plugin(
            "org.example.loop",
            wat.as_bytes(),
            &[],
            WasmLimits {
                fuel: 10_000,
                ..Default::default()
            },
            0,
        )
        .unwrap_err();
        assert_eq!(err.code, "WASM_RUN_FAILED");
    }

    #[test]
    fn filesystem_and_network_imports_denied() {
        for import in ["wasi_snapshot_preview1.fd_write", "env.fetch"] {
            let (module, name) = import.split_once('.').unwrap();
            let wat = format!(
                r#"(module (import "{module}" "{name}" (func))
                    (func (export "scarlix_run") (result i32) (i32.const 0)))"#
            );
            let err = run_wasm_plugin(
                "org.example.evil",
                wat.as_bytes(),
                &["network.http".into(), "filesystem.project.read".into()],
                WasmLimits::default(),
                0,
            )
            .unwrap_err();
            assert_eq!(err.code, "WASM_IMPORT_DENIED", "{import}");
        }
    }

    #[test]
    fn metrics_import_requires_permission() {
        let denied = run_wasm_plugin(
            "org.example.metrics",
            METRICS_PLUGIN_WAT.as_bytes(),
            &[],
            WasmLimits::default(),
            333,
        )
        .unwrap_err();
        assert_eq!(denied.code, "WASM_IMPORT_DENIED");
        let report = run_wasm_plugin(
            "org.example.metrics",
            METRICS_PLUGIN_WAT.as_bytes(),
            &["system.metrics.read".into()],
            WasmLimits::default(),
            333,
        )
        .unwrap();
        assert_eq!(report.result, 333);
        assert_eq!(report.granted_permissions, vec!["system.metrics.read"]);
    }

    #[test]
    fn memory_growth_is_capped() {
        // Grow memory far beyond the 1 MiB cap; trap_on_grow_failure
        // must turn it into a trap instead of allocating.
        let wat = r#"(module (memory 1)
            (func (export "scarlix_run") (result i32)
              (drop (memory.grow (i32.const 1024)))
              (i32.const 1)))"#;
        let err = run_wasm_plugin(
            "org.example.grow",
            wat.as_bytes(),
            &[],
            WasmLimits {
                memory_bytes: 1024 * 1024,
                ..Default::default()
            },
            0,
        )
        .unwrap_err();
        assert_eq!(err.code, "WASM_RUN_FAILED");
    }

    #[test]
    fn limits_are_validated() {
        assert!(WasmLimits {
            fuel: 0,
            ..Default::default()
        }
        .validated()
        .is_err());
        assert!(WasmLimits {
            memory_bytes: MAX_MEMORY_BYTES + 1,
            ..Default::default()
        }
        .validated()
        .is_err());
    }
}
