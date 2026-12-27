//! Diagnostic CLI (Starship-inspired, own code).
//!
//! When the binary is invoked with a known subcommand it runs the
//! CLI instead of opening the GUI: doctor, timings, explain,
//! print-config, commands, preset, live-preview, wasm, undo.
//! Every command supports `--json` for scripts and AI agents.
//! Mutating commands are explicit; preset refuses to overwrite
//! without `--force`.

use std::path::PathBuf;

use scarlix_core::{
    apply_builtin_preset, builtin_presets, command_catalogue, default_preview_dir,
    doctor_diagnostics, explain, live_preview_revert, live_preview_status, print_config,
    run_wasm_plugin, timings, AdapterDiagnostic, WasmLimits, TEST_PLUGIN_WAT,
};

use crate::commands::adapter_diagnostics;

const USAGE: &str = "\
ScarLiX Studio — desktop customization studio

Usage:
  scarlix-studio                      open the GUI
  scarlix-studio doctor [--dest <dir>] [--json]
  scarlix-studio timings [--json]
  scarlix-studio explain [topic] [--json]
  scarlix-studio print-config [--json]
  scarlix-studio commands [--json]
  scarlix-studio preset --list [--json]
  scarlix-studio preset <id> -o <dir> [--force] [--json]
  scarlix-studio live-preview status|revert [--json]
  scarlix-studio wasm test [--json]
  scarlix-studio undo <dir> [--json]
  scarlix-studio --help | --version
";

fn expand(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path)
}

fn print_json<T: serde::Serialize>(value: &T) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).unwrap_or_else(|_| "null".into())
    );
}

fn fail(json: bool, code: &str, message: &str) -> i32 {
    if json {
        print_json(&serde_json::json!({"error": {"code": code, "message": message}}));
    } else {
        eprintln!("error [{code}]: {message}");
    }
    1
}

