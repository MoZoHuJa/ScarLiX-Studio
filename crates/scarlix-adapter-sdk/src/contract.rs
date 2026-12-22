//! Adapter contract test harness (guide section 19.4). Every adapter
//! — built-in or community example — must pass these checks. Returns
//! a list of failure strings; empty means the contract holds.

use std::path::Path;

use scarlix_core::validate::is_safe_relative_path;

use crate::capability::KNOWN_CAPABILITIES;
use crate::compatibility::CompatibilityStatus;
use crate::{DesktopAdapter, ProjectInput};

pub fn run_contract_checks(
    adapter: &dyn DesktopAdapter,
    input: &ProjectInput<'_>,
    dest_dir: &Path,
) -> Vec<String> {
    let mut failures = Vec::new();
    let manifest = adapter.manifest();

    // Manifest is valid and SDK-compatible.
    for error in manifest.validate() {
        failures.push(format!("manifest invalid: {error}"));
    }
    if !manifest.sdk_compatible() {
        failures.push("manifest sdkCompatibility does not cover this SDK".into());
    }

    // Capabilities are known identifiers and internally consistent
    // with the manifest's declared feature support.
    let capabilities = adapter.capabilities();
    if capabilities.adapter_id != manifest.id {
        failures.push("capability report adapter_id does not match manifest".into());
    }
    for cap in &capabilities.capabilities {
        if !KNOWN_CAPABILITIES.contains(&cap.id.as_str()) {
            failures.push(format!("unknown capability id {:?}", cap.id));
        }
        if cap.status != CompatibilityStatus::Native && cap.note.is_none() {
            failures.push(format!(
                "capability {} is {:?} without an explanatory note",
                cap.id, cap.status
            ));
        }
    }
    if manifest.capabilities.theme.export
        && capabilities.status_of("theme.colors") == CompatibilityStatus::Unsupported
    {
        failures.push("manifest claims theme export but theme.colors is unsupported".into());
    }

    // Validation is deterministic and produces findings (unsupported
    // features must surface, not vanish).
    let report_a = adapter.validate_project(input);
    let report_b = adapter.validate_project(input);
    if report_a != report_b {
        failures.push("validate_project is not deterministic".into());
    }
    if report_a.findings.is_empty() {
        failures.push("validate_project produced no findings".into());
    }
    for finding in &report_a.findings {
        if finding.status != CompatibilityStatus::Native && finding.explanation.is_empty() {
            failures.push(format!(
                "finding {} is {:?} without an explanation",
                finding.id, finding.status
            ));
        }
    }

    // Export planning is deterministic, writes nothing, and contains
    // only safe relative paths.
    if manifest.capabilities.theme.export {
        match (
            adapter.plan_export(input, dest_dir),
            adapter.plan_export(input, dest_dir),
        ) {
            (Ok(plan_a), Ok(plan_b)) => {
                if plan_a != plan_b {
                    failures.push("plan_export is not deterministic".into());
                }
                if plan_a.adapter_id != manifest.id {
                    failures.push("export plan adapter_id does not match manifest".into());
                }
                if plan_a.files.is_empty() {
                    failures.push("export plan contains no files".into());
                }
                for file in &plan_a.files {
                    if !is_safe_relative_path(&file.relative_path) {
                        failures.push(format!(
                            "export plan contains unsafe path {:?}",
                            file.relative_path
                        ));
                    }
                }
                if dest_dir.exists() {
                    let written: Vec<_> = std::fs::read_dir(dest_dir)
                        .map(|entries| entries.flatten().collect())
                        .unwrap_or_default();
                    if !written.is_empty() {
                        failures.push("plan_export wrote into the destination directory".into());
                    }
                }
            }
            (Err(e), _) | (_, Err(e)) => {
                failures.push(format!("plan_export failed for a valid project: {e}"));
            }
        }
    }

    failures
}