/// Returns `Some(exit_code)` when a CLI subcommand ran, `None` to
/// open the GUI.
pub fn run_cli(args: &[String]) -> Option<i32> {
    let command = args.first().map(|s| s.as_str())?;
    let json = args.iter().any(|a| a == "--json");
    let positional: Vec<&String> = args[1..].iter().filter(|a| !a.starts_with("--")).collect();
    let adapters = || -> Vec<AdapterDiagnostic> { adapter_diagnostics() };
    match command {
        "--help" | "-h" | "help" => {
            print!("{USAGE}");
            Some(0)
        }
        "--version" | "-V" | "version" => {
            println!("scarlix-studio {}", env!("CARGO_PKG_VERSION"));
            Some(0)
        }
        "doctor" => {
            let dest = args
                .iter()
                .position(|a| a == "--dest")
                .and_then(|i| args.get(i + 1))
                .map(|p| expand(p));
            let report = doctor_diagnostics(adapters(), dest.as_deref());
            if json {
                print_json(&report);
            } else {
                println!(
                    "ScarLiX Studio {} on {}/{}",
                    report.app_version, report.os, report.arch
                );
                for finding in &report.findings {
                    println!("[{}] {}: {}", finding.status, finding.id, finding.detail);
                }
                if let Some(managed) = &report.managed {
                    println!(
                        "managed paths in {}: {}",
                        managed.dest_dir,
                        if managed.healthy {
                            "healthy"
                        } else {
                            "needs attention"
                        }
                    );
                    for finding in &managed.findings {
                        println!(
                            "  [{}] {} — {}",
                            finding.status, finding.path, finding.detail
                        );
                    }
                }
            }
            Some(0)
        }
        "timings" => {
            let entries = timings();
            if json {
                print_json(&entries);
            } else {
                for entry in &entries {
                    println!(
                        "{:>8} µs avg  {} ({} iterations)",
                        entry.average_micros, entry.label, entry.iterations
                    );
                }
            }
            Some(0)
        }
        "explain" => {
            let entries = explain(positional.first().map(|s| s.as_str()));
            if entries.is_empty() {
                return Some(fail(
                    json,
                    "EXPLAIN_UNKNOWN",
                    &format!(
                        "unknown topic {:?}; known: {}",
                        positional.first(),
                        explain(None)
                            .iter()
                            .map(|e| e.id.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ));
            }
            if json {
                print_json(&entries);
            } else {
                for entry in &entries {
                    println!("{} — {}", entry.title, entry.summary);
                    println!("  {}", entry.details);
                }
            }
            Some(0)
        }
        "print-config" => {
            let config = print_config(adapters());
            let _ = json;
            print_json(&config);
            Some(0)
        }
        "commands" => {
            let catalogue = command_catalogue();
            if json {
                print_json(&catalogue);
            } else {
                for entry in &catalogue {
                    println!("{}\n  {}", entry.usage, entry.summary);
                }
            }
            Some(0)
        }
        "preset" => {
            if args.iter().any(|a| a == "--list") || positional.is_empty() {
                let presets = builtin_presets();
                if json {
                    print_json(&presets);
                } else {
                    for preset in &presets {
                        println!("{:<16} {} — {}", preset.id, preset.name, preset.description);
                    }
                }
                return Some(0);
            }
            let preset_id = positional[0].as_str();
            let dest = args
                .iter()
                .position(|a| a == "-o" || a == "--output")
                .and_then(|i| args.get(i + 1))
                .map(|p| expand(p));
            let Some(dest) = dest else {
                return Some(fail(
                    json,
                    "PRESET_DEST_REQUIRED",
                    "preset needs an output directory: preset <id> -o <dir>",
                ));
            };
            let force = args.iter().any(|a| a == "--force" || a == "-f");
            match apply_builtin_preset(preset_id, &dest, force) {
                Ok(report) => {
                    if json {
                        print_json(&report);
                    } else {
                        println!(
                            "preset {} applied to {} (transaction {})",
                            report.preset_id, report.dest_dir, report.transaction_id
                        );
                        for file in &report.files {
                            println!("  {file}");
                        }
                        println!("undo: scarlix-studio undo {}", report.dest_dir);
                    }
                    Some(0)
                }
                Err(error) => Some(fail(json, error.code, &error.message)),
            }
        }
        "live-preview" => {
            let dir = default_preview_dir();
            match positional.first().map(|s| s.as_str()) {
                Some("revert") => match live_preview_revert(&dir) {
                    Ok(status) => {
                        if json {
                            print_json(&status);
                        } else {
                            println!("live preview reverted (active: {})", status.active);
                        }
                        Some(0)
                    }
                    Err(error) => Some(fail(json, error.code, &error.message)),
                },
                _ => {
                    let status = live_preview_status(&dir);
                    if json {
                        print_json(&status);
                    } else {
                        println!(
                            "live preview: active={} session={} revision={:?} channel={}",
                            status.active,
                            status.session_active,
                            status.revision,
                            status.channel_dir
                        );
                    }
                    Some(0)
                }
            }
        }
        "wasm" => {
            let cpu = 0;
            match run_wasm_plugin(
                "org.scarlix.test-plugin",
                TEST_PLUGIN_WAT.as_bytes(),
                &[],
                WasmLimits::default(),
                cpu,
            ) {
                Ok(report) => {
                    if json {
                        print_json(&report);
                    } else {
                        println!(
                            "wasm test plugin: result={} fuel={}/{} log={:?}",
                            report.result,
                            report.fuel_consumed,
                            report.fuel_limit,
                            report.log_codes
                        );
                    }
                    Some(0)
                }
                Err(error) => Some(fail(json, error.code, &error.message)),
            }
        }
        "undo" => {
            let Some(dest) = positional.first() else {
                return Some(fail(
                    json,
                    "UNDO_DEST_REQUIRED",
                    "undo needs a destination directory",
                ));
            };
            match scarlix_core::undo_last_transaction(&expand(dest)) {
                Ok(report) => {
                    if json {
                        print_json(&report);
                    } else {
                        println!(
                            "undid {} in {} (restored {:?}, removed {:?})",
                            report.transaction_id, report.dest_dir, report.restored, report.removed
                        );
                    }
                    Some(0)
                }
                Err(error) => Some(fail(json, error.code, &error.message)),
            }
        }
        _ => None,
    }
}
